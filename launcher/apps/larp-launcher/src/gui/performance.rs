//! Tools → Performance: the last session's report (`larp_launcher::perf`), compared with the
//! one before, plus the recent history. Read from the logs when the page opens; nothing runs.
use super::paint::{AMBER, CYAN, LINE, PANEL, PINK, SUB, WHITE, boxy, fit, label};
use super::*;
use larp_launcher::perf::{self, Session, Summary};

pub(crate) const PERF_PAGE: u32 = 86;
pub(crate) const PERF_SAVE: u32 = 87;
pub(crate) const PERF_REFRESH: u32 = 88;

const GREEN: Rgba = Rgba::hex(0x5be49b);

#[derive(Default)]
pub(crate) struct PerfView {
    pub session: Session,
    pub summary: Summary,
    pub previous: Option<Summary>,
    /// Newest first, this session included.
    pub history: Vec<Summary>,
    pub problem: Option<String>,
}

impl AppState {
    /// Reads the last session and records it in the history.
    pub(crate) fn perf_load(&mut self) {
        let logs = self.root.join("logs");
        let mut view = PerfView::default();
        match fs::read_to_string(logs.join("play.log.err")) {
            Err(_) => view.problem = Some("No game session recorded yet: play once, then open this page again.".into()),
            Ok(text) => {
                let session = perf::parse(&text);
                if session.windows.is_empty() {
                    view.problem = Some("The last session ended before the game showed a frame.".into());
                } else {
                    let settings = perf::session_settings(&fs::read_to_string(logs.join("play.log")).unwrap_or_default());
                    let mut summary = session.summary(&perf::session_id(&logs, &session), &settings);
                    summary.engine = fs::read_to_string(logs.join("session.json")).ok()
                        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
                        .and_then(|v| {
                            let hash = v.get("sha256")?.as_str()?;
                            (v.get("launch_id")?.as_str()? == summary.id && hash.len() == 64
                                && hash.bytes().all(|b| b.is_ascii_hexdigit())).then(|| hash[..12].to_owned())
                        });
                    if let Err(e) = perf::remember(&logs, &summary) {
                        self.log(&format!("{e:#}"));
                    }
                    let mut history = perf::history(&logs);
                    history.reverse();
                    view.previous = history.iter().find(|s| s.id != summary.id).cloned();
                    view.history = history;
                    view.summary = summary;
                    view.session = session;
                }
            }
        }
        self.perf = view;
    }

    /// Writes the report as text in the logs folder and returns its path.
    pub(crate) fn perf_save(&mut self) -> Result<PathBuf> {
        ensure!(self.perf.problem.is_none() && !self.perf.session.windows.is_empty(), "No session to report");
        let v = &self.perf;
        let text = v.summary.text(&v.session, v.previous.as_ref());
        let stamp: String = v.summary.started.chars().filter(char::is_ascii_digit).take(14).collect();
        let path = core::inside(&self.root, Path::new(&format!("logs/performance-report-{stamp}.txt")))?;
        fs::write(&path, text).context("Could not write the report")?;
        Ok(path)
    }

