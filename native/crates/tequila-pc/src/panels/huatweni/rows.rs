//! The settings window's rows out of the options of this way to run the game: which are shown, what they are called in plain words, and how
//! their choices stand.
use larp_game::settings::{Setting, Target, When as Counts};
use larp_ingame_ui::extra::ExtraRow;
use larp_ingame_ui::host::LockReason;
use larp_ingame_ui::settings::{Control, placed};
use larp_ingame_ui::{HostError, When};

use crate::settings::{self, Shown, when_of};

/// Options nothing reads, that only tests want, that belong to another counter than ours, or that need what we do not offer.
const NOT_SHOWN: &[&str] = &[
    "desired_fps", "graphics_quality_preset", "texture_quality", "sharpen_intensity", "grass_lod", "leave_out", "panel_side", "panel_scale",
    "panel_opacity", "neural_rendering", "neural_rendering_scale", "hw_rt_host", "hw_rt_positions", "hw_rt_compact",
];

/// What the options are called, and what they do. (One that is not here has its own words.)
const WORDS: &[(&str, &str, &str)] = &[
    ("display_mode", "Window mode", "Borderless fills the screen and lets you switch to other programs at once. Alt+Enter changes it while you play."),
    ("hdr", "HDR", "Brighter lights and more colours on an HDR screen. HDR must be on in Windows."),
    ("hdr_peak_brightness", "HDR peak brightness", "How bright the brightest spots may get. Set what your screen can do."),
    ("hdr_black_level", "HDR black level", "How dark the shadows get in HDR. Lower is darker."),
    ("hdr_brightness", "HDR brightness", "How bright the whole picture is in HDR."),
    ("hdr_paper_white", "HDR brightness of the HUD", "How bright the HUD, the menus and this window are in HDR."),
    ("hdr_brightness_multiplier", "HDR scene brightness", "Makes the game's picture brighter or darker in HDR. The HUD stays as it is."),
    ("hdr_peak_nits", "HDR limit", "The brightest the picture is made for. Display takes what your screen reports."),
    ("frame_rate", "Frame rate limit", "The most frames a second the game draws. Generated frames come on top."),
    ("upscaler", "Upscaler", "Draws a smaller picture and makes a sharp large one of it. DLSS is for NVIDIA RTX cards, FSR and XeSS run on every card."),
    ("upscaler_mode", "Upscaler quality", "How small the picture is before the upscaler makes it large. Performance is faster, Quality is sharper."),
    ("upscaler_sharpening", "Sharpening", "How much the upscaled picture is sharpened."),
    ("upscaler_sharpener", "Sharpening method", "RCAS avoids bright edges, CAS brings out small details. Only with DLSS."),
    ("ray_reconstruction", "Ray Reconstruction", "Cleaner reflections and shadows from ray tracing. Needs an RTX card and DLSS."),
    ("rr_preset", "Ray Reconstruction model", "Which of NVIDIA's models is used. Auto picks the right one for the upscaler quality."),
    ("beer_rr", "Sharper reflections", "Sharper ray-traced reflections on water, wet roads, glass and cars. Needs an RTX card, DLSS and Ray Reconstruction."),
    ("dlss_preset", "DLSS model", "Which of NVIDIA's models is used. K suits older RTX cards, M newer ones."),
    ("fsr4_int8", "FSR 4 for older cards", "Uses your own FSR 4 file from the folder fsr4-int8 beside settings.ini."),
    ("frame_generation", "Frame generation", "Puts extra frames between the drawn ones, which looks smoother. 2\u{d7} is one extra frame each."),
    ("frame_generator", "Frame generation method", "Who makes the extra frames. DLSS needs an RTX 40 or 50 card, FSR runs on every card."),
    ("reflex", "NVIDIA Reflex", "The game reacts faster to your input. Boost also keeps the card at full speed. NVIDIA cards only."),
    ("frame_warp", "Frame Warp", "Experimental. Moves the finished picture with your aim, so it feels faster. Edges can smear."),
    ("frame_warp_reach", "Frame Warp reach", "How far a picture may be turned. Higher values smear more at the edges."),
    ("texture_detail", "Texture detail", "Lower it when the card's memory is full: each step frees a lot of it."),
    ("depth_of_field", "Depth of field", "Off: nothing in the distance is blurred on purpose."),
    ("first_person", "First person", "See through the character's eyes, on foot and in cars. F7 changes it too."),
    ("first_person_fov", "First person field of view", "How wide you see in first person."),
    ("vignette", "Dark corners", "Off: the corners of the picture are not darkened."),
    ("aim_vignette", "Dark edges while aiming", "Off: the picture does not darken at its edges while you aim or move fast."),
    ("dark_edges", "Dark screen edges", "Off: the sides of the picture are not darkened."),
    ("darkening_strength", "Strength of dark edges", "How much the edges and the overlay darken the picture."),
    ("screen_overlay", "Screen texture", "Off: no dirt or grain lies over the picture."),
    ("heat_haze", "Heat haze", "Off: the air over hot ground does not shimmer."),
    ("lens_flare", "Lens flare", "Off: no light spots across the picture when you look into the sun or a lamp."),
    ("draw_scale", "View distance", "Keeps detailed objects, plants and textures farther away. Higher values cost frame rate and card memory."),
    ("crowd_density", "People on the streets", "Fewer people take work off the processor."),
    ("traffic_density", "Cars on the streets", "Fewer cars take work off the processor."),
    ("scaling_mode", "Game's own render size", "How large the game draws by itself. Counts only while no upscaler is on."),
    ("taa", "Smooth edges (TAA)", "The game's own smoothing over several frames. The upscalers need it and turn it on again."),
    ("motion_blur", "Motion blur", "Off: the picture stays sharp while the view moves."),
    ("motion_blur_limit", "Longest motion blur", "How long a blur may get."),
    ("motion_blur_scale", "Motion blur strength", "How strong the blur is. 1 is the game's own."),
    ("gamma", "Gamma", "Brightness of the middle tones. 15 is the game's own."),
    ("exposure", "Brightness", "Makes the picture brighter or darker. The HUD stays as it is."),
    ("shadow_lift", "Lighter shadows", "Makes only the dark parts of the picture lighter. Not in HDR."),
    ("sync_interval", "Refreshes per frame", "How many screen refreshes a frame stays. Counts only without a frame rate limit."),
    ("pace", "Even frames", "Every frame stays for the same number of screen refreshes. Auto takes as few as this PC keeps up with."),
    ("rain_fix", "Rain fix", "Shows falling rain where it was missing. Missions and cutscenes keep their own rain."),
    ("weather", "Weather", "Rain: wet weather brings real rain. Varied: all kinds of weather in turn."),
    ("perf_alerts", "Performance hints", "Auto: a short message says when a full card, too little memory or shader work costs you frames."),
    ("hud_placement", "Radar place", "On screens wider than 16:9: the radar beside the rest of the HUD, or at the edge of the screen."),
    ("hud_scale", "Radar size", "How large the radar is."),
    ("ray_tracing", "Ray tracing", "Real light, shadows and reflections. Off is faster, and rooms are darker."),
    ("distant_rt_shadows", "Distant ray-traced shadows", "Off: lamps far away throw no shadows, which is a little faster."),
    ("water_light", "Light in water", "Off: water is darker and bluer, and a little faster."),
    ("light_estimate", "Estimated light", "Brightens rooms and shade when ray tracing is off."),
    ("neutral_probe", "Even grey light", "The same faint light everywhere instead of the estimated one. Only with ray tracing off."),
    ("reflection_estimate", "Estimated reflections", "Reflections show roughly what is around. Only with ray tracing off."),
    ("fog_cap", "Fog glow", "How bright fog may glow. Only with ray tracing off."),
    ("mirror_light", "Light in mirrors", "How bright the room in a mirror is. Only with ray tracing off."),
    ("mip_bias", "Texture sharpness", "Below zero textures are sharper and may flicker. Stable is the calm middle."),
    ("adapter", "Graphics card", "Which card draws the game, if the PC has more than one."),
    ("skip_intro", "Skip the videos at the start", "On leaves out the videos before the menu. All also leaves out the menu's moving pictures."),
    ("skip_start", "Go straight into the game", "Presses A for you until the world is there."),
    ("dark_title", "Dark title bar", "Auto follows Windows."),
    ("keep_awake", "Keep the screen on", "The screen does not go dark while you play."),
    ("pause_idle", "Save power when paused", "After this time in the pause menu the game slows down until you touch something."),
    ("record_side", "Drawing goes first", "The threads that draw go before the game's other work."),
    ("screenshot_folder", "Screenshot folder", "Where your screenshots go."),
    ("dsp_gain", "Volume of rooms and loudspeakers", "How loud echoes and the loudspeakers of the game's world are."),
    ("aspect_ratio", "Picture shape", "The shape of the picture at 1440 lines: 21:9 is 3440 by 1440."),
    ("supersampling", "Supersampling", "Draws a larger picture and shrinks it, which is sharper and slower. Up to 4K."),
    ("stretch", "Fill the window", "Stretches the picture when the window has another shape, instead of black bars."),
    ("pause_bars", "Black bars beside the pause menu", "On screens wider than 16:9. Off shows the world there."),
    ("cutscene_bars", "Black bars in cutscenes", "Off: the scene fills the screen."),
    ("preload_workers", "Threads for shaders", "How many threads prepare shaders before the game starts. Auto leaves two of the processor free."),
    ("nvapi_cvv", "Faster way to card memory", "For RTX 20 cards and older versions of Windows. Changes nothing where Windows does it by itself."),
    ("tree_quality", "Trees", "How finely trees are drawn."),
    ("async_compute_enabled", "Work side by side", "Lets the card do two kinds of work at once."),
    ("lod_scale", "Distance of detail", "How far away objects keep their fine models."),
    ("map_msaa", "Smooth map edges", "Smooths the edges on the map."),
    ("vrs_enabled", "Coarser shading where unseen", "Saves the card work where you hardly see it."),
];

