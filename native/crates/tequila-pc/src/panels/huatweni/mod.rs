//! The panels of Huatweni's Launcher: the performance counter (F9), the settings window (F10), messages, achievements and the bar while shaders are
//! made. They are the very ones of its other way to run the game ([`larp_ingame_ui`]); here they are painted to pixels ([`larp_ui::layer`]) and lie
//! over the picture as every panel does.
mod keys;
mod kept;
mod rows;

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use larp_ingame_ui::achievements::{AchievementNotice, AchievementSettingsView, AchievementsSnapshot};
use larp_ingame_ui::input::{Key, PadButton, PadFamily};
use larp_ingame_ui::line::Line;
use larp_ingame_ui::settings::value;
use larp_ingame_ui::{
    DisplayInfo, Extras, FgHealth, FrameSample, GamePauseState, HostError, HudMode, InputEvent, InputKind, OverlayHost, OverlayShell, PerfStatus, PrewarmLook,
    PrewarmReport, SettingId, Settings, SheetState, ToastKind, VRAM_PARTS, When, keys as own_keys,
};
use larp_ui::layer::Layers;
use larp_ui::primitives::{FramePacket, OutputSpec, Stamp};
use larp_ui::text::{ATLAS_SIZE, TextSystem};
use tequila_input::{mnk, pad};
use tequila_overlay::Now;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Gdi::{DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplaySettingsW};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_SHIFT};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::figures::Figures;
use super::load::Load;
use super::{Event, Pane, lock, tell};
use crate::{achievements, render, screenshot, settings};
use kept::Kept;

/// A mouse button over the window, or the wheel. The place is in parts of the window's width and height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Mouse {
    Button { at: [f32; 2], down: bool },
    Wheel(i8),
}

/// Where the mouse went last, until the panels' thread has seen it. (It moves a thousand times a second.)
static MOVED: Mutex<Option<[f32; 2]>> = Mutex::new(None);
/// The notices of achievements that wait to be seen.
static ACHIEVED: Mutex<VecDeque<AchievementNotice>> = Mutex::new(VecDeque::new());

/// The keys the launcher chose for the window, the counter and a screenshot.
pub(super) fn begin() {
    let of = |name: &str| std::env::var(name).ok();
    let [menu, counter, shot] = [of("LARP_MENU_KEY"), of("LARP_PANEL_KEY"), of("LARP_SHOT_KEY")];
    own_keys::set(own_keys::resolve([menu.as_deref(), counter.as_deref(), shot.as_deref()]));
}

/// An achievement was reached, or is a good step further.
pub(crate) fn achieved(notice: AchievementNotice) {
    lock(&ACHIEVED).push_back(notice);
    tell(Event::Changed);
}

/// How achievements are told now, as the player chose it in the window or in the launcher.
pub(crate) fn achievements_told() -> AchievementSettingsView {
    lock(&TOLD).get_or_insert_with(|| Kept::read().achievements).to_owned()
}
static TOLD: Mutex<Option<AchievementSettingsView>> = Mutex::new(None);

