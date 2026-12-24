use super::kit::{Ink, SURFACE, Size, Tone};
use super::*;
use larp_launcher::mods::{self as catalog, CATALOG, Change, Menu, State};
use std::sync::atomic::{AtomicU8, Ordering};

pub(crate) const MODS_TABS: &[&str] = &["Catalog", "Installed"];
const BASE: u32 = 30000;
const REFRESH: u32 = 30100;
const PREV: u32 = 30101;
const NEXT: u32 = 30102;
const OURS: u32 = 30103;
/// Row number of Huatweni's Menu, outside the catalog and local file ranges.
const OURS_ROW: usize = usize::MAX;
const PAGE: usize = 4;

#[derive(Default)]
pub(crate) struct ModsState {
    worker: Option<std::thread::JoinHandle<Result<String>>>,
    progress: Arc<AtomicU8>,
    active: usize,
    states: Vec<State>,
    vise_menu: bool,
    menu: Menu,
    clash: bool,
    files: Vec<String>,
    page: usize,
    confirm: Option<usize>,
}
impl ModsState {
    pub(crate) fn running(&self) -> bool {
        self.worker.is_some()
    }
    fn refresh(&mut self, root: &Path) {
        self.states = CATALOG.iter().map(|m| catalog::state(root, m)).collect();
        self.vise_menu = catalog::vise_menu_present(root);
        self.menu = catalog::menu_state(root);
        self.clash = self.menu == Menu::On && catalog::vise_menu_active(root);
        self.files = catalog::local(root);
        self.page = 0;
        self.confirm = None;
    }
}