fn words(def: &Setting) -> (String, String) {
    if let Some(&(_, label, help)) = WORDS.iter().find(|(key, ..)| *key == def.key) {
        return (label.into(), help.into());
    }
    let help = def.about.replace("The title's", "The game's").replace("the title's", "the game's").replace("The title", "The game").replace("the title", "the game");
    (def.label.into(), help)
}

/// With a large letter in front.
pub(super) fn large(word: &str) -> String {
    let mut letters = word.chars();
    letters.next().map_or_else(String::new, |first| first.to_uppercase().chain(letters).collect())
}

fn name(def: &Setting, text: &str) -> String {
    let with = |unit: &str| format!("{text} {unit}");
    match (def.key, text) {
        ("frame_rate", _) => with("FPS"),
        ("hdr_peak_brightness" | "hdr_paper_white", _) => with("nits"),
        ("hdr_peak_nits", "Display") => "Screen's own".into(),
        ("hdr_peak_nits", _) => with("nits"),
        ("first_person_fov", _) => with("\u{b0}").replace(' ', ""),
        ("upscaler", "off") => "Off (the game's own)".into(),
        ("frame_generation", "2x" | "3x" | "4x") | ("hdr_brightness_multiplier", _) => text.replace('x', "\u{d7}"),
        ("frame_warp_reach", _) => with("\u{b0}").replace(' ', ""),
        ("texture_detail", "full") => "Full".into(),
        ("texture_detail", "1 level down") => "Medium".into(),
        ("texture_detail", "2 levels down") => "Low".into(),
        ("taa", "0") => "Off".into(),
        ("taa", "1") => "On".into(),
        ("taa", "2") => "Stronger".into(),
        ("ray_tracing", "hardware") => "On".into(),
        ("ray_tracing", "software") => "On (software)".into(),
        ("screenshot_folder", "tequila") => "Beside your saves".into(),
        ("screenshot_folder", "pictures") => "Pictures".into(),
        ("screenshot_folder", "captures") => "Videos, Captures".into(),
        ("pace", "1" | "2" | "4") => with(if text == "1" { "refresh" } else { "refreshes" }),
        ("weather", "game") => "Game's own".into(),
        ("darkening_strength", "custom") => "By its own options".into(),
        ("supersampling", "1.25" | "1.5" | "2") => format!("{text}\u{d7}"),
        ("adapter", _) => format!("Card {}", text.trim_start_matches('#')),
        (_, "dlss" | "fsr" | "rcas" | "cas" | "vram" | "k" | "j" | "l" | "m" | "d" | "e" | "f") => text.to_uppercase(),
        (_, "xess") => "XeSS".into(),
        _ => large(text),
    }
}

