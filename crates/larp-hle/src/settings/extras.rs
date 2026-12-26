//! The F10 window's rows beside its catalog: every option of the title and
//! of the layer the catalog does not link, the start options, and the
//! engine switches the launcher keeps in `[overrides]` of `lmb.toml`. Each
//! row names its key; the window places it.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::Ordering;

use larp_ingame_ui::HostError;
use larp_ingame_ui::When as Takes;
use larp_ingame_ui::extra::{ExtraRow, Extras};
use larp_ingame_ui::host::LockReason;
use larp_ingame_ui::settings::Control;

use super::lmb_config::{self, LmbDocument, LmbValue};
use super::overlay::{chosen, linked, linked_value, takes};
use super::{State, extra, look, menu, state};

/// Options whose value nothing in the title reads: kept in the files, not offered.
pub(super) const WITHOUT_READER: [&str; 5] =
    ["desired_fps", "graphics_quality_preset", "texture_quality", "sharpen_intensity", "grass_lod"];
/// Start options the window has under another name, or that are not a value to choose.
const NOT_SHOWN: [&str; 3] = ["perf_overlay", "panel_shown", "graphics_preset"];
const CONSOLE: &str = "console";
const AIM_SPEED: &str = "LARP_ADS_SENS";
const VIEW_DISTANCE: &str = "LARP_LOD_SCALE_DEFAULT";

/// An engine switch the launcher keeps for the next start.
struct Switch {
    /// The variable, and the row's key.
    var: &'static str,
    label: &'static str,
    help: &'static str,
    /// Kept value and its name; off first where it is a switch.
    values: &'static [(&'static str, &'static str)],
    default: &'static str,
}

const OFF_ON: &[(&str, &str)] = &[("0", "Off"), ("1", "On")];
/// `larp_ingame_ui::keys::CHOICES`.
const OWN_KEYS: &[(&str, &str)] = &[
    ("F10", "F10"), ("F9", "F9"), ("F11", "F11"), ("F1", "F1"), ("F2", "F2"), ("F3", "F3"), ("F7", "F7"),
    ("Insert", "Insert"), ("Home", "Home"), ("End", "End"),
];

