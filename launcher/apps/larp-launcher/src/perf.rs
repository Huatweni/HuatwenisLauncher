//! Performance report: what the last game session's log (`logs/play.log.err`) says about
//! frame rate, smoothness, card memory and frame generation, in plain words, plus a history
//! of past sessions (`logs/performance-history.jsonl`) to compare against.
//!
//! The engine writes a summary every ~5 s (`larp_gpu::host`): real frames per second, the
//! times between presents (median / 95th / 99th / longest), the card's memory in use and
//! its budget. Frame generation reports its state (`fg_state ... presented_per_real=`) about
//! once a second. Nothing here runs or changes the game.
use anyhow::{Context, Result};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::OnceLock;

/// Draw calls per frame from which a window counts as gameplay (menus and loading screens
/// draw a few hundred at most; the city draws thousands).
const GAMEPLAY_DRAWS: f32 = 500.;
/// A present interval longer than this is a hitch you can feel.
const HITCH_MS: f32 = 100.;

/// One ~5 s summary from the engine.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Window {
    /// Seconds from the first line of the log.
    pub at_s: f32,
    pub unfocused: bool,
    pub real_fps: f32,
    pub draws: f32,
    pub gpu_pct: Option<f32>,
    pub p99_ms: Option<f32>,
    pub max_ms: Option<f32>,
    pub used_mb: Option<u32>,
    pub budget_mb: Option<u32>,
    /// Shown frames per real frame in this window (frame generation), when reported.
    pub shown_per_real: Option<f32>,
}

impl Window {
    pub fn gameplay(&self) -> bool {
        self.draws >= GAMEPLAY_DRAWS
    }
    pub fn free_mb(&self) -> Option<i64> {
        Some(i64::from(self.budget_mb?) - i64::from(self.used_mb?))
    }
}

/// A whole session read from the log.
#[derive(Clone, Debug, Default)]
pub struct Session {
    pub first_timeout_s: Option<f32>,
    pub started: String,
    pub length_s: f32,
    pub windows: Vec<Window>,
    /// Frame generation states while in gameplay: status -> readings.
    pub fg_states: BTreeMap<String, usize>,
    pub slow_shaders: usize,
    pub slow_submits: usize,
    /// Card memory trims that evicted something.
    pub trims: usize,
}

/// The numbers a session comes down to, kept in the history.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Summary {
    #[serde(default)]
    pub engine: Option<String>,
    #[serde(default)]
    pub over_run: usize,
    #[serde(default)]
    pub first_timeout_s: Option<f32>,
    pub id: String,
    pub started: String,
    pub settings: String,
    pub minutes: f32,
    pub gameplay_minutes: f32,
    pub real_fps: f32,
    pub low_fps: f32,
    pub shown_fps: f32,
    pub p99_ms: f32,
    pub hitches: usize,
    pub longest_ms: f32,
    pub gpu_pct: f32,
    pub min_free_mb: Option<i64>,
    pub budget_mb: Option<u32>,
    pub fg_ok_pct: Option<f32>,
    pub slow_shaders: usize,
    pub slow_submits: usize,
    pub trims: usize,
}

fn re(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).expect("valid pattern"))
}

/// Seconds since 1970 of the log's UTC stamp `2026-12-19T20:09:00.123456Z`.
fn seconds(stamp: &str) -> Option<f64> {
    let s = stamp.strip_suffix('Z')?;
    let (date, clock) = s.split_once('T')?;
    let mut d = date.split('-').map(|p| p.parse::<i64>().ok());
    let (y, m, day) = (d.next()??, d.next()??, d.next()??);
    let mut c = clock.split(':');
    let (h, min) = (c.next()?.parse::<i64>().ok()?, c.next()?.parse::<i64>().ok()?);
    let sec: f64 = c.next()?.parse().ok()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&day) {
        return None;
    }
    // Days from civil (Howard Hinnant).
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some((days * 86_400 + h * 3_600 + min * 60) as f64 + sec)
}

