#![cfg_attr(not(windows), allow(dead_code))]
use anyhow::{Context, Result, bail, ensure};
use larp_launcher::{
    self as core, discover, frontier, launch, migrate, nv_heap, preflight, report, saves,
    steam_shortcut as steam, store, update_feed, updater,
};
use larp_settings::{legacy, lmb_config::LmbConfig};
use larp_ui::{
    hits::{HitMap, Part},
    motion::Spring,
    primitives::{FramePacket, OutputSpec, Rect, SLOT_MIDDLE, Shape},
    raster::Image,
    text::TextSystem,
    theme::*,
    views::Painter,
};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant, SystemTime},
};
#[cfg(windows)]
mod changelog;
mod desktop;
mod hotkeys;
pub(crate) use hotkeys::key_name;
mod launching;
mod legacy_cache;
mod paint;
mod splash;
mod theme_picker;
mod update_panel;
mod performance;
mod rows;
mod kit;
mod shell;
mod presets;
mod system;
mod bench;
mod mods;
mod music;
pub mod smoke;
#[cfg(test)]
mod tests;
pub(crate) use launching::GameProcess;
use launching::{Fix, Launch, Outcome};
use rows::{Kind, ROWS, Section};

/// The built-in quality presets (Low End PC, Series S, Series X, PS5 Pro); user presets live in
/// `gui/presets.rs`.
pub(crate) const PRESETS: [(&str, &str, &str); 4] = larp_settings::presets::BUILTINS;
/// The main tabs down the left side, and the page each one opens.
const MAIN_TABS: [&str; 5] = ["HOME", "SETTINGS", "MODS", "SAVES", "SYSTEM"];
const PAGES: [Page; 5] = [Page::Home, Page::Upscaling, Page::Mods, Page::Saves, Page::System];
/// SETTINGS' sub tabs.
/// In the order of the F10 window's tabs.
const SETTINGS_TABS: [&str; 8] = ["Upscaling", "Graphics", "Display", "Controls", "Interface", "Sound", "Expert", "Tools"];
const SETTINGS_PAGES: [Page; 8] = [
    Page::Upscaling,
    Page::Graphics,
    Page::Display,
    Page::Hotkeys,
    Page::Overlay,
    Page::Audio,
    Page::Expert,
    Page::Tools,
];
/// Sub-tab ids (26..=33), the version and play menus, and the setting search.
const SUB_NAV: u32 = 26;
const VERSION_BTN: u32 = 36;
const PLAY_CARET: u32 = 37;
const SEARCH: u32 = 38;
const VMENU: u32 = 1600;
const PMENU: u32 = 1610;
const DOWNGRADE: u32 = 1620;
const FOUND: u32 = 1650;
const THEME_CUSTOM: u32 = 1690;
const THEME_IMPORT: u32 = 1691;
const THEME_FOLDER: u32 = 1692;
const THEME_CARD: u32 = 1700;
/// Where updates come from when lmb.toml names no feed.
pub(crate) const DEFAULT_FEED: &str = "github:Huatweni/HuatwenisLauncher";
const PLAY: u32 = 1;
const NEXT: u32 = 2;
const BROWSE: u32 = 3;
const BACK: u32 = 4;
const DONE: u32 = 5;
const STEAM: u32 = 7;
const REPORT: u32 = 8;
const HEAP: u32 = 9;
const PRESET: u32 = 10;
const NAV: u32 = 20;
const UNDO: u32 = 35;
const GAME: u32 = 39;
const PREV: u32 = 41;
const MORE: u32 = 42;
const ACCOUNT: u32 = 43;
const CONSENT: u32 = 46;
const CLEAN: u32 = 47;
const CONFIRM_CLEAN: u32 = 48;
const DEVELOPER: u32 = 49;
const DESKTOP: u32 = 53;
const INCLUDE_SAVE: u32 = 54;
const CACHE_PICK: u32 = 55;
const CACHE_RESET: u32 = 56;
/// Tools: the intro movie at start, and what Discord shows.
const INTRO: u32 = 83;
const PRESENCE: u32 = 84;
/// The Discord switch's three stops, left to right: off, game only, everything.
/// 91..=93 (85..=87 clashed with the Performance tile, 86).
const PRESENCE_STOP: u32 = 91;
/// Setup: the named steps across the top (one id each), and Skip on the saves step.
const SETUP_TAB: u32 = 96;
const SETUP_SKIP: u32 = 85;
const SETUP_STEPS: [&str; 4] = ["Game folder", "Saves", "Preset", "Finish"];
const PRESENCE_MODES: [&str; 3] = ["off", "game", "full"];
const WARP_FG_OFF: u32 = 58;
const WARP_BYPASS: u32 = 59;
const EXT_RELOAD: u32 = 60;
const EXT_KEEP: u32 = 61;
const MIG_DISMISS: u32 = 62;
const TREE_FIX: u32 = 63;
const QUAR_RESTORE: u32 = 64;
/// This personal build must never offer to replace itself with an upstream
/// larp-more-better release, so the release check and its banner stay off.
const UPSTREAM_UPDATES: bool = false;
const UPDATE_APPLY: u32 = 65;
const UPDATE_OPEN: u32 = 66;
const CANCEL: u32 = 67;
const CACHE_OPEN: u32 = 68;
const CACHE_CLEAR: u32 = 69;
const LOGS: u32 = 70;
const LMB_FILE: u32 = 71;
const OVERRIDES: u32 = 72;
const HISTORY: u32 = 74;
const OVERLAY_PAGE: u32 = 75;
const SAVE_BACKUP: u32 = 76;
const SAVE_PICK: u32 = 77;
const SAVE_FOLDER: u32 = 73;
const SHADERS: u32 = 78;
const LAUNCH_DISMISS: u32 = 79;
const REPORT_REVEAL: u32 = 80;
const UPDATE_DISMISS: u32 = 81;
/// Tools: offer Huatweni TEST builds too, and check the update feed now.
const TEST_BUILDS: u32 = 89;
const UPDATE_CHECK: u32 = 90;
const OLD_CACHE: u32 = 82;
const INSTALL_NATIVE: u32 = 96;
const PREP_NATIVE: u32 = 97;
const REMOVE_NATIVE: u32 = 98;
const CLEAR_NATIVE: u32 = 99;
const ROW: u32 = 100;
const TITLE: u32 = 400;
const MUSIC_START: u32 = 94;
const MUSIC_LOAD: u32 = 95;
const RESTORE: u32 = 500;
const PAGE_SIZE: usize = 7;
const GUARD: u32 = 600;
const CRASH: u32 = 700;
const SAVE_SOURCE: u32 = 800;
const BACKUP: u32 = 850;
const NVIDIA_ONLY: [&str; 5] = ["reflex", "dlss_preset", "frame_warp", "streamline", "fg_camera"];
const RELEASES: &str = "https://github.com/larp-more-better/larp-more-better/releases";

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Page {
    Setup(u8),
    Home,
    Graphics,
    Display,
    Controls,
    Hotkeys,
    Audio,
    Changelog,
    Tools,
    Shader,
    Upscaling,
    Expert,
    Mods,
    System,
    Saves,
    Snapshots,
    Overlay,
    Performance,
    Launching,
    Crash,
}
impl Page {
    /// The main tab (HOME, SETTINGS, MODS, SAVES, SYSTEM) a page belongs to.
    fn tab(self) -> Option<usize> {
        match self {
            Page::Home => Some(0),
            Page::Graphics
            | Page::Display
            | Page::Upscaling
            | Page::Expert
            | Page::Controls
            | Page::Hotkeys
            | Page::Audio
            | Page::Tools
            | Page::Shader
            | Page::Snapshots
            | Page::Overlay
            | Page::Performance => Some(1),
            Page::Mods => Some(2),
            Page::Saves => Some(3),
            Page::System => Some(4),
            _ => None,
        }
    }
    /// The SETTINGS sub tab a page sits under.
    fn settings_tab(self) -> Option<usize> {
        match self {
            Page::Upscaling => Some(0),
            Page::Graphics => Some(1),
            Page::Display => Some(2),
            Page::Controls | Page::Hotkeys => Some(3),
            Page::Overlay => Some(4),
            Page::Audio => Some(5),
            Page::Expert => Some(6),
            Page::Tools | Page::Shader | Page::Snapshots | Page::Performance => Some(7),
            _ => None,
        }
    }
    fn list(self) -> bool {
        matches!(
            self,
            Page::Upscaling
                | Page::Graphics
                | Page::Display
                | Page::Controls
                | Page::Audio
                | Page::Overlay
                | Page::Expert
        )
    }
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Item {
    /// The theme grid at the top of SETTINGS › UI.
    Themes,
    Head(Section),
    Row(usize),
    Warp,
}
#[derive(Debug, PartialEq)]
pub enum Action {
    None,
    Play,
    Pick,
    PickCache,
    PickSave,
    /// Ask for a truekeys file to bring keybinds in from.
    ImportKeys,
    PickMusic(bool),
    /// Ask where to write the keybinds.
    ExportKeys,
    /// Ask for a `.theme.ini` file to import.
    ImportTheme,
    Reveal(PathBuf),
    Open(PathBuf),
    Draft(String),
    DeveloperMode,
    Hide,
    Restore,
    Quit,
}
/// The user's answer to the stable update pop-up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StableAnswer {
    UpdateNow,
    Later,
    Skip,
}
#[derive(Clone, Copy, Debug)]
pub enum Input {
    Move(f32, f32),
    Down(f32, f32),
    Up(f32, f32),
    Wheel(f32),
    Key(u32),
    /// A pressed key or mouse button for the action picked on the key page, by truekeys name.
    Bind(&'static str),
    Char(char),
    Search,
    Pad(u16),
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum InputMode {
    Pointer,
    Keyboard,
    Gamepad,
}
#[derive(Debug)]
enum Job {
    Native(&'static str),
    Cleaned(u64),
    Steam,
    Report(PathBuf),
    Heap(nv_heap::Record),
    Updated(updater::UpdateApplyReport),
    Cache(u64),
    OldCache(u64),
    Imported(saves::ImportResult),
    Backup(Option<PathBuf>),
}
struct Task {
    worker: std::thread::JoinHandle<Result<Job>>,
    label: &'static str,
    progress: Arc<AtomicUsize>,
}
struct HeapReading {
    dir: PathBuf,
    gpu: String,
    driver: String,
    leaf: String,
    target: u32,
    value: Option<u32>,
}
impl HeapReading {
    fn record(self) -> Result<nv_heap::Record> {
        nv_heap::Record::observe(
            &self.dir,
            &self.gpu,
            &self.driver,
            &self.leaf,
            Some(self.target),
            self.value,
        )
    }
}
pub(crate) type Http = Arc<dyn updater::HttpClient + Send + Sync>;
type Stamp = Option<(SystemTime, u64)>;
pub(crate) struct Banner {
    text: String,
    buttons: Vec<(u32, &'static str)>,
    alert: bool,
}
pub struct AppState {
    root: PathBuf,
    art: PathBuf,
    smoke: bool,
    pub game: Option<PathBuf>,
    titles: Vec<PathBuf>,
    release: Option<discover::Release>,
    version: String,
    pub(crate) hw: discover::Hardware,
    banner: Option<String>,
    cfg: LmbConfig,
    saved: LmbConfig,
    stamp: Stamp,
    pending: Option<Instant>,
    note: String,
    save_error: Option<String>,
    external: bool,
    guardrails: Vec<frontier::Guardrail>,
    migration: Option<migrate::MigrationReport>,
    quarantine: Option<migrate::ShaderQuarantineNotice>,
    local_app_data: Option<PathBuf>,
    update_notice: Option<String>,
    health: Option<preflight::HealthReport>,
    health_job: Option<std::thread::JoinHandle<Result<preflight::HealthReport>>>,
    update: Option<updater::ReleaseInfo>,
    update_job: Option<std::thread::JoinHandle<Result<updater::UpdateStatus>>>,
    /// The running check came from the Tools button, so report "up to date" and errors.
    update_manual: bool,
    /// A stable update arrived that the user has not been asked about yet.
    stable_prompt: bool,
    update_panel: Option<update_panel::UpdatePanel>,
    http: Http,
    page: Page,
    focus: u32,
    native_confirm: Option<u32>,
    slider_drag: Option<(u32, f32, f32)>,
    down: Option<(u32, Part)>,
    hover: Option<u32>,
    pointer: Option<(f32, f32)>,
    mode: InputMode,
    scroll: f32,
    scroll_max: f32,
    reveal: bool,
    typing: Option<(usize, String)>,
    offset: usize,
    libraries: Vec<PathBuf>,
    steam: Vec<(PathBuf, u32)>,
    account: usize,
    installed: bool,
    first_steam: bool,
    close_steam: bool,
    include_save: bool,
    heap: Option<nv_heap::Record>,
    heap_status: String,
    probe: Option<std::thread::JoinHandle<Result<HeapReading>>>,
    snapshots: Vec<store::SnapshotInfo>,
    save_sources: Vec<saves::SaveSource>,
    /// What the last import or restore did, shown on the setup step.
    save_note: String,
    backups: Vec<PathBuf>,
    last_report: Option<PathBuf>,
    developer_mode: Option<bool>,
    /// The optional Beer RR engine is installed.
    beer: bool,
    undo: Option<String>,
    message: String,
    until: f64,
    task: Option<Task>,
    cleanup: legacy_cache::Cleanup,
    hk: hotkeys::HotkeyState,
    perf: performance::PerfView,
    after: Option<u32>,
    launch: Option<Launch>,
    launch_error: Option<String>,
    crash: Option<preflight::CrashDiagnosis>,
    pub hits: HitMap,
    displayed: larp_ui::primitives::Stamp,
    mask: u32,
    splash: Option<splash::Splash>,
    clock: Instant,
    pub packet: FramePacket,
    pub text: Option<TextSystem>,
    seq: u64,
    pub backdrop: Image,
    pub bg_revision: u64,
    pub live_resize: bool,
    springs: std::collections::HashMap<u32, Spring>,
    pub animate: bool,
    pub os_reduce: bool,
    presets: presets::PresetState,
    system: system::SystemState,
    mods: mods::ModsState,
    /// The sub tab shown on MODS and SYSTEM.
    sub: usize,
    /// The open pop-up: VERSION_BTN, PLAY_CARET, SEARCH or DOWNGRADE.
    menu: Option<u32>,
    releases: Option<Vec<(update_feed::FeedEntry, bool)>>,
    releases_job: Option<std::thread::JoinHandle<Result<Vec<(update_feed::FeedEntry, bool)>>>>,
    search: Option<String>,
}

#[cfg(not(windows))]
fn developer_mode() -> Option<bool> {
    None
}

#[cfg(windows)]
fn developer_mode() -> Option<bool> {
    use windows::{
        Win32::{
            Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS},
            System::Registry::*,
        },
        core::{PCWSTR, w},
    };
    let mut key = HKEY::default();
    let mut value = 0u32;
    let mut bytes = size_of::<u32>() as u32;
    unsafe {
        match RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            w!("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\AppModelUnlock"),
            None,
            KEY_QUERY_VALUE,
            &mut key,
        ) {
            ERROR_SUCCESS => {}
            ERROR_FILE_NOT_FOUND => return Some(false),
            _ => return None,
        }
        let status = RegGetValueW(
            key,
            PCWSTR::null(),
            w!("AllowDevelopmentWithoutDevLicense"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut value).cast()),
            Some(&mut bytes),
        );
        let _ = RegCloseKey(key);
        match status {
            ERROR_FILE_NOT_FOUND => Some(false),
            ERROR_SUCCESS if bytes == 4 && value <= 1 => Some(value == 1),
            _ => None,
        }
    }
}

fn file_stamp(root: &Path) -> Stamp {
    let meta = fs::metadata(root.join("lmb.toml")).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}


impl AppState {
    pub fn refresh_developer_mode(&mut self) {
        self.developer_mode = developer_mode();
    }