/// As the launcher's Settings page has them (`gui/rows.rs`).
const SWITCHES: &[Switch] = &[
    Switch {
        var: VIEW_DISTANCE,
        label: "View distance",
        help: "Keeps detailed objects farther away. Higher values cost processor and graphics time; 200% and more only suits very fast PCs.",
        values: &[
            ("0.75", "75%"), ("0.80", "80%"), ("1.00", "100%"), ("1.25", "125%"), ("1.50", "150%"), ("2.00", "200%"),
            ("3.00", "300%"), ("4.00", "400%"),
        ],
        default: "1.00",
    },
    Switch {
        var: "LARP_PLANT_DISTANCE",
        label: "Trees in 3D",
        help: "How far away trees, palms and bushes are 3D models and not flat pictures, so they do not change while you come closer. Among many trees this and the next one cost about 3 ms a picture.",
        values: &[("0", "Game's own"), ("1.5", "1.5\u{d7}"), ("2", "2\u{d7}"), ("3", "3\u{d7}"), ("4", "4\u{d7}"), ("6", "6\u{d7}")],
        default: "3",
    },
    Switch {
        var: "LARP_PLANT_SIZE",
        label: "Small plants in 3D",
        help: "Up to how many times its own size a plant is a 3D model, inside the distance above. Bushes far away are a few pixels high, and as flat pictures they save 1 to 4 ms a picture among many plants. All keeps every plant at the full distance.",
        values: &[("30", "30\u{d7}"), ("50", "50\u{d7}"), ("80", "80\u{d7}"), ("0", "All")],
        default: "50",
    },
    Switch {
        var: "LARP_PLANT_MODELS",
        label: "Fine tree and plant models",
        help: "How much farther trees, palms and bushes keep their finer 3D model. Among many plants 3\u{d7} costs about a tenth of the frame rate more and Full about a third.",
        values: &[("0", "Game's own"), ("1.5", "1.5\u{d7}"), ("2", "2\u{d7}"), ("3", "3\u{d7}"), ("full", "Full")],
        default: "1.5",
    },
    Switch {
        var: "LARP_GRASS_DISTANCE",
        label: "Grass distance",
        help: "How far away grass, small plants and leaves on the ground are there. 1.6\u{d7} is the distance of a Series X. Where there is much grass, 2\u{d7} costs about 3 ms a picture and 3\u{d7} about 6.",
        values: &[("0", "Game's own"), ("1.6", "1.6\u{d7}"), ("2", "2\u{d7}"), ("3", "3\u{d7}")],
        default: "1.6",
    },
    Switch {
        var: "LARP_OBJECT_ALONE",
        label: "Small objects",
        help: "How far away small things without a distant model are there: fountains, benches, signs. Other small things come as early as on a Series X. Goes back while card memory is short.",
        values: &[("0", "Game's own"), ("1.5", "1.5\u{d7}"), ("2", "2\u{d7}"), ("3", "3\u{d7}")],
        default: "2",
    },
    Switch {
        var: "LARP_CSM_REACH",
        label: "Sun shadow distance",
        help: "How far away the sun's shadows are drawn. With the game's own, shaded places in the distance are light at sunset and go dark as you come closer.",
        values: &[("0", "Game's own"), ("240", "240 m"), ("320", "320 m"), ("480", "480 m")],
        default: "320",
    },
    Switch {
        var: "LARP_MIP_FADE",
        label: "Fade in detail",
        help: "Blends finer textures in over a moment instead of switching to them at once.",
        values: OFF_ON,
        default: "1",
    },
    Switch {
        var: "LARP_DRIVING_DETAIL",
        label: "Detail while driving",
        help: "Loads detail ahead of the car, so streets are sharp when you get there.",
        values: OFF_ON,
        default: "1",
    },
    Switch {
        var: "LARP_AIM_VIGNETTE",
        label: "Dark edges while aiming",
        help: "Off: the picture does not darken at its edges while you aim or move fast.",
        values: OFF_ON,
        default: "1",
    },
    Switch {
        var: "LARP_LENS_FLARE",
        label: "Lens flare",
        help: "Off: no light spots across the picture when you look into the sun or a lamp.",
        values: OFF_ON,
        default: "1",
    },
    Switch {
        var: "LARP_CUTSCENE_BARS",
        label: "Black bars in cutscenes",
        help: "Off: the scene fills the screen. Now and then something shows that the bars were meant to hide.",
        values: OFF_ON,
        default: "1",
    },
    Switch {
        var: "LARP_FG_HUDLESS",
        label: "Clean frames for generation",
        help: "Generates frames from the picture without the HUD so the HUD stays sharp. Turn off if the HUD ghosts.",
        values: OFF_ON,
        default: "1",
    },
    Switch {
        var: AIM_SPEED,
        label: "Aiming sensitivity",
        help: "Mouse speed while aiming down sights, as a share of the normal mouse speed.",
        values: &[
            ("0.5", "0.5\u{d7}"), ("0.7", "0.7\u{d7}"), ("0.75", "0.75\u{d7}"), ("1.0", "1\u{d7}"), ("1.25", "1.25\u{d7}"), ("1.5", "1.5\u{d7}"),
            ("2.0", "2\u{d7}"),
        ],
        default: "1.0",
    },
    Switch {
        var: "LARP_WALK_KEY",
        label: "Walk key",
        help: "Hold this key to walk slowly with the keyboard.",
        values: &[("off", "None"), ("G", "G"), ("Z", "Z"), ("X", "X"), ("C", "C")],
        default: "off",
    },
    Switch {
        var: "LARP_WALK_SCALE",
        label: "Walk speed",
        help: "How far the walk key tilts the stick. Lower is slower.",
        values: &[("0.2", "20%"), ("0.3", "30%"), ("0.4", "40%"), ("0.5", "50%"), ("0.6", "60%")],
        default: "0.4",
    },
    Switch {
        var: "LARP_MENU_KEY",
        label: "Menu key",
        help: "The key that opens and closes this window.",
        values: OWN_KEYS,
        default: "F10",
    },
    Switch {
        var: "LARP_PANEL_KEY",
        label: "Performance counter key",
        help: "The key that shows, resizes and hides the performance counter.",
        values: OWN_KEYS,
        default: "F9",
    },
    Switch {
        var: "LARP_SHOT_KEY",
        label: "Screenshot key",
        help: "The key that saves a picture of the game.",
        values: OWN_KEYS,
        default: "F11",
    },
    Switch {
        var: "LARP_LMB_MELEE",
        label: "Left click melee",
        help: "Without TrueKeys: hit with the left mouse button when unarmed.",
        values: OFF_ON,
        default: "0",
    },
];

