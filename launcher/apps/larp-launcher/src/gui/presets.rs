//! HOME page: quality presets (built-in and your own), the PC recommendation, and the
//! "preload shaders, then play" action behind the Play button's menu. IDs 10000-19999.
use super::kit::{ACCENT, Check, Ink, LINE, SURFACE, SURFACE_HI, Size, Tone};
use super::*;
use larp_launcher::sysinfo;
use larp_settings::presets::{self as pre, BUILTINS, UserPreset};
use std::thread::JoinHandle;

pub(crate) const PRESETS_TABS: &[&str] = &["Presets"];

const BUILTIN: u32 = 10000; // +0..4
const RECOMMEND_LABEL: &str = "Recommended for this PC";

#[test]
fn fresh_install_offers_only_five_choices() {
    let dir = tempfile::tempdir().unwrap();
    let users = pre::list(&pre::user_dir(dir.path()));
    let labels: Vec<_> = std::iter::once(RECOMMEND_LABEL)
        .chain(BUILTINS.iter().map(|p| p.1))
        .chain(users.iter().map(|p| p.name.as_str()))
        .collect();
    assert_eq!(labels, ["Recommended for this PC", "Low End PC", "Xbox Series S", "Xbox Series X", "PS5 Pro"]);
}

#[test]
fn missing_preset_keeps_live_settings_as_custom() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut app = super::smoke::fixture(dir.path(), None, dir.path().join("art"))?;
    app.cfg.meta.profile = "user:removed".into();
    let before = app.cfg.clone();
    app.reload_presets();
    assert_eq!(app.applied_label(), "Custom");
    assert_eq!(app.cfg, before);
    Ok(())
}

const RECOMMEND: u32 = 10010;
const UNDO: u32 = 10011;
const NAME: u32 = 10012;
const SAVE: u32 = 10013;
const IMPORT: u32 = 10014;
const FOLDER: u32 = 10015;
const PAGE: u32 = 10016; // +0 previous, +1 next
const USER: u32 = 10100; // + row * 4 + (0 apply, 1 export, 2 delete)
const ROWS_PER_PAGE: usize = 4;

/// The built-in preset an `lmb.toml` profile name stands for, if any.
pub(crate) fn active_builtin(cfg: &LmbConfig) -> Option<usize> {
    let canonical = LmbConfig::canonical_profile_name(cfg.meta.profile.trim())?;
    BUILTINS.iter().position(|(k, _, _)| *k == canonical)
}

#[derive(Default)]
pub(crate) struct PresetState {
    name: String,
    naming: bool,
    users: Vec<UserPreset>,
    loaded: bool,
    page: usize,
    /// Row waiting for a second click on Delete.
    confirm: Option<usize>,
    /// Settings before the last preset change: (what changed, the old config).
    undo: Option<(String, Box<LmbConfig>)>,
    probe: Option<JoinHandle<()>>,
    probed: bool,
    preload: Option<JoinHandle<Result<i32>>>,
    play_after: bool,
    play_now: bool,
}

impl PresetState {
    /// Name of the shader preload in progress (for the status bar), if any.
    pub(crate) fn busy(&self) -> Option<&'static str> {
        self.preload.as_ref().map(|_| "Preparing shaders")
    }
}

impl AppState {
    fn preset_dir(&self) -> PathBuf {
        pre::user_dir(&self.root)
    }

    fn reload_presets(&mut self) {
        self.presets.users = pre::list(&self.preset_dir());
        self.presets.loaded = true;
        let pages = self.presets.users.len().div_ceil(ROWS_PER_PAGE).max(1);
        self.presets.page = self.presets.page.min(pages - 1);
    }

    /// The built-in preset that fits this PC, with the GPU it was picked for.
    pub(crate) fn recommended_preset(&self) -> (&'static str, String) {
        let gpu = self.hw.gpu.clone().unwrap_or_default();
        let vram = self.hw.dedicated_mib.unwrap_or(0) as u32;
        let (ram, threads) = if self.presets.probed {
            let s = sysinfo::probe();
            (s.ram_gb, s.threads)
        } else {
            (0, std::thread::available_parallelism().map_or(0, |n| n.get() as u32))
        };
        (pre::recommend(&gpu, vram, ram, threads), gpu)
    }