    pub fn open(root: &Path, art: PathBuf, smoke: bool) -> Result<Self> {
        Self::open_with(root, art, smoke, Arc::new(updater::WinHttpClient))
    }

    pub(crate) fn open_with(root: &Path, art: PathBuf, smoke: bool, http: Http) -> Result<Self> {
        let real_root = legacy_cache::real_directory(root);
        let root = core::resolved_root(root)?;
        #[cfg(windows)]
        let (verified, probe) = match nv_heap::open(&root) {
            Ok((release, probe)) => (Ok(release), probe),
            Err(e) => (Err(e), None),
        };
        #[cfg(not(windows))]
        let verified = discover::verify(&root);
        let (release, banner) = match verified {
            Ok(r) => (Some(r), None),
            Err(e) => (None, Some(format!("Read only · {e:#}"))),
        };
        let version = release
            .as_ref()
            .map(|r| r.version.clone())
            .unwrap_or_default();
        let (libraries, xbox) = if smoke {
            (vec![root.join("fake-steam")], Vec::new())
        } else {
            (discover::steam_roots(), discover::xbox_roots())
        };
        let titles = discover::auto_discover_titles(&root, &libraries, &xbox);
        let game = discover::game(&root, &libraries, &xbox);
        let steam = libraries
            .iter()
            .flat_map(|p| {
                steam::accounts(p)
                    .unwrap_or_default()
                    .into_iter()
                    .map(move |a| (p.clone(), a))
            })
            .collect();
        let hw = discover::hardware();
        let mut s = Self {
            local_app_data: if smoke {
                Some(root.join("fixture-local"))
            } else {
                std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
            },
            beer: root.join(discover::BEER_RR).is_file(),
            root,
            art,
            smoke,
            game,
            titles,
            release,
            version,
            heap_status: if hw.vendor == Some(0x10de) {
                "NVIDIA driver profile unavailable for this build"
            } else {
                "Requires a supported NVIDIA graphics card"
            }
            .into(),
            hw,
            banner,
            cfg: LmbConfig::default(),
            saved: LmbConfig::default(),
            stamp: None,
            pending: None,
            note: String::new(),
            save_error: None,
            external: false,
            guardrails: vec![],
            migration: None,
            quarantine: None,
            update_notice: None,
            health: None,
            health_job: None,
            update: None,
            update_job: None,
            update_manual: false,
            stable_prompt: false,
            update_panel: None,
            http,
            page: Page::Home,
            focus: PLAY,
            native_confirm: None,
            slider_drag: None,
            down: None,
            hover: None,
            pointer: None,
            mode: InputMode::Pointer,
            scroll: 0.,
            scroll_max: 0.,
            reveal: false,
            typing: None,
            offset: 0,
            libraries,
            steam,
            account: 0,
            installed: false,
            first_steam: false,
            close_steam: false,
            include_save: false,
            heap: None,
            probe: None,
            snapshots: vec![],
            save_sources: vec![],
            save_note: String::new(),
            backups: vec![],
            last_report: None,
            developer_mode: developer_mode(),
            undo: None,
            message: String::new(),
            until: 0.,
            task: None,
            cleanup: Default::default(),
            hk: Default::default(),
            perf: Default::default(),
            after: None,
            launch: None,
            launch_error: None,
            crash: None,
            hits: HitMap::default(),
            displayed: Default::default(),
            mask: 0,
            splash: None,
            clock: Instant::now(),
            packet: FramePacket::with_capacity(),
            text: Some(TextSystem::new()),
            seq: 0,
            backdrop: Image::new(0, 0),
            bg_revision: 0,
            live_resize: false,
            springs: Default::default(),
            animate: false,
            os_reduce: false,
            presets: Default::default(),
            system: Default::default(),
            mods: Default::default(),
            sub: 0,
            menu: None,
            releases: None,
            releases_job: None,
            search: None,
        };
        s.load_user_themes();
        s.load_config();
        if !smoke {
            music::supply(&s.root);
            match saves::home::settle(&s.root) {
                Ok(done) => {
                    for settled in done {
                        s.log(&settled.note());
                        s.toast(settled.note(), None);
                    }
                }
                Err(e) => s.log(&format!("Saves stay in the launcher's folder: {e:#}")),
            }
        }
        if !smoke && !s.cfg.ui.skip_splash {
            s.splash = Some(splash::Splash::default());
        }
        if real_root
            && s.writable()
            && !smoke
            && let Some(r) = &s.release
        {
            s.cleanup.scan(s.root.clone(), r);
        }
        s.check_steam();
        s.passive_update_check(std::env::var_os(updater::EXTERNAL_UPDATER_VAR).as_deref());
        #[cfg(windows)]
        if !smoke
            && let Some(r) = &s.release
            && s.banner.is_none()
            && let Some(target) = nv_heap::target(s.hw.vendor, s.hw.dedicated_mib)
            && let Some(leaf) = r.exe.file_name().and_then(|n| n.to_str())
        {
            let leaf = leaf.to_owned();
            let gpu = s.hw.gpu.clone().unwrap_or("NVIDIA".into());
            let driver = s.hw.driver_version.clone().unwrap_or_else(|| "unknown".into());
            match std::thread::Builder::new().spawn(move || {
                let dir = nv_heap::profile_dir().context("Cannot access NVIDIA profile folder")?;
                let v = probe.context("NVIDIA profile unavailable")?.query()?;
                Ok(HeapReading {
                    dir,
                    gpu,
                    driver,
                    leaf,
                    target,
                    value: v,
                })
            }) {
                Ok(p) => s.probe = Some(p),
                Err(e) => s.heap_status = format!("Cannot start NVIDIA profile check · {e}"),
            }
        }
        if !smoke && s.probe.is_none() {
            s.start_health();
        }
        Ok(s)
    }

    pub(crate) fn load_config(&mut self) {
        self.migration = None;
        self.quarantine = None;
        self.update_notice = None;
        let loaded = if self.writable() && self.release.as_ref().is_some_and(|r| r.is_v07) {
            migrate::migrate_if_needed(&self.root).map(|(cfg, report)| {
                if report.migrated || report.tree_tess_carryover {
                    self.migration = Some(report);
                }
                cfg
            })
        } else {
            store::load_lmb(&self.root)
        };
        match loaded {
            Ok(cfg) => {
                let old = fs::read_to_string(self.root.join("lmb.toml")).is_ok_and(|t| LmbConfig::has_row_overrides(&t));
                if old && self.writable() && let Err(e) = store::save_lmb(&self.root, &cfg, "Options moved to their own keys") {
                    self.log(&format!("Options kept as overrides: {e:#}"));
                }
                self.saved = cfg.clone();
                self.cfg = cfg;
            }
            Err(e) => {
                self.log(&format!("lmb.toml unavailable: {e:#}"));
                if self.banner.is_none() {
                    self.banner = Some(format!("Settings unavailable · {e:#}"));
                }
            }
        }
        self.stamp = file_stamp(&self.root);
        if self.writable()
            && let Some(r) = self.release.as_ref().filter(|r| r.is_v07)
        {
            match migrate::check_and_quarantine_shader_replace(&self.root, &r.version) {
                Ok(notice) => self.quarantine = notice,
                Err(e) => self.log(&format!("Shader check failed: {e:#}")),
            }
        }
        self.reconcile_shader_cache();
        let dir = PathBuf::from(self.cfg.meta.game_dir.trim());
        if dir.is_absolute()
            && let Some(exe) = discover::resolve_executable(&dir)
        {
            self.game = Some(exe);
        }
        self.mouse_settings_from_keys();
        self.recheck();
        let setup = self.writable() && (!self.cfg.meta.setup_done || self.game.is_none());
        self.goto(if setup { Page::Setup(1) } else { Page::Home });
    }