/// A message for the game's window. True: it was for these panels.
pub(super) fn message(message: u32, wparam: usize, lparam: isize) -> bool {
    const STILL_DOWN: isize = 1 << 30;
    const RETURN: usize = 0x0d;
    const F4: usize = 0x73;
    const F7: usize = 0x76;
    const COUNTER: u8 = own_keys::STOCK[1];
    const WINDOW: u8 = own_keys::STOCK[0];
    const SHOT: u8 = own_keys::STOCK[2];
    let again = lparam & STILL_DOWN != 0;
    let key = super::which(wparam, lparam);
    let what = own_keys::stock(key, own_keys::chosen());
    // (While the window waits for a key, any may be it.)
    let listens = mnk::capturing_rebind();
    match message {
        // With Alt these are Windows' and the game window's own.
        WM_SYSKEYDOWN | WM_SYSKEYUP if matches!(wparam, F4 | RETURN) => false,
        WM_KEYDOWN | WM_SYSKEYDOWN if !listens && what == Some(SHOT) => {
            if !again {
                screenshot::take();
            }
            true
        }
        WM_KEYDOWN if !listens && wparam == F7 && super::open() => {
            if !again {
                settings::change_first_person();
            }
            true
        }
        WM_KEYDOWN | WM_SYSKEYDOWN if super::open() || matches!(what, Some(WINDOW | COUNTER)) => {
            if !again {
                tell(Event::Key { vk: key, down: true });
            }
            true
        }
        WM_KEYUP | WM_SYSKEYUP if super::open() || matches!(what, Some(WINDOW | COUNTER)) => {
            tell(Event::Key { vk: key, down: false });
            true
        }
        WM_CHAR | WM_SYSCHAR => super::open(),
        // (The game has its cursor hidden.)
        WM_SETCURSOR if super::open() && lparam as u16 == HTCLIENT as u16 => {
            // SAFETY: Windows' own arrow, on the window's thread.
            unsafe { SetCursor(LoadCursorW(std::ptr::null_mut(), IDC_ARROW)) };
            true
        }
        WM_KILLFOCUS => {
            tell(Event::Away);
            false
        }
        _ => false,
    }
}

/// The mouse over the game's window while the settings window is open.
pub(super) fn pointer(window: HWND, message: u32, wparam: usize, lparam: isize) {
    if mnk::capturing_rebind() {
        return;
    }
    let at = || super::tequila::place(window, lparam);
    match message {
        WM_MOUSEMOVE => *lock(&MOVED) = at(),
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_LBUTTONUP => {
            if let Some(at) = at() {
                tell(Event::Mouse(Mouse::Button { at, down: message != WM_LBUTTONUP }));
            }
        }
        WM_MOUSEWHEEL => {
            let notches = i32::from((wparam >> 16) as u16 as i16) / 120;
            if notches != 0 {
                tell(Event::Mouse(Mouse::Wheel(notches.clamp(-8, 8) as i8)));
            }
        }
        _ => {}
    }
}

/// A key as the window knows it, of those that are pressed on the keyboard.
fn key_of(vk: u8) -> Option<Key> {
    let vk = own_keys::stock(vk, own_keys::chosen())?;
    // SAFETY: a plain question.
    let shift = || unsafe { GetAsyncKeyState(VK_SHIFT.into()) } < 0;
    Some(match vk {
        0x78 => Key::F9,
        0x79 => Key::F10,
        0x25 => Key::Left,
        0x26 => Key::Up,
        0x27 => Key::Right,
        0x28 => Key::Down,
        0x0d => Key::Enter,
        0x1b | 0x08 => Key::Escape,
        0x09 if shift() => Key::BackTab,
        0x09 => Key::Tab,
        b'M' => Key::M,
        b'X' => Key::X,
        other => Key::Other(other),
    })
}

const BUTTONS: [(u32, PadButton); 12] = [
    (pad::VIEW, PadButton::Select),
    (pad::MENU, PadButton::Start),
    (pad::UP, PadButton::DpadUp),
    (pad::DOWN, PadButton::DpadDown),
    (pad::LEFT, PadButton::DpadLeft),
    (pad::RIGHT, PadButton::DpadRight),
    (pad::A, PadButton::A),
    (pad::B, PadButton::B),
    (pad::X, PadButton::X),
    (pad::Y, PadButton::Y),
    (pad::LEFT_SHOULDER, PadButton::Lb),
    (pad::RIGHT_SHOULDER, PadButton::Rb),
];

/// What the window asks, and what it changes.
struct Host {
    kept: Kept,
    listens: keys::Listens,
    /// The keys that are held.
    held: Vec<u8>,
    display: DisplayInfo,
}

impl Host {
    fn keep(&mut self) -> Result<(), HostError> {
        *lock(&TOLD) = Some(self.kept.achievements);
        self.kept.write().map_err(|why| {
            tracing::warn!("settings window: {} cannot be written: {why}", kept::FILE);
            HostError::Io
        })
    }
}

