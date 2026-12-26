//! The Controls tab: the mouse, the keyboard, what each key does and what a controller does. All but the controller's is kept in `bindings.ini`
//! by [`tequila_input::mnk`]. (After `larp-hle`'s menu, there from VODKA and larp-more-better, GPL-3.0-or-later, as Tequila has it.)
use std::sync::LazyLock;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, Instant};

use larp_ingame_ui::extra::{ExtraRow, PRESSED, PUT_BACK};
use larp_ingame_ui::settings::Control;
use larp_ingame_ui::{HostError, When, keys as own_keys};
use tequila_input::{AutoCenterMode, mnk};

const AIM: &[f32] = &[0.0004, 0.0006, 0.0008, 0.0010, 0.0012, 0.0015, 0.0018, 0.0022, 0.0026, 0.0030, 0.0040, 0.0050, 0.0060];
const STICK: &[f32] = &[0.045, 0.075, 0.100, 0.135, 0.175, 0.220, 0.280, 0.350];
const CENTER: [AutoCenterMode; 3] = [AutoCenterMode::Auto, AutoCenterMode::Off, AutoCenterMode::On];
const SPRINT: [mnk::SprintMode; 4] = [mnk::SprintMode::TapA, mnk::SprintMode::HoldA, mnk::SprintMode::Click, mnk::SprintMode::HoldLs];
const RESET: &str = "keys_reset";

/// The rows for the mouse and the keyboard as a whole.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Of {
    Aim,
    Stick,
    Invert,
    Wheel,
    Actions,
    Layout,
    Sprint,
    Driving,
    Center,
    Prompts,
}

const OF: [(Of, &str, &str, &str); 10] = [
    (Of::Aim, "keys_aim", "Mouse sensitivity", "How fast the view turns with the mouse. The keys [ and ] change it while you play."),
    (Of::Stick, "keys_stick", "Mouse as right stick", "How fast the mouse moves the right stick, as in the weapon wheel."),
    (Of::Invert, "keys_invert", "Invert mouse up and down", "Mouse forward looks down."),
    (Of::Wheel, "keys_wheel", "Mouse wheel changes weapon", "The wheel goes through your weapons on foot, and through the items in the weapon wheel."),
    (Of::Actions, "keys_actions", "Extra PC keys", "Keys a controller has no button for: headlights, quick throw, other shoulder, dive, aim from the car."),
    (Of::Layout, "keys_layout", "Follow the controller layout", "Keeps the keys on foot right when the controller layout in the game's menu is another. Off sends the buttons exactly as you set them."),
    (Of::Sprint, "keys_sprint", "Auto-sprint key", "What the auto-sprint key does while you move, if you gave it a key below."),
    (Of::Driving, "keys_driving", "Keyboard driving", "W and S are gas and brake in vehicles, Space the handbrake. F5 changes it while you play."),
    (Of::Center, "keys_center", "Camera follows the car", "Auto waits a moment after you moved the mouse. F8 changes it while you play."),
    (Of::Prompts, "keys_prompts", "Button pictures", "Which buttons the game shows in its hints. Auto shows your keys."),
];

fn nearest(steps: &[f32], is: f32) -> usize {
    let far = |n: &usize| (steps[*n] - is).abs();
    (0..steps.len()).min_by(|a, b| far(a).total_cmp(&far(b))).unwrap_or(0)
}

fn row(key: &'static str, label: &str, help: &str, control: Control, options: Vec<String>, value: usize, default: usize) -> ExtraRow {
    ExtraRow {
        key,
        label: label.into(),
        help: help.into(),
        options,
        value: value as u16,
        default: default as u16,
        control,
        when: When::Now,
        pending: false,
        locked: None,
        group: "Controls",
    }
}

fn words(of: &[&str]) -> Vec<String> {
    of.iter().map(|&w| w.into()).collect()
}

fn at<T: PartialEq>(all: &[T], is: T) -> usize {
    all.iter().position(|one| *one == is).unwrap_or(0)
}