/// What this run changed of [`SWITCHES`]: the variables keep what the run started with.
static EDITED: Mutex<BTreeMap<&'static str, &'static str>> = Mutex::new(BTreeMap::new());

fn same(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
        || matches!((a.parse::<f64>(), b.parse::<f64>()), (Ok(a), Ok(b)) if (a - b).abs() < 1e-6)
}

impl Switch {
    fn index(&self, value: &str) -> Option<usize> {
        let value = match value.trim() {
            v if self.values.len() == 2 && v.eq_ignore_ascii_case("on") => "1",
            v if self.values.len() == 2 && v.eq_ignore_ascii_case("off") => "0",
            v => v,
        };
        self.values.iter().position(|(v, _)| same(v, value))
    }

    fn default(&self) -> usize {
        self.index(self.default).unwrap_or(0)
    }

    fn running(&self, var: Option<&str>) -> Option<usize> {
        match var {
            Some(v) if !v.trim().is_empty() => self.index(v),
            _ => Some(self.default()),
        }
    }

    fn when(&self) -> Takes {
        if self.var == AIM_SPEED || self.var == VIEW_DISTANCE && super::live() { Takes::Now } else { Takes::Start }
    }

    fn row(&self, var: Option<&str>, edited: Option<&str>) -> ExtraRow {
        let running = self.running(var);
        let now = edited.and_then(|v| self.index(v)).or(running);
        let mut options: Vec<String> = self.values.iter().map(|(_, name)| (*name).to_owned()).collect();
        // A value typed by hand is shown as it is and stays until another is chosen.
        let value = now.unwrap_or_else(|| {
            options.push(var.unwrap_or_default().trim().to_owned());
            options.len() - 1
        });
        ExtraRow {
            key: self.var,
            label: self.label.to_owned(),
            help: self.help.to_owned(),
            options,
            value: value as u16,
            default: self.default() as u16,
            control: if self.values.len() == 2 { Control::Toggle } else { Control::Choice },
            when: self.when(),
            pending: self.when() == Takes::Start && edited.is_some() && now != running,
            locked: None,
            group: "Other",
        }
    }

    /// As the launcher keeps it: the default takes the key out.
    fn keep(&self, doc: &mut LmbDocument, value: &str) {
        if self.var == VIEW_DISTANCE {
            doc.remove("overrides", self.var);
            doc.set("graphics", "view_distance", LmbValue::Str(value.to_owned()));
        } else if value == self.default {
            doc.remove("overrides", self.var);
        } else {
            doc.set("overrides", self.var, LmbValue::Str(value.to_owned()));
        }
    }
}

/// The order a start option's values stand in the window: numbers from low
/// to high and off before on, other lists as they are.
fn order(o: &extra::Start) -> Vec<usize> {
    let mut at: Vec<usize> = (0..o.values.len()).collect();
    let rank = |i: usize| match o.values[i].0 {
        "off" => Some(0.0),
        "on" => Some(1.0),
        v => v.parse::<f64>().ok(),
    };
    if at.iter().all(|&i| rank(i).is_some()) {
        at.sort_by(|&a, &b| rank(a).unwrap_or(0.0).total_cmp(&rank(b).unwrap_or(0.0)));
    }
    at
}

fn place(order: &[usize], value: usize) -> u16 {
    order.iter().position(|&i| i == value).unwrap_or(0) as u16
}

fn start_control(o: &extra::Start) -> Control {
    if matches!(o.key, "panel_scale" | "panel_opacity" | "sensitivity") {
        Control::Slider
    } else if o.values.len() == 2 && o.values.iter().all(|(v, _)| matches!(*v, "0" | "1" | "on" | "off")) {
        Control::Toggle
    } else {
        Control::Choice
    }
}