fn switch(on: bool) -> u8 {
    if on { value::ON } else { value::OFF }
}

impl OverlayHost for Host {
    fn apply_live_setting(&mut self, id: SettingId, value: u8, _: When) -> Result<When, HostError> {
        match id {
            SettingId::PerfHud => self.kept.hud = HudMode::from_value(value),
            SettingId::ReduceMotion => self.kept.calm = value != value::OFF,
            SettingId::BootHint => self.kept.hint = value != value::OFF,
            _ => return Err(HostError::Unavailable),
        }
        Ok(When::Now)
    }

    fn persist_setting(&mut self, _: SettingId, _: u8) -> Result<(), HostError> {
        self.keep()
    }

    fn undo_last(&mut self, _: &[(SettingId, u8)]) {}

    fn current_display_info(&self) -> DisplayInfo {
        self.display
    }

    fn trigger_toast(&mut self, _: ToastKind) {}

    fn timing(&self, _: SettingId) -> When {
        When::Now
    }

    fn extras(&self) -> Extras {
        Extras::whole(rows::all().into_iter().chain(self.listens.rows()))
    }

    fn set_extra(&mut self, key: &'static str, value: u16, keep: bool) -> Result<When, HostError> {
        let of_keys = self.listens.set(key, value, keep, &self.held);
        of_keys.or_else(|| rows::set(key, value.into(), keep)).unwrap_or(Err(HostError::Unavailable))
    }

    fn snapshot(&self) -> Option<Settings> {
        let mut all = Settings::defaults();
        all.set(SettingId::PerfHud, self.kept.hud.value());
        all.set(SettingId::ReduceMotion, switch(self.kept.calm));
        all.set(SettingId::BootHint, switch(self.kept.hint));
        Some(all)
    }

    fn exit_game(&mut self) -> bool {
        // (As the cross of the window does it.)
        crate::system::window::handle().is_some_and(|window| {
            // SAFETY: a message for a window of this program's.
            unsafe { PostMessageW(window as HWND, WM_CLOSE, 0, 0) != 0 }
        })
    }

    fn poll_achievement_toast(&mut self) -> Option<AchievementNotice> {
        let notice = lock(&ACHIEVED).pop_front()?;
        Some(AchievementNotice { position: self.kept.achievements.position, ..notice })
    }

    fn achievements_snapshot(&self) -> Option<AchievementsSnapshot> {
        Some(achievements::snapshot(self.kept.achievements))
    }

    fn set_achievement_settings(&mut self, settings: AchievementSettingsView) -> Result<(), HostError> {
        self.kept.achievements = AchievementSettingsView { enabled: false, ..settings };
        self.keep()
    }

    fn trigger_test_achievement_toast(&mut self) -> Result<(), HostError> {
        achievements::sample();
        Ok(())
    }
}

fn leaked(text: &str) -> &'static str {
    Box::leak(text.to_owned().into_boxed_str())
}

/// The launcher's version, for the counter.
fn version() -> &'static str {
    static VERSION: OnceLock<&'static str> = OnceLock::new();
    VERSION.get_or_init(|| {
        let of = |name: &str| std::env::var(name).ok().filter(|v| !v.trim().is_empty());
        leaked(of("HUATWENI_LAUNCHER_VERSION").or_else(|| of("HUATWENI_VERSION")).unwrap_or_default().trim().trim_start_matches('v'))
    })
}

/// The card's name, for the counter.
fn card(known: &str) -> &'static str {
    static NAME: OnceLock<&'static str> = OnceLock::new();
    if known.is_empty() && NAME.get().is_none() {
        return "";
    }
    NAME.get_or_init(|| {
        let said = std::env::var("HUATWENI_GPU_NAME").ok().filter(|n| !n.trim().is_empty());
        leaked(said.as_deref().unwrap_or(known).trim().trim_start_matches("NVIDIA ").trim())
    })
}