impl Of {
    fn row(self, key: &'static str, label: &str, help: &str) -> ExtraRow {
        let switch = |on: bool, usual: bool| row(key, label, help, Control::Toggle, words(&["Off", "On"]), on.into(), usual.into());
        let choice = |names: &[&str], is: usize| row(key, label, help, Control::Choice, words(names), is, 0);
        match self {
            // (In parts of the usual speed, which says more than radians.)
            Self::Aim => {
                let usual = nearest(AIM, 0.0015);
                let names = AIM.iter().map(|v| format!("{:.0}%", 100.0 * v / AIM[usual])).collect();
                row(key, label, help, Control::Slider, names, nearest(AIM, mnk::aim_sensitivity()), usual)
            }
            Self::Stick => {
                let usual = nearest(STICK, 0.135);
                let names = STICK.iter().map(|v| format!("{:.0}%", 100.0 * v / STICK[usual])).collect();
                row(key, label, help, Control::Slider, names, nearest(STICK, mnk::stick_sensitivity()), usual)
            }
            Self::Invert => switch(mnk::invert_y(), false),
            Self::Wheel => switch(mnk::wheel_weapon_switch_enabled(), true),
            Self::Actions => switch(mnk::native_actions_enabled(), true),
            Self::Layout => switch(mnk::auto_pad_layout_enabled(), true),
            Self::Driving => switch(mnk::keyboard_driving_setting(), true),
            Self::Sprint => choice(&["Tap for you", "Hold for you", "Press the stick once", "Hold the stick in"], at(&SPRINT, mnk::sprint_mode())),
            Self::Center => {
                let when = if tequila_input::auto_center_hook_active() { When::Now } else { When::Start };
                ExtraRow { when, ..choice(&["Auto", "Never", "Always"], at(&CENTER, mnk::vehicle_auto_center_mode())) }
            }
            Self::Prompts => {
                let names = mnk::PromptMode::ALL.map(|m| match m {
                    mnk::PromptMode::Auto => "Auto",
                    mnk::PromptMode::Keys => "Keyboard",
                    mnk::PromptMode::Xbox => "Xbox",
                    mnk::PromptMode::PlayStation => "PlayStation",
                });
                ExtraRow { when: When::Start, ..choice(&names, at(&mnk::PromptMode::ALL, mnk::prompt_mode())) }
            }
        }
    }

    fn choose(self, n: usize) -> Result<When, HostError> {
        let on = n != 0;
        let of = |steps: &[f32]| steps.get(n).copied().ok_or(HostError::Rejected);
        let done = match self {
            Self::Aim => mnk::set_aim_sensitivity(of(AIM)?),
            Self::Stick => mnk::set_stick_sensitivity(of(STICK)?),
            Self::Invert => mnk::set_invert_y(on),
            Self::Wheel => mnk::set_wheel_weapon_switch_enabled(on),
            Self::Actions => mnk::set_native_actions_enabled(on),
            Self::Layout => mnk::set_auto_pad_layout(on),
            Self::Driving => mnk::set_keyboard_driving(on),
            Self::Sprint => mnk::set_sprint_mode(*SPRINT.get(n).ok_or(HostError::Rejected)?),
            Self::Center => mnk::set_vehicle_auto_center_mode(*CENTER.get(n).ok_or(HostError::Rejected)?),
            Self::Prompts => mnk::set_prompt_mode(*mnk::PromptMode::ALL.get(n).ok_or(HostError::Rejected)?),
        };
        done.map_err(|why| {
            tracing::warn!("settings window: the keys' file: {why}");
            HostError::Io
        })?;
        Ok(match self {
            Self::Prompts => When::Start,
            Self::Center if !tequila_input::auto_center_hook_active() => When::Start,
            _ => When::Now,
        })
    }
}

/// What a controller does, for as long as the game runs: the launcher keeps these.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Pad {
    Triggers,
    LightBar,
    OtherLight,
    Speaker,
}