fn start_row(s: &State, i: usize) -> ExtraRow {
    let o = &extra::STARTS[i];
    let order = order(o);
    let when = if extra::live(o) { Takes::Now } else { Takes::Start };
    let (label, help) = look::start_words(o);
    ExtraRow {
        key: o.key,
        label,
        help,
        options: order.iter().map(|&v| extra::name(o.values[v].1).to_owned()).collect(),
        value: place(&order, extra::current(s, i)),
        default: place(&order, extra::default_of(o)),
        control: start_control(o),
        when,
        pending: when == Takes::Start && s.menu.edited.contains(o.key),
        locked: extra::fixed(i).then_some(LockReason::Launch),
        group: "Other",
    }
}

fn group(key: &str) -> &'static str {
    if super::overlay::untested(key) {
        ["Quality", "Shadows and ray tracing", "Textures and distance", "Water and clouds"][look::untested_tab(key)]
    } else {
        "Other"
    }
}

fn opt_row(s: &State, o: usize) -> ExtraRow {
    let opt = &s.opts[o];
    let when = takes(opt.when(s.live));
    let mut options: Vec<String> =
        std::iter::once(opt.display_text(None)).chain((0..opt.def.choices.len()).map(|i| opt.display_text(Some(i)))).collect();
    let value = match chosen(opt) {
        None => 0,
        Some(text) => match opt.def.choices.iter().position(|c| c.text == text) {
            Some(i) => i + 1,
            None => {
                options.push(text.to_owned());
                options.len() - 1
            }
        },
    };
    ExtraRow {
        key: opt.def.key,
        label: menu::setting_label(opt.def).to_owned(),
        help: menu::setting_about(opt.def).to_owned(),
        options,
        value: value as u16,
        default: 0,
        control: Control::Choice,
        when,
        pending: when == Takes::Start && opt.wanted != opt.running,
        locked: menu::opt_lock(s, o),
        group: group(opt.def.key),
    }
}

fn console_row(s: &State) -> ExtraRow {
    let running = crate::console::current() == crate::console::Console::SeriesS;
    let chosen = menu::series_s(s);
    ExtraRow {
        key: CONSOLE,
        label: larp_core::i18n::text("look.console.label").to_owned(),
        help: larp_core::i18n::text("look.console.about").to_owned(),
        options: vec!["Xbox Series X".to_owned(), "Xbox Series S".to_owned()],
        value: u16::from(chosen),
        default: 0,
        control: Control::Choice,
        when: Takes::Start,
        pending: !menu::console_fixed() && chosen != running,
        locked: menu::console_fixed().then_some(LockReason::Launch),
        group: "Other",
    }
}

fn shown_opt(s: &State, o: usize, switches: bool) -> bool {
    let opt = &s.opts[o];
    // The view distance is the same number, and gives way to this option when it is set.
    let twice = switches && opt.def.key == "lod_scale" && chosen(opt).is_none();
    !twice && !linked(opt.def.key) && !WITHOUT_READER.contains(&opt.def.key)
}

fn shown_start(key: &str) -> bool {
    !NOT_SHOWN.contains(&key) && !linked_value(key)
}

pub(super) fn rows() -> Extras {
    let guard = state();
    let Some(s) = guard.as_ref() else {
        return Extras::default();
    };
    let switches = lmb_config::active_path().is_some();
    let edited = EDITED.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let kept = SWITCHES
        .iter()
        .filter(|_| switches)
        .filter(|w| w.var != VIEW_DISTANCE || !s.opts.iter().any(|o| o.def.key == "lod_scale" && chosen(o).is_some()))
        .map(|w| w.row(std::env::var(w.var).ok().as_deref(), edited.get(w.var).copied()));
    Extras::new(
        (0..extra::STARTS.len())
            .filter(|&i| shown_start(extra::STARTS[i].key))
            .map(|i| start_row(s, i))
            .chain([console_row(s)])
            .chain(kept)
            .chain((0..s.opts.len()).filter(|&o| shown_opt(s, o, switches)).map(|o| opt_row(s, o))),
    )
}