/// How small the picture is that the upscaler gets.
fn quality(upscaler: u32, drawn: Option<[u32; 4]>) -> &'static str {
    let Some([w, _, to, _]) = drawn.filter(|_| upscaler != 0) else { return "" };
    let names = [(1.0, "Native"), (0.77, "Ultra Quality"), (2.0 / 3.0, "Quality"), (0.58, "Balanced"), (0.5, "Performance"), (1.0 / 3.0, "Ultra Performance")];
    let is = f64::from(w) / f64::from(to.max(1));
    names.into_iter().find(|(part, _)| (part - is).abs() < 0.012).map_or("", |(_, name)| name)
}

/// What stands on the counter beside the frame rate.
fn status(now: &Now, figures: &Figures, rays: bool) -> PerfStatus {
    const GB: f32 = 1.0e9;
    let gb = |bytes: u64| bytes as f32 / GB;
    let upscaler = match now.upscaler {
        tequila_overlay::DLSS => "DLSS",
        tequila_overlay::FSR => "FSR",
        tequila_overlay::XESS => "XeSS",
        _ => "TAAU",
    };
    let each = now.generated_each;
    let (fg, factor) = match figures.shown {
        Some(_) if each > 0 => (FgHealth::Active, each as u8 + 1),
        None if each > 0 => (FgHealth::Paused, each as u8 + 1),
        _ => (FgHealth::Off, 1),
    };
    let used = now.memory.map_or(0, |[[_, used], _]| used);
    let mut parts = [("", 0.0); VRAM_PARTS];
    let mut n = 0;
    let [files, drawn, buffers, others] = now.pools;
    let rest = used.saturating_sub(files + drawn + buffers + others);
    let mut all = [("textures", files), ("screen targets", drawn), ("buffers", buffers), ("ray tracing", others), ("game, driver & DLSS", rest)];
    all.sort_by(|a, b| b.1.cmp(&a.1));
    for (name, bytes) in all.into_iter().filter(|(_, bytes)| gb(*bytes) >= 0.05) {
        parts[n] = (name, gb(bytes));
        n += 1;
    }
    PerfStatus {
        fg,
        fg_factor: factor,
        fg_name: now.generator.unwrap_or(""),
        upscaler,
        render: now.drawn_for.map(|[w, h, ..]| [w, h]),
        output: now.output.map_or([0; 2], |(w, h)| [w, h]),
        live_upscaler: upscaler,
        quality: quality(now.upscaler, now.drawn_for),
        rt: rays,
        hdr: now.hdr,
        reflex_cap_fps: 0,
        vram_used_gb: gb(used),
        vram_total_gb: gb(now.card_memory),
        ram_used_gb: figures.memory.map_or(0.0, |[own, _]| gb(own)),
        specs: Line::new(),
        cpu_pct: figures.processor.map(|[_, all]| all),
        gpu_pct: figures.card,
        vram_parts: parts,
        vram_parts_n: n,
        version: version(),
        gpu_name: card(&now.card),
    }
}

/// How often the screen shows another picture, as Windows says it.
fn refresh() -> u16 {
    let mut mode = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
    // SAFETY: a structure of the size it says.
    let read = unsafe { EnumDisplaySettingsW(std::ptr::null(), ENUM_CURRENT_SETTINGS, &mut mode) };
    if read != 0 && mode.dmDisplayFrequency > 1 { mode.dmDisplayFrequency.try_into().unwrap_or(u16::MAX) } else { 0 }
}

/// What closed the window is still held: until it is let go the game gets nothing.
struct Closing {
    keys: Vec<u8>,
    buttons: u32,
    until: Instant,
}