/// Which choice each has.
static AT: [AtomicUsize; 4] = [const { AtomicUsize::new(NOT_YET) }; 4];
const NOT_YET: usize = usize::MAX;
const LAUNCH: &str = "launch";

const PADS: [(Pad, &str, &str, &str); 4] = [
    (Pad::Triggers, "pad_triggers", "Trigger strength", "How strongly the triggers of a DualSense press back and shake. For this run; the launcher keeps it for good."),
    (Pad::LightBar, "pad_light", "Light bar", "The light of a PlayStation controller. Game lets the game choose it. For this run; the launcher keeps it for good."),
    (Pad::OtherLight, "pad_other_light", "Lights of other controllers", "The Xbox button and coloured lights of other controllers. For this run; the launcher keeps it for good."),
    (Pad::Speaker, "pad_speaker", "Controller speaker", "How much louder the DualSense's speaker is than the game meant. For this run; the launcher keeps it for good."),
];

impl Pad {
    fn all(self) -> &'static [&'static str] {
        match self {
            Self::OtherLight => &[LAUNCH, "auto", "dynamic", "off", "blue", "magenta", "red", "amber", "white"],
            Self::LightBar => &[LAUNCH, "dynamic", "off", "blue", "magenta", "red", "amber", "white"],
            Self::Triggers => &["strong", "medium", "weak", "off"],
            Self::Speaker => &["-24", "-18", "-12", "-9", "-6", "-3", "0", "3", "6", "9", "12", "18", "24"],
        }
    }

    fn said(self, word: &str) -> String {
        match (self, word) {
            (Self::Speaker, _) if word.starts_with('-') || word == "0" => format!("{word} dB"),
            (Self::Speaker, _) => format!("+{word} dB"),
            (_, LAUNCH) => "As in the launcher".into(),
            (_, "dynamic") => "Game".into(),
            _ => super::rows::large(word),
        }
    }

    /// What the launcher said at the start.
    fn began(self) -> Option<String> {
        let name = match self {
            Self::OtherLight => "LARP_XBOX_LED",
            Self::LightBar => "LARP_DS_LIGHTBAR",
            Self::Triggers => "LARP_DS_TRIGGER_STRENGTH",
            Self::Speaker => "LARP_DS_SPEAKER_GAIN_DB",
        };
        std::env::var(name).ok().map(|v| v.trim().to_ascii_lowercase()).filter(|v| !v.is_empty())
    }

    /// Where it was at the start.
    fn first(self) -> usize {
        match self {
            Self::OtherLight | Self::LightBar => 0,
            Self::Triggers => self.began().and_then(|w| self.all().iter().position(|&of| of == w)).unwrap_or(0),
            Self::Speaker => {
                let is = self.began().and_then(|w| w.parse::<f32>().ok()).filter(|db| db.is_finite()).unwrap_or(0.0);
                let steps: Vec<f32> = self.all().iter().map(|w| w.parse().unwrap_or(0.0)).collect();
                nearest(&steps, is)
            }
        }
    }

    fn row(self, key: &'static str, label: &str, help: &str) -> ExtraRow {
        let first = self.first();
        let is = Some(AT[self as usize].load(Relaxed)).filter(|&n| n != NOT_YET).unwrap_or(first);
        let control = if self == Self::Speaker { Control::Slider } else { Control::Choice };
        row(key, label, help, control, self.all().iter().map(|w| self.said(w)).collect(), is, first)
    }

    fn choose(self, n: usize) -> Result<When, HostError> {
        let &word = self.all().get(n).ok_or(HostError::Rejected)?;
        AT[self as usize].store(n, Relaxed);
        let light = |usual: &str| if word == LAUNCH { self.began().unwrap_or_else(|| usual.to_owned()) } else { word.to_owned() };
        match self {
            Self::OtherLight => tequila_input::set_other_light(&light("auto")),
            Self::LightBar => tequila_input::set_lightbar(&light("dynamic")),
            Self::Triggers => tequila_input::set_trigger_strength(tequila_input::TriggerRow::Both, word),
            Self::Speaker => tequila_input::set_speaker_gain_db(word.parse().unwrap_or(0.0)),
        }
        Ok(When::Now)
    }
}