pub(super) fn set(key: &str, value: u16, keep: bool) -> Result<Takes, HostError> {
    let to = usize::from(value);
    if let Some(w) = SWITCHES.iter().find(|w| w.var == key) {
        return set_switch(w, to, keep);
    }
    let mut guard = state();
    let s = guard.as_mut().ok_or(HostError::Unavailable)?;
    if key == CONSOLE {
        if menu::console_fixed() || to > 1 {
            return Err(HostError::Rejected);
        }
        if keep && (to == 1) != menu::series_s(s) {
            menu::switch_console(s);
        }
        return Ok(Takes::Start);
    }
    if let Some(i) = extra::start(key).filter(|_| shown_start(key)) {
        return set_start(s, i, to, keep);
    }
    let o = s.opts.iter().position(|o| o.def.key == key).ok_or(HostError::Unavailable)?;
    if to > s.opts[o].def.choices.len() || menu::opt_lock(s, o).is_some() {
        return Err(HostError::Rejected);
    }
    let when = takes(menu::apply_pick(s, o, menu::pick(to)));
    if keep {
        let opt = &s.opts[o];
        let text = opt.wanted.map_or("default", |i| opt.def.choices[i].text);
        let def = opt.def;
        println!("settings       menu: {} -> {text}", def.key);
        match lmb_config::active_path() {
            Some(lmb) => {
                s.file.set(def.key, text, def.page);
                drop(guard);
                lmb_config::update_async(&lmb, |doc| lmb_config::set_game_setting(doc, def.key, text))
                    .map_err(|_| HostError::Io)?;
            }
            None => menu::persist_pick(s, o).map_err(|_| HostError::Io)?,
        }
    }
    Ok(when)
}

fn set_start(s: &mut State, i: usize, to: usize, keep: bool) -> Result<Takes, HostError> {
    let o = &extra::STARTS[i];
    let at = *order(o).get(to).ok_or(HostError::Rejected)?;
    if extra::fixed(i) {
        return Err(HostError::Rejected);
    }
    if keep {
        extra::set(s, i, at);
    } else if o.key.starts_with("panel_") {
        larp_gpu::overlay::panels::set(o.key, o.values[at].0);
    }
    Ok(if extra::live(o) { Takes::Now } else { Takes::Start })
}

/// The rows of the keys no two of which may be the same.
const OWN_KEY_VARS: [&str; 3] = ["LARP_MENU_KEY", "LARP_PANEL_KEY", "LARP_SHOT_KEY"];

/// The other key row on `value`, and the key it gets for it: the one this row leaves.
fn trade(w: &Switch, value: &str, now: impl Fn(&Switch) -> &'static str) -> Option<(&'static Switch, &'static str)> {
    if !OWN_KEY_VARS.contains(&w.var) {
        return None;
    }
    let other = SWITCHES.iter().find(|o| o.var != w.var && OWN_KEY_VARS.contains(&o.var) && now(o) == value)?;
    Some((other, now(w)))
}

fn set_switch(w: &'static Switch, to: usize, keep: bool) -> Result<Takes, HostError> {
    let (value, _) = *w.values.get(to).ok_or(HostError::Rejected)?;
    if keep {
        let edited = EDITED.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let now = |o: &Switch| {
            let var = std::env::var(o.var).ok();
            let at = edited.get(o.var).and_then(|v| o.index(v)).or_else(|| o.running(var.as_deref()));
            o.values[at.unwrap_or_else(|| o.default())].0
        };
        if let Some((other, key)) = trade(w, value, now) {
            keep_switch(other, key)?;
        }
        keep_switch(w, value)?;
    }
    Ok(w.when())
}