/// What it is called where nothing is chosen and the usual is none of the choices.
fn usual(o: &Shown) -> String {
    match (o.def.key, o.usual.as_str()) {
        ("rain_fix", _) => "As in the launcher".into(),
        ("adapter", _) => "Windows chooses".into(),
        (_, "" | "game") => "Game's own".into(),
        _ if o.def.target.in_block() => format!("Game's own ({})", name(o.def, &o.usual)),
        _ => "Automatic".into(),
    }
}

/// How an option's choices stand in the window: which is where, and which is the usual one.
#[derive(Debug, PartialEq)]
struct Order {
    /// In front of the choices is one of its own for "nothing chosen".
    lead: bool,
    /// The choices by their places in the option.
    choices: Vec<usize>,
    default: usize,
}

fn number(text: &str) -> Option<f64> {
    let text = text.trim_end_matches(['%', 'x']).trim_start_matches('+');
    match text.split_once('/') {
        Some((a, b)) => Some(a.parse::<f64>().ok()? / b.parse::<f64>().ok().filter(|b| *b != 0.0)?),
        None => text.parse().ok(),
    }
}

impl Order {
    fn of(def: &Setting, usual: &str) -> Order {
        let mut choices: Vec<usize> = (0..def.choices.len()).filter(|&i| (def.key, def.choices[i].text) != ("perf_alerts", "always")).collect();
        // From low to high, off first, then what is no number, as it stands.
        let rank = |&i: &usize| match def.choices[i].text {
            "off" => (0, 0.0),
            text => number(text).map_or((if def.choices.len() == 2 && text == "on" { 2 } else { 1 }, 0.0), |n| (2, n)),
        };
        // (A list of names has an order of its own.)
        if choices.iter().filter(|i| rank(i).0 != 1).count() * 2 > choices.len() || choices.len() == 2 {
            choices.sort_by(|a, b| rank(a).0.cmp(&rank(b).0).then(rank(a).1.total_cmp(&rank(b).1)));
        } else if let Some(off) = choices.iter().position(|i| def.choices[*i].text == "off") {
            let off = choices.remove(off);
            choices.insert(0, off);
        }
        let same = |i: &usize| {
            let text = def.choices[*i].text;
            text.eq_ignore_ascii_case(usual) || matches!((number(text), number(usual)), (Some(a), Some(b)) if (a - b).abs() < 1e-6)
        };
        match choices.iter().position(same) {
            Some(default) => Order { lead: false, choices, default },
            None => Order { lead: true, choices, default: 0 },
        }
    }