/// What a key does, as the window says it. (One that is not here has the words of its file.)
const NAMES: &[(&str, &str, &str)] = &[
    ("MoveUp", "Forward / gas", "Walk forward, or gas in a vehicle."),
    ("MoveDown", "Back / brake", "Walk back, or brake and reverse in a vehicle."),
    ("MoveLeft", "Left", "Walk or steer to the left."),
    ("MoveRight", "Right", "Walk or steer to the right."),
    ("Walk", "Walk slowly (hold)", "Walks slowly while you hold it."),
    ("Sprint", "Auto-sprint", "Sprints for you while you move. How it does that is set above."),
    ("A", "Sprint / confirm", "The A button: run, swim faster, and choose in menus."),
    ("X", "Jump / climb", "The X button: jump and climb. In a car it changes the weapon you shoot with."),
    ("Y", "Enter or leave a vehicle", "The Y button."),
    ("B", "Reload / back", "The B button: reload, and go back in menus."),
    ("RB", "Cover", "The right shoulder button: take cover, or shoot from a car."),
    ("LS", "Crouch", "The left stick pressed in: crouch, or the landing gear of a plane."),
    ("RS", "Look behind", "The right stick pressed in."),
    ("LB", "Weapon wheel", "The left shoulder button: hold it for the weapon wheel."),
    ("RT", "Shoot", "The right trigger."),
    ("LT", "Aim", "The left trigger."),
    ("Focus", "Special ability", "Both sticks pressed in together."),
    ("SwitchShoulder", "Other shoulder", "Looks over the other shoulder while you aim."),
    ("QuickThrow", "Quick throw", "Throws a grenade at once, or sets off what you laid."),
    ("Dive", "Dive", "Dives while you swim."),
    ("Handbrake", "Handbrake", "The handbrake of a car."),
    ("Horn", "Horn", "The horn of a car."),
    ("Headlights", "Headlights", "The lights of a vehicle."),
    ("VehicleAim", "Aim from a vehicle", "Aims out of a car."),
    ("AircraftYawLeft", "Fly: turn left", "Turns a plane or a helicopter to the left."),
    ("AircraftYawRight", "Fly: turn right", "Turns a plane or a helicopter to the right."),
    ("AircraftPitchForward", "Fly: nose down", "Tilts a plane or a helicopter forward."),
    ("AircraftPitchBack", "Fly: nose up", "Tilts a plane or a helicopter back."),
    ("AircraftGear", "Fly: landing gear", "Takes the wheels in, or lets them out."),
    ("Menu", "Pause menu", "The Menu button."),
    ("View", "Map", "The View button."),
    ("DpadUp", "Phone / up", "Up on the D-pad: takes out the phone."),
    ("DpadDown", "Down", "Down on the D-pad."),
    ("DpadLeft", "Left on the D-pad", "Left on the D-pad."),
    ("DpadRight", "Use / right on the D-pad", "Right on the D-pad: talk, open, pick up."),
    ("RightStickMouse", "Mouse moves the stick (hold)", "While you hold it the mouse moves the right stick itself, for small games in the game."),
    ("LookUp", "Right stick up", "For small games in the game."),
    ("LookDown", "Right stick down", "For small games in the game."),
    ("LookLeft", "Right stick left", "For small games in the game."),
    ("LookRight", "Right stick right", "For small games in the game."),
];

/// The rows' keys, in the order of [`mnk::CONTROLS`].
static BINDS: LazyLock<Vec<&'static str>> = LazyLock::new(|| mnk::CONTROLS.iter().map(|c| &*format!("bind_{}", c.key).leak()).collect());