fn keep_switch(w: &'static Switch, value: &'static str) -> Result<(), HostError> {
    let lmb = lmb_config::active_path().ok_or(HostError::Unavailable)?;
    lmb_config::update_async(&lmb, |doc| w.keep(doc, value)).map_err(|_| HostError::Io)?;
    EDITED.lock().unwrap_or_else(|e| e.into_inner()).insert(w.var, value);
    println!("settings       menu: {} -> {value}", w.var);
    if w.var == AIM_SPEED
        && let Ok(share) = value.parse::<f32>()
    {
        crate::modules::gameinput::mouse::set_ads_sensitivity(share);
    }
    if w.var == VIEW_DISTANCE
        && let Ok(scale) = value.parse::<f32>()
    {
        super::LOD_CHOSEN.store(scale.to_bits(), Ordering::Relaxed);
        super::lod_want(Some(f64::from(scale)));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn switch(var: &str) -> &'static Switch {
        SWITCHES.iter().find(|w| w.var == var).expect("switch")
    }

    #[test]
    fn every_switch_has_its_default_among_its_values() {
        for w in SWITCHES {
            assert!(w.index(w.default).is_some(), "{}", w.var);
            assert_eq!(w.row(None, None).value, w.row(None, None).default, "{}", w.var);
        }
    }

    #[test]
    fn two_keys_trade_places() {
        let stock = |o: &Switch| o.values[o.default()].0;
        let (other, key) = trade(switch("LARP_PANEL_KEY"), "F10", stock).expect("the menu has it");
        assert_eq!((other.var, key), ("LARP_MENU_KEY", "F9"));
        assert!(trade(switch("LARP_PANEL_KEY"), "F1", stock).is_none());
        assert!(trade(switch("LARP_WALK_KEY"), "G", stock).is_none());
        for ((value, name), (_, known)) in OWN_KEYS.iter().zip(larp_ingame_ui::keys::CHOICES) {
            assert_eq!((*value, *name), (known, known));
        }
    }

    #[test]
    fn a_switch_shows_the_running_value_and_waits_for_the_next_start() {
        let w = switch("LARP_WALK_SCALE");
        assert_eq!(w.row(Some("0.40"), None).value, 2);
        let changed = w.row(Some("0.4"), Some("0.6"));
        assert_eq!((changed.value, changed.pending), (4, true));
        assert!(!w.row(Some("0.4"), Some("0.4")).pending);
        let own = w.row(Some("0.47"), None);
        assert_eq!((own.text(), own.options.len()), ("0.47", 6));
    }

    #[test]
    fn switches_are_kept_where_the_launcher_reads_them() {
        let mut doc = LmbDocument::new();
        let walk = switch("LARP_WALK_KEY");
        walk.keep(&mut doc, "Z");
        assert_eq!(doc.get_str("overrides", "LARP_WALK_KEY").as_deref(), Some("Z"));
        walk.keep(&mut doc, "off");
        assert_eq!(doc.get_str("overrides", "LARP_WALK_KEY"), None);
        switch(VIEW_DISTANCE).keep(&mut doc, "1.50");
        assert_eq!(doc.get_str("graphics", "view_distance").as_deref(), Some("1.50"));
    }

    #[test]
    fn numbers_stand_from_low_to_high_and_off_before_on() {
        let names = |key: &str| {
            let o = &extra::STARTS[extra::start(key).expect("start")];
            order(o).into_iter().map(|i| o.values[i].0).collect::<Vec<_>>()
        };
        assert_eq!(names("panel_opacity"), ["0", "25", "50", "75", "100"]);
        assert_eq!(names("sensitivity"), ["0.25", "0.5", "0.75", "1", "1.25", "1.5", "2", "3"]);
        assert_eq!(names("advisor"), ["0", "1"]);
        assert_eq!(names("mixed_input"), ["off", "on"]);
        assert_eq!(names("vehicle_auto_center"), ["1", "auto", "0"]);
        assert_eq!(start_control(&extra::STARTS[extra::start("advisor").unwrap()]), Control::Toggle);
    }

    #[test]
    fn no_option_shows_twice_and_none_without_a_reader() {
        for key in ["upscaler", "upscaler_mode", "motion_blur", "motion_blur_scale", "resolution", "rr_mode"] {
            assert!(linked(key), "{key}");
        }
        for key in ["prompts", "ds_triggers", "fg_backend", "display_mode", "depth_of_field", "panel_shown"] {
            assert!(!shown_start(key), "{key}");
        }
        for key in ["sensitivity", "invert_y", "panel_scale", "panel_opacity", "stretch", "controls"] {
            assert!(shown_start(key), "{key}");
        }
        for key in WITHOUT_READER {
            let def = larp_game::settings::SETTINGS.iter().find(|d| d.key == key).expect("still in the files");
            assert!(def.about.contains("no reader"), "{key}");
        }
        for def in larp_game::settings::SETTINGS.iter().filter(|d| d.about.contains("no reader")) {
            assert!(WITHOUT_READER.contains(&def.key), "{}", def.key);
        }
    }
}