    fn at(&self, pick: Option<usize>) -> usize {
        pick.and_then(|p| self.choices.iter().position(|&c| c == p)).map_or(self.default, |at| at + usize::from(self.lead))
    }

    /// (The usual one is no choice of its own: a later version may have another.)
    fn pick(&self, at: usize) -> Result<Option<usize>, HostError> {
        if at == self.default {
            return Ok(None);
        }
        self.choices.get(at - usize::from(self.lead)).map(|&c| Some(c)).ok_or(HostError::Rejected)
    }
}

fn group(key: &str) -> &'static str {
    match key {
        "record_side" | "preload_workers" | "nvapi_cvv" | "keep_awake" => "This way to run the game",
        "dsp_gain" => "Sound",
        k if k.contains("shadow") || k.starts_with("rt_") => "Shadows and ray tracing",
        k if k.starts_with("water") || k.starts_with("volumetrics") => "Water and clouds",
        k if k.starts_with("tex_") || ["lod", "texture", "mip", "cull", "decoration"].iter().any(|part| k.contains(part)) => "Textures and distance",
        _ => "Quality",
    }
}

fn counts(when: Counts) -> When {
    match when {
        Counts::Now => When::Now,
        Counts::Reset => When::Reset,
        Counts::Start(_) => When::Start,
    }
}

fn row(o: &Shown) -> ExtraRow {
    let def = o.def;
    let (label, mut help) = words(def);
    if let Some(now) = status(o) {
        help = format!("{help} {now}");
    }
    let when = counts(when_of(def));
    if let Some((value, _)) = &o.fixed {
        let only = vec![name(def, value)];
        return ExtraRow { key: def.key, label, help, options: only, value: 0, default: 0, control: Control::Choice, when, pending: false, locked: Some(LockReason::Launcher), group: group(def.key) };
    }
    let order = Order::of(def, &o.usual);
    let names = order.choices.iter().map(|&c| name(def, def.choices[c].text));
    let options: Vec<String> = order.lead.then(|| usual(o)).into_iter().chain(names).collect();
    let switch = options.len() == 2 && options[0] == "Off" && options[1] == "On";
    let numbers = !order.lead && options.len() > 5 && order.choices.iter().filter(|&&c| number(def.choices[c].text).is_some()).count() + 1 >= options.len();
    ExtraRow {
        key: def.key,
        label,
        help,
        value: order.at(o.pick) as u16,
        default: order.default as u16,
        control: if switch { Control::Toggle } else if numbers { Control::Slider } else { Control::Choice },
        options,
        when,
        pending: when == When::Start && order.at(o.pick) != order.at(o.running),
        locked: None,
        group: group(def.key),
    }
}