    fn applied_label(&self) -> String {
        let p = self.cfg.meta.profile.trim();
        if let Some(key) = p.strip_prefix(pre::USER_PREFIX) {
            return self.presets.users.iter().find(|u| u.key == key).map_or("Custom".into(), |u| u.name.clone());
        }
        active_builtin(&self.cfg).map_or("Custom".into(), |i| BUILTINS[i].1.into())
    }

    /// Whether the settings still match the applied built-in preset.
    fn builtin_modified(&self, i: usize) -> bool {
        let mut fresh = self.cfg.clone();
        fresh.apply_profile(BUILTINS[i].0).is_ok() && fresh != self.cfg
    }

    fn remember_for_undo(&mut self, what: String) {
        self.presets.undo = Some((what, Box::new(self.cfg.clone())));
    }

    pub(crate) fn apply_builtin_preset(&mut self, i: usize) -> Result<()> {
        let (key, name, _) = BUILTINS[i];
        self.remember_for_undo(name.into());
        let r = self.save_now(&format!("{name} applied"), |c| c.apply_profile(key));
        if r.is_err() {
            self.presets.undo = None;
        }
        r
    }

    fn apply_user_preset(&mut self, i: usize) -> Result<()> {
        let preset = self.presets.users.get(i).cloned().context("Preset not found")?;
        self.remember_for_undo(preset.name.clone());
        let r = self.save_now(&format!("{} applied", preset.name), |c| {
            preset.apply(c);
            Ok(())
        });
        if r.is_err() {
            self.presets.undo = None;
        }
        r
    }

    fn save_current_as_preset(&mut self) -> Result<()> {
        self.commit_edits(false)?;
        self.flush()?;
        let name = self.presets.name.trim().to_string();
        let preset = UserPreset::capture(&name, "", &self.cfg)?;
        pre::save(&self.preset_dir(), &preset)?;
        let key = preset.key.clone();
        self.edit(&format!("Saved preset {name}"), |c| c.meta.profile = format!("{}{key}", pre::USER_PREFIX))?;
        self.presets.name.clear();
        self.presets.naming = false;
        self.reload_presets();
        self.toast(format!("Preset \"{name}\" saved"), None);
        Ok(())
    }

    /// Writes the preset file to `presets\exported` and returns its path.
    fn export_user_preset(&mut self, i: usize) -> Result<PathBuf> {
        let preset = self.presets.users.get(i).cloned().context("Preset not found")?;
        let dir = self.preset_dir().join("exported");
        fs::create_dir_all(&dir)?;
        let path = dir.join(format!("{}.{}", preset.key, pre::EXT));
        fs::write(&path, preset.to_toml())?;
        Ok(path)
    }

    /// Imports every `.toml` file waiting in `presets\import`, then moves them to `presets\imported`.
    fn import_waiting_presets(&mut self) -> Result<usize> {
        let inbox = self.preset_dir().join("import");
        fs::create_dir_all(&inbox)?;
        let done = self.preset_dir().join("imported");
        let mut n = 0;
        let mut last_err = None;
        for entry in fs::read_dir(&inbox)?.flatten() {
            let path = entry.path();
            if !path.extension().is_some_and(|x| x.eq_ignore_ascii_case(pre::EXT)) {
                continue;
            }
            match pre::import(&self.preset_dir(), &path) {
                Ok(_) => {
                    n += 1;
                    fs::create_dir_all(&done)?;
                    let _ = fs::rename(&path, done.join(entry.file_name()));
                }
                Err(e) => last_err = Some(e),
            }
        }
        self.reload_presets();
        match (n, last_err) {
            (0, Some(e)) => Err(e),
            _ => Ok(n),
        }
    }

    fn undo_preset(&mut self) -> Result<()> {
        let (what, old) = self.presets.undo.take().context("Nothing to undo")?;
        self.save_now(&format!("{what} undone"), |c| {
            *c = *old;
            Ok(())
        })
    }