impl AppState {
    pub(crate) fn mods_page(&mut self, p: &mut Painter, sub: usize, area: Rect) {
        if self.mods.states.is_empty() {
            self.mods.refresh(&self.root)
        }
        let installed = sub == 1;
        let x = area.x;
        let right = x + area.w;
        self.heading(
            p,
            x,
            area.y + 22.0,
            if installed {
                "Installed mods"
            } else {
                "Mod catalog"
            },
        );
        let note = if installed {
            "Only catalog installs can be changed here. Local files stay under your control."
        } else {
            "Third-party code runs on Play. Install only mods you trust. Both scripts require VISE."
        };
        self.text(p, note, x, area.y + 52.0, Size::Body, Ink::Dim);
        self.btn(
            p,
            REFRESH,
            Rect::new(right - 140.0, area.y + 6.0, 140.0, 40.0),
            "Refresh",
            Tone::Secondary,
        );
        let mut rows: Vec<usize> = (0..CATALOG.len())
            .filter(|&i| !installed || self.mods.states[i] != State::Available)
            .collect();
        if self.mods.menu != Menu::Missing {
            rows.insert(0, OURS_ROW);
        }
        if installed {
            rows.extend(CATALOG.len()..CATALOG.len() + self.mods.files.len());
        }
        let page = if installed { self.mods.page } else { 0 };
        if rows.is_empty() {
            self.text(
                p,
                "No mods installed",
                x,
                area.y + 122.0,
                Size::H,
                Ink::Mute,
            );
        }
        for (j, &i) in rows.iter().skip(page * PAGE).take(PAGE).enumerate() {
            let y = area.y + 84.0 + j as f32 * 120.0;
            let r = Rect::new(x, y, area.w, 106.0);
            let active = self.mods.running() && self.mods.active == i;
            self.card(p, r, active);
            if i == OURS_ROW {
                let on = self.mods.menu == Menu::On;
                self.text(p, "Huatweni's Menu", x + 24.0, y + 43.0, Size::H, Ink::Main);
                self.text(p, "Menu  (F4)", x + 24.0, y + 78.0, Size::Body, Ink::Dim);
                self.switch(p, OURS, x + 202.0, y + 59.0, on);
                self.text(
                    p,
                    if self.mods.clash {
                        "VISE menu is also on. Turn one off"
                    } else {
                        "Included with the launcher"
                    },
                    right - 300.0,
                    y + 52.0,
                    Size::Body,
                    if self.mods.clash { Ink::Accent } else { Ink::Mute },
                );
                continue;
            }
            let Some(item) = CATALOG.get(i) else {
                let name =
                    super::paint::fit(p, &self.mods.files[i - CATALOG.len()], area.w - 200.0, 17.0);
                self.text(p, &name, x + 24.0, y + 58.0, Size::Body, Ink::Main);
                self.text(
                    p,
                    "Local file",
                    right - 132.0,
                    y + 58.0,
                    Size::Small,
                    Ink::Mute,
                );
                continue;
            };
            self.text(p, item.name, x + 24.0, y + 43.0, Size::H, Ink::Main);
            if i == 0 && !active && matches!(self.mods.states[i], State::Enabled | State::Disabled)
            {
                self.text(
                    p,
                    "VISE menu  (F4)",
                    x + 24.0,
                    y + 78.0,
                    Size::Body,
                    Ink::Dim,
                );
                self.switch(p, BASE + 3, x + 202.0, y + 59.0, self.mods.vise_menu);
            } else {
                self.text(p, item.detail, x + 24.0, y + 74.0, Size::Body, Ink::Dim);
            }
            let id = BASE + 4 * i as u32;
            let action = Rect::new(right - 174.0, y + 32.0, 150.0, 42.0);
            if active {
                let t = self.mods.progress.load(Ordering::Relaxed);
                self.text(
                    p,
                    match t {
                        0..=10 if self.mods.states[i] == State::Available => "Downloading",
                        0..=10 => "Preparing files",
                        11..=55 => "Checking SHA-256",
                        _ => "Applying changes",
                    },
                    right - 282.0,
                    y + 35.0,
                    Size::Small,
                    Ink::Accent,
                );
                self.progress(
                    p,
                    Rect::new(right - 282.0, y + 62.0, 256.0, 5.0),
                    if t <= 10 { -1.0 } else { t as f32 / 100.0 },
                );
                continue;
            }
            let state = self.mods.states[i];
            match state {
                State::Available => self.btn_on(p, id, action, "Install", Tone::Primary, SURFACE),
                State::External => self.text(
                    p,
                    "Local installation",
                    right - 185.0,
                    y + 52.0,
                    Size::Body,
                    Ink::Mute,
                ),
                State::Enabled | State::Disabled => {
                    let on = state == State::Enabled;
                    let waiting = i != 0 && self.mods.states[0] != State::Enabled;
                    self.text(
                        p,
                        if !on {
                            "Disabled"
                        } else if waiting {
                            "Needs VISE"
                        } else {
                            "Enabled"
                        },
                        right - 366.0,
                        y + 58.0,
                        Size::Body,
                        if on && !waiting { Ink::Ok } else { Ink::Dim },
                    );
                    self.switch(p, id + 1, right - 246.0, y + 41.0, on);
                    let confirm = self.mods.confirm == Some(i);
                    self.btn_on(
                        p,
                        id + 2,
                        action,
                        if confirm { "Confirm" } else { "Uninstall" },
                        if confirm {
                            Tone::Danger
                        } else {
                            Tone::Secondary
                        },
                        SURFACE,
                    );
                }
            }
        }
        if rows.len() > PAGE {
            self.text(
                p,
                &format!("{} / {}", page + 1, rows.len().div_ceil(PAGE)),
                x,
                area.y + 586.0,
                Size::Body,
                Ink::Dim,
            );
            if page > 0 {
                self.btn(
                    p,
                    PREV,
                    Rect::new(right - 280.0, area.y + 560.0, 130.0, 40.0),
                    "Previous",
                    Tone::Ghost,
                );
            }
            if (page + 1) * PAGE < rows.len() {
                self.btn(
                    p,
                    NEXT,
                    Rect::new(right - 140.0, area.y + 560.0, 140.0, 40.0),
                    "Next",
                    Tone::Secondary,
                );
            }
        }
    }
    pub(crate) fn mods_click(
        &mut self,
        id: u32,
        _dir: i32,
        _fraction: Option<f32>,
    ) -> Result<Action> {
        if self.busy() || self.mods.running() {
            return Ok(Action::None);
        }
        let confirm = self.mods.confirm.take();
        match id {
            REFRESH => self.mods.refresh(&self.root),
            PREV => self.mods.page = self.mods.page.saturating_sub(1),
            NEXT => self.mods.page += 1,
            OURS => {
                let on = self.mods.menu != Menu::On;
                let message = match catalog::set_menu(&self.root, on) {
                    Ok(true) => "Huatweni's Menu enabled. VISE menu switched off".into(),
                    Ok(false) if on => "Huatweni's Menu enabled".into(),
                    Ok(false) => "Huatweni's Menu disabled".into(),
                    Err(e) => format!("{e:#}"),
                };
                let page = self.mods.page;
                self.mods.refresh(&self.root);
                self.mods.page = page;
                self.toast(message, None);
            }
            BASE..=30011 => {
                let i = ((id - BASE) / 4) as usize;
                let Some(&state) = self.mods.states.get(i) else {
                    return Ok(Action::None);
                };
                let op = match (id - BASE) % 4 {
                    3 if i == 0 => Change::ViseMenu(!self.mods.vise_menu),
                    0 => Change::Install,
                    1 if state == State::Enabled => Change::Disable,
                    1 => Change::Enable,
                    2 if confirm == Some(i) => Change::Remove,
                    2 => {
                        self.mods.confirm = Some(i);
                        return Ok(Action::None);
                    }
                    _ => return Ok(Action::None),
                };
                self.mods.active = i;
                let root = self.root.clone();
                let http = self.http.clone();
                let progress = self.mods.progress.clone();
                progress.store(0, Ordering::Relaxed);
                let ours_was_on = self.mods.menu == Menu::On;
                self.mods.worker = Some(std::thread::spawn(move || {
                    catalog::change(&root, i, op, http.as_ref(), |n| {
                        progress.store(n, Ordering::Relaxed)
                    })?;
                    if ours_was_on && catalog::menu_state(&root) == Menu::Off {
                        return Ok("VISE menu enabled. Huatweni's Menu switched off".into());
                    }
                    if i == 0 && op == Change::Install && !catalog::vise_menu_present(&root) {
                        return Ok("VISE installed. Switch on VISE menu to use F4".into());
                    }
                    Ok(format!(
                        "{} {}",
                        CATALOG[i].name,
                        match op {
                            Change::Install => "installed",
                            Change::Enable => "enabled",
                            Change::Disable => "disabled",
                            Change::Remove => "removed",
                            Change::ViseMenu(true) => "menu enabled",
                            Change::ViseMenu(false) => "menu disabled",
                        }
                    ))
                }));
            }
            _ => {}
        }
        Ok(Action::None)
    }
    pub(crate) fn mods_tick(&mut self) -> bool {
        let Some(job) = self.mods.worker.as_ref() else {
            return false;
        };
        if job.is_finished() {
            let message = match self.mods.worker.take().unwrap().join() {
                Ok(Ok(s)) => s,
                Ok(Err(e)) => format!("{e:#}"),
                Err(_) => "Mod operation interrupted".into(),
            };
            self.mods.refresh(&self.root);
            self.toast(message, None);
        }
        true
    }
}