/// Reads a session from the engine's log text.
pub fn parse(text: &str) -> Session {
    static ANSI: OnceLock<Regex> = OnceLock::new();
    static HOST: OnceLock<Regex> = OnceLock::new();
    static TIMES: OnceLock<Regex> = OnceLock::new();
    static MEM: OnceLock<Regex> = OnceLock::new();
    static FG: OnceLock<Regex> = OnceLock::new();
    static BUSY: OnceLock<Regex> = OnceLock::new();
    static EVICT: OnceLock<Regex> = OnceLock::new();
    let ansi = re(&ANSI, r"\x1b\[[0-9;]*m");
    let host = re(&HOST, r"larp_gpu::host: ([\d.]+) fps, [\d.]+ ms/frame .*? ([\d.]+) draws/frame");
    let times = re(&TIMES, r"times between presents over \d+ frames: .*?99th ([\d.]+), longest ([\d.]+)");
    let mem = re(&MEM, r"the card's own in use (\d+) MB of a budget of (\d+) MB");
    let fg = re(&FG, r"fg_state .*?presented_per_real=([\d.]+) status=(\w+)");
    let busy = re(&BUSY, r"about (\d+)% busy");
    let evict = re(&EVICT, r"vram trim: .*evicted: textures (\d+) .*shadows (\d+) .*kept-mips (\d+)");

    let mut s = Session::default();
    let (mut origin, mut last) = (None::<f64>, 0f64);
    let mut ratios: Vec<f32> = vec![];
    let mut states: Vec<String> = vec![];
    let mut timing: Option<(f64, f32, f32)> = None;
    for raw in text.lines() {
        let line = ansi.replace_all(raw, "");
        let Some(now) = line.split_whitespace().next().and_then(seconds) else {
            continue;
        };
        let origin = *origin.get_or_insert_with(|| {
            s.started = line.split_whitespace().next().unwrap_or_default().to_string();
            now
        });
        last = now;
        if s.first_timeout_s.is_none() && line.contains("fence timed out") {
            s.first_timeout_s = Some((now - origin) as f32);
        }
        if let Some(m) = fg.captures(&line) {
            ratios.push(m[1].parse().unwrap_or(1.));
            states.push(m[2].to_string());
        } else if let Some(m) = times.captures(&line) {
            timing = Some((now, m[1].parse().unwrap_or(0.), m[2].parse().unwrap_or(0.)));
        } else if let Some(m) = host.captures(&line) {
            let mut w = Window {
                unfocused: states.iter().any(|st| st == "unfocused"),
                at_s: (now - origin) as f32,
                real_fps: m[1].parse().unwrap_or(0.),
                draws: m[2].parse().unwrap_or(0.),
                gpu_pct: busy.captures(&line).and_then(|b| b[1].parse().ok()),
                ..Default::default()
            };
            if let Some((t, p99, max)) = timing.take()
                && (now - t).abs() < 1.
            {
                w.p99_ms = Some(p99);
                w.max_ms = Some(max);
            }
            if !ratios.is_empty() {
                w.shown_per_real = Some(ratios.iter().sum::<f32>() / ratios.len() as f32);
            }
            if w.gameplay() {
                for st in states.drain(..) {
                    *s.fg_states.entry(st).or_default() += 1;
                }
            }
            ratios.clear();
            states.clear();
            s.windows.push(w);
        } else if let Some(m) = mem.captures(&line) {
            if let Some(w) = s.windows.last_mut()
                && w.used_mb.is_none()
                && (now - origin) as f32 - w.at_s < 1.
            {
                w.used_mb = m[1].parse().ok();
                w.budget_mb = m[2].parse().ok();
            }
        } else if line.contains("pipeline blobs: one creation from its blob took over") {
            s.slow_shaders += 1;
        } else if line.contains("host: slow submission") {
            s.slow_submits += 1;
        } else if let Some(m) = evict.captures(&line)
            && (1..=3).any(|i| &m[i] != "0")
        {
            s.trims += 1;
        }
    }
    if let Some(origin) = origin {
        s.length_s = (last - origin) as f32;
    }
    s
}

fn mean(v: impl Iterator<Item = f32>) -> Option<f32> {
    let (sum, n) = v.fold((0., 0usize), |(s, n), x| (s + x, n + 1));
    (n > 0).then(|| sum / n as f32)
}

fn median(mut v: Vec<f32>) -> Option<f32> {
    if v.is_empty() {
        return None;
    }
    v.sort_by(f32::total_cmp);
    Some(v[v.len() / 2])
}

