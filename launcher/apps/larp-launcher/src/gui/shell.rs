//! The window chrome: logo and main tabs down the left side, the sub tabs and setting search
//! along the top, and the bottom bar (version menu, status, PLAY with its caret menu).
use super::kit::*;
use super::*;

pub(crate) const SIDEBAR_W: f32 = 176.;
pub(crate) const SUB_H: f32 = 52.;
/// Where page content starts and the bottom bar begins (canvas units).
pub(crate) const CONTENT_TOP: f32 = SUB_H + 4.;
pub(crate) const BOTTOM_TOP: f32 = 742.;

/// The area a page module paints into.
pub(crate) fn content(x: f32) -> Rect {
    Rect::new(x + 48., CONTENT_TOP + 8., 1184., BOTTOM_TOP - CONTENT_TOP - 16.)
}

fn section_page(section: Section) -> Page {
    match section {
        Section::Core | Section::Visuals | Section::Advanced => Page::Graphics,
        Section::Display => Page::Display,
        Section::Hdr => Page::Hdr,
        Section::Controls | Section::DualSense => Page::Controls,
        Section::Audio => Page::Audio,
        Section::Overlay => Page::Overlay,
    }
}

impl AppState {
    pub(crate) fn sub_tabs(&self) -> &'static [&'static str] {
        match self.page.tab() {
            Some(0) => presets::PRESETS_TABS,
            Some(1) => &SETTINGS_TABS,
            Some(2) => mods::MODS_TABS,
            Some(3) => &["Save manager"],
            Some(4) => system::SYSTEM_TABS,
            _ => &[],
        }
    }
    fn sub_selected(&self) -> Option<usize> {
        match self.page.tab() {
            Some(0) | Some(3) => Some(0),
            Some(1) => self.page.settings_tab(),
            Some(2) | Some(4) => Some(self.sub),
            _ => None,
        }
    }

    /// The logo and the main tabs, pinned to the left edge.
    pub(crate) fn sidebar(&mut self, p: &mut Painter, fh: f32) {
        p.rect(Rect::new(0., 0., SIDEBAR_W, fh), SURFACE, 0.);
        p.rect(Rect::new(SIDEBAR_W - 1., 0., 1., fh), LINE, 0.);
        p.logo(Rect::new(24., 18., SIDEBAR_W - 48., 98.), 1.);

        let live = !matches!(self.page, Page::Setup(_) | Page::Launching | Page::Crash);
        let current = self.page.tab();
        let rect = |i: usize| Rect::new(14., 142. + i as f32 * 54., SIDEBAR_W - 28., 44.);
        let k = lean(44.);
        let slide = current.map(|c| self.spring(0x4700_0001, rect(c).y, rect(c).y, SPRING_SNAP));
        if let Some(y) = slide {
            let r = Rect::new(rect(0).x, y, rect(0).w, 44.);
            primary_fill(p, r, 0.);
            hatch(p, r, ON_ACCENT, 0.7, 0.12);
        }
        for (i, t) in MAIN_TABS.iter().enumerate() {
            let r = rect(i);
            let id = NAV + i as u32;
            let on = current == Some(i) && slide.is_some_and(|y| (y - r.y).abs() < r.h * 0.5);
            let h = if live { self.hover_t(id) } else { 0. };
            if !on && h > 0.01 {
                p.slant(r, k, TEXT.alpha(0.07 * h));
            }
            let c = if on {
                ON_ACCENT
            } else if h > 0.5 {
                TEXT
            } else {
                TEXT_DIM
            };
            p.heavy = on;
            p.text(t, r.x + 24., r.y + 28., bold(16.), c, false);
            p.heavy = false;
            if live {
                p.hit(id, Part::Tab, r);
                self.slant_ring(p, id, r);
            }
        }
        // The graphics card, quietly, at the foot.
        if let Some(gpu) = self.hw.gpu.clone() {
            let gpu = gpu.replace("NVIDIA GeForce ", "").replace("AMD Radeon ", "Radeon ");
            let gpu = clip_text(p, &gpu, SIDEBAR_W - 44., tok(Size::Small));
            p.text(&gpu, 24., BOTTOM_TOP - 36., tok(Size::Small), TEXT_DIM, false);
            if let Some(m) = self.hw.dedicated_mib {
                let vram = format!("{:.0} GB video memory", m as f64 / 1024.);
                p.text(&vram, 24., BOTTOM_TOP - 18., tok(Size::Small), TEXT_MUTE, false);
            }
        }
    }

    /// Sub tabs and search. `fw` is the full window width in canvas units.
    pub(crate) fn top_bar(&mut self, p: &mut Painter, x: f32, fw: f32) {
        p.rect(Rect::new(0., 0., fw, SUB_H), BG, 0.);
        let live = !matches!(self.page, Page::Setup(_) | Page::Launching | Page::Crash);
        // Sub tabs with a sliding underline.
        let tabs = self.sub_tabs();
        let sel = self.sub_selected();
        let mut at = x + 48.;
        let y = 5.;
        let mut srects = Vec::with_capacity(tabs.len());
        for t in tabs {
            let w = p.measure(t, bold(15.5), false);
            srects.push(Rect::new(at - 4., y + 6., w + 8., 34.));
            at += w + 30.;
        }
        for (i, t) in tabs.iter().enumerate() {
            let r = srects[i];
            let id = SUB_NAV + i as u32;
            let on = sel == Some(i);
            let h = if live { self.hover_t(id) } else { 0. };
            let c = if on || h > 0.5 { TEXT } else { TEXT_DIM };
            p.text(t, r.x + 4., y + 29., bold(15.5), c, false);
            if live {
                p.hit(id, Part::Tab, r);
                self.ring(p, id, r);
            }
        }
        if let Some(r) = sel.and_then(|i| srects.get(i)).copied() {
            let ux = self.spring(0x4700_0003, r.x + 4., r.x + 4., SPRING_SNAP);
            let uw = self.spring(0x4700_0004, r.w - 8., r.w - 8., SPRING_SNAP);
            p.rect(Rect::new(ux, y + 39., uw, 2.), TEXT, 1.);
        }
        p.rect(Rect::new(0., SUB_H, fw, 1.), LINE, 0.);
        let back = match self.page {
            Page::Shader | Page::Snapshots | Page::Performance => Some("‹ Back to Tools"),
            Page::Controls => Some("‹ Keyboard & mouse"),
            Page::Changelog => Some("‹ Back"),
            _ => None,
        };
        if let Some(label) = back.filter(|_| live) {
            self.btn(p, BACK, Rect::new(x + 1232. - 210., y + 4., 210., 34.), label, Tone::Ghost);
        } else if live && self.page.tab() == Some(1) {
            self.search_box(p, Rect::new(x + 1232. - 250., y + 4., 250., 34.));
        }
    }

    fn search_box(&mut self, p: &mut Painter, r: Rect) {
        let h = self.hover_t(SEARCH);
        let open = self.search.is_some();
        p.rect(r, SURFACE, 6.);
        p.rect(r, TEXT.alpha(0.03 + 0.04 * h), 6.);
        if open {
            p.border(r, TEXT_DIM, 1., 6., None);
        }
        // A small magnifier: a ring and a handle.
        p.border(Rect::new(r.x + 12., r.y + 10., 11., 11.), TEXT_DIM, 1.5, 6., None);
        p.segment([r.x + 21., r.y + 19.], [r.x + 26., r.y + 24.], 1.6, TEXT_DIM);
        let (s, c) = match &self.search {
            Some(q) if !q.is_empty() => (format!("{q}|"), TEXT),
            Some(_) => ("Type to search…".to_string(), TEXT_MUTE),
            None => ("Find a setting".to_string(), TEXT_MUTE),
        };
        let s = clip_text(p, &s, r.w - 50., bold(14.));
        p.text(&s, r.x + 36., r.y + 22., bold(14.), c, false);
        p.hit(SEARCH, Part::Button, r);
        self.ring(p, SEARCH, r);
    }

    /// Settings rows whose title or help matches the search, best (title) matches first.
    pub(crate) fn found(&self) -> Vec<usize> {
        let Some(q) = self.search.as_deref().map(str::trim).filter(|q| !q.is_empty()) else {
            return vec![];
        };
        let q = q.to_ascii_lowercase();
        let mut out: Vec<(u8, usize)> = ROWS
            .iter()
            .enumerate()
            .filter(|(i, _)| self.visible(*i))
            .filter_map(|(i, r)| {
                if r.title.to_ascii_lowercase().contains(&q) {
                    Some((0, i))
                } else if r.help.to_ascii_lowercase().contains(&q) || r.key.contains(&q) {
                    Some((1, i))
                } else {
                    None
                }
            })
            .collect();
        out.sort();
        out.into_iter().map(|(_, i)| i).take(8).collect()
    }
    pub(crate) fn jump_to_found(&mut self, n: usize) {
        let Some(&i) = self.found().get(n) else {
            return;
        };
        let section = ROWS[i].section;
        if section == Section::Advanced {
            self.advanced = true;
        }
        self.goto(section_page(section));
        self.focus = ROW + i as u32;
        self.reveal = true;
    }

    /// The bottom bar: version (menu), status, PLAY with its caret (menu).
    pub(crate) fn bottom_bar(&mut self, p: &mut Painter, x: f32, fw: f32, fh: f32) {
        let top = BOTTOM_TOP;
        p.rect(Rect::new(0., top, fw, fh - top), BG, 0.);
        p.rect(Rect::new(0., top, fw, 1.), LINE, 0.);
        let live = !matches!(self.page, Page::Setup(_));

        // Version, bottom left, under the sidebar.
        let vr = Rect::new(14., top + 11., SIDEBAR_W - 28., 50.);
        let h = self.hover_t(VERSION_BTN);
        p.rect(vr, SURFACE, 8.);
        p.rect(vr, TEXT.alpha(0.015 + 0.03 * h), 8.);
        let version = format!("v{}", env!("CARGO_PKG_VERSION"));
        p.text(&version, vr.x + 14., vr.y + 22., bold(15.), TEXT, true);
        let (line, ink) = if self.update.is_some() {
            ("Update available", ACCENT)
        } else if self.update_job.is_some() || self.releases_job.is_some() {
            ("Checking…", TEXT_MUTE)
        } else {
            ("Updates & news", TEXT_MUTE)
        };
        p.text(line, vr.x + 14., vr.y + 40., tok(Size::Small), ink, false);
        p.shape(Rect::new(vr.right() - 22., vr.y + 21., 9., 6.), Shape::TriangleUp, TEXT_DIM);
        if live {
            p.hit(VERSION_BTN, Part::Button, vr);
            self.ring(p, VERSION_BTN, vr);
        }

        // Status in the middle.
        let sx = x + 48.;
        let (title, detail, tone) = self.status_line();
        p.text(&title, sx, top + 35., bold(16.), tone, false);
        let d = clip_text(p, &detail, 640., tok(Size::Small));
        p.text(&d, sx, top + 54., tok(Size::Small), TEXT_MUTE, false);
        if let Some(t) = &self.task {
            let n = t.progress.load(Ordering::Relaxed);
            let _ = n;
            self.progress(p, Rect::new(sx, top + 62., 300., 3.), -1.);
        }

        // PLAY and its caret, bottom right.
        // Two slanted buttons of one shape: their facing edges lean alike, with a slit between.
        let k = lean(54.);
        let slit = 4.;
        let caret = Rect::new(fw - 24. - 66., top + 9., 66., 54.);
        let play = Rect::new(caret.x + k - slit - 214., top + 9., 214., 54.);
        let running = self.launch.is_some();
        let label = if running { "RUNNING" } else { "PLAY" };
        if live {
            for (id, r) in [(PLAY, play), (PLAY_CARET, caret)] {
                let h = self.hover_t(id);
                let h = if id == PLAY_CARET && self.menu == Some(PLAY_CARET) { 1. } else { h };
                primary_fill(p, r, h);
                if self.down.is_some_and(|(d, _)| d == id) {
                    p.slant(r, k, ON_ACCENT.alpha(0.14));
                }
            }
            hatch(p, play, ON_ACCENT, 0.62, 0.12);
            let token = bold(24.);
            let tw = p.measure(label, token, false);
            let cx = play.x + play.w * 0.5 + if running { 0. } else { 13. };
            p.text(label, cx - tw * 0.5, play.y + 36., token, ON_ACCENT, false);
            if !running {
                p.shape(
                    Rect::new(cx - tw * 0.5 - 27., play.y + 18.5, 15., 17.),
                    Shape::TriangleRight,
                    ON_ACCENT,
                );
            }
            let up = self.menu != Some(PLAY_CARET);
            p.shape(
                Rect::new(caret.x + caret.w * 0.5 - 7., caret.y + 23., 14., 8.),
                if up { Shape::TriangleUp } else { Shape::TriangleDown },
                ON_ACCENT,
            );
            // The hit areas meet in the middle of the slit.
            let mid = caret.x + (k - slit) * 0.5;
            p.hit(PLAY, Part::Button, Rect::new(play.x, play.y, mid - play.x, play.h));
            p.hit(PLAY_CARET, Part::Button, Rect::new(mid, caret.y, caret.right() - mid, caret.h));
            self.slant_ring(p, PLAY, play);
            self.slant_ring(p, PLAY_CARET, caret);
        }

        // Menus go last so they sit on top.
        match self.menu {
            Some(VERSION_BTN) => {
                let items = ["Check for updates", "Changelog", "Downgrade…"];
                self.menu(p, VMENU, vr, &items);
            }
            Some(PLAY_CARET) => {
                let items = ["Play", "Preload shaders, then play"];
                let anchor = Rect::new(play.x, play.y, caret.right() - play.x, play.h);
                self.menu(p, PMENU, anchor, &items);
            }
            Some(DOWNGRADE) => self.downgrade_menu(p, vr),
            _ => {}
        }
    }

    /// The search results under the search box (SETTINGS only).
    pub(crate) fn search_results(&mut self, p: &mut Painter, x: f32) {
        if self.search.as_deref().is_none_or(|q| q.trim().is_empty()) {
            return;
        }
        let found = self.found();
        let anchor = Rect::new(x + 1232. - 380., 9., 380., 34.);
        if found.is_empty() {
            self.menu(p, FOUND, anchor, &["No matching setting"]);
            return;
        }
        let names: Vec<String> = found
            .iter()
            .map(|&i| {
                let page = SETTINGS_TABS[section_page(ROWS[i].section).settings_tab().unwrap_or(0)];
                format!("{}  ·  {page}", ROWS[i].title)
            })
            .collect();
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        self.menu(p, FOUND, anchor, &refs);
    }

    fn status_line(&self) -> (String, String, Rgba) {
        if let Some(t) = &self.task {
            return (format!("{}…", t.label), "Please wait".into(), TEXT);
        }
        if self.launch.is_some() {
            return ("Game running".into(), "Close the game to change settings".into(), OK);
        }
        if let Some(b) = self.presets.busy() {
            return (b.to_string(), "Please wait".into(), TEXT);
        }
        if let Some(reason) = &self.banner {
            return ("Not ready".into(), reason.clone(), WARN);
        }
        if self.game.is_none() {
            return ("Choose your game".into(), "Press PLAY to pick the game folder".into(), WARN);
        }
        let mut parts = vec![self.subtitle()];
        parts.extend(self.spec_chips());
        let res = self.cfg.display.resolution.replace('x', "×");
        if !res.is_empty() && res != "match_monitor" {
            parts.push(res);
        }
        ("Ready to explore Leonida".into(), parts.join(", "), TEXT)
    }

    // ---- Downgrade ----

    pub(crate) fn start_releases(&mut self) {
        self.menu = Some(DOWNGRADE);
        if self.releases_job.is_some() {
            return;
        }
        self.releases = None;
        let http = self.http.clone();
        let feed = match self.feed() {
            f if update_feed::github_repo(&f).is_some() => f,
            _ => DEFAULT_FEED.to_string(),
        };
        if let Ok(job) = std::thread::Builder::new()
            .spawn(move || update_feed::all_releases(&feed, &*http))
        {
            self.releases_job = Some(job);
        }
    }
    pub(crate) fn poll_releases(&mut self) -> bool {
        if !self.releases_job.as_ref().is_some_and(|j| j.is_finished()) {
            return false;
        }
        let job = self.releases_job.take().unwrap();
        match job.join().map_err(|_| anyhow::anyhow!("Release list stopped")).and_then(|r| r) {
            Ok(list) => self.releases = Some(list),
            Err(e) => {
                self.releases = Some(vec![]);
                self.toast(format!("Could not list releases · {e:#}"), None);
            }
        }
        true
    }
    fn older_releases(&self) -> Vec<(update_feed::FeedEntry, bool)> {
        let current = update_feed::parse_version(env!("CARGO_PKG_VERSION"));
        let test_builds = self.cfg.ui.test_builds;
        self.releases
            .iter()
            .flatten()
            .filter(|(e, pre)| test_builds || !(*pre || e.version.contains("-TEST")))
            .filter(|(e, _)| update_feed::parse_version(&e.version) != current)
            .take(10)
            .cloned()
            .collect()
    }
    fn downgrade_menu(&mut self, p: &mut Painter, anchor: Rect) {
        let anchor = Rect::new(anchor.x, anchor.y, 300., anchor.h);
        if self.releases.is_none() {
            self.menu(p, FOUND + 9, anchor, &["Loading releases…"]);
            return;
        }
        let list = self.older_releases();
        if list.is_empty() {
            self.menu(p, FOUND + 9, anchor, &["No other releases found"]);
            return;
        }
        let names: Vec<String> = list
            .iter()
            .map(|(e, pre)| format!("Install v{}{}", e.version, if *pre { "  ·  TEST" } else { "" }))
            .collect();
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        self.menu(p, DOWNGRADE, anchor, &refs);
    }
    /// Install an older (or other) release with the normal, hash-checked update path.
    pub(crate) fn downgrade(&mut self, n: usize) -> Result<()> {
        let list = self.older_releases();
        let Some((e, _)) = list.get(n) else {
            return Ok(());
        };
        let feed = match self.feed() {
            f if update_feed::github_repo(&f).is_some() => f,
            _ => DEFAULT_FEED.to_string(),
        };
        self.update = Some(updater::ReleaseInfo {
            tag: format!("v{}", e.version),
            version: e.version.clone(),
            notes: e.notes.clone(),
            asset_name: Some(if update_feed::is_setup(&e.url, &e.version) {
                format!("Huatweni-Launcher-Setup-{}.exe", e.version)
            } else {
                format!("Huatweni-Launcher-{}.zip", e.version)
            }),
            asset_url: Some(update_feed::resolve(&feed, &e.url)),
            asset_sha256: Some(e.sha256.clone()),
        });
        self.menu = None;
        self.start_update_apply()
    }
}