    fn reconcile_shader_cache(&mut self) {
        if !self.writable() || self.cfg != self.saved {
            return;
        }
        let Some(release) = self.release.as_ref().filter(|r| r.is_v07) else {
            return;
        };
        let outcome = frontier::reconcile_cache_epoch(
            &self.root,
            &mut self.cfg,
            frontier::ReleaseShaders::of(release),
            self.local_app_data.as_deref(),
        );
        self.update_notice = outcome.notice;
        if outcome.changed {
            self.save_quietly("Shader cache version recorded");
        }
    }

    fn save_quietly(&mut self, summary: &str) {
        match store::save_lmb(&self.root, &self.cfg, summary) {
            Ok(_) => {
                self.saved = self.cfg.clone();
                self.stamp = file_stamp(&self.root);
            }
            Err(e) => {
                self.log(&format!("Could not save lmb.toml: {e:#}"));
                self.cfg = self.saved.clone();
            }
        }
    }

    fn acknowledge_update(&mut self) -> Result<()> {
        ensure!(self.writable(), "Read only");
        if let Some(release) = self.release.as_ref() {
            frontier::ReleaseShaders::of(release).acknowledge(&mut self.cfg);
            self.save_quietly("Update acknowledged");
        }
        self.update_notice = None;
        Ok(())
    }

    pub(crate) fn old_cache(&self) -> Option<PathBuf> {
        frontier::old_cache_dir(&self.root, &self.cfg, self.local_app_data.as_deref())
            .filter(|dir| dir.is_dir())
    }

    fn start_health(&mut self) {
        if self.smoke || self.health_job.is_some() {
            return;
        }
        let root = self.root.clone();
        let cfg = self.cfg.clone();
        let hw = self.hw.clone();
        let heap = self.heap.as_ref().and_then(|r| r.last_read);
        if let Ok(job) = std::thread::Builder::new()
            .spawn(move || preflight::run_health_checks(&root, &cfg, &hw, heap))
        {
            self.health_job = Some(job);
        }
    }

    fn passive_update_check(&mut self, external_updater: Option<&std::ffi::OsStr>) {
        if (UPSTREAM_UPDATES || self.has_feed())
            && !self.smoke
            && self.cfg.ui.check_updates
            && self.release.is_some()
            && updater::startup_check_allowed(external_updater)
        {
            self.start_update_check();
        }
    }

    /// The owner's own update feed (`[ui] update_feed`); empty means no Huatweni updates.
    fn has_feed(&self) -> bool {
        !self.feed().trim().is_empty()
    }

    /// The update feed (`[ui] update_feed`, the public GitHub releases by default). Empty means
    /// no updates; Downgrade then falls back to the public releases.
    pub(crate) fn feed(&self) -> String {
        self.cfg.ui.update_feed.trim().to_string()
    }
    fn start_update_check(&mut self) {
        if self.update_job.is_some() {
            return;
        }
        let http = self.http.clone();
        // Inventory describes the engine, which has a separate version.
        let version = env!("CARGO_PKG_VERSION").to_owned();
        let feed = self.feed();
        let channel = update_feed::Channel::from_test_builds(self.cfg.ui.test_builds);
        if let Ok(job) = std::thread::Builder::new().spawn(move || {
            if !feed.trim().is_empty() {
                update_feed::check(&feed, channel, &version, &*http)
            } else if UPSTREAM_UPDATES {
                updater::check_for_updates(
                    &version,
                    updater::DEFAULT_RELEASE_API,
                    Some(updater::DEFAULT_FALLBACK_RELEASE_API),
                    &*http,
                )
            } else {
                Ok(updater::UpdateStatus::Skipped("No update feed set".into()))
            }
        }) {
            self.update_job = Some(job);
        }
    }

    /// Act on the stable update pop-up. Skip remembers only this version and hides the banner.
    pub fn answer_stable_prompt(&mut self, answer: StableAnswer) -> Result<()> {
        let Some(version) = self.update.as_ref().map(|u| u.version.clone()) else {
            return Ok(());
        };
        match answer {
            StableAnswer::UpdateNow => self.start_update_apply()?,
            StableAnswer::Later => {}
            StableAnswer::Skip => {
                update_feed::skip_version(&self.root, &version)?;
                self.update = None;
                self.toast(format!("Skipped {version} · Tools › Check for updates offers it again"), None);
            }
        }
        Ok(())
    }