impl Session {
    /// The windows the numbers come from: gameplay, or everything when there was none.
    fn counted(&self) -> Vec<&Window> {
        let play: Vec<&Window> = self.windows.iter().filter(|w| w.gameplay()).collect();
        if play.is_empty() { self.windows.iter().collect() } else { play }
    }

    pub fn summary(&self, id: &str, settings: &str) -> Summary {
        let w = self.counted();
        let gameplay = self.windows.iter().filter(|w| w.gameplay()).count();
        let real = mean(w.iter().map(|w| w.real_fps)).unwrap_or(0.);
        let ratio = mean(w.iter().filter_map(|w| w.shown_per_real)).unwrap_or(1.);
        let fg_total: usize = self.fg_states.values().sum();
        let mut consecutive = 0;
        let mut over_run = 0;
        for sample in &self.windows {
            if sample.budget_mb.is_some_and(|b| b > 0) && sample.free_mb().is_some_and(|f| f < 0) {
                consecutive += 1;
                over_run = over_run.max(consecutive);
            } else {
                consecutive = 0;
            }
        }
        Summary {
            over_run,
            engine: None,
            first_timeout_s: self.first_timeout_s,
            id: id.to_string(),
            started: self.started.clone(),
            settings: settings.to_string(),
            minutes: self.length_s / 60.,
            gameplay_minutes: gameplay as f32 * 5. / 60.,
            real_fps: real,
            low_fps: w.iter().map(|w| w.real_fps).fold(f32::INFINITY, f32::min).min(real),
            shown_fps: real * ratio,
            p99_ms: median(w.iter().filter_map(|w| w.p99_ms).collect()).unwrap_or(0.),
            hitches: w.iter().filter(|w| w.max_ms.is_some_and(|m| m > HITCH_MS)).count(),
            longest_ms: w.iter().filter_map(|w| w.max_ms).fold(0., f32::max),
            gpu_pct: mean(w.iter().filter_map(|w| w.gpu_pct)).unwrap_or(0.),
            min_free_mb: w.iter().filter_map(|w| w.free_mb()).min(),
            budget_mb: w.iter().filter_map(|w| w.budget_mb).max(),
            fg_ok_pct: (fg_total > 0)
                .then(|| *self.fg_states.get("ok").unwrap_or(&0) as f32 * 100. / fg_total as f32),
            slow_shaders: self.slow_shaders,
            slow_submits: self.slow_submits,
            trims: self.trims,
        }
    }
}

/// What a frame generation state means, for the findings.
fn fg_reason(status: &str) -> &'static str {
    match status {
        "paused_no_inputs" => "the game sent no camera data to frame generation (menus, phone, map, cutscenes, or the window out of focus)",
        "no_reflex_frame" => "Reflex had no frame to pair it with (loading, or Reflex off)",
        "upshift_held" | "transition" => "frame generation was switching on or off",
        "paused_menu" | "paused" => "a menu was open",
        _ => "frame generation was not running",
    }
}