pub(super) struct Ours {
    shell: OverlayShell,
    host: Host,
    packet: FramePacket,
    text: TextSystem,
    layers: Layers,
    began: Instant,
    revision: u64,
    /// What the player sees now, for a click to be meant for.
    seen: Stamp,
    pad: u32,
    stick: [f32; 2],
    closing: Option<Closing>,
    size: [u32; 2],
    /// When the counter gets new figures, and the bar at the start.
    next: Option<Instant>,
    load: Load,
    panes: Vec<Arc<Pane>>,
    failed: bool,
}

impl Default for Ours {
    fn default() -> Self {
        let kept = Kept::read();
        *lock(&TOLD) = Some(kept.achievements);
        let display = DisplayInfo { width: 0, height: 0, refresh_hz: 0, vrr: false, hdr: false, peak_nits: 0 };
        let host = Host { kept, listens: keys::Listens::default(), held: Vec::new(), display };
        let mut shell = OverlayShell::new(host.snapshot().unwrap_or_else(Settings::defaults), display, 0.0);
        shell.set_pause_state(GamePauseState::Loading, 0.0);
        Self {
            shell,
            host,
            packet: FramePacket::with_capacity(),
            text: TextSystem::new(),
            layers: Layers::default(),
            began: Instant::now(),
            revision: 0,
            seen: Stamp::default(),
            pad: 0,
            stick: [0.0; 2],
            closing: None,
            size: [0; 2],
            next: None,
            load: Load::default(),
            panes: Vec::new(),
            failed: false,
        }
    }
}

impl Ours {
    /// How often the counter has new figures.
    const EVERY: Duration = Duration::from_millis(200);
    /// While something moves there is a picture of it this often.
    const MOVES: Duration = Duration::from_millis(8);

    fn t(&self, now: Instant) -> f64 {
        now.saturating_duration_since(self.began).as_secs_f64()
    }

    pub(super) fn is_open(&self) -> bool {
        self.shell.sheet_state() == SheetState::Open
    }

    /// How long nothing here changes by itself.
    pub(super) fn wait(&self) -> Option<Duration> {
        self.shell.moves().then_some(Self::MOVES)
    }

    fn send(&mut self, kind: InputKind, now: Instant) {
        let t = self.t(now);
        self.shell.handle(InputEvent { t, kind }, &mut self.host);
    }

    fn at(&self, [x, y]: [f32; 2]) -> (f32, f32) {
        (x * self.size[0] as f32, y * self.size[1] as f32)
    }

    /// What the thread heard. `keys`: those that are held now.
    pub(super) fn heard(&mut self, event: &Event, keys: &[u8], now: Instant) {
        let was_open = self.is_open();
        self.host.held.clear();
        self.host.held.extend_from_slice(keys);
        match *event {
            Event::Key { vk, down } if !down || !self.host.listens.now() => {
                if let Some(key) = key_of(vk) {
                    self.send(InputKind::Key { key, down }, now);
                }
            }
            Event::Hud => {
                for down in [true, false] {
                    self.send(InputKind::Key { key: Key::F9, down }, now);
                }
            }
            Event::Menu => {
                let t = self.t(now);
                if was_open {
                    self.shell.close(t);
                } else {
                    self.shell.open_from_menu(t, &self.host);
                }
            }
            Event::Away => {
                self.host.listens.stop();
                self.send(InputKind::FocusLost, now);
            }
            Event::Mouse(_) if self.host.listens.now() => {}
            Event::Mouse(Mouse::Button { at, down }) => {
                let ((x, y), displayed) = (self.at(at), self.seen);
                let kind = InputKind::PointerButton { x, y, down, displayed };
                if self.shell.accepts_pointer(kind) {
                    self.send(kind, now);
                }
            }
            Event::Mouse(Mouse::Wheel(notches)) if was_open => self.send(InputKind::Wheel { notches }, now),
            _ => {}
        }
        self.turned(was_open, now);
    }