/// How it stands now, where that may be another thing than what was chosen.
fn status(o: &Shown) -> Option<String> {
    use crate::render::upscaler::Who;
    use crate::render::{hdr, upscaler};
    if o.def.key.starts_with("hdr_") && !hdr::on() {
        return Some("HDR is off now, so this does nothing yet.".into());
    }
    if o.def.target != Target::Upscaler {
        return None;
    }
    let now = match upscaler::who() {
        Who::Own => "the game's own",
        Who::Dlss => "DLSS",
        Who::Fsr => "FSR",
        Who::Xess => "XeSS",
    };
    Some(format!("Running now: {now}."))
}

fn wanted(def: &Setting) -> bool {
    !(def.at_launch() || def.ini_only() || NOT_SHOWN.contains(&def.key))
}

pub(super) fn all() -> Vec<ExtraRow> {
    let shown = settings::shown();
    // (Those a tab names first: of the many others the last ones would be left out, if there were ever too many.)
    let (named, others): (Vec<_>, Vec<_>) = shown.iter().filter(|o| wanted(o.def)).partition(|o| placed(o.def.key, true));
    named.into_iter().chain(others).map(row).collect()
}

/// A row got its option `at`. `None`: it is none of these.
pub(super) fn set(key: &str, at: usize, keep: bool) -> Option<Result<When, HostError>> {
    let shown = settings::shown();
    let o = shown.iter().find(|o| o.def.key == key)?;
    let done = Order::of(o.def, &o.usual).pick(at).and_then(|pick| {
        let done = if keep { settings::choose(o.def.key, pick) } else { settings::try_pick(o.def.key, pick) };
        done.map_err(|why| {
            tracing::warn!("settings window: {key}: {why}");
            HostError::Rejected
        })
    });
    Some(done.map(|()| counts(when_of(o.def))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use larp_game::settings::SETTINGS;

    fn shown(def: &'static Setting, pick: Option<usize>) -> Shown {
        Shown { def, usual: def.target.layer_default().unwrap_or_default().into(), pick, running: None, fixed: None }
    }

    #[test]
    fn every_choice_is_reached_and_read_back() {
        for def in SETTINGS.iter().filter(|def| wanted(def)) {
            let order = Order::of(def, def.target.layer_default().unwrap_or_default());
            let all = order.choices.len() + usize::from(order.lead);
            for at in 0..all {
                let pick = order.pick(at).unwrap();
                assert_eq!(order.at(pick), at, "{}", def.key);
            }
            assert!(order.pick(all).is_err());
            let row = row(&shown(def, None));
            assert_eq!((row.value, row.options.len()), (row.default, all), "{}", def.key);
            assert!(!row.pending);
            println!("{} | {} | {:?} | {} | {}", def.key, row.label, row.control, row.options.join(", "), row.help);
        }
    }

    #[test]
    fn nothing_of_another_program_or_of_the_workshop_is_said() {
        for def in SETTINGS.iter().filter(|def| wanted(def)) {
            let row = row(&shown(def, None));
            let all = format!("{} {} {}", row.label, row.help, row.options.join(" ")).to_lowercase();
            for word in ["tequila", "darner", "vodka", "the title", "beer", "larp_"] {
                assert!(!all.contains(word), "{}: {all}", def.key);
            }
        }
    }

    #[test]
    fn switches_have_off_first_and_numbers_go_up() {
        let of = |key: &str| row(&shown(SETTINGS.iter().find(|s| s.key == key).unwrap(), None));
        for key in ["depth_of_field", "heat_haze", "cutscene_bars", "stretch", "motion_blur"] {
            let row = of(key);
            assert!(row.options.iter().any(|o| o == "Off"), "{key}: {:?}", row.options);
        }
        assert_eq!((of("heat_haze").control, of("heat_haze").value), (Control::Toggle, 1));
        assert_eq!((of("draw_scale").control, of("draw_scale").text().to_owned()), (Control::Slider, "100%".to_owned()));
        let sharp = of("upscaler_sharpening");
        assert_eq!((sharp.options[0].as_str(), sharp.text()), ("Off", "0.2"));
    }
}