impl Summary {
    /// Plain-language findings, the most important first.
    pub fn findings(&self, s: &Session) -> Vec<String> {
        let mut out = vec![];
        if let Some(at) = self.first_timeout_s {
            out.push(format!("GPU wait timed out {at:.0} seconds after start. Save this report before restarting."));
        }
        if self.over_run >= 3 {
            out.push(format!("Video memory exceeded its budget for {} readings in a row. Try a lower resolution next launch.", self.over_run));
        }
        if self.gameplay_minutes < 1. {
            out.push("Less than a minute of gameplay was recorded: play longer for numbers worth comparing.".into());
        }
        if let Some(ok) = self.fg_ok_pct
            && ok < 80.
        {
            let worst = s
                .fg_states
                .iter()
                .filter(|(k, _)| k.as_str() != "ok")
                .max_by_key(|(_, v)| **v)
                .map(|(k, _)| k.as_str())
                .unwrap_or("");
            out.push(format!(
                "Frame generation ran only {ok:.0}% of gameplay; most often because {}. The screen showed about {:.0} fps instead of {:.0}.",
                fg_reason(worst),
                self.shown_fps,
                self.real_fps * 2.
            ));
        }
        if let (Some(free), Some(budget)) = (self.min_free_mb, self.budget_mb) {
            if free < 0 {
                out.push(format!("Card memory ran out: {} MB over the {budget} MB budget at the worst moment. Expect blurry textures and big fps drops; lower draw distance or textures.", -free));
            } else if free < 400 {
                out.push(format!("Card memory got tight: only {free} MB of {budget} MB left at the worst moment."));
            }
        }
        if self.hitches > 0 {
            out.push(format!(
                "{} of the 5-second windows had a hitch over {HITCH_MS:.0} ms (longest {:.0} ms).",
                self.hitches, self.longest_ms
            ));
        }
        if self.real_fps > 0. && self.low_fps < self.real_fps * 0.75 {
            out.push(format!("The frame rate dipped to {:.0} real fps in the worst window (average {:.0}).", self.low_fps, self.real_fps));
        }
        if self.gpu_pct > 95. {
            out.push(format!("The graphics card was {:.0}% busy: it is the limit. Lower settings to gain fps.", self.gpu_pct));
        } else if self.gameplay_minutes >= 1. && self.gpu_pct < 70. && self.real_fps < 29.5 {
            out.push(format!("The graphics card was only {:.0}% busy while under 30 fps: the CPU or the game's own work is the limit, not graphics settings.", self.gpu_pct));
        }
        if self.slow_shaders > 20 {
            out.push(format!("{} shaders took over 100 ms to prepare: short stutters while the cache warms up; they fade over the next sessions.", self.slow_shaders));
        }
        if self.trims > 0 {
            out.push(format!("Textures were evicted from card memory {} times to make room.", self.trims));
        }
        if out.is_empty() {
            out.push("No problems found: steady frame rate, memory to spare and frame generation running.".into());
        }
        out
    }

    /// The report as text, for a message to whoever helps tune the game.
    pub fn text(&self, s: &Session, previous: Option<&Summary>) -> String {
        let mut t = String::new();
        let free = self.min_free_mb.map_or("?".into(), |f| f.to_string());
        let budget = self.budget_mb.map_or("?".into(), |b| b.to_string());
        t += &format!("Huatweni performance report · session {}\n", self.started);
        t += &format!("Settings: {}\n", self.settings);
        t += &format!(
            "Length {:.1} min, gameplay {:.1} min\n",
            self.minutes, self.gameplay_minutes
        );
        t += &format!(
            "Real fps {:.1} (worst window {:.1}), shown ~{:.0}; p99 frame {:.1} ms; hitches {} (longest {:.0} ms)\n",
            self.real_fps, self.low_fps, self.shown_fps, self.p99_ms, self.hitches, self.longest_ms
        );
        t += &format!(
            "GPU {:.0}% busy; card memory min free {free} of {budget} MB; frame generation running {}\n",
            self.gpu_pct,
            self.fg_ok_pct.map_or("n/a".into(), |p| format!("{p:.0}%"))
        );
        t += &format!(
            "Slow shader preparations {}, slow submissions {}, texture evictions {}\n",
            self.slow_shaders, self.slow_submits, self.trims
        );
        t += &format!("Engine {}. Longest over-budget run {} readings.\n", self.engine.as_deref().unwrap_or("unknown"), self.over_run);
        let focused: Vec<_> = s.windows.iter().filter(|w| w.gameplay() && !w.unfocused).collect();
        if let Some(real) = mean(focused.iter().map(|w| w.real_fps)) {
            let shown = mean(focused.iter().filter_map(|w| w.shown_per_real.map(|r| r * w.real_fps)));
            let p99 = median(focused.iter().filter_map(|w| w.p99_ms).collect());
            t += &format!("Gameplay excluding known focus loss (samples {}) {:.1} real fps, shown {}, median window p99 {} ms.\n",
                focused.len(), real, shown.map_or("unknown".into(), |v| format!("~{v:.1}")),
                p99.map_or("unknown".into(), |v| format!("{v:.1}")));
        }
        if !s.fg_states.is_empty() {
            let states: Vec<String> = s.fg_states.iter().map(|(k, v)| format!("{k}={v}")).collect();
            t += &format!("Frame generation states: {}\n", states.join(" "));
        }
        if let Some(p) = previous {
            if self.engine.is_none() || p.engine.is_none() || self.engine != p.engine || self.settings != p.settings || self.settings == "unknown settings" {
                t += "Comparison caution. Engine or recorded settings differ or are unknown.\n";
            }
            t += &format!(
                "Previous session {}: real fps {:.1}, shown ~{:.0}, p99 {:.1} ms, hitches {}, min free {} MB ({})\n",
                p.started,
                p.real_fps,
                p.shown_fps,
                p.p99_ms,
                p.hitches,
                p.min_free_mb.map_or("?".into(), |f| f.to_string()),
                p.settings
            );
        }
        t += "Findings:\n";
        for f in self.findings(s) {
            t += &format!("- {f}\n");
        }
        // The roughest windows: the longest 99th-percentile frame, then the lowest fps.
        let mut slow: Vec<&Window> = s.windows.iter().filter(|w| w.gameplay()).collect();
        slow.sort_by(|a, b| {
            b.p99_ms.unwrap_or(0.).total_cmp(&a.p99_ms.unwrap_or(0.)).then(a.real_fps.total_cmp(&b.real_fps))
        });
        if !slow.is_empty() {
            t += "Roughest moments (minute:second, real fps, p99 ms, GPU %, free MB):\n";
            for w in slow.iter().take(5) {
                t += &format!(
                    "  {:02}:{:02}  {:.1}  {}  {}  {}\n",
                    (w.at_s / 60.) as u32,
                    (w.at_s % 60.) as u32,
                    w.real_fps,
                    w.p99_ms.map_or("?".into(), |v| format!("{v:.1}")),
                    w.gpu_pct.map_or("?".into(), |v| format!("{v:.0}")),
                    w.free_mb().map_or("?".into(), |v| v.to_string())
                );
            }
        }
        t
    }
}