fn bind_row(n: usize, listens: bool) -> ExtraRow {
    let control = &mnk::CONTROLS[n];
    let (label, about) = NAMES.iter().find(|(key, ..)| *key == control.key).map_or((control.label, control.about), |&(_, label, about)| (label, about));
    let is = mnk::format_binding(control.key).replace("(unbound)", "none");
    let usual = is.eq_ignore_ascii_case(control.default_text);
    let shown = match &*is {
        _ if listens => "Press a key\u{2026}".into(),
        "" | "none" => "\u{2013}".into(),
        _ => is,
    };
    let normal = if control.default_text == "none" { "nothing" } else { control.default_text };
    let help = if listens {
        "Press the new key or mouse button now. Esc leaves it as it was, Delete takes the key away.".to_owned()
    } else {
        format!("{about} Choose it, then press the new key. Normally: {normal}.")
    };
    let mut row = row(BINDS[n], label, &help, Control::Press, vec![shown], 0, 0);
    if !usual && !listens {
        // (Something to go back to: the row's one option is not the usual one.)
        row.options.push(normal.into());
        row.default = 1;
    }
    row.group = "More keys";
    row
}

/// A control waits for its new key.
#[derive(Debug)]
struct Waits {
    control: usize,
    since: Instant,
    /// First what began it has to be let go.
    first: bool,
    /// Keys that were down already are not the player's next.
    down: Vec<u8>,
}

/// What is going on with the keys on the page.
#[derive(Debug, Default)]
pub(super) struct Listens {
    waits: Option<Waits>,
    /// When "all keys as they were" was pressed once.
    asked: Option<Instant>,
}

/// What came of listening.
#[derive(Debug, PartialEq)]
pub(super) enum Heard {
    Nothing,
    /// It is over, with something to say if it did not go well.
    Over(Option<String>),
}

impl Listens {
    const LONGEST: Duration = Duration::from_secs(12);
    const SURE: Duration = Duration::from_secs(5);

    pub(super) fn now(&self) -> bool {
        self.waits.is_some()
    }

    pub(super) fn stop(&mut self) {
        if self.waits.take().is_some() {
            mnk::set_capturing_rebind(false);
        }
        self.asked = None;
    }

    pub(super) fn rows(&self) -> impl Iterator<Item = ExtraRow> {
        let there = mnk::bindings_path().is_some();
        let waits = self.waits.as_ref().map(|w| w.control);
        let general = OF.iter().filter(move |_| there).map(|&(of, key, label, help)| of.row(key, label, help));
        let pads = PADS.iter().map(|&(pad, key, label, help)| pad.row(key, label, help));
        let binds = (0..mnk::CONTROLS.len()).filter(move |_| there).map(move |n| bind_row(n, waits == Some(n)));
        let sure = self.asked.is_some_and(|at| at.elapsed() < Self::SURE);
        let shown = if sure { "Press again" } else { "Put back" };
        let help = "Puts all keys and the mouse back as they were in the beginning. Your old file stays beside the new one.";
        let reset = there.then(|| row(RESET, "Default keys", help, Control::Press, words(&[shown]), 0, 0));
        general.chain(pads).chain(binds).chain(reset)
    }

    /// A row of these; `None`: it is none of them.
    pub(super) fn set(&mut self, key: &str, n: u16, keep: bool, held: &[u8]) -> Option<Result<When, HostError>> {
        if let Some((of, ..)) = OF.iter().find(|(_, k, ..)| *k == key) {
            // (Each change is written: only the last one of a slider.)
            return Some(if keep { of.choose(n.into()) } else { Ok(When::Now) });
        }
        if let Some((pad, ..)) = PADS.iter().find(|(_, k, ..)| *k == key) {
            return Some(pad.choose(n.into()));
        }
        if key == RESET {
            if self.asked.take().is_some_and(|at| at.elapsed() < Self::SURE) {
                return Some(mnk::reset_defaults().map(|_| When::Now).map_err(|_| HostError::Io));
            }
            self.asked = Some(Instant::now());
            return Some(Ok(When::Now));
        }
        let control = BINDS.iter().position(|bind| *bind == key)?;
        self.asked = None;
        Some(match n {
            PRESSED => {
                self.waits = Some(Waits { control, since: Instant::now(), first: true, down: held.to_vec() });
                Ok(When::Now)
            }
            PUT_BACK => {
                let of = &mnk::CONTROLS[control];
                mnk::set_binding_text(of.key, of.default_text).map(|_| When::Now).map_err(|_| HostError::Io)
            }
            _ => Err(HostError::Rejected),
        })
    }