    /// The window was perhaps opened or closed.
    fn turned(&mut self, was_open: bool, now: Instant) {
        let buttons = || tequila_input::pads_now().buttons;
        match (was_open, self.is_open()) {
            (false, true) => {
                (self.closing, self.pad, self.stick) = (None, buttons(), [0.0; 2]);
                if let Some(why) = settings::trouble() {
                    self.say(&why, false, Duration::from_secs(8), now);
                }
                *lock(&MOVED) = None;
            }
            (true, false) => {
                self.host.listens.stop();
                self.closing = Some(Closing { keys: self.host.held.clone(), buttons: buttons(), until: now + Duration::from_secs(2) });
            }
            _ => {}
        }
    }

    /// The pads and the mouse, which are looked at. Whether the window has all input, and the game none.
    pub(super) fn poll(&mut self, keys: &[u8], now: Instant) -> bool {
        self.host.held.clear();
        self.host.held.extend_from_slice(keys);
        let was_open = self.is_open();
        if was_open {
            self.of_pads(now);
            if let Some(at) = lock(&MOVED).take().filter(|_| !self.host.listens.now()) {
                let (x, y) = self.at(at);
                self.send(InputKind::PointerMove { x, y }, now);
            }
            self.turned(was_open, now);
        }
        if let Some(closing) = &self.closing {
            let held = closing.keys.iter().any(|k| keys.contains(k)) || tequila_input::pads_now().buttons & closing.buttons != 0;
            if !held || now >= closing.until {
                self.closing = None;
            }
        }
        self.is_open() || self.closing.is_some()
    }

    fn of_pads(&mut self, now: Instant) {
        let pads = tequila_input::pads_now();
        let family = if tequila_input::last_pad_used() == Some(true) { PadFamily::PlayStation } else { PadFamily::Xbox };
        let changed = pads.buttons ^ std::mem::replace(&mut self.pad, pads.buttons);
        if self.host.listens.now() {
            let confirms = pads.buttons & pad::A != 0 || self.host.held.contains(&0x0d) || self.host.held.contains(&0x20);
            let back = changed & pads.buttons & pad::B != 0;
            let held = std::mem::take(&mut self.host.held);
            let heard = self.host.listens.hear(&held, confirms, back);
            self.host.held = held;
            self.after(heard, now);
            // (Only what is let go is the window's: what goes down is the answer.)
            for (bit, button) in BUTTONS.into_iter().filter(|(bit, _)| changed & bit != 0 && pads.buttons & bit == 0) {
                let _ = bit;
                self.send(InputKind::Pad { button, down: false, family }, now);
            }
            return;
        }
        let heard = self.host.listens.hear(&[], false, false);
        self.after(heard, now);
        for (bit, button) in BUTTONS.into_iter().filter(|(bit, _)| changed & bit != 0) {
            self.send(InputKind::Pad { button, down: pads.buttons & bit != 0, family }, now);
        }
        let stick = [pads.left_x, pads.left_y];
        if stick != std::mem::replace(&mut self.stick, stick) {
            self.send(InputKind::Stick { x: stick[0], y: stick[1], family }, now);
        }
    }

    fn after(&mut self, heard: keys::Heard, now: Instant) {
        let keys::Heard::Over(said) = heard else { return };
        let t = self.t(now);
        self.shell.refresh(t, &self.host);
        if let Some(said) = said {
            self.shell.say(Line::format(format_args!("{said}")), false, 4.0, t);
        }
    }

    /// A message for some seconds.
    pub(super) fn say(&mut self, text: &str, good: bool, stays: Duration, now: Instant) {
        let t = self.t(now);
        self.shell.say(Line::format(format_args!("{text}")), good, stays.as_secs_f64(), t);
    }