    pub(crate) fn performance(&mut self, p: &mut Painter, x: f32, y: f32) {
        let body = TypeToken { size: 15., line: 22., semibold: false };
        let small = TypeToken { size: 13., line: 18., semibold: true };
        self.back(p, x, y, "Performance");
        self.button(p, PERF_REFRESH, Rect::new(x + 1232. - 300., y + 100., 120., 42.), "Refresh", false);
        self.button(p, PERF_SAVE, Rect::new(x + 1232. - 170., y + 100., 170., 42.), "Save report", false);
        if let Some(problem) = self.perf.problem.clone() {
            let r = Rect::new(x + 48., y + 170., 1184., 80.);
            boxy(p, r, PANEL);
            label(p, &problem, r.x + 24., r.y + 48., 17., SUB);
            return;
        }
        let s = self.perf.summary.clone();
        let prev = self.perf.previous.clone().filter(|p| {
            s.engine.is_some() && s.engine == p.engine && s.settings != "unknown settings" && s.settings == p.settings
        });
        let now = perf::now_unix();
        let head = format!(
            "Last session, {} · {} · {:.0} min, {:.1} min of it in the game world",
            perf::ago(&s.started, now),
            s.settings,
            s.minutes,
            s.gameplay_minutes
        );
        let head = fit(p, &head, 1184., 15.);
        p.text(&head, x + 48., y + 176., body, SUB, false);

        // Six numbers, each with the change since the previous session.
        // `higher_better`: None for a number that is neither good nor bad by itself.
        let delta = |now: f32, before: Option<f32>, higher_better: Option<bool>, unit: &str| -> (String, Rgba) {
            match before {
                Some(b) if (now - b).abs() >= 0.1 => {
                    let d = (now - b).abs();
                    let n = if d < 10. { format!("{d:.1}") } else { format!("{d:.0}") };
                    let tone = match higher_better {
                        Some(h) if (now > b) == h => GREEN,
                        Some(_) => PINK,
                        None => SUB,
                    };
                    (format!("{}{n}{unit} vs last", if now > b { "+" } else { "−" }), tone)
                }
                Some(_) => ("same as last".into(), SUB),
                None => ("first session recorded".into(), SUB),
            }
        };
        let free = s.min_free_mb.map_or("?".into(), |f| format!("{f} MB"));
        let cards: [(&str, String, String, (String, Rgba)); 6] = [
            ("REAL FPS", format!("{:.1}", s.real_fps), format!("worst window {:.0}", s.low_fps), delta(s.real_fps, prev.as_ref().map(|p| p.real_fps), Some(true), "")),
            ("ON SCREEN", format!("~{:.0}", s.shown_fps), "with frame gen".into(), delta(s.shown_fps, prev.as_ref().map(|p| p.shown_fps), Some(true), "")),
            ("SMOOTHNESS", format!("{:.0} ms", s.p99_ms), format!("{} hitches", s.hitches), delta(s.p99_ms, prev.as_ref().map(|p| p.p99_ms), Some(false), " ms")),
            ("GRAPHICS CARD", format!("{:.0}%", s.gpu_pct), "busy on average".into(), delta(s.gpu_pct, prev.as_ref().map(|p| p.gpu_pct), None, "%")),
            ("CARD MEMORY", free, format!("least free, of {}", s.budget_mb.map_or("?".into(), |b| format!("{:.1} GB", b as f32 / 1024.))), delta(s.min_free_mb.unwrap_or(0) as f32, prev.as_ref().and_then(|p| p.min_free_mb).map(|f| f as f32), Some(true), " MB")),
            ("FG RUNNING", s.fg_ok_pct.map_or("n/a".into(), |v| format!("{v:.0}%")), "of gameplay".into(), delta(s.fg_ok_pct.unwrap_or(0.), prev.as_ref().and_then(|p| p.fg_ok_pct), Some(true), "%")),
        ];
        let (gap, cy) = (12., y + 196.);
        let cw = (1184. - 5. * gap) / 6.;
        for (i, (title, value, detail, (change, tone))) in cards.iter().enumerate() {
            let r = Rect::new(x + 48. + i as f32 * (cw + gap), cy, cw, 118.);
            boxy(p, r, PANEL.alpha(0.92));
            label(p, title, r.x + 16., r.y + 26., 12., SUB.alpha(0.8));
            label(p, value, r.x + 16., r.y + 60., 26., CYAN);
            let d = fit(p, detail, cw - 28., 13.);
            p.text(&d, r.x + 16., r.y + 84., small, SUB, false);
            let c = fit(p, change, cw - 28., 13.);
            p.text(&c, r.x + 16., r.y + 104., small, *tone, false);
        }

        // What it means.
        let findings = s.findings(&self.perf.session);
        let fr = Rect::new(x + 48., y + 328., 1184., 236.);
        boxy(p, fr, PANEL.alpha(0.92));
        label(p, "WHAT THIS MEANS", fr.x + 20., fr.y + 30., 12., SUB.alpha(0.8));
        p.push_clip(fr);
        let mut ty = fr.y + 60.;
        for f in &findings {
            let good = f.starts_with("No problems");
            p.rect(Rect::new(fr.x + 22., ty - 9., 7., 7.), if good { GREEN } else { AMBER }, 3.5);
            let end = p.wrap(f, fr.x + 40., ty, fr.w - 64., body, WHITE);
            ty = end + 30.;
        }
        p.pop_clip();

        // Recent sessions.
        let hy = y + 578.;
        label(p, "RECENT SESSIONS", x + 48., hy, 12., SUB.alpha(0.8));
        let cols: [(&str, f32); 8] = [
            ("When", 0.),
            ("Settings", 130.),
            ("Game min", 560.),
            ("Real fps", 660.),
            ("On screen", 760.),
            ("p99 ms", 870.),
            ("Hitches", 960.),
            ("Least free", 1060.),
        ];
        for (name, cx) in cols {
            p.text(name, x + 60. + cx, hy + 26., small, SUB, false);
        }
        p.rect(Rect::new(x + 48., hy + 34., 1184., 1.), LINE, 0.);
        let rows: Vec<Summary> = self.perf.history.iter().take(5).cloned().collect();
        for (i, h) in rows.iter().enumerate() {
            let ry = hy + 58. + i as f32 * 26.;
            let tone = if i == 0 { WHITE } else { SUB };
            let settings = fit(p, &h.settings, 410., 13.);
            let cells = [
                perf::ago(&h.started, now),
                settings,
                format!("{:.1}", h.gameplay_minutes),
                format!("{:.1}", h.real_fps),
                format!("~{:.0}", h.shown_fps),
                format!("{:.0}", h.p99_ms),
                h.hitches.to_string(),
                h.min_free_mb.map_or("?".into(), |f| format!("{f} MB")),
            ];
            for ((_, cx), cell) in cols.iter().zip(cells.iter()) {
                p.text(cell, x + 60. + cx, ry, small, tone, false);
            }
        }
    }
}