/// The session's settings in a few words, from `logs/play.log` (what the engine started with):
/// "Xbox Series S · DLSS quality · FG 2x · draw 80%".
pub fn session_settings(play_log: &str) -> String {
    let value = |key: &str| {
        play_log
            .lines()
            .find_map(|l| l.split_once(&format!("{key}=")).map(|(_, v)| v.split_whitespace().next().unwrap_or("").to_string()))
    };
    let mut parts = vec![];
    if let Some(console) = play_log.lines().find_map(|l| l.strip_prefix("console").map(|v| v.trim().to_string())) {
        parts.push(console);
    }
    if let Some(size) = play_log.lines().find(|l| l.contains("options set:"))
        .and_then(|l| l.split_once("resolution="))
        .and_then(|(_, tail)| tail.split(',').next())
        .filter(|v| v.len() <= 12 && v.contains('x') && v.bytes().all(|c| c.is_ascii_digit() || c == b'x'))
    {
        parts.push(size.to_string());
    }
    match (value("LARP_UPSCALER"), value("LARP_UPSCALER_SCALE")) {
        (Some(u), Some(m)) => parts.push(format!("{} {m}", u.to_uppercase())),
        (Some(u), None) => parts.push(u.to_uppercase()),
        _ => {}
    }
    if let Some(fg) = value("LARP_FRAME_GENERATION") {
        parts.push(if fg == "off" { "no FG".into() } else { format!("FG {fg}") });
    }
    if let Some(lod) = value("LARP_LOD_SCALE_DEFAULT").and_then(|v| v.parse::<f32>().ok()) {
        parts.push(format!("draw {:.0}%", lod * 100.));
    }
    if parts.is_empty() { "unknown settings".into() } else { parts.join(" · ") }
}

/// How long ago a log stamp was, in words ("12 min ago", "3 h ago", "2 days ago").
pub fn ago(stamp: &str, now_unix: f64) -> String {
    let Some(t) = seconds(stamp) else {
        return "earlier".into();
    };
    let s = (now_unix - t).max(0.);
    match s {
        s if s < 90. => "just now".into(),
        s if s < 3_600. => format!("{:.0} min ago", s / 60.),
        s if s < 86_400. => format!("{:.0} h ago", s / 3_600.),
        s if s < 2. * 86_400. => "yesterday".into(),
        s => format!("{:.0} days ago", s / 86_400.),
    }
}

pub fn now_unix() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0., |d| d.as_secs_f64())
}