    /// What is held now. `confirms`: a key or button that chooses is still down; `back`: the pad's button for it went down.
    pub(super) fn hear(&mut self, held: &[u8], confirms: bool, back: bool) -> Heard {
        const ESCAPE: u8 = 0x1b;
        const DELETE: u8 = 0x2e;
        if self.asked.is_some_and(|at| at.elapsed() >= Self::SURE) {
            self.asked = None;
            return Heard::Over(None);
        }
        let Some(waits) = &mut self.waits else { return Heard::Nothing };
        if waits.first {
            if confirms {
                return Heard::Nothing;
            }
            waits.first = false;
            waits.down = held.to_vec();
            let _ = mnk::take_rebind_mouse_vk();
            mnk::set_capturing_rebind(true);
            return Heard::Nothing;
        }
        waits.down.retain(|key| held.contains(key));
        let fresh = || held.iter().copied().filter(|vk| *vk != 0 && !waits.down.contains(vk));
        // (Shift, Ctrl and Alt only once nothing else came with them.)
        let key = fresh().find(|vk| !matches!(vk, 0x10..=0x12 | 0xa0..=0xa5)).or_else(|| fresh().next()).or_else(mnk::take_rebind_mouse_vk);
        let over = back || waits.since.elapsed() > Self::LONGEST;
        let Some(vk) = key.or(over.then_some(ESCAPE)) else { return Heard::Nothing };
        let control = &mnk::CONTROLS[waits.control];
        self.stop();
        let done = match vk {
            ESCAPE => return Heard::Over(None),
            DELETE => mnk::set_binding(control.key, None),
            _ if own_keys::chosen().contains(&vk) => return Heard::Over(Some(format!("{} belongs to this window. Choose another key.", mnk::vk_name(vk)))),
            _ => mnk::set_binding(control.key, Some(vk)),
        };
        Heard::Over(done.err().map(|why| {
            tracing::warn!("settings window: {}: {why}", control.key);
            "The key could not be kept: bindings.ini cannot be written.".to_owned()
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use larp_ingame_ui::settings::placed;

    #[test]
    fn every_row_has_a_place_and_plain_words() {
        for key in OF.iter().map(|o| o.1).chain(PADS.iter().map(|p| p.1)).chain(BINDS.iter().copied()).chain([RESET]) {
            assert!(placed(key, true), "{key}");
        }
        for control in mnk::CONTROLS {
            assert!(NAMES.iter().any(|(key, ..)| *key == control.key), "{}", control.key);
        }
        for (of, key, label, help) in OF {
            let row = of.row(key, label, help);
            assert!(usize::from(row.value) < row.options.len() && usize::from(row.default) < row.options.len(), "{key}");
        }
        for (pad, key, label, help) in PADS {
            let row = pad.row(key, label, help);
            assert!(usize::from(row.value) < row.options.len() && usize::from(row.default) < row.options.len(), "{key}");
        }
    }

    #[test]
    fn a_control_waits_until_what_chose_it_is_let_go() {
        let mut listens = Listens::default();
        assert_eq!(listens.set("bind_Horn", PRESSED, true, &[0x0d]), Some(Ok(When::Now)));
        assert!(listens.now() && bind_row(0, true).text().starts_with("Press"));
        assert_eq!(listens.hear(&[0x0d], true, false), Heard::Nothing);
        assert_eq!(listens.hear(&[], false, false), Heard::Nothing);
        assert!(listens.now() && mnk::capturing_rebind());
        // Escape leaves it as it was.
        assert_eq!(listens.hear(&[0x1b], false, false), Heard::Over(None));
        assert!(!listens.now() && !mnk::capturing_rebind());
        assert!(listens.set("keys_of_nobody", 0, true, &[]).is_none());
    }
}