    pub(crate) fn presets_page(&mut self, p: &mut Painter, _sub: usize, a: Rect) {
        if !self.presets.loaded {
            self.reload_presets();
        }
        if !self.presets.probed && self.presets.probe.is_none() {
            self.presets.probe = Some(std::thread::spawn(|| {
                sysinfo::probe();
            }));
        }
        let locked = !self.writable() || self.launch.is_some();
        let left_w = 740.;
        let active = active_builtin(&self.cfg);
        let applied = self.applied_label();

        // Built-in presets: a 2 x 2 grid.
        self.heading(p, a.x, a.y + 40., "Quality presets");
        let after = p.measure("Quality presets", super::kit::tok(Size::Title), false) + 20.;
        self.text(p, &format!("Applied: {applied}"), a.x + after, a.y + 39., Size::Small, Ink::Dim);
        let cw = (left_w - 16.) / 2.;
        let ch = 100.;
        for (i, (_, name, desc)) in BUILTINS.iter().enumerate() {
            let r = Rect::new(a.x + (i % 2) as f32 * (cw + 16.), a.y + 70. + (i / 2) as f32 * (ch + 12.), cw, ch);
            let on = active == Some(i);
            self.card(p, r, on);
            self.text(p, name, r.x + 20., r.y + 34., Size::H, Ink::Main);
            let tag = if on && self.builtin_modified(i) { "Modified" } else if on { "Active" } else { "" };
            if !tag.is_empty() {
                self.text(p, tag, r.right() - 90., r.y + 34., Size::Small, if tag == "Active" { Ink::Ok } else { Ink::Warn });
            }
            self.text(p, desc, r.x + 20., r.y + 62., Size::Small, Ink::Dim);
            let id = BUILTIN + i as u32;
            p.hit(id, Part::Button, r);
            self.ring(p, id, r);
        }

        // Your presets.
        let top = a.y + 70. + 2. * (ch + 12.) + 30.;
        self.heading(p, a.x, top, "My presets");
        let list = Rect::new(a.x, top + 36., left_w, a.bottom() - top - 36.);
        self.card(p, list, false);
        if self.presets.users.is_empty() {
            self.text(p, "No saved presets yet.", list.x + 20., list.y + 40., Size::Body, Ink::Main);
            self.text(p, "Set things up in SETTINGS, then save them here under a name.", list.x + 20., list.y + 66., Size::Small, Ink::Dim);
        }
        let first = self.presets.page * ROWS_PER_PAGE;
        let shown: Vec<(usize, String, String)> = self
            .presets
            .users
            .iter()
            .enumerate()
            .skip(first)
            .take(ROWS_PER_PAGE)
            .map(|(i, u)| (i, u.name.clone(), u.description.clone()))
            .collect();
        let active_user = self.cfg.meta.profile.strip_prefix(pre::USER_PREFIX).map(str::to_string);
        for (row, (i, name, _)) in shown.iter().enumerate() {
            let y = list.y + 8. + row as f32 * 46.;
            let is_active = active_user.as_deref() == self.presets.users.get(*i).map(|u| u.key.as_str());
            self.text(p, name, list.x + 20., y + 29., Size::Body, if is_active { Ink::Accent } else { Ink::Main });
            if is_active {
                self.text(p, "Active", list.x + 260., y + 29., Size::Small, Ink::Ok);
            }
            let base = USER + row as u32 * 4;
            let confirm = self.presets.confirm == Some(*i);
            self.btn_on(p, base, Rect::new(list.right() - 330., y + 5., 90., 34.), "Apply", Tone::Secondary, SURFACE);
            self.btn_on(p, base + 1, Rect::new(list.right() - 232., y + 5., 90., 34.), "Export", Tone::Ghost, SURFACE);
            self.btn_on(
                p,
                base + 2,
                Rect::new(list.right() - 134., y + 5., 114., 34.),
                if confirm { "Sure?" } else { "Delete" },
                Tone::Danger,
                SURFACE,
            );
        }
        let pages = self.presets.users.len().div_ceil(ROWS_PER_PAGE);
        if pages > 1 {
            self.btn_on(p, PAGE, Rect::new(list.right() - 150., list.bottom() - 44., 56., 30.), "‹", Tone::Ghost, SURFACE);
            self.btn_on(p, PAGE + 1, Rect::new(list.right() - 82., list.bottom() - 44., 56., 30.), "›", Tone::Ghost, SURFACE);
            self.text(p, &format!("{} / {pages}", self.presets.page + 1), list.x + 20., list.bottom() - 22., Size::Small, Ink::Dim);
        }

        // Right column: recommendation, then save / import.
        let rx = a.x + left_w + 24.;
        let rw = a.w - left_w - 24.;
        let rec = Rect::new(rx, a.y + 20., rw, 232.);
        self.card(p, rec, false);
        self.heading(p, rec.x + 20., rec.y + 34., RECOMMEND_LABEL);
        let (key, gpu) = self.recommended_preset();
        let fits = pre::builtin_name(key);
        self.status(p, rec.x + 20., rec.y + 62., if self.presets.probed { Check::Ok } else { Check::Pending });
        let gpu = if gpu.is_empty() { "your graphics card".to_string() } else { gpu };
        self.text(p, &format!("{fits} fits your"), rec.x + 52., rec.y + 66., Size::Body, Ink::Main);
        self.text(p, &gpu, rec.x + 52., rec.y + 90., Size::Body, Ink::Accent);
        self.text(p, "Based on GPU, video memory, RAM and CPU threads.", rec.x + 20., rec.y + 122., Size::Small, Ink::Dim);
        let recommended_active = active.is_some_and(|i| BUILTINS[i].0 == key);
        let label = if recommended_active { "Applied" } else { "Apply recommended" };
        self.btn_on(p, RECOMMEND, Rect::new(rec.x + 24., rec.y + 150., 220., 44.), label, Tone::Primary, SURFACE);
        if self.presets.undo.is_some() {
            self.btn_on(p, UNDO, Rect::new(rec.x + 262., rec.y + 150., 120., 44.), "Undo", Tone::Ghost, SURFACE);
        }

        let sv = Rect::new(rx, a.y + 268., rw, a.h - 268.);
        self.card(p, sv, false);
        self.heading(p, sv.x + 20., sv.y + 34., "Save your settings");
        self.text(p, "Stores the current graphics, display and engine switches.", sv.x + 20., sv.y + 56., Size::Small, Ink::Dim);
        let field = Rect::new(sv.x + 20., sv.y + 84., rw - 40., 42.);
        let lit = if self.presets.naming { Ink::Main } else { Ink::Mute };
        self.text(p, "Name", field.x, field.y - 2., Size::Small, Ink::Dim);
        let field = Rect::new(field.x, field.y + 6., field.w, field.h);
        p.rect(field, SURFACE_HI, 6.);
        p.border(field, if self.presets.naming { ACCENT } else { LINE }, 1.5, 6., None);
        let shown_name = if self.presets.name.is_empty() && !self.presets.naming {
            "My preset".to_string()
        } else if self.presets.naming && (self.now() * 2.) as i64 % 2 == 0 {
            format!("{}|", self.presets.name)
        } else {
            self.presets.name.clone()
        };
        if self.presets.naming {
            self.animate = true;
        }
        self.text(p, &shown_name, field.x + 14., field.y + 29., Size::Body, lit);
        p.hit(NAME, Part::Button, field);
        self.ring(p, NAME, field);
        self.btn_on(p, SAVE, Rect::new(sv.x + 20., sv.y + 148., rw - 40., 44.), "Save as preset", if locked { Tone::Ghost } else { Tone::Primary }, SURFACE);
        self.text(p, "Share presets", sv.x + 20., sv.y + 220., Size::H, Ink::Main);
        self.text(p, "Export writes a .toml file. To import, drop .toml files", sv.x + 20., sv.y + 246., Size::Small, Ink::Dim);
        self.text(p, "into the import folder, then press Import.", sv.x + 20., sv.y + 264., Size::Small, Ink::Dim);
        let half = (rw - 56.) / 2.;
        self.btn_on(p, IMPORT, Rect::new(sv.x + 24., sv.y + 284., half, 40.), "Import", Tone::Secondary, SURFACE);
        self.btn_on(p, FOLDER, Rect::new(sv.x + 32. + half, sv.y + 284., half, 40.), "Open folder", Tone::Ghost, SURFACE);
        if self.presets.preload.is_some() {
            self.animate = true;
            self.text(p, "Preparing shaders, the game starts after.", sv.x + 20., sv.bottom() - 40., Size::Small, Ink::Warn);
            self.progress(p, Rect::new(sv.x + 20., sv.bottom() - 24., rw - 40., 6.), -1.);
        }
    }

