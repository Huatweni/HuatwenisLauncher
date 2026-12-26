//! What is left of Tequila's own panels: when to warn (a full card, no memory left, many shaders to make), and what they hear of how things stand.
//! Nothing of them is drawn: the counter, the settings, the messages and what a warning says are [`super::huatweni`]'s.
//!
//! `LARP_F1_MENU=1` brings the imported menu instead, with its pages for the trainer and more (`docs/F1_MENU.md`).
#[cfg(test)]
pub(super) mod tests;

use std::sync::OnceLock;
use std::time::{Duration, Instant};

use tequila_overlay::Now;
use tequila_overlay::overlay::advisor::{self, Cause};
use tequila_overlay::overlay;
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect;

use crate::render;

/// The imported menu and its keys (F1, F2, F3, F4) are wanted instead of Tequila's.
pub(super) fn others() -> bool {
    #[cfg(test)]
    if tests::OTHERS.load(std::sync::atomic::Ordering::Relaxed) {
        return true;
    }
    static OTHERS: OnceLock<bool> = OnceLock::new();
    *OTHERS.get_or_init(|| std::env::var("LARP_F1_MENU").is_ok_and(|v| v.trim() == "1"))
}

/// The settings that are the panels' own, whenever one of them changes.
pub(crate) fn settings_are(which: larp_game::settings::Target, value: Option<f64>) {
    use larp_game::settings::Target;
    match which {
        Target::PanelScale => overlay::ask_panel_scale((value.unwrap_or(1.0) * 100.0).round() as u32),
        Target::PanelOpacity => overlay::ask_panel_opacity((value.unwrap_or(0.8) * 100.0).round() as u32),
        // (Always: the bar with what limits the frames, which our counter says as well.)
        Target::PerfAlerts => advisor::set_mode(match advisor::Mode::from_setting(value) {
            advisor::Mode::Off => advisor::Mode::Off,
            _ => advisor::Mode::Auto,
        }),
        _ => {}
    }
}

fn inside(window: HWND) -> Option<[f32; 2]> {
    let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    // SAFETY: a plain question.
    (unsafe { GetClientRect(window, &mut r) } != 0 && r.right > 0 && r.bottom > 0).then_some([r.right as f32, r.bottom as f32])
}

/// The place a message of the mouse names, as parts of the window's width and height.
pub(super) fn place(window: HWND, lparam: isize) -> Option<[f32; 2]> {
    let [w, h] = inside(window)?;
    Some([f32::from(lparam as u16 as i16) / w, f32::from((lparam >> 16) as u16 as i16) / h])
}

/// The window's dots an inch, and how high it is inside.
fn dots() -> Option<(u32, u32)> {
    let window = crate::system::window::handle()? as HWND;
    // SAFETY: a plain question.
    let dpi = unsafe { GetDpiForWindow(window) };
    Some((dpi, inside(window)?[1] as u32)).filter(|_| dpi > 0)
}

#[derive(Default)]
pub(super) struct Tequila {
    /// When the panels hear next how things stand, and when of the card's work.
    next: Option<Instant>,
    second: Option<Instant>,
    /// Whether the card's work is known, for whoever sees it.
    known: bool,
    starts: Starts,
    stands: Now,
    /// The warning that was given last, while it stands.
    warned: Option<std::mem::Discriminant<Cause>>,
}

impl Tequila {
    /// How often it is looked how things stand. (The figures change twice a second.)
    const EVERY: Duration = Duration::from_millis(250);

    /// How things stood when it was looked last.
    pub(super) fn stands(&self) -> &Now {
        &self.stands
    }

    /// How many pipelines the start has made of how many, while it makes them and the player wants to see it.
    pub(super) fn begins(&self) -> Option<(u64, u64)> {
        self.starts.shown
    }

    /// How things stand is looked at and passed on, now and then. `size`: of the picture.
    pub(super) fn turn(&mut self, size: [u32; 2], now: Instant) {
        if size[0] == 0 || self.next.is_some_and(|next| now < next) {
            return;
        }
        self.next = Some(now + Self::EVERY);
        let mut stands = render::facts::now(size, dots());
        stands.starting = self.starts.look(stands.pipelines[0], stands.pipelines[2], render::frames::world_drawn(), super::building::at_start());
        advisor::note_frame_cap(render::frames::most());
        self.stands = stands.clone();
        tequila_overlay::tell(stands);
        // (Lists have no clock while nobody sees what it says. Asked for, the first answer takes a second.)
        let seen = overlay::shows_busy();
        if self.second.is_none_or(|at| now.saturating_duration_since(at) >= Duration::from_secs(1)) || seen && !self.known {
            self.second = Some(now);
            let busy = if seen || render::card_busy_always() { render::card_busy() } else { None };
            self.known = busy.is_some();
            tequila_overlay::second(busy);
        }
    }

    /// A warning, once when it begins.
    pub(super) fn warns(&mut self) -> Option<String> {
        self.warned_of(advisor::raised())
    }

    fn warned_of(&mut self, cause: Option<Cause>) -> Option<String> {
        let kind = cause.as_ref().map(std::mem::discriminant);
        if std::mem::replace(&mut self.warned, kind) == kind {
            return None;
        }
        cause.map(|cause| words(&cause))
    }
}

/// What a warning says: what is wrong, and what helps.
fn words(cause: &Cause) -> String {
    let gb = |bytes: u64| bytes as f64 / f64::from(1 << 30);
    let window = larp_ingame_ui::keys::name(larp_ingame_ui::keys::menu());
    match *cause {
        Cause::Vram { usage, .. } => {
            format!("The card's memory is full ({:.1} of {:.1} GB). Lower Texture detail in {window}, or close other programs.", gb(usage.used), gb(usage.budget))
        }
        Cause::LowCommit { left } => format!("Windows is running out of memory ({:.1} GB left). Close other programs, or the game may stop.", gb(left)),
        Cause::SharedFull { usage } => {
            format!("The card uses too much of the PC's memory ({:.1} of {:.1} GB). Close other programs.", gb(usage.used), gb(usage.budget))
        }
        Cause::Shaders { left } => format!("{left} shaders are being made. It may stutter for a moment."),
    }
}

/// The bar while the pipelines of the start are being made, until the world is there.
#[derive(Default)]
struct Starts {
    /// How many there were when it began.
    from: Option<u64>,
    shown: Option<(u64, u64)>,
}

impl Starts {
    /// So few come and go all the time.
    const MANY: u64 = 40;

    /// Whether the start is making them. `seen`: whether the player wants the bar.
    fn look(&mut self, made: u64, waiting: u64, world: bool, seen: bool) -> bool {
        if world || waiting == 0 || (self.from.is_none() && waiting < Self::MANY) {
            self.from = None;
            self.shown = None;
            return false;
        }
        let from = *self.from.get_or_insert(made);
        let done = made.saturating_sub(from);
        let now = (done, done + waiting);
        self.shown = seen.then_some(now);
        true
    }
}