    /// Goes on, and paints what is another than before. `begins`: how many pipelines the start has made of how many, while it makes them.
    pub(super) fn turn(&mut self, size: [u32; 2], stands: &Now, begins: Option<(u64, u64)>, now: Instant) -> bool {
        if size[0] == 0 || size[1] == 0 {
            return false;
        }
        let t = self.t(now);
        if self.size != size || self.host.display.hdr != stands.hdr {
            self.size = size;
            self.host.display = DisplayInfo { width: size[0], height: size[1], refresh_hz: refresh(), vrr: false, hdr: stands.hdr, peak_nits: 0 };
            self.shell.set_display_info(self.host.display);
            self.shell.resized();
        }
        let was_open = self.is_open();
        let pause = match () {
            () if !render::frames::world_drawn() => GamePauseState::Loading,
            () if tequila_input::paused() => GamePauseState::NativePauseMenu,
            () => GamePauseState::Playing,
        };
        self.shell.set_pause_state(pause, t);
        self.turned(was_open, now);
        let mut new = self.shell.moves();
        self.shell.tick(t, &mut self.host);
        if self.next.is_none_or(|next| now >= next) {
            self.next = Some(now + Self::EVERY);
            let report = begins.map_or(PrewarmReport::IDLE, |(made, of)| PrewarmReport::active(made, of, false, PrewarmLook::Banner));
            self.shell.set_prewarm(report, t);
            if self.shell.hud_mode() != HudMode::Off {
                self.count(stands, now);
                new = true;
            }
        }
        // (Once more after the last movement, so that it ends where it should.)
        new |= self.shell.moves();
        if new { self.paint() } else { false }
    }

    /// The counter's figures.
    fn count(&mut self, stands: &Now, now: Instant) {
        let times = render::frames::last_minute();
        let mut figures = Figures::of_frames(&times);
        figures.shown = render::frames::with_generated();
        self.load.fill(&mut figures, now);
        let rays = settings::shown().iter().find(|o| o.def.key == "ray_tracing").is_some_and(|o| {
            let is = o.running.map_or(o.usual.as_str(), |n| o.def.choices[n].text);
            is != "off"
        });
        let status = status(stands, &figures, rays);
        let each = if status.fg == FgHealth::Active { f32::from(status.fg_factor) } else { 1.0 };
        self.shell.set_perf_status(status);
        self.shell.clear_telemetry();
        let last = &times[times.len().saturating_sub(larp_ingame_ui::telemetry::LOW_WINDOW)..];
        // (What of a frame's time the card was at work.)
        let busy = figures.card.map(|percent| (percent / 100.0).min(1.0));
        last.iter().for_each(|ms| self.shell.push_frame_sample(FrameSample { frame_ms: ms / each, gpu_ms: busy.map(|part| ms * part), cpu_ms: 0.0 }));
    }

    /// Whether there is anything new to be seen.
    fn paint(&mut self) -> bool {
        if self.shell.is_idle() {
            self.layers.clear();
            return !std::mem::take(&mut self.panes).is_empty();
        }
        self.revision += 1;
        let spec = OutputSpec::new(self.size[0], self.size[1], 1);
        let mask = match self.shell.build(&mut self.packet, &mut self.text, spec, self.revision) {
            Ok(mask) => mask,
            Err(why) => {
                if !std::mem::replace(&mut self.failed, true) {
                    tracing::warn!("panels: ours cannot be painted: {why:?}");
                }
                return !std::mem::take(&mut self.panes).is_empty();
            }
        };
        let began = Instant::now();
        let atlas = self.text.atlas();
        let panes = self.layers.paint(&self.packet, atlas.pixels(), ATLAS_SIZE, atlas.generation(), 4);
        let took = began.elapsed();
        if took > Duration::from_millis(12) {
            tracing::debug!("panels: {} strips painted in {:.1} ms", self.layers.painted(), took.as_secs_f32() * 1000.0);
        }
        self.seen = self.packet.stamp();
        self.shell.presented(self.seen, mask);
        let same = panes.len() == self.panes.len() && panes.iter().zip(&self.panes).all(|(a, b)| Arc::ptr_eq(a, b));
        self.panes = panes;
        !same
    }

    pub(super) fn panes(&self) -> &[Arc<Pane>] {
        &self.panes
    }
}

#[cfg(test)]
mod tests;