    pub(crate) fn presets_click(&mut self, id: u32, _dir: i32, _fraction: Option<f32>) -> Result<Action> {
        if id != NAME {
            self.presets.naming = false;
        }
        if !(USER..USER + 100).contains(&id) {
            self.presets.confirm = None;
        }
        match id {
            BUILTIN..=10009 => {
                let i = (id - BUILTIN) as usize;
                if i < BUILTINS.len() {
                    self.apply_builtin_preset(i)?;
                }
            }
            RECOMMEND => {
                let (key, _) = self.recommended_preset();
                if let Some(i) = BUILTINS.iter().position(|(k, _, _)| *k == key) {
                    self.apply_builtin_preset(i)?;
                }
            }
            UNDO => self.undo_preset()?,
            NAME => self.presets.naming = true,
            SAVE => self.save_current_as_preset()?,
            IMPORT => {
                let n = self.import_waiting_presets()?;
                if n == 0 {
                    let dir = self.preset_dir().join("import");
                    self.toast("No .toml files in the import folder".into(), None);
                    return Ok(Action::Open(dir));
                }
                self.toast(format!("Imported {n} preset(s)"), None);
            }
            FOLDER => {
                let dir = self.preset_dir().join("import");
                fs::create_dir_all(&dir)?;
                return Ok(Action::Open(dir));
            }
            PAGE => self.presets.page = self.presets.page.saturating_sub(1),
            10017 => {
                let pages = self.presets.users.len().div_ceil(ROWS_PER_PAGE).max(1);
                self.presets.page = (self.presets.page + 1).min(pages - 1);
            }
            USER..=10199 => {
                let row = ((id - USER) / 4) as usize;
                let i = self.presets.page * ROWS_PER_PAGE + row;
                match (id - USER) % 4 {
                    0 => self.apply_user_preset(i)?,
                    1 => return Ok(Action::Reveal(self.export_user_preset(i)?)),
                    2 if i < self.presets.users.len() => {
                        if self.presets.confirm == Some(i) {
                            let key = self.presets.users.get(i).map(|u| u.key.clone()).context("Preset not found")?;
                            pre::delete(&self.preset_dir(), &key)?;
                            self.presets.confirm = None;
                            self.reload_presets();
                            self.toast("Preset deleted".into(), None);
                        } else {
                            self.presets.confirm = Some(i);
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        Ok(Action::None)
    }

    /// Typed characters while the name field has focus. True when consumed.
    pub(crate) fn presets_char(&mut self, c: char) -> bool {
        if !self.presets.naming {
            return false;
        }
        if (c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.' | '\'' | '!')) && self.presets.name.chars().count() < 40 {
            self.presets.name.push(c);
        }
        true
    }

    /// Keys while the name field has focus: 8 backspace, 13 enter (save), 27 escape. True when consumed.
    pub(crate) fn presets_key(&mut self, key: u32) -> Result<bool> {
        if !self.presets.naming {
            return Ok(false);
        }
        match key {
            8 => {
                self.presets.name.pop();
            }
            13 => self.save_current_as_preset()?,
            27 => self.presets.naming = false,
            _ => return Ok(false),
        }
        Ok(true)
    }

    pub(crate) fn presets_tick(&mut self) -> bool {
        let mut redraw = false;
        if self.presets.probe.as_ref().is_some_and(|h| h.is_finished()) {
            self.presets.probe = None;
            self.presets.probed = true;
            redraw = true;
        }
        if self.presets.preload.as_ref().is_some_and(|h| h.is_finished()) {
            let result = self.presets.preload.take().map(|h| h.join());
            let after = std::mem::take(&mut self.presets.play_after);
            match result {
                Some(Ok(Ok(0))) => {
                    self.toast("Shaders ready".into(), None);
                    self.presets.play_now = after;
                }
                Some(Ok(Ok(code))) => self.toast(format!("Shader preparation stopped (code {code}); not starting the game"), None),
                Some(Ok(Err(e))) => self.toast(format!("{e:#}"), None),
                _ => self.toast("Shader preparation stopped unexpectedly".into(), None),
            }
            redraw = true;
        }
        redraw
    }

    /// True once after a shader preload finished and the game should start now.
    /// The shell calls this every tick and treats `true` like a press on PLAY.
    pub(crate) fn take_play_request(&mut self) -> bool {
        std::mem::take(&mut self.presets.play_now)
    }

    /// Play button menu: "Preload shaders, then play". Builds every shader pipeline first
    /// (`LARP_PRELOAD=1`), then the shell starts the game (see `take_play_request`).
    pub(crate) fn preload_then_play(&mut self) -> Result<Action> {
        ensure!(self.presets.preload.is_none(), "Shaders are already being prepared");
        self.commit_edits(false)?;
        self.flush()?;
        ensure!(self.launch.is_none(), "The game is already starting");
        if let Some(reason) = &self.banner {
            bail!("{reason}")
        }
        let root = self.root.clone();
        self.presets.play_after = true;
        self.presets.preload = Some(std::thread::spawn(move || launch::preload_shaders(&root, None)));
        self.toast("Preparing shaders first. The game starts when they are ready.".into(), None);
        Ok(Action::None)
    }
}