#[test]
fn catalog_and_local_pages_render() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let mut app = smoke::fixture(root, None, root.join("art"))?;
    app.save_now("Setup complete", |cfg| {
        cfg.meta.setup_done = true;
        Ok(())
    })?;
    std::fs::create_dir_all(root.join("mods"))?;
    for i in 0..5 {
        std::fs::write(root.join(format!("mods/Local{i}.asi")), [])?;
    }
    std::fs::write(root.join("mods/HuatweniMenu.asi"), [])?;
    app.goto(Page::Mods);
    app.until = 0.;
    for (sub, control) in [(0, BASE), (1, NEXT)] {
        app.sub = sub;
        smoke::frame(&mut app)?;
        ensure!(
            app.hits.iter().any(|h| h.node == control),
            "Missing mod action {control}"
        );
        if let Some(out) = std::env::var_os("MODS_SCREENSHOTS") {
            larp_ui::soft::write_png(
                &app.software(),
                &Path::new(&out).join(format!("mods-{sub}.png")),
            )?;
        }
    }
    app.mods_click(NEXT, 1, None)?;
    smoke::frame(&mut app)?;
    ensure!(app.hits.iter().any(|h| h.node == PREV));
    ensure!(!app.hits.iter().any(|h| h.node == NEXT));
    app.sub = 0;
    app.mods.states[0] = State::Enabled;
    for enabled in [false, true] {
        app.mods.vise_menu = enabled;
        smoke::frame(&mut app)?;
        for control in [BASE + 1, BASE + 2, BASE + 3] {
            ensure!(app.hits.iter().any(|h| h.node == control));
        }
    }
    // The fourth row keeps every catalog action on the one catalog page.
    ensure!(app.hits.iter().any(|h| h.node == OURS));
    ensure!(app.hits.iter().any(|h| h.node == BASE + 8));
    for on in [false, true] {
        app.mods_click(OURS, 1, None)?;
        ensure!((app.mods.menu == Menu::On) == on);
        smoke::frame(&mut app)?;
        ensure!(app.hits.iter().any(|h| h.node == OURS));
    }
    app.mods.states = vec![State::Available; CATALOG.len()];
    app.sub = 1;
    app.mods.page = 0;
    smoke::frame(&mut app)?;
    ensure!(app.hits.iter().any(|h| h.node == OURS));
    Ok(())
}