    /// Download, hash-check, back up and install the offered build. Refuses while the game runs.
    fn start_update_apply(&mut self) -> Result<()> {
        ensure!(self.writable(), "Read only");
        let root = self.root.clone();
        updater::native::stop_background(&root)?;
        launch::ensure_idle(&root).context("Close the game before updating")?;
        let info = self.update.clone().context("No update available")?;
        let url = info.asset_url.clone().context("No update package")?;
        let from_feed = self.has_feed();
        let feed = self.feed();
        ensure!(
            !from_feed || info.asset_sha256.is_some(),
            "Update has no SHA-256 · not installed"
        );
        let http = self.http.clone();
        self.start("Downloading update", move |_| {
            let bytes = if url.starts_with("https://") && let Some(hash) = info.asset_sha256.as_deref() {
                updater::fetch_pinned(&root, &url, hash, 1 << 30, &*http)?
            } else if from_feed {
                update_feed::fetch_package(&url, &*http)?
            } else {
                http.get_bytes(&url, 1 << 30)?
            };
            if from_feed && update_feed::github_repo(&feed).is_some()
                && update_feed::is_setup(&url, &info.version)
            {
                launch::ensure_idle(&root).context("Close the game before updating")?;
                updater::start_setup(&root, &bytes, info.asset_sha256.as_deref().unwrap_or(""))?;
                return Ok(Job::Updated(updater::UpdateApplyReport {
                    awaiting_exit: true,
                    ..Default::default()
                }));
            }
            Ok(Job::Updated(updater::apply_staged_update(
                &root,
                &bytes,
                info.asset_sha256.as_deref(),
            )?))
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }
    pub fn log(&self, message: &str) {
        launch::launcher_log(&self.root, message);
    }
    pub fn refresh_display(&mut self, hw: discover::Hardware) -> Result<()> {
        self.hw = hw;
        self.recheck();
        Ok(())
    }
    fn check_steam(&mut self) {
        self.installed = self.steam.get(self.account).is_some_and(|(p, a)| {
            steam::installed(p, *a, &core::current_launcher_exe(&self.root)).unwrap_or(false)
        })
    }
    fn recheck(&mut self) {
        self.guardrails = frontier::evaluate_guardrails(&self.root, &self.cfg, &self.hw);
        self.guardrails
            .retain(|guard| !guard.id.starts_with("dlss_nr.") && guard.id != "vram.dlss_nr");
    }
    pub fn live(&self) -> bool {
        self.release.is_some()
    }
    fn writable(&self) -> bool {
        self.live() && self.banner.is_none()
    }
    fn nvidia(&self) -> bool {
        !matches!(self.hw.vendor_name(), "amd" | "intel")
    }
    fn title_id(&self) -> String {
        discover::title_id(&self.root, self.game.as_ref().and_then(|g| g.parent()))
    }
    fn edit(&mut self, note: &str, change: impl FnOnce(&mut LmbConfig)) -> Result<()> {
        ensure!(self.writable(), "Read only");
        ensure!(self.launch.is_none(), "Close the game first");
        change(&mut self.cfg);
        self.pending = Some(Instant::now() + Duration::from_millis(250));
        self.note = note.into();
        self.recheck();
        Ok(())
    }
    fn save_now(
        &mut self,
        note: &str,
        change: impl FnOnce(&mut LmbConfig) -> Result<()>,
    ) -> Result<()> {
        ensure!(self.writable(), "Read only");
        ensure!(self.launch.is_none(), "Close the game first");
        change(&mut self.cfg)?;
        self.pending = None;
        self.note = note.into();
        self.recheck();
        self.commit()
    }
    pub fn flush(&mut self) -> Result<()> {
        if self.pending.take().is_some() {
            self.commit()?;
        }
        Ok(())
    }
    fn commit(&mut self) -> Result<()> {
        let result = (|| -> Result<Option<String>> {
            ensure!(
                file_stamp(&self.root) == self.stamp,
                "lmb.toml changed outside the launcher"
            );
            let summary = self.cfg.diff_summary(&self.saved);
            store::save_lmb(&self.root, &self.cfg, &summary)
        })();
        match result {
            Ok(id) => {
                let was = std::mem::replace(&mut self.saved, self.cfg.clone());
                self.mouse_settings_to_keys(&was);
                self.stamp = file_stamp(&self.root);
                self.save_error = None;
                if id.is_some() {
                    let note = std::mem::take(&mut self.note);
                    self.toast(note, id);
                }
                Ok(())
            }
            Err(e) => {
                let reason = format!("{e:#}");
                self.log(&format!("Could not save changes: {reason}"));
                if reason.contains("outside the launcher") {
                    self.external = true;
                }
                self.save_error = Some(if reason.contains("game already running") {
                    "Could not save · close the game first".into()
                } else if self.external {
                    "Could not save · lmb.toml changed outside the launcher".into()
                } else {
                    format!("Could not save lmb.toml · {reason}")
                });
                Err(e.context("Could not save changes"))
            }
        }
    }
    fn reload_cfg(&mut self) {
        match store::load_lmb(&self.root) {
            Ok(cfg) => {
                self.saved = cfg.clone();
                self.cfg = cfg;
                self.save_error = None;
            }
            Err(e) => self.save_error = Some(format!("Could not read lmb.toml · {e:#}")),
        }
        self.pending = None;
        self.external = false;
        self.typing = None;
        self.stamp = file_stamp(&self.root);
        self.recheck();
    }
    pub(crate) fn activated(&mut self) {
        self.refresh_developer_mode();
        self.beer = self.root.join(discover::BEER_RR).is_file();
        self.check_external();
    }
    pub fn check_external(&mut self) {
        if !self.writable() || self.launch.is_some() || file_stamp(&self.root) == self.stamp {
            return;
        }
        if self.pending.is_none() && self.cfg == self.saved && self.typing.is_none() {
            self.reload_cfg();
            self.toast("Reloaded lmb.toml changes".into(), None);
        } else {
            self.external = true;
        }
    }
    fn selected(&self) -> Option<usize> {
        presets::active_builtin(&self.cfg)
    }
    fn recommended(&self) -> usize {
        let key = self.recommended_preset().0;
        PRESETS.iter().position(|(k, _, _)| *k == key).unwrap_or(1)
    }
    fn customized(&self) -> bool {
        self.selected().is_some_and(|i| {
            let mut fresh = self.cfg.clone();
            fresh.apply_profile(PRESETS[i].0).is_ok() && fresh != self.cfg
        })
    }
    /// Whether the intro movie plays at start.
    pub(crate) fn intro_plays(&self) -> bool {
        self.cfg.graphics.movies == "all" && self.cfg.overrides.get("LARP_SKIP_INTRO").is_none_or(|v| v.trim() != "1")
    }
    fn presence_ini(&self) -> PathBuf {
        self.root.join("mods").join("HuatweniPresence.ini")
    }
    /// What Discord shows: `full` (the game and what you're doing), `game` (the game only) or `off`.
    pub(crate) fn presence_mode(&self) -> String {
        let text = fs::read_to_string(self.presence_ini()).unwrap_or_default();
        text.lines()
            .filter_map(|l| l.split_once('='))
            .find(|(k, _)| k.trim().eq_ignore_ascii_case("mode"))
            .map(|(_, v)| v.trim().to_ascii_lowercase())
            .filter(|v| matches!(v.as_str(), "full" | "game" | "off"))
            .unwrap_or_else(|| "full".into())
    }
    fn set_presence_mode(&mut self, mode: &str) -> Result<()> {
        let path = self.presence_ini();
        let text = fs::read_to_string(&path).context("Discord presence isn't installed (mods\\HuatweniPresence.ini)")?;
        let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
        let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
        match lines.iter().position(|l| l.split_once('=').is_some_and(|(k, _)| k.trim().eq_ignore_ascii_case("mode"))) {
            Some(i) => lines[i] = format!("mode={mode}"),
            None => {
                let at = lines.iter().position(|l| l.trim().eq_ignore_ascii_case("[presence]")).map_or(lines.len(), |i| i + 1);
                lines.insert(at, format!("mode={mode}"));
            }
        }
        let mut out = lines.join(nl);
        out.push_str(nl);
        fs::write(&path, out).context("Could not save the Discord setting")?;
        self.note = format!("Discord status: {}", presence_label(mode));
        Ok(())
    }
    pub(crate) fn import_music(&mut self, source: &Path, startup: bool) -> Result<()> {
        let name = if startup { "bootup.mp3" } else { "loadingscreen.mp3" };
        ensure!(source.extension().is_some_and(|x| x.eq_ignore_ascii_case("mp3"))
            && source.is_file() && source.metadata()?.len() > 0, "Choose a non-empty MP3 file");
        let dir = self.root.join("sfx");
        fs::create_dir_all(&dir)?;
        let mut staged = tempfile::NamedTempFile::new_in(&dir)?;
        std::io::copy(&mut fs::File::open(source)?, staged.as_file_mut())?;
        staged.persist(dir.join(name)).context("Could not save your MP3")?;
        let note = format!("Saved sfx/{name} for the next start");
        // Choosing a file means wanting to hear it.
        let key = if startup { "intro_sound" } else { "loading_song" };
        let (row, value) = (ROWS.iter().find(|r| r.key == key).unwrap(), if startup { "music" } else { "on" });
        if (row.get)(&self.cfg) != value {
            return self.save_now(&note, |c| {
                (row.set)(c, value);
                Ok(())
            });
        }
        self.note = note;
        Ok(())
    }
    fn preset(&mut self, i: usize) -> Result<()> {
        self.apply_builtin_preset(i)
    }
    fn visible(&self, i: usize) -> bool {
        let key = ROWS[i].key;
        if key == "ui_theme" {
            return false;
        }
        if key == "native_renderer" {
            return self.cfg.ui.native_renderer || (self.hw.is_rtx() && (updater::native::manifest().is_some() || updater::native::installed(&self.root)));
        }
        if key == "rr_raw" {
            return self.beer && self.hw.is_rtx();
        }
        if key == "rr_mode" && self.cfg.graphics.upscaler != "dlss-rr" {
            return false;
        }
        self.nvidia() || !(NVIDIA_ONLY.contains(&key) || key == "mfg_unlocker")
    }
    fn enabled(&self, i: usize) -> bool {
        self.writable()
            && self.launch.is_none()
            && !(ROWS[i].key.starts_with("hdr_") && !self.cfg.display.hdr)
    }
    fn warp_conflict(&self) -> bool {
        self.guardrails.iter().any(|guard| guard.id == "fg.warp")
    }
    /// How many rows of a heading differ from what the chosen preset sets.
    fn changes(&self, section: Section) -> usize {
        let mut base = LmbConfig::default();
        if let Some(i) = self.selected() {
            let _ = base.apply_profile(PRESETS[i].0);
        }
        rows::layout()
            .iter()
            .filter(|place| place.1 == section)
            .flat_map(|place| &place.2)
            .filter(|&&i| self.visible(i) && (ROWS[i].get)(&self.cfg) != (ROWS[i].get)(&base))
            .count()
    }
    pub(crate) fn items(&self) -> Vec<Item> {
        let mut out = vec![];
        if self.page == Page::Overlay {
            out.push(Item::Themes);
        }
        for (_, section, rows) in rows::layout().iter().filter(|place| place.0 == self.page) {
            let mut shown = rows.iter().filter(|&&i| self.visible(i)).peekable();
            if shown.peek().is_none() {
                continue;
            }
            out.push(Item::Head(*section));
            if *section == Section::InputDelay && self.warp_conflict() {
                out.push(Item::Warp);
            }
            out.extend(shown.map(|&i| Item::Row(i)));
        }
        out
    }
    pub(crate) fn choices(&self, i: usize) -> Vec<(String, String)> {
        let row = ROWS[i];
        if let Kind::Monitor = row.kind {
            return std::iter::once(("primary".to_string(), "Primary display".to_string()))
                .chain(
                    self.hw
                        .monitors
                        .iter()
                        .map(|m| (m.index.to_string(), m.display_label())),
                )
                .collect();
        }
        let nvidia = self.nvidia();
        row.choices()
            .iter()
            .filter(|(v, _)| {
                nvidia
                    || !match row.key {
                        "upscaler" => matches!(*v, "dlss" | "dlss-rr"),
                        "frame_generator" => *v == "dlss",
                        _ => false,
                    }
            })
            .map(|(v, l)| (v.to_string(), l.to_string()))
            .collect()
    }
    pub(crate) fn value_label(&self, i: usize) -> String {
        let row = ROWS[i];
        let raw = (row.get)(&self.cfg);
        if let Kind::Monitor = row.kind {
            return self
                .choices(i)
                .into_iter()
                .find(|(v, _)| v.eq_ignore_ascii_case(&raw))
                .map_or(raw, |(_, l)| l);
        }
        row.label(&raw)
    }
    fn set_row(&mut self, i: usize, v: &str) -> Result<()> {
        let row = ROWS[i];
        let note = format!("{} · {}", row.title, row.label(v));
        self.edit(&note, |c| {
            if row.key == "frame_rate" && c.display.frame_pacing == "auto_vrr" {
                c.set_frame_pacing("manual");
            }
            (row.set)(c, v)
        })
    }
    fn row_activate(&mut self, i: usize, dir: i32, fraction: Option<f32>) -> Result<()> {
        ensure!(
            self.items().contains(&Item::Row(i)) && self.enabled(i),
            "Setting unavailable"
        );
        let row = ROWS[i];
        let current = (row.get)(&self.cfg);
        match row.kind {
            Kind::Toggle => self.set_row(i, if current == "on" { "off" } else { "on" }),
            Kind::Slider { min, max, step, .. } => {
                let value = slider_value(min, max, step, &current, dir, fraction);
                self.set_row(i, &value.to_string())
            }
            Kind::Choice(values) if values.len() > 25 => {
                let index = match fraction {
                    Some(f) => (f.clamp(0., 1.) * (values.len() - 1) as f32).round() as usize,
                    None => values.iter().position(|(v, _)| *v == current).unwrap_or_default()
                        .saturating_add_signed(dir as isize).min(values.len() - 1),
                };
                self.set_row(i, values[index].0)
            }
            Kind::Text => {
                self.typing = Some((i, current));
                self.focus = ROW + i as u32;
                Ok(())
            }
            _ => {
                let choices = self.choices(i);
                ensure!(!choices.is_empty(), "Setting unavailable");
                let n = choices.len() as i32;
                let next = match choices
                    .iter()
                    .position(|(v, _)| v.eq_ignore_ascii_case(&current))
                {
                    Some(at) => (at as i32 + dir).rem_euclid(n),
                    None if dir > 0 => 0,
                    None => n - 1,
                } as usize;
                let value = choices[next].0.clone();
                if value == "custom" {
                    let typed = if rows::FRAME_RATES.iter().any(|(v, _)| *v == current) {
                        String::new()
                    } else {
                        current
                    };
                    self.typing = Some((i, typed));
                    self.focus = ROW + i as u32;
                    return Ok(());
                }
                self.set_row(i, &value)
            }
        }
    }
    fn commit_edits(&mut self, strict: bool) -> Result<()> {
        let Some((i, typed)) = self.typing.clone() else {
            return Ok(());
        };
        let frame_rate = matches!(ROWS[i].kind, Kind::FrameRate);
        let valid = if frame_rate {
            frontier::custom_rate(&typed)
        } else {
            rows::valid_extra_ids(&typed)
        };
        if !valid {
            if strict {
                bail!(if frame_rate {
                    "Enter 1 to 1000 fps"
                } else {
                    "Use 4 to 20 letters or digits per ID, separated by commas"
                });
            }
            self.typing = None;
            return Ok(());
        }
        self.typing = None;
        if typed != (ROWS[i].get)(&self.cfg) {
            self.set_row(i, &typed)?;
        }
        Ok(())
    }
    fn reset_focus(&mut self) {
        for i in 920..924 {
            self.springs.remove(&i);
        }
    }
    fn highlighted(&self, id: u32) -> bool {
        id != 0
            && if self.mode == InputMode::Pointer {
                self.hover == Some(id)
            } else {
                self.focus == id
            }
    }
    fn first_row(&self) -> u32 {
        self.items()
            .iter()
            .find_map(|item| match item {
                Item::Row(i) => Some(ROW + *i as u32),
                _ => None,
            })
            .unwrap_or(BACK)
    }
    fn goto(&mut self, page: Page) {
        if let Err(e) = self.commit_edits(false) {
            self.log(&format!("Could not keep typed value: {e:#}"));
        }
        if page == Page::Controls {
            self.mouse_settings_from_keys();
        }
        self.reset_focus();
        self.cleanup.disarm();
        let was = self.page.tab();
        self.page = page;
        self.menu = None;
        self.search = None;
        if matches!(page, Page::Mods | Page::System) && was != page.tab() {
            self.sub = 0;
        }
        self.typing = None;
        self.save_error = None;
        self.close_steam = false;
        self.hover = None;
        self.offset = 0;
        self.scroll = 0.;
        self.springs.remove(&902);
        self.down = None;
        self.mask = 0;
        self.focus = match page {
            Page::Upscaling
            | Page::Graphics
            | Page::Display
            | Page::Controls
            | Page::Audio
            | Page::Overlay
            | Page::Expert => self.first_row(),
            Page::Home | Page::Setup(4) => PLAY,
            Page::Setup(1 | 2) => NEXT,
            Page::Setup(_) => PRESET + self.recommended() as u32,
            Page::Mods => NAV + 2,
            Page::System => NAV + 4,
            Page::Tools => SHADERS,
            Page::Shader => CACHE_PICK,
            Page::Saves => SAVE_BACKUP,
            Page::Launching => CANCEL,
            Page::Crash => CRASH,
            Page::Snapshots => BACK,
            Page::Performance => performance::PERF_REFRESH,
            Page::Hotkeys => hotkeys::HK_GROUP,
            Page::Changelog => changelog::CHANGELOG,
        };
        if matches!(page, Page::Saves | Page::Setup(2)) {
            self.save_note.clear();
            self.refresh_saves();
        }
        if page == Page::Hotkeys {
            self.hk.selected = None;
            self.hk.info = None;
            self.hk.note = None;
            self.hk_load();
        }
        self.springs.remove(&900);
        self.until = 0.;
    }
    fn now(&self) -> f64 {
        self.clock.elapsed().as_secs_f64()
    }
    pub fn toast(&mut self, m: String, id: Option<String>) {
        self.message = m;
        self.undo = id;
        self.until = self.now() + 5.;
        self.springs.remove(&901);
    }
    pub fn tick(&self) -> bool {
        self.animate || self.polling() || self.until > 0.
    }
    fn start(
        &mut self,
        label: &'static str,
        work: impl FnOnce(Arc<AtomicUsize>) -> Result<Job> + Send + 'static,
    ) -> Result<()> {
        ensure!(self.task.is_none(), "Wait for the current operation");
        let progress = Arc::new(AtomicUsize::new(0));
        let p = progress.clone();
        self.task = Some(Task {
            label,
            progress,
            worker: std::thread::Builder::new().spawn(move || work(p))?,
        });
        Ok(())
    }
    fn background_jobs(&mut self) {
        if self.probe.as_ref().is_some_and(|p| p.is_finished()) {
            match self
                .probe
                .take()
                .unwrap()
                .join()
                .unwrap_or_else(|_| Err(anyhow::anyhow!("NVIDIA profile check stopped")))
                .and_then(HeapReading::record)
            {
                Ok(r) => self.heap = Some(r),
                Err(e) => {
                    self.log(&format!("NVIDIA profile check failed: {e:#}"));
                    self.heap_status = format!("Profile check failed · {e:#}")
                }
            }
            self.start_health();
        }
        if self.health_job.as_ref().is_some_and(|j| j.is_finished()) {
            match self.health_job.take().unwrap().join() {
                Ok(Ok(report)) => self.health = Some(report),
                Ok(Err(e)) => self.log(&format!("Health checks failed: {e:#}")),
                Err(_) => self.log("Health checks stopped"),
            }
        }
        if self.update_job.as_ref().is_some_and(|j| j.is_finished()) {
            match self.update_job.take().unwrap().join() {
                Ok(Ok(updater::UpdateStatus::UpdateAvailable(info))) => {
                    self.stable_prompt = self.has_feed()
                        && !update_feed::is_test_build(&info.version)
                        && update_feed::wants_stable_popup(&self.root, &info.version);
                    self.update = Some(info);
                }
                Ok(Ok(updater::UpdateStatus::UpToDate(v))) if self.update_manual => {
                    self.toast(format!("Up to date · {v}"), None)
                }
                Ok(Ok(updater::UpdateStatus::Skipped(why))) if self.update_manual => {
                    self.toast(format!("No update check · {why}"), None)
                }
                Ok(Ok(_)) => {}
                Ok(Err(e)) if self.update_manual => {
                    self.log(&format!("Update check failed: {e:#}"));
                    self.toast(format!("Update check failed · {e:#}"), None)
                }
                Ok(Err(e)) => self.log(&format!("Update check failed: {e:#}")),
                Err(_) => self.log("Update check stopped"),
            }
            self.update_manual = false;
        }
    }
    pub fn poll(&mut self) -> Result<Action> {
        self.cleanup.poll();
        self.background_jobs();
        let mut redraw = self.presets_tick();
        redraw |= self.system_tick();
        redraw |= self.mods_tick();
        redraw |= self.poll_releases();
        if redraw {
            self.animate = true;
        }
        if self.take_play_request() && self.launch.is_none() {
            self.commit_edits(false)?;
            self.flush()?;
            return Ok(Action::Play);
        }
        if !self.external && self.pending.is_some_and(|due| Instant::now() >= due) {
            self.flush()?;
        }
        if let Some(action) = self.poll_launch()? {
            return Ok(action);
        }
        // Asked only after START: the check often finishes while that screen is still up.
        if self.stable_prompt && self.splash.is_none() && self.task.is_none() && self.launch.is_none() {
            self.stable_prompt = false;
            if let Some(u) = self.update.as_ref() {
                self.open_update_panel(u.version.clone());
            }
        }
        if self.task.as_ref().is_none_or(|t| !t.worker.is_finished()) {
            return Ok(Action::None);
        }
        let worker = self.task.take().unwrap().worker;
        let after = self.after.take();
        let job = worker
            .join()
            .map_err(|_| anyhow::anyhow!("Tool stopped"))
            .and_then(|r| r);
        let job = match job {
            Err(e) if after.is_some() => {
                self.optional_failed(e);
                return Ok(Action::None);
            }
            other => other?,
        };
        match job {
            Job::Native(note) => self.toast(note.into(), None),
            Job::Cleaned(bytes) => self.toast(
                format!(
                    "Freed {} from old v0.5 shader cache",
                    legacy_cache::readable(bytes)
                ),
                None,
            ),
            Job::Steam => {
                self.check_steam();
                self.first_steam = false;
                self.toast("Added to Steam · Start Steam again".into(), None)
            }
            Job::Report(p) => {
                self.toast(format!("Report saved · {}", p.display()), None);
                self.last_report = Some(p.clone());
                return Ok(Action::Reveal(p));
            }
            Job::Heap(r) => {
                self.toast(format!("NVIDIA shader heap · {:?}", r.state), None);
                self.heap = Some(r)
            }
            Job::Updated(r) => {
                if r.awaiting_exit {
                    return Ok(Action::Quit);
                }
                self.update = None;
                self.toast(
                    format!(
                        "Updated {} files · saves and lmb.toml kept · Restart the launcher",
                        r.files_updated
                    ),
                    None,
                )
            }
            Job::Cache(bytes) => self.toast(
                format!("Shader cache cleared · {}", legacy_cache::readable(bytes)),
                None,
            ),
            Job::OldCache(bytes) => {
                self.cfg.meta.old_cache_dir.clear();
                self.save_quietly("Old shader cache deleted");
                self.toast(
                    format!("Old shader cache deleted · {}", legacy_cache::readable(bytes)),
                    None,
                )
            }
            Job::Imported(r) => {
                self.refresh_saves();
                self.save_note = format!("Copied {} save files · {} kept", r.copied_files, r.skipped_existing);
                self.toast(self.save_note.clone(), None)
            }
            Job::Backup(dir) => {
                self.refresh_saves();
                self.toast(
                    match dir {
                        Some(d) => format!("Saves backed up · {}", d.display()),
                        None => "No saves to back up yet".into(),
                    },
                    None,
                )
            }
        }
        if let Some(id) = after {
            return self.activate(id, 1, None);
        }
        Ok(Action::None)
    }
    fn poll_launch(&mut self) -> Result<Option<Action>> {
        let root = self.root.clone();
        let Some(l) = &mut self.launch else {
            return Ok(None);
        };
        let now = Instant::now();
        if now >= l.next_read {
            l.next_read = now + Duration::from_millis(125);
            if let Some(p) = launch::read_prewarm_progress(&root).or_else(|| self.cfg.ui.native_renderer.then(|| launch::native_progress(&root)).flatten()) {
                let ready = p.phase == "window_ready";
                l.progress = Some(p);
                if ready && !l.hidden {
                    l.hidden = true;
                    return Ok(Some(Action::Hide));
                }
            }
        }
        let Some(code) = l.process.try_wait()? else {
            return Ok(None);
        };
        let l = self.launch.take().unwrap();
        self.finish_launch(code, l.started, l.canceled);
        Ok(Some(Action::Restore))
    }
    pub(crate) fn begin_launch(&mut self, process: Box<dyn GameProcess>) {
        self.launch_error = None;
        self.crash = None;
        self.goto(Page::Launching);
        self.launch = Some(Launch::new(process, unix_now()));
    }
    fn finish_launch(&mut self, code: i32, started: i64, canceled: bool) {
        self.reload_cfg();
        match launching::outcome(&self.root, code, started, canceled) {
            Outcome::Success => {
                self.goto(Page::Home);
                self.toast("Game closed · Settings reloaded".into(), None);
            }
            Outcome::Canceled => {
                self.goto(Page::Home);
                self.toast("Launch canceled".into(), None);
            }
            Outcome::Failed(reason) => {
                self.goto(Page::Home);
                self.launch_error = Some(reason);
            }
            Outcome::Crash(diag) => {
                self.crash = Some(diag);
                self.goto(Page::Crash);
            }
        }
    }
    fn optional_failed(&mut self, e: anyhow::Error) {
        self.first_steam = false;
        self.close_steam = false;
        self.toast(format!("Play now · Retry in Tools · {e:#}"), None);
    }
    pub fn closing(&mut self) {
        self.cleanup.cancel();
        self.after = None;
    }
    fn game_hint(exe: &Path) -> &Path {
        exe.parent()
            .filter(|dir| discover::resolve_executable(dir).as_deref() == Some(exe))
            .unwrap_or(exe)
    }
    pub fn choose(&mut self, target: PathBuf) -> Result<()> {
        let resolved = if target.is_file() {
            let parent = core::resolved_root(target.parent().context("Select the game folder")?)?;
            let name = target.file_name().context("Select the game folder")?;
            core::inside(&parent, Path::new(name))?
        } else {
            core::resolved_root(&target)?
        };
        let exe = discover::resolve_executable(&resolved)
            .context("No game found in that folder. Select the folder that holds the game.")?;
        let hint = Self::game_hint(&exe)
            .to_str()
            .context("Path encoding")?
            .to_owned();
        self.save_now("Game folder saved", |c| {
            c.meta.game_dir = hint;
            Ok(())
        })?;
        self.game = Some(exe);
        Ok(())
    }
    pub fn choose_cache_dir(&mut self, dir: PathBuf) -> Result<()> {
        let raw = dir.to_str().context("Path encoding")?.trim().to_owned();
        ensure!(
            !raw.contains(['"', '\'', '\r', '\n', '\0']),
            "Select a folder without quotes"
        );
        let path = Path::new(&raw);
        ensure!(path.is_absolute() && path.is_dir(), "Select an existing folder");
        self.save_now("Shader cache folder saved", |c| {
            c.meta.cache_dir = raw;
            Ok(())
        })
    }
    pub fn import_saves_from(&mut self, dir: PathBuf) -> Result<()> {
        ensure!(self.writable(), "Read only");
        let root = self.root.clone();
        let tid = saves::import_title_id(&self.title_id(), &dir)?;
        self.start("Importing saves", move |_| {
            Ok(Job::Imported(saves::import_saves(&saves::home::ready(&root)?, &tid, &dir, true)?))
        })
    }
    /// Moves setup to a step (1 to 4), from NEXT, Skip or the named steps at the top.
    fn setup_step(&mut self, n: u8) -> Result<()> {
        ensure!(n == 1 || self.game.is_some(), "Choose your game folder first");
        if n == 4 && self.selected().is_none() {
            self.preset(self.recommended())?
        }
        self.goto(Page::Setup(n));
        Ok(())
    }
    fn refresh_saves(&mut self) {
        let tid = self.title_id();
        self.save_sources = saves::discover_save_sources(&self.root, &tid, &[]).unwrap_or_default();
        self.backups = saves::list_backups(&saves::home::home(&self.root), &tid).unwrap_or_default();
    }
    pub(crate) fn cache_dir(&self) -> PathBuf {
        frontier::resolved_cache_dir(&self.root, &self.cfg, self.local_app_data.as_deref())
    }
    fn finish_setup(&mut self) -> Result<()> {
        if !self.cfg.meta.setup_done {
            self.save_now("Setup complete", |c| {
                c.meta.setup_done = true;
                Ok(())
            })?;
        }
        if !self.smoke {
            let exes = preflight::runtime_exe_paths(&self.root);
            if let Err(e) = preflight::ensure_gpu_preference(&exes) {
                self.log(&format!("GPU preference: {e:#}"));
            }
            if let Err(e) = preflight::ensure_game_bar_registration(&exes) {
                self.log(&format!("Game Bar registration: {e:#}"));
            }
        }
        Ok(())
    }
    pub(crate) fn crash_fixes(&self) -> Vec<Fix> {
        self.crash
            .as_ref()
            .map(|d| launching::fixes(d, self.nvidia()))
            .unwrap_or_default()
    }
    fn crash_fix(&mut self, fix: Fix) -> Result<Action> {
        let root = self.root.clone();
        match fix {
            Fix::Heap => return self.activate(HEAP, 1, None),
            Fix::Skip(hashes) => {
                let merged = preflight::apply_skip_pipelines(&root, &hashes)?;
                self.reload_cfg();
                self.toast(
                    format!("{} shader pipeline(s) skipped next launch", merged.len()),
                    None,
                );
            }
            Fix::V3 => {
                preflight::apply_force_v3(&root)?;
                self.reload_cfg();
                self.toast("Next launch uses the x86-64-v3 build".into(), None);
            }
            Fix::ClearCache => return self.activate(CACHE_CLEAR, 1, None),
            Fix::Restore => {
                let last = store::list_snapshots(&root)?
                    .into_iter()
                    .next()
                    .context("No saved settings to restore yet")?;
                let id = store::restore(&root, &last.id, false)?;
                self.reload_cfg();
                self.toast(format!("Restored settings from {}", last.display_time), id);
            }
            Fix::Report => return self.activate(REPORT, 1, None),
            Fix::Dismiss => {
                self.crash = None;
                self.goto(Page::Home);
            }
        }
        Ok(Action::None)
    }
    pub(crate) fn banners(&self) -> Vec<Banner> {
        let mut out = vec![];
        if self.external {
            out.push(Banner {
                text: "lmb.toml changed outside the launcher".into(),
                buttons: vec![(EXT_RELOAD, "Reload"), (EXT_KEEP, "Keep mine")],
                alert: true,
            });
        }
        if let Some(reason) = &self.launch_error {
            out.push(Banner {
                text: format!("Could not start the game · {reason}"),
                buttons: vec![(LOGS, "Open logs"), (LAUNCH_DISMISS, "Dismiss")],
                alert: true,
            });
        }
        if let Some(reason) = &self.banner {
            out.push(Banner {
                text: reason.clone(),
                buttons: vec![],
                alert: true,
            });
        }
        if let Some(q) = &self.quarantine {
            out.push(Banner {
                text: format!(
                    "{} old shader file(s) moved to {}",
                    q.dxil_count,
                    q.quarantined_to.display()
                ),
                buttons: vec![(QUAR_RESTORE, "Restore shaders")],
                alert: false,
            });
        }
        if let Some(text) = &self.update_notice {
            out.push(Banner {
                text: text.clone(),
                buttons: vec![(UPDATE_DISMISS, "Dismiss")],
                alert: false,
            });
        }
        if let Some(m) = &self.migration {
            if m.tree_tess_carryover && self.cfg.graphics.tree_tessellation_enabled {
                out.push(Banner {
                    text: "Tree tessellation is on".into(),
                    buttons: vec![(TREE_FIX, "Reset tree_tessellation_enabled to Off")],
                    alert: false,
                });
            }
            if m.migrated {
                out.push(Banner {
                    text: format!(
                        "Settings moved to lmb.toml · {} kept",
                        m.migrated_keys.len()
                    ),
                    buttons: vec![(MIG_DISMISS, "Dismiss")],
                    alert: false,
                });
            }
        }
        if let Some(u) = self.update.as_ref().filter(|_| UPSTREAM_UPDATES || self.has_feed()) {
            let kind = if update_feed::is_test_build(&u.version) { "TEST build" } else { "Update" };
            out.push(Banner {
                text: format!("{kind} {} available", u.tag),
                buttons: vec![if u.asset_url.is_some() {
                    (UPDATE_APPLY, "Update")
                } else {
                    (UPDATE_OPEN, "Download release")
                }],
                alert: false,
            });
        }
        out
    }
    fn activate(&mut self, id: u32, dir: i32, fraction: Option<f32>) -> Result<Action> {
        use Page::*;
        let root = self.root.clone();
        if self.native_confirm != Some(id) {
            self.native_confirm = None;
        }
        if id != CONFIRM_CLEAN {
            self.cleanup.disarm();
        }
        if !(ROW..TITLE).contains(&id) && !self.external {
            self.flush()?;
        }
        if self.launch.is_some() && id != CANCEL {
            return Ok(Action::None);
        }
        let keep_menu = matches!(id, VERSION_BTN | PLAY_CARET | SEARCH) || id == VMENU + 2;
        if !keep_menu {
            self.menu = None;
            self.search = None;
        }
        match id {
            10000..=19999 => return self.presets_click(id, dir, fraction),
            20000..=29999 => return self.system_click(id, dir, fraction),
            30000..=39999 => return self.mods_click(id, dir, fraction),
            NAV..=24 => self.goto(PAGES[(id - NAV) as usize]),
            SUB_NAV..=33 => {
                let i = (id - SUB_NAV) as usize;
                match self.page.tab() {
                    Some(1) => self.goto(SETTINGS_PAGES[i.min(SETTINGS_PAGES.len() - 1)]),
                    _ => {
                        self.sub = i;
                        self.scroll = 0.;
                    }
                }
            }
            VERSION_BTN | PLAY_CARET | SEARCH => {
                if self.menu == Some(id) {
                    self.menu = None;
                    self.search = None;
                } else {
                    self.menu = Some(id);
                    self.search = (id == SEARCH).then(String::new);
                    self.springs.retain(|k, _| (*k >> 24) != 0x46);
                }
            }
            VMENU => {
                self.menu = None;
                return self.activate(UPDATE_CHECK, 1, None);
            }
            id if id == VMENU + 1 => self.goto(Changelog),
            id if id == VMENU + 2 => self.start_releases(),
            PMENU => {
                self.menu = None;
                return self.activate(PLAY, 1, None);
            }
            id if id == PMENU + 1 => {
                ensure!(!self.busy(), "Wait for the current operation");
                return self.preload_then_play();
            }
            DOWNGRADE..FOUND => self.downgrade((id - DOWNGRADE) as usize)?,
            FOUND..THEME_CUSTOM => self.jump_to_found((id - FOUND) as usize),
            THEME_CUSTOM | THEME_IMPORT | THEME_FOLDER => return self.theme_action(id),
            THEME_CARD..1800 => self.pick_theme((id - THEME_CARD) as usize)?,
            changelog::CHANGELOG => self.goto(Changelog),
            MUSIC_START | MUSIC_LOAD if self.page == Page::Audio && self.writable() && self.launch.is_none() => {
                return Ok(Action::PickMusic(id == MUSIC_START));
            }
            hotkeys::HK_IMPORT => return Ok(Action::ImportKeys),
            hotkeys::HK_EXPORT => return Ok(Action::ExportKeys),
            hotkeys::HK_GROUP..1400 => self.hk_activate(id)?,
            GAME if !self.writable() => bail!("Read only"),
            GAME => self.goto(Setup(1)),
            DEVELOPER => return Ok(Action::DeveloperMode),
            CLEAN | CONFIRM_CLEAN => self.clean_old(id == CONFIRM_CLEAN)?,
            BROWSE => return Ok(Action::Pick),
            TITLE..RESTORE => {
                let dir = self
                    .titles
                    .get((id - TITLE) as usize)
                    .context("Game not found")?
                    .clone();
                self.choose(dir)?;
            }
            NEXT => match self.page {
                Setup(n) if n < 4 => self.setup_step(n + 1)?,
                _ => {}
            },
            SETUP_SKIP if self.page == Setup(2) => self.setup_step(3)?,
            SETUP_TAB..ROW if matches!(self.page, Setup(_)) => self.setup_step((id - SETUP_TAB) as u8 + 1)?,
            BACK if self.page == Setup(1) && !self.cfg.meta.setup_done => return Ok(Action::Quit),
            BACK => self.goto(match self.page {
                Setup(n) if n > 1 => Setup(n - 1),
                Shader | Snapshots | Performance => Tools,
                Controls => Hotkeys,
                _ => Home,
            }),
            PLAY | DONE => {
                ensure!(!self.busy(), "Wait for the current operation");
                if self.page == Setup(4) {
                    self.finish_setup()?;
                }
                if self.page == Setup(4) && self.first_steam {
                    if let Err(e) = self.tool() {
                        self.optional_failed(e)
                    } else {
                        self.after = Some(id);
                    }
                } else if id == DONE {
                    self.goto(Home)
                } else if self.game.is_none() && self.writable() {
                    self.goto(Setup(1))
                } else if let Some(reason) = &self.banner {
                    bail!("{reason}");
                } else {
                    self.commit_edits(false)?;
                    self.flush()?;
                    return Ok(Action::Play);
                }
            }
            CANCEL => {
                if let Some(l) = &mut self.launch {
                    l.canceled = true;
                    if let Err(e) = l.process.kill() {
                        self.log(&format!("Cancel: {e:#}"));
                    }
                    self.toast("Stopping the game…".into(), None);
                }
            }
            id if (PRESET..PRESET + PRESETS.len() as u32).contains(&id) => self.preset((id - PRESET) as usize)?,
            INSTALL_NATIVE..=CLEAR_NATIVE => {
                ensure!(self.writable() && !self.busy() && self.hw.is_rtx(), "Native renderer unavailable");
                if id >= REMOVE_NATIVE && self.native_confirm.take() != Some(id) {
                    self.native_confirm = Some(id);
                    return Ok(Action::None);
                }
                match id {
                    INSTALL_NATIVE => self.start("Downloading native renderer", move |_| {
                        updater::native::install(&root)?;
                        Ok(Job::Native("Native renderer installed. Turn it on in Expert."))
                    })?,
                    PREP_NATIVE => {
                        let hw = self.hw.clone();
                        self.start("Preparing native shaders", move |_| {
                            launch::prepare_native(&root, &hw)?;
                            Ok(Job::Native("Shader preparation finished"))
                        })?;
                    }
                    _ => {
                        if id == REMOVE_NATIVE && self.cfg.ui.native_renderer {
                            self.save_now("Classic renderer", |c| { c.ui.native_renderer = false; Ok(()) })?;
                        }
                        self.start("Removing native files", move |_| {
                            updater::native::remove(&root, id == CLEAR_NATIVE)?;
                            Ok(Job::Native(if id == CLEAR_NATIVE { "Converted files removed" } else { "Renderer removed. Converted files kept." }))
                        })?;
                    }
                }
            }
            WARP_FG_OFF => self.save_now("Frame generation off", |c| {
                frontier::apply_guardrail_fix(c, &frontier::GuardrailFixAction::DisableFg);
                Ok(())
            })?,
            WARP_BYPASS => self.save_now("Frame Warp bypass on", |c| {
                frontier::apply_guardrail_fix(
                    c,
                    &frontier::GuardrailFixAction::EnableFrameWarpWithFg,
                );
                Ok(())
            })?,
            EXT_RELOAD => {
                self.reload_cfg();
                self.toast("Reloaded lmb.toml".into(), None);
            }
            EXT_KEEP => {
                self.external = false;
                self.pending = None;
                self.stamp = file_stamp(&root);
                self.note = "Kept launcher settings".into();
                self.commit()?;
            }
            MIG_DISMISS => {
                if let Some(m) = &mut self.migration {
                    m.migrated = false;
                }
            }
            TREE_FIX => self.save_now("Tree tessellation off", |c| {
                c.graphics.tree_tessellation_enabled = false;
                Ok(())
            })?,
            QUAR_RESTORE => {
                let notice = self.quarantine.clone().context("Nothing to restore")?;
                migrate::restore_quarantined_shader_replace(&root, &notice.quarantined_to)?;
                self.quarantine = None;
                self.toast("Shader files restored".into(), None);
            }
            LAUNCH_DISMISS => self.launch_error = None,
            UPDATE_DISMISS => self.acknowledge_update()?,
            OLD_CACHE => {
                ensure!(self.writable(), "Read only");
                let old = self.old_cache().context("No old shader cache found")?;
                self.start("Deleting old shader cache", move |_| {
                    launch::ensure_idle(&root)?;
                    Ok(Job::OldCache(frontier::remove_old_cache(&old)?))
                })?;
            }
            UPDATE_OPEN => {
                let tag = self.update.as_ref().map(|u| u.tag.clone()).unwrap_or_default();
                return Ok(Action::Draft(if tag.is_empty() {
                    RELEASES.into()
                } else {
                    format!("{RELEASES}/tag/{tag}")
                }));
            }
            UPDATE_APPLY => self.start_update_apply()?,
            UPDATE_CHECK => {
                ensure!(self.has_feed(), "Set update_feed in lmb.toml [ui] first");
                self.update_manual = true;
                self.start_update_check();
            }
            TEST_BUILDS => {
                let on = !self.cfg.ui.test_builds;
                self.save_now(if on { "TEST builds on" } else { "TEST builds off" }, |c| {
                    c.ui.test_builds = on;
                    Ok(())
                })?;
                if !on && self.update.as_ref().is_some_and(|u| update_feed::is_test_build(&u.version)) {
                    self.update = None;
                }
                if self.has_feed() {
                    self.start_update_check();
                }
            }
            GUARD..CRASH => {
                let (g, f) = (((id - GUARD) / 4) as usize, ((id - GUARD) % 4) as usize);
                let fix = self
                    .guardrails
                    .get(g)
                    .and_then(|r| r.fixes.get(f))
                    .context("Fix unavailable")?
                    .clone();
                self.save_now(&fix.label, |c| {
                    frontier::apply_guardrail_fix(c, &fix.action);
                    Ok(())
                })?;
            }
            CRASH..SAVE_SOURCE => {
                let fix = self
                    .crash_fixes()
                    .get((id - CRASH) as usize)
                    .context("Action unavailable")?
                    .clone();
                return self.crash_fix(fix);
            }
            SHADERS => self.goto(Shader),
            HISTORY => {
                self.snapshots = store::list_snapshots(&root)?;
                self.goto(Snapshots)
            }
            OVERLAY_PAGE => self.goto(Overlay),
            performance::PERF_PAGE => {
                self.perf_load();
                self.goto(Performance)
            }
            performance::PERF_REFRESH => self.perf_load(),
            performance::PERF_SAVE => return Ok(Action::Open(self.perf_save()?)),
            CACHE_PICK if self.writable() => return Ok(Action::PickCache),
            CACHE_RESET if self.writable() => self.save_now("Shader cache reset to default", |c| {
                c.meta.cache_dir.clear();
                Ok(())
            })?,
            CACHE_OPEN => {
                let dir = self.cache_dir();
                fs::create_dir_all(&dir)
                    .with_context(|| format!("Cannot open {}", dir.display()))?;
                return Ok(Action::Open(dir));
            }
            CACHE_CLEAR => {
                ensure!(self.writable(), "Read only");
                let dir = self.cache_dir();
                self.start("Clearing shader cache", move |_| {
                    launch::ensure_idle(&root)?;
                    Ok(Job::Cache(frontier::clear_cache(&dir)?))
                })?;
            }
            SAVE_BACKUP => {
                ensure!(self.writable(), "Read only");
                let tid = self.title_id();
                self.start("Backing up saves", move |_| {
                    Ok(Job::Backup(saves::backup_saves(&saves::home::ready(&root)?, &tid)?))
                })?;
            }
            SAVE_FOLDER => {
                let dir = saves::home::ready(&root)?.join("data").join(self.title_id()).join("saves");
                fs::create_dir_all(&dir)?;
                return Ok(Action::Open(dir));
            }
            SAVE_PICK if self.writable() => return Ok(Action::PickSave),
            SAVE_SOURCE..BACKUP => {
                let source = self
                    .save_sources
                    .get((id - SAVE_SOURCE) as usize)
                    .context("Save folder not found")?
                    .path
                    .clone();
                self.import_saves_from(source)?;
            }
            BACKUP..900 => {
                ensure!(self.writable(), "Read only");
                let dir = self
                    .backups
                    .get((id - BACKUP) as usize)
                    .context("Backup not found")?
                    .clone();
                let tid = self.title_id();
                self.start("Restoring saves", move |_| {
                    Ok(Job::Imported(saves::restore_backup(&saves::home::ready(&root)?, &tid, &dir)?))
                })?;
            }
            LOGS => {
                let dir = core::inside(&root, Path::new("logs"))?;
                fs::create_dir_all(&dir)?;
                return Ok(Action::Open(dir));
            }
            LMB_FILE | OVERRIDES => {
                let path = core::inside(&root, Path::new("lmb.toml"))?;
                if !path.try_exists()? {
                    self.save_now("Created lmb.toml", |_| Ok(()))?;
                    if !path.try_exists()? {
                        store::save_lmb(&root, &self.cfg, "Created lmb.toml")?;
                        self.stamp = file_stamp(&root);
                    }
                }
                ensure!(
                    fs::symlink_metadata(&path)?.file_type().is_file(),
                    "Cannot open lmb.toml"
                );
                return Ok(Action::Open(path));
            }
            REPORT_REVEAL => {
                return Ok(Action::Reveal(
                    self.last_report.clone().context("Create a report first")?,
                ));
            }
            MORE => self.offset += PAGE_SIZE,
            PREV => self.offset = self.offset.saturating_sub(PAGE_SIZE),
            UNDO | RESTORE..GUARD => {
                ensure!(self.writable(), "Read only");
                let name = if id == UNDO {
                    self.undo.clone()
                } else {
                    self.snapshots
                        .get(self.offset + (id - RESTORE) as usize)
                        .map(|s| s.id.clone())
                }
                .context("Snapshot not found")?;
                let restored = store::restore(&root, &name, id == UNDO)?;
                self.reload_cfg();
                if id != UNDO {
                    self.snapshots = store::list_snapshots(&root)?;
                }
                self.toast("Settings restored".into(), restored)
            }
            ROW..TITLE => self.row_activate((id - ROW) as usize, dir, fraction)?,
            STEAM if self.page == Setup(4) => self.first_steam = !self.first_steam,
            CONSENT => self.close_steam = !self.close_steam,
            STEAM => self.tool()?,
            ACCOUNT => {
                if !self.steam.is_empty() {
                    self.account = (self.account + 1) % self.steam.len();
                    self.check_steam();
                }
            }
            INCLUDE_SAVE => self.include_save = !self.include_save,
            INTRO => {
                let play = !self.intro_plays();
                self.save_now(if play { "The intro plays" } else { "Intro skipped" }, |c| {
                    if play {
                        c.graphics.movies = "all".into();
                        c.overrides.remove("LARP_SKIP_INTRO");
                    } else {
                        c.graphics.movies = "intro".into();
                    }
                    Ok(())
                })?;
            }
            PRESENCE => {
                let next = match self.presence_mode().as_str() {
                    "full" => "game",
                    "game" => "off",
                    _ => "full",
                };
                self.set_presence_mode(next)?;
            }
            PRESENCE_STOP..=93 => self.set_presence_mode(PRESENCE_MODES[(id - PRESENCE_STOP) as usize])?,
            #[cfg(windows)]
            DESKTOP => {
                ensure!(self.writable(), "Read only");
                ensure!(
                    !self.smoke,
                    "Desktop shortcuts unavailable during smoke tests"
                );
                desktop::create(&root, &desktop::folder()?)?;
                self.toast("Desktop shortcut created".into(), None);
            }
            REPORT => {
                let include_save = std::mem::take(&mut self.include_save);
                let version = self.version.clone();
                let libraries = self.libraries.clone();
                self.start("Creating report", move |_| {
                    let canaries = report::runtime_canaries(&root, &libraries);
                    Ok(Job::Report(report::build(report::ReportPlan {
                        root: &root,
                        include_save,
                        version: &version,
                        canaries: &canaries.iter().map(String::as_str).collect::<Vec<_>>(),
                    })?))
                })?;
            }
            #[cfg(windows)]
            HEAP => {
                ensure!(self.writable(), "Read only");
                let mut r = self.heap.clone().context("No NVIDIA profile")?;
                self.start("Updating NVIDIA profile", move |_| {
                    let retry = r.state != nv_heap::State::Offer;
                    r.fix_once(&root, &nv_heap::profile_dir()?, retry)?;
                    Ok(Job::Heap(r))
                })?
            }
            #[cfg(not(windows))]
            HEAP => bail!("NVIDIA profile tools need Windows"),
            _ => {}
        }
        Ok(Action::None)
    }
    fn tool(&mut self) -> Result<()> {
        ensure!(self.writable(), "Read only");
        let (steam, account) = self
            .steam
            .get(self.account)
            .context("No Steam account found. Sign into Steam once and restart the launcher.")?
            .clone();
        let exe = core::current_launcher_exe(&self.root);
        let art = core::art::search_dirs(
            &self.root,
            self.game.as_ref().and_then(|g| g.parent()),
            Some(&self.art),
        );
        let smoke = self.smoke;
        let consent = std::mem::take(&mut self.close_steam);
        self.start("Adding Steam shortcut", move |_| {
            ensure!(exe.is_file(), "Cannot locate launcher executable");
            let plan = steam::Install {
                steam: &steam,
                account,
                exe: &exe,
                art: &art,
                proton: false,
            };
            if smoke {
                steam::smoke_install(plan)?;
            } else {
                steam::apply_with_consent(plan, consent)?;
            }
            Ok(Job::Steam)
        })
    }
    pub fn publish(&mut self, h: &HitMap, mask: u32) {
        self.displayed = self.packet.stamp();
        self.hits.copy_display(h);
        self.mask = mask;
    }
    pub fn soft_publish(&mut self) {
        self.displayed = self.packet.stamp();
        self.hits.copy_display(self.packet.hits());
        self.mask = self.packet.slot_mask();
    }
    pub fn busy(&self) -> bool {
        self.task.is_some() || self.system.running() || self.mods.running()
    }
    pub fn polling(&self) -> bool {
        self.busy()
            || self.probe.is_some()
            || self.pending.is_some()
            || self.health_job.is_some()
            || self.update_job.is_some()
            || self.stable_prompt
            || self.launch.is_some()
            || self.cleanup.pending()
            || self.cleanup.armed()
            || self.releases_job.is_some()
            || self.presets.busy().is_some()
    }
    pub fn clear_pointer(&mut self, leave: bool) {
        self.slider_drag = None;
        if leave {
            self.pointer = None;
            if self.hover == Some(self.focus) {
                self.focus = 0;
            }
            self.hover = None
        } else {
            self.down = None
        }
    }
    pub fn prepare_close(&mut self) {
        if let Err(e) = self.commit_edits(false).and_then(|_| self.flush()) {
            self.log(&format!("Close: unsaved changes dropped: {e:#}"));
        }
        self.closing();
    }
    pub fn preflight(&mut self) -> Result<()> {
        self.commit_edits(false)?;
        self.flush()?;
        ensure!(self.launch.is_none(), "The game is already starting");
        if let Some(reason) = &self.banner {
            bail!("{reason}")
        }
        if let Err(e) = launch::preflight(&self.root, &self.hw) {
            let reason = format!("{e:#}");
            if reason.contains("Select target executable") {
                self.game = None;
                self.goto(Page::Setup(1));
            } else if reason.contains("conflict") {
                self.goto(Page::Upscaling);
            } else if reason.contains("Refresh") || reason.contains("display rate") {
                self.goto(Page::Display)
            }
            return Err(e);
        }
        let native_log = self.root.join("logs/native-start.log");
        if native_log.is_file() && self.cfg.ui.native_renderer {
            fs::remove_file(native_log).context("Cannot reset native progress")?;
        }
        let progress = self.root.join("logs/prewarm-progress.json");
        if progress.is_file() {
            fs::remove_file(&progress).context("Cannot reset launch progress")?;
        }
        Ok(())
    }
    pub(crate) fn wheel(&mut self, notches: f32) {
        if self.page.list() || self.page == Page::Changelog {
            self.scroll = (self.scroll - notches * 132.).clamp(0., self.scroll_max);
        } else if self.page == Page::Snapshots {
            if notches < 0. && self.offset + PAGE_SIZE < self.snapshots.len() {
                self.offset += PAGE_SIZE;
            } else if notches > 0. {
                self.offset = self.offset.saturating_sub(PAGE_SIZE);
            }
        }
    }
    fn native_buttons(&self) -> Vec<(u32, &'static str)> {
        let mut buttons = vec![];
        if !self.hw.is_rtx() { return buttons; }
        let installed = updater::native::installed(&self.root);
        if updater::native::manifest().is_some() {
            buttons.push((INSTALL_NATIVE, if installed { "Update" } else { "Install" }));
        }
        if installed {
            if updater::native::manifest().is_some_and(|m| updater::native::current(&self.root, &m)) {
                buttons.push((PREP_NATIVE, "Prepare shaders now"));
            }
            buttons.push((REMOVE_NATIVE, if self.native_confirm == Some(REMOVE_NATIVE) { "Confirm removal" } else { "Remove" }));
        }
        if self.root.join("data/native/render.pack").is_file() {
            buttons.push((CLEAR_NATIVE, if self.native_confirm == Some(CLEAR_NATIVE) { "Confirm deletion" } else { "Delete converted files" }));
        }
        buttons
    }
    fn list_step(&mut self, key: u32) -> bool {
        if !self.page.list() {
            return false;
        }
        let mut ids: Vec<u32> = self
            .items()
            .iter()
            .filter_map(|item| match item {
                Item::Row(i) => Some(ROW + *i as u32),
                Item::Warp => Some(WARP_FG_OFF),
                Item::Head(_) | Item::Themes => None,
            })
            .collect();
        if let Some(i) = ROWS.iter().position(|row| row.key == "native_renderer")
            && let Some(n) = ids.iter().position(|id| *id == ROW + i as u32) {
            ids.splice(n+1..n+1, self.native_buttons().into_iter().map(|b| b.0));
        }
        if self.page == Page::Audio {
            ids.splice(0..0, [MUSIC_START, MUSIC_LOAD]);
        }
        let Some(at) = ids
            .iter()
            .position(|id| *id == self.focus || (self.focus == WARP_BYPASS && *id == WARP_FG_OFF))
        else {
            return false;
        };
        let next = if key == 38 {
            at.checked_sub(1)
        } else {
            Some(at + 1).filter(|n| *n < ids.len())
        };
        match next {
            Some(n) => {
                self.focus = ids[n];
                self.reveal = true;
                true
            }
            None => false,
        }
    }
    pub fn input(&mut self, input: Input) -> Result<Action> {
        if self.splash.is_some() {
            return Ok(self.splash_input(input));
        }
        if self.update_panel.is_some() {
            return self.update_panel_input(input);
        }
        if let Input::Wheel(notches) = input {
            self.wheel(notches);
            return Ok(Action::None);
        }
        if let Input::Move(x, y) | Input::Down(x, y) | Input::Up(x, y) = input {
            let prev = self.pointer.replace((x, y));
            if matches!(input, Input::Move(..))
                && (prev == Some((x, y)) || (prev.is_none() && self.mode != InputMode::Pointer))
            {
                return Ok(Action::None);
            }
        }
        let mode = match input {
            Input::Move(..) | Input::Down(..) | Input::Up(..) => InputMode::Pointer,
            Input::Pad(_) => InputMode::Gamepad,
            _ => InputMode::Keyboard,
        };
        if mode != self.mode {
            self.reset_focus();
            self.hover = None;
            self.mode = mode;
        }
        if let Some((id, left, width)) = self.slider_drag {
            if let Input::Move(x, _) | Input::Up(x, _) = input {
                if matches!(input, Input::Up(..)) {
                    self.slider_drag = None;
                }
                return self.activate(id, 1, Some(((x - left) / width).clamp(0., 1.)));
            }
            self.slider_drag = None;
        }
        let hit = |x, y| self.hits.test(x, y, self.displayed, self.mask);
        if let Input::Down(x, y) | Input::Up(x, y) = input {
            self.hover = hit(x, y).map(|h| h.node);
        }
        let typing_id = self.typing.as_ref().map(|(i, _)| ROW + *i as u32);
        let key = match input {
            Input::Wheel(_) => return Ok(Action::None),
            Input::Move(x, y) => {
                self.hover = hit(x, y).map(|h| h.node);
                if let Some(h) = hit(x, y) {
                    self.focus = h.node;
                }
                return Ok(Action::None);
            }
            Input::Down(x, y) => {
                if let Some(h) = hit(x, y).filter(|h| h.part == Part::SliderTrack) {
                    self.down = None;
                    self.focus = h.node;
                    self.slider_drag = Some((h.node, h.rect.x, h.rect.w));
                    return self.activate(h.node, 1, Some(((x - h.rect.x) / h.rect.w).clamp(0., 1.)));
                }
                self.down = hit(x, y).map(|h| (h.node, h.part));
                return Ok(Action::None);
            }
            Input::Up(x, y) => {
                let h = hit(x, y);
                let pressed = h.filter(|h| Some((h.node, h.part)) == self.down.take());
                if typing_id.is_some() && pressed.is_none_or(|h| Some(h.node) != typing_id) {
                    self.commit_edits(false)?;
                }
                let Some(h) = pressed else {
                    return Ok(Action::None);
                };
                self.focus = h.node;
                if h.part == Part::Label {
                    return Ok(Action::None);
                }
                if Some(h.node) == typing_id {
                    if h.part == Part::Value {
                        return Ok(Action::None);
                    }
                    return self.input(Input::Key(if h.part == Part::StepLeft { 37 } else { 39 }));
                }
                return self.activate(
                    h.node,
                    if h.part == Part::StepLeft { -1 } else { 1 },
                    (h.part == Part::SliderTrack)
                        .then(|| ((x - h.rect.x) / h.rect.w).clamp(0., 1.)),
                );
            }
            Input::Search => return Ok(Action::None),
            Input::Char(c) => {
                if self.presets_char(c) {
                    return Ok(Action::None);
                }
                if let Some(s) = &mut self.search {
                    if !c.is_control() && s.chars().count() < 40 {
                        s.push(c);
                    }
                    return Ok(Action::None);
                }
                if let Some((i, s)) = &mut self.typing {
                    let digits = matches!(ROWS[*i].kind, Kind::FrameRate);
                    if digits {
                        if c.is_ascii_digit() && s.len() < 4 {
                            s.push(c)
                        }
                    } else if (c.is_ascii_alphanumeric() || matches!(c, ',' | ' '))
                        && s.len() < 256
                    {
                        s.push(c);
                    }
                }
                return Ok(Action::None);
            }
            Input::Pad(b) => match b {
                1 => 38,
                2 => 40,
                4 => 37,
                8 => 39,
                4096 => 13,
                8192 if self.page == Page::Home
                    || (self.page == Page::Setup(1) && !self.cfg.meta.setup_done) =>
                {
                    self.toast("Press Esc to quit".into(), None);
                    return Ok(Action::None);
                }
                8192 => 27,
                256 | 512 => {
                    if self.launch.is_none()
                        && let Some(i) = self.page.tab()
                    {
                        if !self.external {
                            self.flush()?;
                        }
                        self.goto(PAGES[(i + if b == 256 { PAGES.len() - 1 } else { 1 }) % PAGES.len()]);
                    }
                    return Ok(Action::None);
                }
                _ => 0,
            },
            Input::Key(k) => k,
            Input::Bind(name) => {
                self.hover = None;
                self.hk_bind(name)?;
                return Ok(Action::None);
            }
        };
        if self.presets_key(key)? {
            return Ok(Action::None);
        }
        if let Some(s) = &mut self.search {
            match key {
                8 => {
                    s.pop();
                }
                27 => {
                    self.search = None;
                    self.menu = None;
                }
                13 => self.jump_to_found(0),
                _ => {}
            }
            return Ok(Action::None);
        }
        if key == 27 && self.menu.is_some() {
            self.menu = None;
            return Ok(Action::None);
        }
        if let Some((i, s)) = &mut self.typing {
            match key {
                8 => {
                    s.pop();
                }
                27 => self.typing = None,
                37 | 39 if matches!(ROWS[*i].kind, Kind::FrameRate) => {
                    let start = s
                        .parse::<i32>()
                        .ok()
                        .filter(|n| *n > 0)
                        .unwrap_or(self.cfg.display.frame_rate.max(60) as i32);
                    *s = (start + if key == 37 { -5 } else { 5 })
                        .clamp(1, 1000)
                        .to_string()
                }
                13 => self.commit_edits(true)?,
                _ => {}
            }
            return Ok(Action::None);
        }
        self.hover = None;
        if key == 27
            && self.page == Page::Hotkeys
            && (self.hk.selected.is_some() || self.hk.info.is_some())
        {
            self.hk.selected = None;
            self.hk.info = None;
            return Ok(Action::None);
        }
        if key == 27 {
            return match self.page {
                Page::Home => Ok(Action::Quit),
                Page::Launching => Ok(Action::None),
                Page::Crash => self.crash_fix(Fix::Dismiss),
                _ => self.activate(BACK, 1, None),
            };
        }
        let mut ids: Vec<_> = self
            .hits
            .iter()
            .filter(|h| h.slot & self.mask != 0)
            .map(|h| h.node)
            .collect();
        ids.dedup();
        if ids.is_empty() {
            return Ok(Action::None);
        }
        let i = ids.iter().position(|v| *v == self.focus);
        if i.is_some()
            && (key == 13 || matches!(key, 37 | 39) && (ROW..TITLE).contains(&self.focus))
        {
            return self.activate(self.focus, if key == 37 { -1 } else { 1 }, None);
        }
        if matches!(key, 38 | 40) && self.list_step(key) {
            return Ok(Action::None);
        }
        if matches!(key, 9 | 37..=40) {
            let step = if matches!(key, 37 | 38) {
                ids.len() - 1
            } else {
                1
            };
            self.focus = ids[i.map_or(0, |i| (i + step) % ids.len())];
            self.reveal = true;
        }
        Ok(Action::None)
    }
}

impl AppState {
    pub fn software(&self) -> Image {
        larp_ui::raster::render(
            &self.packet,
            &self.backdrop,
            self.text.as_ref().unwrap().atlas().pixels(),
            larp_ui::text::ATLAS_SIZE,
            Default::default(),
        )
    }
}

/// The Tools tile's words for a Discord presence mode.
pub(crate) fn presence_label(mode: &str) -> &'static str {
    match mode {
        "game" => "Shows the game only",
        "off" => "Hidden from Discord",
        _ => "Shows what you're doing",
    }
}

fn slider_value(min: i32, max: i32, step: i32, current: &str, dir: i32, fraction: Option<f32>) -> i32 {
    match fraction {
        Some(f) => min + ((max - min) as f32 * f.clamp(0., 1.) / step as f32).round() as i32 * step,
        None => current.parse::<i32>().unwrap_or(min).saturating_add(dir * step),
    }.clamp(min, max)
}

#[test]
fn sliders_reach_every_tick_and_stop_at_both_ends() {
    let mut cfg = LmbConfig::default();
    for row in ROWS {
        let Kind::Slider { min, max, step, .. } = row.kind else { continue };
        for tick in (min..=max).step_by(step as usize) {
            let frac = (tick - min) as f32 / (max - min) as f32;
            let value = slider_value(min, max, step, "", 1, Some(frac));
            (row.set)(&mut cfg, &value.to_string());
            let saved = (row.get)(&cfg);
            assert_eq!(saved, tick.to_string(), "{}", row.key);
            for dir in [-1, 1] {
                assert_eq!(slider_value(min, max, step, &saved, dir, None), (tick + dir * step).clamp(min, max));
            }
        }
        assert_eq!(slider_value(min, max, step, "", 1, Some(1.5)), max);
        assert_eq!(slider_value(min, max, step, "", 1, Some(-0.5)), min);
    }
}