/// Past sessions, oldest first.
pub fn history(logs: &Path) -> Vec<Summary> {
    std::fs::read_to_string(logs.join("performance-history.jsonl"))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

/// Adds `summary` to the history unless that session is already there; at most 200 kept.
pub fn remember(logs: &Path, summary: &Summary) -> Result<()> {
    let mut all = history(logs);
    if let Some(old) = all.iter_mut().find(|s| s.id == summary.id) {
        if old == summary || old.minutes > summary.minutes {
            return Ok(());
        }
        *old = summary.clone();
    } else {
        all.push(summary.clone());
    }
    let keep = all.len().saturating_sub(200);
    let text: String = all[keep..]
        .iter()
        .map(|s| serde_json::to_string(s).map(|l| l + "\n"))
        .collect::<std::result::Result<_, _>>()?;
    std::fs::write(logs.join("performance-history.jsonl"), text).context("Could not save the performance history")
}

/// The last session's id: `logs/session.json`'s launch id, or the log's first timestamp.
pub fn session_id(logs: &Path, s: &Session) -> String {
    std::fs::read_to_string(logs.join("session.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| v.get("launch_id")?.as_str().map(str::to_string))
        .unwrap_or_else(|| s.started.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = "\
2026-12-19T20:09:00.000000Z  INFO larp_gpu::host: start\n\
2026-12-19T20:09:04.000000Z  INFO larp_gpu::slfg: fg_state backend=streamline req_mult=2 eff_mult=2 presented_per_real=2.00 status=ok vram_est_mib=70\n\
2026-12-19T20:09:05.000000Z  INFO larp_gpu::host: times between presents over 150 frames: shortest 3.4 ms, median 33.4, 95th percentile 40.4, 99th 50.0, longest 180.0; change\n\
2026-12-19T20:09:05.000100Z  INFO larp_gpu::host: 30.0 fps, 33.3 ms/frame (0.1 ms preparing), 4000 draws/frame; dropped per frame: 0; the card about 80% busy\n\
2026-12-19T20:09:05.000200Z  INFO larp_gpu::host:   card memory, the system's count: the card's own in use 8000 MB of a budget of 8288 MB, the PC's shared\n\
2026-12-19T20:09:09.000000Z  INFO larp_gpu::slfg: fg_state backend=streamline req_mult=2 eff_mult=1 presented_per_real=1.00 status=paused_no_inputs vram_est_mib=70\n\
2026-12-19T20:09:10.000000Z  INFO larp_gpu::host: 20.0 fps, 50 ms/frame (0.1 ms preparing), 5000 draws/frame; the card about 90% busy\n\
2026-12-19T20:09:10.000100Z  INFO larp_gpu::host:   card memory, the system's count: the card's own in use 8400 MB of a budget of 8288 MB\n\
2026-12-19T20:09:11.000000Z  WARN larp_gpu::pipeline::blobs: pipeline blobs: one creation from its blob took over 100 ms in the driver\n\
2026-12-19T20:09:12.000000Z  INFO larp_gpu::cardmem::trim: vram trim: tier hot; use 99%; evicted: textures 12 (300 MB), shadows 0 (0 MB), kept-mips 0 (0 MB); remade 0\n\
2026-12-19T20:09:15.000000Z  INFO larp_gpu::host: 60.0 fps, 16 ms/frame (0.1 ms preparing), 30 draws/frame; the card about 5% busy\n";

    #[test]
    fn reads_windows_memory_fg_and_events() {
        let s = parse(LOG);
        assert_eq!(s.windows.len(), 3);
        assert_eq!(s.windows[0].p99_ms, Some(50.));
        assert_eq!(s.windows[0].free_mb(), Some(288));
        assert_eq!(s.windows[1].free_mb(), Some(-112));
        assert_eq!(s.windows[1].p99_ms, None, "a timing line belongs only to its own window");
        assert_eq!((s.slow_shaders, s.trims), (1, 1));
        assert_eq!(s.fg_states.get("ok"), Some(&1));
        assert_eq!(s.fg_states.get("paused_no_inputs"), Some(&1));
        assert!((s.length_s - 15.).abs() < 0.01);
        let sum = s.summary("x", "Huatweni");
        // The menu window (30 draws) is left out of the numbers.
        assert_eq!(sum.real_fps, 25.);
        assert_eq!(sum.low_fps, 20.);
        assert_eq!(sum.shown_fps, 25. * 1.5);
        assert_eq!(sum.min_free_mb, Some(-112));
        assert_eq!(sum.hitches, 1);
        assert_eq!(sum.fg_ok_pct, Some(50.));
        let findings = sum.findings(&s).join("\n");
        assert!(findings.contains("Card memory ran out: 112 MB over"), "{findings}");
        assert!(findings.contains("Frame generation ran only 50%"), "{findings}");
        let text = sum.text(&s, None);
        assert!(text.contains("Roughest moments") && text.contains("00:05  30.0  50.0"), "{text}");
    }

    #[test]
    fn memory_warnings_require_consecutive_valid_samples() {
        let mut session = parse(&LOG.replace("status=ok", "status=unfocused"));
        assert!(session.windows[0].unfocused);
        let report = session.summary("id", "a").text(&session, None);
        assert!(report.contains("excluding known focus loss (samples 1) 20.0 real fps"));
        let high = session.windows[1].clone();
        session.windows = vec![high.clone(), high.clone(), Window::default(), high.clone()];
        assert_eq!(session.summary("id", "a").over_run, 2);
        session.windows.extend([high.clone(), high]);
        let summary = session.summary("id", "a");
        assert_eq!(summary.over_run, 3);
        assert!(summary.findings(&session)[0].contains("3 readings"));
        let mut old = serde_json::to_value(&summary).unwrap();
        for field in ["engine", "over_run", "first_timeout_s"] {
            old.as_object_mut().unwrap().remove(field);
        }
        assert_eq!(serde_json::from_value::<Summary>(old).unwrap().over_run, 0);
    }

    #[test]
    fn first_timeout_and_comparison_survive_report_export() {
        let session = parse(&format!("{LOG}malformed\n2026-12-19T20:09:17.000000Z WARN Wait on gpu fence timed out after 500ms\n2026-12-19T20:09:18.000000Z WARN fence timed out\n"));
        let mut summary = session.summary("id", "a");
        assert_eq!(summary.first_timeout_s, Some(17.));
        summary.engine = Some("abcd".into());
        let report = summary.text(&session, Some(&session.summary("old", "b")));
        assert!(report.contains("Comparison caution") && report.contains("GPU wait timed out"));
        assert!(session_settings("options set: resolution=1920x1080, frame_rate=30").contains("1920x1080"));
    }

    #[test]
    fn settings_come_from_the_play_log() {
        let log = "settings       lmb.toml: LARP_UPSCALER=dlss\nsettings       lmb.toml: LARP_UPSCALER_SCALE=quality\nsettings       lmb.toml: LARP_FRAME_GENERATION=2x\nsettings       lmb.toml: LARP_LOD_SCALE_DEFAULT=0.80\nconsole        Xbox Series S\n";
        assert_eq!(session_settings(log), "Xbox Series S · DLSS quality · FG 2x · draw 80%");
        assert_eq!(session_settings(""), "unknown settings");
    }

    #[test]
    fn stamps_count_seconds_since_1970() {
        assert_eq!(seconds("1970-01-01T00:00:01.5Z"), Some(1.5));
        assert_eq!(seconds("2026-12-19T20:09:08Z"), Some(1_797_710_948.0));
        assert_eq!(seconds("garbage"), None);
    }

    #[test]
    fn history_keeps_each_session_once() -> Result<()> {
        let d = tempfile::tempdir()?;
        let s = parse(LOG);
        remember(d.path(), &s.summary("a", "x"))?;
        remember(d.path(), &s.summary("a", "x"))?;
        remember(d.path(), &s.summary("b", "y"))?;
        let h = history(d.path());
        assert_eq!(h.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["a", "b"]);
        assert_eq!(h[0], s.summary("a", "x"));
        Ok(())
    }

    #[test]
    fn the_installed_log_reads_when_present() {
        let logs = Path::new(r"C:\Games\Grand Theft Auto VI\Ports\Huatweni Launcher\logs");
        let Ok(text) = std::fs::read_to_string(logs.join("play.log.err")) else {
            return;
        };
        let s = parse(&text);
        assert!(!s.windows.is_empty());
        let sum = s.summary(&session_id(logs, &s), "installed");
        assert!(sum.real_fps > 0.);
        println!("{}", sum.text(&s, None));
    }
}
