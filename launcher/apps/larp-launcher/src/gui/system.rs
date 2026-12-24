use super::kit::{Check, Ink, Size, Tone};
use super::*;
use larp_launcher::{bench as runner, runtimes, session_log, sysinfo};

pub(crate) const SYSTEM_TABS: &[&str] = &["Overview", "Runtimes", "Benchmarking", "Logs"];
const REFRESH: u32 = 20000;
const REFLEX: u32 = 20001;
const MODE: u32 = 20002;
const POWER: u32 = 20003;
const HAGS: u32 = 20004;
const DOWNLOAD: u32 = 20100;
const EXPORT: u32 = 20200;
const OPEN: u32 = 20201;
const PAGE: u32 = 20202;
const COUNT: usize = 8;
#[derive(Default)]
pub(crate) struct SystemState {
    rows: Vec<runtimes::Check>,
    plugins: Vec<(&'static str, bool)>,
    mode: Option<bool>,
    entries: Vec<session_log::Entry>,
    page: usize,
    pub(super) runs: Vec<runner::Run>,
    pub(super) track: usize,
    pub(super) run_page: usize,
    pub(super) worker: Option<std::thread::JoinHandle<Result<String>>>,
    last: Option<usize>,
    live: bool,
}
impl SystemState {
    pub(crate) fn running(&self) -> bool {
        self.worker.is_some()
    }
    fn refresh(&mut self, root: &Path) {
        self.rows = runtimes::scan(root);
        self.plugins = runtimes::plugins(root, &sysinfo::probe().gpu, &self.rows);
        self.mode = sysinfo::game_mode();
        self.entries = session_log::history(root);
        self.page = 0;
        self.runs = runner::history(root);
        self.run_page = 0;
    }
}
/// Each hardware target with what this PC has in brackets; 0 means it wasn't detected.
fn hardware_targets(avx: bool, threads: u32, ram_gb: u32, vram_mb: u32) -> [(&'static str, String, Option<bool>); 4] {
    let have = |n: u32, unit: &str| match n {
        0 => "(unknown)".to_string(),
        n => format!("(you have {n}{unit})"),
    };
    let cpu = if avx { "(your CPU has them)" } else { "(your CPU lacks them)" };
    [
        ("AVX2, BMI2 and FMA", cpu.to_string(), Some(avx)),
        ("8 logical processors", have(threads, ""), (threads > 0).then_some(threads >= 8)),
        ("16 GB system memory", have(ram_gb, " GB"), (ram_gb > 0).then_some(ram_gb >= 16)),
        (
            "8 GB dedicated graphics memory",
            have((vram_mb + 512) / 1024, " GB"),
            (vram_mb > 0).then_some(vram_mb >= 8000),
        ),
    ]
}

#[test]
fn hardware_targets_name_what_this_pc_has() {
    let owner = hardware_targets(true, 28, 32, 10053);
    assert_eq!((owner[1].0, owner[1].1.as_str()), ("8 logical processors", "(you have 28)"));
    assert_eq!(owner[2].1, "(you have 32 GB)");
    assert_eq!(owner[3].1, "(you have 10 GB)");
    assert!(owner.iter().all(|t| t.2 == Some(true)));
    let none = hardware_targets(false, 0, 0, 0);
    assert!(none[1..].iter().all(|t| t.1 == "(unknown)" && t.2.is_none()));
}
impl AppState {
    pub(crate) fn system_page(&mut self, p: &mut Painter, sub: usize, area: Rect) {
        if self.system.last != Some(sub) {
            self.system.last = Some(sub);
            self.system.refresh(&self.root);
        }
        match sub {
            0 => self.overview(p, area),
            1 => self.runtime_list(p, area),
            2 => self.benchmark_page(p, area),
            _ => self.logs_page(p, area),
        }
    }
    fn check_line(&mut self, p: &mut Painter, x: f32, y: f32, name: &str, ok: Option<bool>) {
        if ok.is_none() {
            self.text(p, "?", x + 5., y + 15., Size::Small, Ink::Mute);
        } else {
            self.status(
                p,
                x,
                y,
                match ok {
                    Some(true) => Check::Ok,
                    Some(false) => Check::Warn,
                    None => Check::Pending,
                },
            );
        }
        self.text(p, name, x + 30., y + 15., Size::Body, Ink::Main);
    }
    fn overview(&mut self, p: &mut Painter, a: Rect) {
        let s = sysinfo::probe();
        let w = (a.w - 20.) * 0.5;
        let x = a.x + 24.;
        let right = a.x + w + 20.;
        let y = a.y;
        self.card(p, Rect::new(a.x, y, w, 286.), false);
        self.card(p, Rect::new(a.x, y + 302., w, a.h - 302.), false);
        self.card(p, Rect::new(right, y, w, 286.), false);
        self.card(p, Rect::new(right, y + 302., w, a.h - 302.), false);
        self.heading(p, x, y + 39., "Hardware");
        let version_text = self.hw.driver_version.clone();
        let driver = version_text.as_deref().unwrap_or("—");
        for (i, (key, value)) in [
            ("CPU", s.cpu.clone()),
            ("GPU", s.gpu.clone()),
            ("RAM", format!("{} GB", s.ram_gb)),
            ("Driver", driver.to_owned()),
            ("OS", s.os.clone()),
        ]
        .into_iter()
        .enumerate()
        {
            let top = y + 83. + i as f32 * 42.;
            self.text(p, key, x, top, Size::Small, Ink::Dim);
            let value = kit::clip_text(p, &value, w - 126., kit::tok(Size::Body));
            self.text(p, &value, x + 78., top, Size::Body, Ink::Main);
        }
        self.heading(p, x, y + 342., "Hardware targets");
        #[cfg(target_arch = "x86_64")]
        let avx = std::is_x86_feature_detected!("avx2")
            && std::is_x86_feature_detected!("bmi2")
            && std::is_x86_feature_detected!("fma");
        #[cfg(not(target_arch = "x86_64"))]
        let avx = false;
        for (i, (label, have, ok)) in hardware_targets(avx, s.threads, s.ram_gb, s.vram_mb)
            .into_iter()
            .enumerate()
        {
            let top = y + 382. + i as f32 * 55.;
            let label = kit::clip_text(p, label, w - 78., kit::tok(Size::Body));
            self.check_line(p, x, top, &label, ok);
            // What this PC has: smaller and dimmer than the target itself.
            let used = p.measure(&label, kit::tok(Size::Body), false) + 8.;
            let have = kit::clip_text(p, &have, w - 78. - used, kit::tok(Size::Small));
            self.text(p, &have, x + 30. + used, top + 15., Size::Small, Ink::Dim);
        }
        let x = right + 24.;
        self.heading(p, x, y + 39., "Plugins");
        self.btn_on(
            p,
            REFRESH,
            Rect::new(a.right() - 142., y + 13., 120., 36.),
            "Rescan",
            Tone::Ghost,
            kit::SURFACE,
        );
        for i in 0..self.system.plugins.len() {
            let (label, ok) = self.system.plugins[i];
            self.check_line(p, x, y + 68. + i as f32 * 44., label, Some(ok));
        }
        self.text(
            p,
            "These are hardware guidelines. Actual performance varies.",
            a.x + 24.,
            a.bottom() - 34.,
            Size::Small,
            Ink::Dim,
        );
        self.heading(p, x, y + 342., "System settings");
        let nv = self.hw.vendor == Some(0x10de);
        let reflex = matches!(self.cfg.graphics.reflex.as_str(), "on" | "boost");
        self.text(
            p,
            "?   Status unknown or unavailable on this PC.",
            x,
            a.bottom() - 34.,
            Size::Small,
            Ink::Dim,
        );
        let version = discover::parse_driver_version(driver)
            .filter(|_| nv)
            .map(|_| !preflight::is_nvidia_driver_outdated(driver));
        for (i, (label, ok, id)) in [
            ("Windows Game Mode", self.system.mode, MODE),
            ("Hardware GPU scheduling", self.hw.hags_enabled, HAGS),
            (
                "Power saver off",
                self.hw.power_saver_active.map(|b| !b),
                POWER,
            ),
            ("NVIDIA driver 621.01 or newer", version, 0),
            ("NVIDIA Reflex low latency", nv.then_some(reflex), REFLEX),
        ]
        .into_iter()
        .enumerate()
        {
            let top = y + 378. + i as f32 * 51.;
            if !nv && i >= 3 {
                continue;
            }
            self.check_line(p, x, top, label, ok);
            if id != 0 && ok != Some(true) && (id != REFLEX || nv) {
                self.btn_on(
                    p,
                    id,
                    Rect::new(a.right() - 132., top - 8., 110., 34.),
                    if id == REFLEX { "Enable" } else { "Open" },
                    Tone::Ghost,
                    kit::SURFACE,
                );
            }
        }
    }
    fn runtime_list(&mut self, p: &mut Painter, a: Rect) {
        self.heading(p, a.x, a.y + 31., "Runtime components");
        self.btn(
            p,
            REFRESH,
            Rect::new(a.right() - 150., a.y, 150., 42.),
            "Rescan",
            Tone::Secondary,
        );
        for i in 0..self.system.rows.len() {
            let y = a.y + 58. + i as f32 * 78.;
            let r = &self.system.rows[i];
            let (name, ok, detail) = (r.name, r.ok, r.detail);
            self.card(p, Rect::new(a.x, y, a.w, 66.), false);
            self.check_line(p, a.x + 22., y + 22., name, Some(ok));
            self.text(
                p,
                detail,
                a.x + 360.,
                y + 37.,
                Size::Small,
                if ok { Ink::Dim } else { Ink::Warn },
            );
            if !ok {
                self.btn_on(
                    p,
                    DOWNLOAD + i as u32,
                    Rect::new(a.right() - 172., y + 12., 150., 42.),
                    "Download",
                    Tone::Secondary,
                    kit::SURFACE,
                );
            }
        }
        self.text(p,"Visual C++ comes from Microsoft. For bundled DLLs, download Setup and choose the current install folder.",a.x,a.bottom()-34.,Size::Small,Ink::Dim);
    }
    fn logs_page(&mut self, p: &mut Painter, a: Rect) {
        self.heading(p, a.x, a.y + 31., "Play sessions");
        self.btn(
            p,
            OPEN,
            Rect::new(
                a.right()
                    - if self.system.entries.is_empty() {
                        152.
                    } else {
                        346.
                    },
                a.y,
                152.,
                44.,
            ),
            "Open logs",
            Tone::Secondary,
        );
        if !self.system.entries.is_empty() {
            self.btn(
                p,
                EXPORT,
                Rect::new(a.right() - 184., a.y, 184., 44.),
                "Export history",
                Tone::Primary,
            );
        }
        for (x, label) in [
            (18., "Started"),
            (266., "Build"),
            (424., "Settings"),
            (568., "Time"),
            (702., "FPS / Low"),
            (892., "Hitches"),
            (1020., "Exit"),
        ] {
            self.text(p, label, a.x + x, a.y + 72., Size::Small, Ink::Dim);
        }
        let n = self.system.entries.len();
        if n == 0 {
            self.text(
                p,
                "Your first session will appear here after you play.",
                a.x + 18.,
                a.y + 123.,
                Size::Body,
                Ink::Dim,
            );
            return;
        }
        let start = self.system.page * COUNT;
        for i in start..n.min(start + COUNT) {
            let e = &self.system.entries[i];
            let y = a.y + 106. + (i - start) as f32 * 51.;
            let cols = [
                (18., e.date()),
                (266., e.build.clone()),
                (424., e.settings.chars().take(9).collect()),
                (
                    568.,
                    e.end.map_or("—".into(), |end| {
                        format!("{} min", (end - e.start).max(0) / 60)
                    }),
                ),
                (
                    702.,
                    e.fps.map_or("—".into(), |v| {
                        format!("{v:.1} / {:.1}", e.low.unwrap_or_default())
                    }),
                ),
                (892., e.hitches.to_string()),
                (
                    1020.,
                    match e.crash {
                        Some(true) => "Error",
                        Some(false) => "Clean",
                        None if e.end.is_none() => "Unfinished",
                        None => "No exit code",
                    }
                    .into(),
                ),
            ];
            self.card(p, Rect::new(a.x, y, a.w, 46.), false);
            for (x, label) in cols {
                self.text(p, &label, a.x + x, y + 29., Size::Body, Ink::Main);
            }
        }
        self.text(
            p,
            "Export includes up to 200 session summaries and settings hashes.",
            a.x,
            a.bottom() - 37.,
            Size::Small,
            Ink::Dim,
        );
        let pages = n.div_ceil(COUNT);
        if pages > 1 {
            self.stepper(
                p,
                PAGE,
                Rect::new(a.right() - 200., a.bottom() - 49., 200., 42.),
                &format!("{} / {pages}", self.system.page + 1),
                self.system.page,
                pages,
            );
        }
    }
    pub(crate) fn system_click(
        &mut self,
        id: u32,
        dir: i32,
        _fraction: Option<f32>,
    ) -> Result<Action> {
        match id {
            REFRESH => {
                self.hw = discover::hardware();
                self.system.refresh(&self.root);
                self.toast("Components rescanned".into(), None);
            }
            MODE => return Ok(Action::Draft("ms-settings:gaming-gamemode".into())),
            POWER => return Ok(Action::Draft("ms-settings:powersleep".into())),
            HAGS => return Ok(Action::Draft("ms-settings:display-advancedgraphics".into())),
            REFLEX => self.edit("NVIDIA Reflex enabled", |cfg| {
                cfg.graphics.reflex = "on".into()
            })?,
            DOWNLOAD..=20109 => {
                if let Some(row) = self
                    .system
                    .rows
                    .get((id - DOWNLOAD) as usize)
                    .filter(|r| !r.ok)
                {
                    return Ok(Action::Draft(row.url.into()));
                }
            }
            EXPORT => {
                return Ok(Action::Reveal(session_log::export(
                    &self.root,
                    &self.system.entries,
                )?));
            }
            OPEN => {
                let path = self.root.join("logs");
                core::clean(&path)?;
                fs::create_dir_all(&path)?;
                return Ok(Action::Open(path));
            }
            PAGE => {
                self.system.page = self
                    .system
                    .page
                    .saturating_add_signed(dir as isize)
                    .min(self.system.entries.len().div_ceil(COUNT).saturating_sub(1))
            }
            _ => return self.benchmark_click(id, dir),
        }
        Ok(Action::None)
    }
    pub(crate) fn system_tick(&mut self) -> bool {
        if self.system.live != self.launch.is_some() {
            self.system.live = self.launch.is_some();
            self.system.last = None;
            return true;
        }
        if self.system.worker.as_ref().is_some_and(|w| w.is_finished()) {
            let msg = match self.system.worker.take().unwrap().join() {
                Ok(Ok(msg)) => msg,
                Ok(Err(e)) => format!("{e:#}"),
                Err(_) => "VIrage stopped unexpectedly".into(),
            };
            self.system.last = None;
            self.toast(msg, None);
            return true;
        }
        false
    }
}

#[test]
fn system_pages_render_and_export() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let mut app = smoke::fixture(root, None, root.join("art"))?;
    app.save_now("Setup complete", |cfg| {
        cfg.meta.setup_done = true;
        Ok(())
    })?;
    session_log::Session::start(root).finish(Some(0));
    app.goto(Page::System);
    app.until = 0.;
    for (sub, control) in [REFRESH, DOWNLOAD + 1, 21010, EXPORT]
        .into_iter()
        .enumerate()
    {
        app.sub = sub;
        smoke::frame(&mut app)?;
        ensure!(
            app.hits.iter().any(|h| h.node == control),
            "Missing action {control} on System page {sub}"
        );
        if let Some(out) = std::env::var_os("SYSTEM_SCREENSHOTS") {
            larp_ui::soft::write_png(
                &app.software(),
                &Path::new(&out).join(format!("system-{sub}.png")),
            )?;
        }
    }
    let Action::Reveal(path) = app.system_click(EXPORT, 1, None)? else {
        bail!("Missing diagnostics file")
    };
    ensure!(path.is_file());
    Ok(())
}
