use larp_settings::lmb_config::{LmbConfig, TomlValue};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Section {
    Core,
    Visuals,
    Advanced,
    Display,
    Hdr,
    Controls,
    DualSense,
    Audio,
    Overlay,
}

impl Section {
    pub(crate) fn title(self) -> &'static str {
        match self {
            Section::Core => "Upscaling & frame generation",
            Section::Visuals => "Visuals & Add-ons",
            Section::Advanced => "Advanced & Experimental",
            Section::Display => "Display",
            Section::Hdr => "HDR",
            Section::Controls => "Controls",
            Section::DualSense => "DualSense",
            Section::Audio => "Sound",
            Section::Overlay => "In-Game Overlay & UI",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Kind {
    Choice(&'static [(&'static str, &'static str)]),
    Toggle,
    Slider {
        min: i32,
        max: i32,
        step: i32,
        unit: &'static str,
    },
    Monitor,
    FrameRate,
    Text,
}

#[derive(Clone, Copy)]
pub(crate) struct Row {
    pub key: &'static str,
    pub title: &'static str,
    pub help: &'static str,
    pub section: Section,
    pub kind: Kind,
    pub get: fn(&LmbConfig) -> String,
    pub set: fn(&mut LmbConfig, &str),
}

fn flag(v: bool) -> String {
    if v { "on" } else { "off" }.into()
}

fn on(v: &str) -> bool {
    v == "on"
}

fn num<T: std::str::FromStr + Default>(v: &str) -> T {
    v.trim().parse().unwrap_or_default()
}

pub(crate) const FRAME_RATES: &[(&str, &str)] = &[
    ("0", "Uncapped"),
    ("30", "30 fps"),
    ("40", "40 fps"),
    ("60", "60 fps"),
    ("120", "120 fps"),
    ("144", "144 fps"),
    ("165", "165 fps"),
    ("240", "240 fps"),
    ("custom", "Custom…"),
];

pub(crate) const RESOLUTIONS: &[(&str, &str)] = &[
    ("match_monitor", "Match monitor"),
    ("1280x720", "1280×720"),
    ("1664x936", "1664×936"),
    ("1920x1080", "1920×1080"),
    ("1920x1200", "1920×1200"),
    ("2560x1080", "2560×1080"),
    ("2560x1440", "2560×1440"),
    ("2560x1600", "2560×1600"),
    ("3440x1440", "3440×1440"),
    ("3840x1600", "3840×1600"),
    ("3840x2160", "3840×2160"),
    ("5120x1440", "5120×1440"),
    ("5120x2160", "5120×2160"),
];

const MOTION_BLUR: &[(&str, &str)] = &[
    ("off", "Off"),
    ("0.25", "25%"),
    ("0.5", "50%"),
    ("0.75", "75%"),
    ("1", "100%"),
    ("1.5", "150%"),
    ("2", "200%"),
];

fn motion_blur(c: &LmbConfig) -> String {
    let game = &c.graphics.game;
    if game
        .get("motion_blur")
        .is_some_and(|v| v.eq_ignore_ascii_case("off"))
    {
        return "off".into();
    }
    let Some(raw) = game.get("motion_blur_scale").map(|v| v.trim()) else {
        return "1".into();
    };
    let Ok(scale) = raw.parse::<f32>() else {
        return "1".into();
    };
    MOTION_BLUR
        .iter()
        .find(|(v, _)| v.parse::<f32>().is_ok_and(|step| (step - scale).abs() < 0.001))
        .map_or_else(|| raw.to_string(), |(v, _)| (*v).to_string())
}

/// Rows stored as engine variables in `[overrides]`: the launcher shows the engine's default
/// when the variable is unset and drops the variable again when the default is picked.
fn ov_get(c: &LmbConfig, key: &str, default: &str) -> String {
    c.overrides.get(key).map(|v| v.trim().to_string()).filter(|v| !v.is_empty()).unwrap_or_else(|| default.into())
}

fn ov_set(c: &mut LmbConfig, key: &str, default: &str, v: &str) {
    if v.trim().is_empty() || v == default {
        c.overrides.remove(key);
    } else {
        c.overrides.insert(key.into(), v.trim().into());
    }
}

/// Volume of the bootup sound and the loading screen music in percent. The engine reads the
/// same override for the song.
pub(crate) fn music_volume(c: &LmbConfig) -> u8 {
    ov_get(c, "LARP_LOADING_SONG_VOLUME", larp_launcher::frontier::MUSIC_VOLUME).parse().unwrap_or(15).min(100)
}

const SENSITIVITY: &[(&str, &str)] = &[
    ("0.5", "0.5×"),
    ("0.75", "0.75×"),
    ("1.0", "1.0×"),
    ("1.25", "1.25×"),
    ("1.5", "1.5×"),
    ("2.0", "2.0×"),
];

const AUTO_ON_OFF: &[(&str, &str)] = &[("auto", "Auto"), ("on", "On"), ("off", "Off")];

// Share F10 labels and exact choice strings without linking the engine into the launcher.
#[allow(dead_code)]
#[path = "../../../../../crates/larp-game/src/settings.rs"]
mod engine;

const fn definition(key: &str) -> &'static engine::Setting {
    let mut i = 0;
    while i < engine::SETTINGS.len() {
        let def = &engine::SETTINGS[i];
        if def.key.len() == key.len() {
            let mut j = 0;
            while j < key.len() && def.key.as_bytes()[j] == key.as_bytes()[j] {
                j += 1;
            }
            if j == key.len() {
                return def;
            }
        }
        i += 1;
    }
    panic!("Unknown F10 key")
}

macro_rules! game_row {
    ($section:ident, $key:literal) => {{
        const DEF: &engine::Setting = definition($key);
        const VALUES: [(&str, &str); DEF.choices.len() + 1] = {
            let mut values = [("default", "Default"); DEF.choices.len() + 1];
            let mut i = 0;
            while i < DEF.choices.len() {
                let text = DEF.choices[i].text;
                values[i + 1] = (text, text);
                i += 1;
            }
            values
        };
        Row {
            key: $key,
            title: DEF.label,
            help: DEF.about,
            section: Section::$section,
            kind: Kind::Choice(&VALUES),
            get: |c| c.graphics.game.get($key).cloned().unwrap_or_else(|| "default".into()),
            set: |c, v| {
                if v == "default" {
                    c.graphics.game.remove($key);
                } else {
                    c.graphics.game.insert($key.into(), v.into());
                }
            },
        }
    }};
}

fn ui_value(c: &LmbConfig, key: &str, fallback: &str) -> String {
    match c.extra_keys.get("ui").and_then(|m| m.get(key)) {
        Some(TomlValue::Str(v)) => v.clone(),
        _ => fallback.into(),
    }
}

fn set_ui_value(c: &mut LmbConfig, key: &str, value: &str) {
    c.extra_keys.entry("ui".into()).or_default().insert(key.into(), TomlValue::Str(value.into()));
}

pub(crate) const ROWS: &[Row] = &[
    Row {
        key: "upscaler",
        title: "Upscaler",
        help: "Renders a smaller picture and scales it up to raise frame rate. DLSS options need an NVIDIA RTX card.",
        section: Section::Core,
        kind: Kind::Choice(&[
            ("off", "Off"),
            ("dlss", "NVIDIA DLSS"),
            ("dlss-rr", "DLSS RR"),
            ("fsr", "AMD FSR"),
            ("xess", "Intel XeSS"),
            ("dittosr", "DittoSR"),
        ]),
        get: |c| c.graphics.upscaler.clone(),
        set: |c, v| c.graphics.upscaler = v.into(),
    },
    Row {
        key: "upscaler_mode",
        title: "Upscaling quality",
        help: "Quality looks sharper. Performance draws fewer pixels for more speed.",
        section: Section::Core,
        kind: Kind::Choice(&[
            ("ultra-perf", "Ultra Performance"),
            ("perf", "Performance"),
            ("balanced", "Balanced"),
            ("quality", "Quality"),
            ("ultra-quality", "Ultra Quality"),
            ("native", "Native"),
        ]),
        get: |c| c.graphics.upscaler_mode.clone(),
        set: |c, v| c.graphics.upscaler_mode = v.into(),
    },
    Row {
        key: "frame_generator",
        title: "Frame generator",
        help: "Choose NVIDIA DLSS, AMD FSR or Intel XeSS, then select a multiplier below.",
        section: Section::Core,
        kind: Kind::Choice(&[
            ("off", "Off"),
            ("dlss", "NVIDIA DLSS"),
            ("skodar", "Skodar"),
            ("mvfg", "MVFG"),
            ("ditto", "Ditto"),
            ("xess", "Intel XeSS"),
            ("fsr", "AMD FSR"),
        ]),
        get: |c| c.graphics.frame_generator.clone(),
        set: |c, v| c.graphics.frame_generator = v.into(),
    },
    Row {
        key: "frame_generation",
        title: "Frame generation multiplier",
        help: "Adds extra frames for smoother motion. Higher multipliers can add input delay.",
        section: Section::Core,
        kind: Kind::Choice(&[
            ("off", "Off"),
            ("2x", "2×"),
            ("3x", "3×"),
            ("4x", "4×"),
            ("5x", "5×"),
            ("6x", "6×"),
        ]),
        get: |c| c.graphics.frame_generation.clone(),
        set: |c, v| c.graphics.frame_generation = v.into(),
    },
    Row {
        key: "streamline",
        title: "NVIDIA DLSS backend",
        help: "Choose Streamline or NGX for DLSS frame generation on the next launch. Skodar can override this choice.",
        section: Section::Core,
        kind: Kind::Choice(&[("off", "NVIDIA NGX"), ("on", "NVIDIA Streamline")]),
        get: |c| c.graphics.streamline.clone(),
        set: |c, v| c.graphics.streamline = v.into(),
    },
    Row {
        key: "xess_fg",
        title: "XeSS frame generation",
        help: "Auto turns it on when the frame generator is XeSS. 3× and 4× need Intel Arc.",
        section: Section::Core,
        kind: Kind::Choice(AUTO_ON_OFF),
        get: |c| c.graphics.xess_fg.clone(),
        set: |c, v| c.graphics.xess_fg = v.into(),
    },
    Row {
        key: "mfg_unlocker",
        title: "MFG Unlocker",
        help: "Lets RTX 20, 30 and 40 cards use 3× and higher. Auto keeps it off with Skodar and Frame Warp.",
        section: Section::Core,
        kind: Kind::Choice(AUTO_ON_OFF),
        get: |c| c.graphics.mfg_unlocker.clone(),
        set: |c, v| c.graphics.mfg_unlocker = v.into(),
    },
    Row {
        key: "rr_raw",
        title: "Beer RR (crisp reflections)",
        help: "Experimental. Sharper reflections from a separate engine. Turns on DLSS RR and Crisp ray tracing. The first start compiles its own shaders.",
        section: Section::Core,
        kind: Kind::Toggle,
        get: |c| flag(c.graphics.beer_rr()),
        set: |c, v| c.graphics.set_beer_rr(on(v)),
    },
    Row {
        key: "rr_mode",
        title: "Ray Reconstruction quality",
        help: "Controls Ray Reconstruction detail. Balanced avoids shimmer and flicker on most GPUs.",
        section: Section::Advanced,
        kind: Kind::Choice(&[
            ("perf", "Performance"),
            ("balanced", "Balanced"),
            ("quality", "Quality"),
            ("native", "Native"),
            ("ultra-perf", "Ultra Performance"),
            ("default", "Default"),
        ]),
        get: |c| c.graphics.rr_mode.clone(),
        set: |c, v| c.graphics.rr_mode = v.into(),
    },
    Row {
        key: "reflex",
        title: "NVIDIA Reflex",
        help: "Reduces input delay. Boost keeps GPU clocks high and can use more power.",
        section: Section::Advanced,
        kind: Kind::Choice(&[("off", "Off"), ("on", "On"), ("boost", "Boost")]),
        get: |c| c.graphics.reflex.clone(),
        set: |c, v| c.graphics.reflex = v.into(),
    },
    Row {
        key: "sharpening",
        title: "Sharpening",
        help: "Makes the upscaled picture look sharper. Higher strength may make edges look harsh.",
        section: Section::Visuals,
        kind: Kind::Choice(&[
            ("off", "Off"),
            ("0.1", "0.1"),
            ("0.2", "0.2"),
            ("0.3", "0.3"),
            ("0.4", "0.4"),
            ("0.5", "0.5"),
            ("0.6", "0.6"),
            ("0.7", "0.7"),
            ("0.8", "0.8"),
            ("0.9", "0.9"),
            ("1", "1.0"),
        ]),
        get: |c| {
            c.graphics
                .game
                .get("upscaler_sharpening")
                .cloned()
                .unwrap_or_else(|| "off".into())
        },
        set: |c, v| {
            c.graphics.game.insert("upscaler_sharpening".into(), v.into());
        },
    },
    Row {
        key: "sharpen_mode",
        title: "Sharpening mode",
        help: "Chooses the DLSS filter. Set sharpening above zero to see its effect.",
        section: Section::Visuals,
        kind: Kind::Choice(&[("nis", "NIS"), ("cas", "CAS"), ("rcas", "RCAS (VODKA)")]),
        get: |c| c.graphics.sharpen_mode.clone(),
        set: |c, v| c.graphics.sharpen_mode = v.into(),
    },
    Row {
        key: "depth_of_field",
        title: "Depth of field",
        help: "Blurs distant or out-of-focus objects in cutscenes and aiming.",
        section: Section::Visuals,
        kind: Kind::Toggle,
        get: |c| flag(c.graphics.depth_of_field),
        set: |c, v| c.graphics.depth_of_field = on(v),
    },
    Row {
        key: "vignette",
        title: "Vignette (dark edges)",
        help: "Darkens the corners of the screen. Turn off for a brighter, even picture.",
        section: Section::Visuals,
        kind: Kind::Toggle,
        get: |c| flag(c.graphics.vignette),
        set: |c, v| c.graphics.vignette = on(v),
    },
    Row {
        key: "heatwave",
        title: "Heat haze / heatwave",
        help: "Turn off to remove the shimmering haze above hot surfaces.",
        section: Section::Visuals,
        kind: Kind::Toggle,
        get: |c| flag(c.graphics.heatwave),
        set: |c, v| c.graphics.heatwave = on(v),
    },
    Row {
        key: "motion_blur",
        title: "Motion blur",
        help: "Blurs the picture during fast camera and car movement. Lower it or turn it off for a sharper image in motion.",
        section: Section::Visuals,
        kind: Kind::Choice(MOTION_BLUR),
        get: motion_blur,
        set: |c, v| {
            let enabled = v != "off";
            c.graphics
                .game
                .insert("motion_blur".into(), flag(enabled));
            if enabled {
                c.graphics
                    .game
                    .insert("motion_blur_scale".into(), v.into());
            }
        },
    },
    Row {
        key: "view_distance",
        title: "View distance",
        help: "Draws detailed objects farther away. Higher values cost CPU and GPU time.",
        section: Section::Visuals,
        kind: Kind::Choice(&[
            ("0.75", "75%"),
            ("0.80", "80%"),
            ("1.00", "100%"),
            ("1.25", "125%"),
            ("1.50", "150%"),
        ]),
        get: |c| c.graphics.view_distance.clone(),
        set: |c, v| c.graphics.view_distance = v.into(),
    },
    Row {
        key: "driving_detail",
        title: "Detail while driving",
        help: "Request detail ahead of the car. Above 100 km/h, small objects can still gain detail and larger ones can reach full detail. Restart the game.",
        section: Section::Visuals,
        kind: Kind::Toggle,
        get: |c| if ov_get(c, "LARP_DRIVING_DETAIL", "1") == "0" { "off".into() } else { "on".into() },
        set: |c, v| ov_set(c, "LARP_DRIVING_DETAIL", "1", if v == "on" { "1" } else { "0" }),
    },
    Row {
        key: "mip_fade",
        title: "Fade in detail",
        help: "Blend in finer textures over 0.30 to 0.45 seconds when first requested. Coarser levels switch immediately. Restart the game.",
        section: Section::Visuals,
        kind: Kind::Toggle,
        get: |c| if ov_get(c, "LARP_MIP_FADE", "1") == "0" { "off".into() } else { "on".into() },
        set: |c, v| ov_set(c, "LARP_MIP_FADE", "1", if v == "on" { "1" } else { "0" }),
    },
    Row {
        key: "crowd_density",
        title: "Crowd density",
        help: "How many people walk the streets. Fewer people cost less CPU and GPU time. Also live in F10.",
        section: Section::Visuals,
        kind: Kind::Choice(DENSITY),
        get: |c| c.graphics.crowd_density.clone(),
        set: |c, v| c.graphics.crowd_density = v.into(),
    },
    Row {
        key: "traffic_density",
        title: "Traffic density",
        help: "How many cars drive and park. Fewer cars cost less CPU and GPU time. Also live in F10.",
        section: Section::Visuals,
        kind: Kind::Choice(DENSITY),
        get: |c| c.graphics.traffic_density.clone(),
        set: |c, v| c.graphics.traffic_density = v.into(),
    },
    Row {
        key: "movies",
        title: "Startup movies",
        help: "Skip intro keeps in-game TVs working. Disable all also turns off TVs in the world.",
        section: Section::Visuals,
        kind: Kind::Choice(&[
            ("intro", "Skip intro (keeps TVs)"),
            ("all", "Play all"),
            ("off", "Disable all (breaks TVs)"),
        ]),
        get: |c| c.graphics.movies.clone(),
        set: |c, v| c.graphics.movies = v.into(),
    },
    Row {
        key: "ultimate_edition",
        title: "Ultimate Edition",
        help: "Turn on if you own the Ultimate Edition so its content unlocks in game.",
        section: Section::Visuals,
        kind: Kind::Toggle,
        get: |c| flag(c.addons.ultimate_edition),
        set: |c, v| c.addons.ultimate_edition = on(v),
    },
    Row {
        key: "vice_city_pack",
        title: "Vice City Pack",
        help: "Turn on if you own the Vice City Pack so its content unlocks in game.",
        section: Section::Visuals,
        kind: Kind::Toggle,
        get: |c| flag(c.addons.vice_city_pack),
        set: |c, v| c.addons.vice_city_pack = on(v),
    },
    Row {
        key: "extra_ids",
        title: "Other add-on IDs",
        help: "Store IDs of other add-ons you own, separated by commas. Saved when you press Enter or leave the field.",
        section: Section::Visuals,
        kind: Kind::Text,
        get: |c| c.addons.extra_ids.join(","),
        set: |c, v| {
            c.addons.extra_ids = v
                .split(',')
                .map(|s| s.trim().to_ascii_uppercase())
                .filter(|s| !s.is_empty())
                .collect()
        },
    },
    Row {
        key: "dlss_preset",
        title: "DLSS model preset",
        help: "Auto uses K. On RTX 40/50, Performance uses M and Ultra Performance uses L.",
        section: Section::Advanced,
        kind: Kind::Choice(&[("default", "Auto"), ("k", "K"), ("m", "M"), ("l", "L"), ("j", "J")]),
        get: |c| match c.graphics.dlss_preset.as_str() {
            "" | "auto" | "0" => "default".into(),
            preset => preset.into(),
        },
        set: |c, v| c.graphics.dlss_preset = v.into(),
    },
    Row {
        key: "rt_ultra",
        title: "Ray tracing quality",
        help: "Tunes how reflections and lighting are cleaned up. Default (stock) keeps the game's tuning.",
        section: Section::Advanced,
        kind: Kind::Choice(&[
            ("off", "Default (stock)"),
            ("auto", "Auto"),
            ("crisp", "Crisp"),
            ("max", "Max"),
            ("raw", "Raw"),
            ("rr", "DLSS RR"),
        ]),
        get: |c| c.graphics.rt_ultra.clone(),
        set: |c, v| c.graphics.rt_ultra = v.into(),
    },
    Row {
        key: "rt_gi_ultra",
        title: "Ultra ray-traced GI",
        help: "Unclamps Global Illumination Ultra for less boiling. Uses more VRAM and may add outdoor haze.",
        section: Section::Advanced,
        kind: Kind::Toggle,
        get: |c| flag(c.graphics.rt_gi_ultra),
        set: |c, v| c.graphics.rt_gi_ultra = on(v),
    },
    Row {
        key: "frame_warp",
        title: "Reflex 2 Frame Warp (Exp.)",
        help: "Adjusts the view using the latest input. On RTX 20 and 30 cards, DLSS frame generation through Streamline turns Frame Warp off by default.",
        section: Section::Advanced,
        kind: Kind::Choice(&[("off", "Off"), ("on", "On")]),
        get: |c| c.graphics.frame_warp.clone(),
        set: |c, v| c.graphics.frame_warp = v.into(),
    },
    Row {
        key: "low_memory",
        title: "Memory mode",
        help: "Auto trims memory only when needed. On saves 0.5 to 1 GB of RAM for 16 GB PCs; may add slight pop-in.",
        section: Section::Advanced,
        kind: Kind::Choice(AUTO_ON_OFF),
        get: |c| c.graphics.low_memory.clone(),
        set: |c, v| c.graphics.low_memory = v.into(),
    },
    Row {
        key: "prewarm_tier",
        title: "Shader prewarm",
        help: "Full prepares every shader before play for the smoothest game. Fast starts sooner.",
        section: Section::Advanced,
        kind: Kind::Choice(&[("full", "Full"), ("fast", "Fast"), ("off", "Off")]),
        get: |c| c.graphics.prewarm_tier.clone(),
        set: |c, v| c.graphics.prewarm_tier = v.into(),
    },
    Row {
        key: "vram_limit",
        title: "VRAM cap",
        help: "Limits how much video memory the game may use, as a share of your card's total.",
        section: Section::Advanced,
        kind: Kind::Choice(&[
            ("off", "Off"),
            ("50", "50%"), ("55", "55%"), ("60", "60%"),
            ("65", "65%"), ("70", "70%"), ("75", "75%"),
            ("80", "80%"),
            ("85", "85%"),
            ("90", "90%"),
            ("95", "95%"),
        ]),
        get: |c| c.graphics.vram_limit.clone(),
        set: |c, v| c.graphics.vram_limit = v.into(),
    },
    Row {
        key: "shader_replace",
        title: "Shader replacements",
        help: "Auto uses bundled replacement shaders that match this release.",
        section: Section::Advanced,
        kind: Kind::Choice(AUTO_ON_OFF),
        get: |c| c.graphics.shader_replace.clone(),
        set: |c, v| c.graphics.shader_replace = v.into(),
    },
    Row {
        key: "ui_half",
        title: "HUD / UI resolution",
        help: "Use the default interface resolution or force full resolution.",
        section: Section::Advanced,
        kind: Kind::Choice(&[("default", "Default"), ("off", "Full")]),
        get: |c| c.graphics.ui_half.clone(),
        set: |c, v| c.graphics.ui_half = v.into(),
    },
    Row {
        key: "monitor",
        title: "Monitor",
        help: "Chooses which screen shows the game.",
        section: Section::Display,
        kind: Kind::Monitor,
        get: |c| c.display.monitor.clone(),
        set: |c, v| c.display.monitor = v.into(),
    },
    Row {
        key: "resolution",
        title: "Resolution",
        help: "Match monitor uses your screen's size, clamped to a 16:9 mode the game supports.",
        section: Section::Display,
        kind: Kind::Choice(RESOLUTIONS),
        get: |c| c.display.resolution.clone(),
        set: |c, v| c.set_resolution(v),
    },
    Row {
        key: "window_mode",
        title: "Window mode",
        help: "Borderless fills the screen without a mode switch. Fullscreen takes exclusive control.",
        section: Section::Display,
        kind: Kind::Choice(&[
            ("borderless", "Borderless"),
            ("fullscreen", "Fullscreen"),
            ("windowed", "Windowed"),
        ]),
        get: |c| c.display.window_mode.clone(),
        set: |c, v| c.display.window_mode = v.into(),
    },
    Row {
        key: "frame_pacing",
        title: "Frame pacing",
        help: "Auto VRR caps just under your refresh rate for variable refresh screens and turns VSync off.",
        section: Section::Display,
        kind: Kind::Choice(&[("manual", "Manual"), ("auto_vrr", "Auto VRR")]),
        get: |c| c.display.frame_pacing.clone(),
        set: |c, v| c.set_frame_pacing(v),
    },
    Row {
        key: "frame_rate",
        title: "Frame rate cap",
        help: "Limits frames per second. A lower cap reduces heat and power use.",
        section: Section::Display,
        kind: Kind::FrameRate,
        get: |c| c.display.frame_rate.to_string(),
        set: |c, v| c.display.frame_rate = num(v),
    },
    Row {
        key: "adaptive_pacing",
        title: "Smooth frame pacing",
        help: "Evens out CPU-limited frames. Pauses with frame generation or an explicit pacing mode.",
        section: Section::Display,
        kind: Kind::Toggle,
        get: |c| flag(c.display.adaptive_pacing),
        set: |c, v| c.display.adaptive_pacing = on(v),
    },
    Row {
        key: "vsync",
        title: "VSync",
        help: "Prevents horizontal tears in motion. It can add input delay.",
        section: Section::Display,
        kind: Kind::Toggle,
        get: |c| flag(c.display.vsync),
        set: |c, v| c.display.vsync = on(v),
    },
    Row {
        key: "no_tearing",
        title: "Disable tearing",
        help: "Stops the screen showing parts of two frames at once.",
        section: Section::Display,
        kind: Kind::Toggle,
        get: |c| flag(c.display.no_tearing),
        set: |c, v| c.display.no_tearing = on(v),
    },
    Row {
        key: "background_fps",
        title: "Background FPS",
        help: "Frame limit while the game is not in focus. Unlimited keeps full speed.",
        section: Section::Display,
        kind: Kind::Choice(&[
            ("0", "Unlimited"),
            ("15", "15 fps"),
            ("30", "30 fps"),
            ("60", "60 fps"),
        ]),
        get: |c| c.display.background_fps.to_string(),
        set: |c, v| c.display.background_fps = num(v),
    },
    Row {
        key: "hdr",
        title: "High dynamic range",
        help: "Shows brighter highlights and more color on HDR screens.",
        section: Section::Hdr,
        kind: Kind::Toggle,
        get: |c| flag(c.display.hdr),
        set: |c, v| c.display.hdr = on(v),
    },
    Row {
        key: "hdr_auto",
        title: "Auto HDR",
        help: "Reads peak brightness from Windows when available.",
        section: Section::Hdr,
        kind: Kind::Toggle,
        get: |c| flag(c.display.hdr_auto),
        set: |c, v| c.display.hdr_auto = on(v),
    },
    Row {
        key: "hdr_tonemap",
        title: "HDR tone mapping",
        help: "RenoDRT keeps highlight color; Game uses the original curve.",
        section: Section::Hdr,
        kind: Kind::Choice(&[("renodrt", "RenoDRT"), ("game", "Game"), ("off", "Off"), ("aces", "ACES"), ("dice", "DICE"), ("reinhard", "Reinhard"), ("renodx", "RenoDX"), ("psychov", "PsychoV")]),
        get: |c| c.display.hdr_tonemap.clone(),
        set: |c, v| c.display.hdr_tonemap = v.into(),
    },
    Row {
        key: "hdr_peak_nits",
        title: "Peak brightness",
        help: "Set to your screen's peak brightness.",
        section: Section::Hdr,
        kind: Kind::Slider {
            min: 0,
            max: 10000,
            step: 25,
            unit: " nits",
        },
        get: |c| c.display.hdr_peak_nits.to_string(),
        set: |c, v| c.display.hdr_peak_nits = num(v),
    },
    Row {
        key: "hdr_paper_white",
        title: "Paper white",
        help: "Adjusts how bright menus and on-screen details look with HDR on.",
        section: Section::Hdr,
        kind: Kind::Slider {
            min: 80,
            max: 500,
            step: 1,
            unit: " nits",
        },
        get: |c| c.display.hdr_paper_white.to_string(),
        set: |c, v| c.display.hdr_paper_white = num(v),
    },
    Row {
        key: "hdr_brightness",
        title: "HDR brightness",
        help: "Adjusts HDR picture brightness without changing peak brightness.",
        section: Section::Hdr,
        kind: Kind::Slider {
            min: 50,
            max: 200,
            step: 5,
            unit: "%",
        },
        get: |c| ((c.display.hdr_brightness * 100.0).round() as i32).to_string(),
        set: |c, v| c.display.set_hdr_brightness(num::<i32>(v) as f32 / 100.0),
    },
    Row {
        key: "prompts",
        title: "Button prompts",
        help: "Shows button hints for your controller or keyboard.",
        section: Section::Controls,
        kind: Kind::Choice(&[
            ("auto", "Auto"),
            ("xbox", "Xbox"),
            ("playstation", "PlayStation"),
            ("steam", "Steam"),
            ("keys", "Keyboard"),
        ]),
        get: |c| c.controls.prompts.clone(),
        set: |c, v| c.controls.prompts = v.into(),
    },
    Row {
        key: "preset",
        title: "Keyboard & mouse preset",
        help: "Vodka puts Enter Car on F and Interact on E, with a Shift walk and sprint toggle.",
        section: Section::Controls,
        kind: Kind::Choice(&[
            ("default", "Default"),
            ("vodka", "Vodka (F = Enter Car)"),
            ("classic", "Classic"),
        ]),
        get: |c| c.controls.preset.clone(),
        set: |c, v| c.apply_controls_preset(v),
    },
    Row {
        key: "first_person_fov",
        title: "First-person FOV (Experimental)",
        help: "Horizontal view at 16:9 on game build 1.0.2.1. Move fully left for the game's default.",
        section: Section::Controls,
        kind: Kind::Slider {
            min: 59,
            max: 120,
            step: 1,
            unit: "\u{b0}",
        },
        // Reserve the tick before 60 for the game's default (stored as zero).
        get: |c| c.controls.first_person_fov.max(59).to_string(),
        set: |c, v| c.controls.first_person_fov = match num(v) {
            degrees @ 60..=120 => degrees,
            _ => 0,
        },
    },
    Row {
        key: "kbm_enabled",
        title: "Mouse & keyboard",
        help: "Lets you play with a mouse and keyboard.",
        section: Section::Controls,
        kind: Kind::Toggle,
        get: |c| flag(c.controls.kbm_enabled),
        set: |c, v| c.controls.kbm_enabled = on(v),
    },
    Row {
        key: "keyboard_driving",
        title: "Keyboard driving",
        help: "Steer vehicles with the keyboard.",
        section: Section::Controls,
        kind: Kind::Toggle,
        get: |c| flag(c.controls.keyboard_driving),
        set: |c, v| c.controls.keyboard_driving = on(v),
    },
    Row {
        key: "mixed_input",
        title: "Mixed input",
        help: "Switch between controller and keyboard without restarting.",
        section: Section::Controls,
        kind: Kind::Toggle,
        get: |c| flag(c.controls.mixed_input),
        set: |c, v| c.controls.mixed_input = on(v),
    },
    Row {
        key: "first_person",
        title: "First-person mode",
        help: "Plays in the first-person camera. F7 also toggles it in game.",
        section: Section::Controls,
        kind: Kind::Toggle,
        get: |c| flag(c.controls.first_person),
        set: |c, v| c.controls.first_person = on(v),
    },
    Row {
        key: "pad_first_person",
        title: "First-Person shortcut",
        help: "Toggles first person from the controller during gameplay.",
        section: Section::Controls,
        kind: Kind::Choice(&[
            ("off", "Off"),
            ("stick_clicks", "L3 + R3"),
            ("steam_grip", "Steam Right Grip"),
        ]),
        get: |c| c.controls.pad_first_person.clone(),
        set: |c, v| c.controls.pad_first_person = v.into(),
    },
    Row {
        key: "ds_haptics",
        title: "Haptics",
        help: "Lets you feel in-game effects through a DualSense controller.",
        section: Section::DualSense,
        kind: Kind::Toggle,
        get: |c| flag(c.controls.ds_haptics),
        set: |c, v| c.controls.ds_haptics = on(v),
    },
    Row {
        key: "ds_haptics_gain",
        title: "Haptics gain",
        help: "Makes haptic effects stronger or softer.",
        section: Section::DualSense,
        kind: Kind::Slider {
            min: -12,
            max: 12,
            step: 1,
            unit: " dB",
        },
        get: |c| c.controls.ds_haptics_gain.to_string(),
        set: |c, v| c.controls.ds_haptics_gain = num(v),
    },
    Row {
        key: "ds_triggers",
        title: "Adaptive triggers",
        help: "Adds resistance to the L2 and R2 triggers.",
        section: Section::DualSense,
        kind: Kind::Toggle,
        get: |c| flag(c.controls.ds_triggers),
        set: |c, v| c.controls.ds_triggers = on(v),
    },
    Row {
        key: "ds_trigger_strength",
        title: "Trigger strength",
        help: "How firm the adaptive triggers feel.",
        section: Section::DualSense,
        kind: Kind::Slider {
            min: 0,
            max: 100,
            step: 5,
            unit: "%",
        },
        get: |c| c.controls.ds_trigger_strength.to_string(),
        set: |c, v| c.controls.ds_trigger_strength = num(v),
    },
    Row {
        key: "ds_trigger_rumble",
        title: "Trigger rumble",
        help: "Vibrates the triggers with weapon fire and engines.",
        section: Section::DualSense,
        kind: Kind::Toggle,
        get: |c| flag(c.controls.ds_trigger_rumble),
        set: |c, v| c.controls.ds_trigger_rumble = on(v),
    },
    Row {
        key: "intro_sound",
        title: "Bootup sound",
        help: "What plays with the opening titles. Music is bootup.mp3 from the sfx folder, which you can replace. SFX is the original sound of the title animation.",
        section: Section::Audio,
        kind: Kind::Choice(&[("music", "Music"), ("sfx", "SFX"), ("off", "Off")]),
        get: |c| c.ui.intro_sound.clone(),
        set: |c, v| c.ui.intro_sound = v.into(),
    },
    Row {
        key: "loading_song",
        title: "Loading screen music",
        help: "Plays loadingscreen.mp3 from the sfx folder while loading. You can replace that file. When off, you hear the game's own loading sound.",
        section: Section::Audio,
        kind: Kind::Toggle,
        get: |c| if ov_get(c, "LARP_LOADING_SONG", "1") == "0" { "off".into() } else { "on".into() },
        set: |c, v| ov_set(c, "LARP_LOADING_SONG", "1", if v == "on" { "1" } else { "0" }),
    },
    Row {
        key: "music_volume",
        title: "Bootup and loading volume",
        help: "How loud the bootup sound and the loading screen music are.",
        section: Section::Audio,
        kind: Kind::Slider { min: 5, max: 100, step: 5, unit: "%" },
        get: |c| music_volume(c).to_string(),
        set: |c, v| ov_set(c, "LARP_LOADING_SONG_VOLUME", larp_launcher::frontier::MUSIC_VOLUME, v),
    },
    Row {
        key: "game_volume",
        title: "Game volume",
        help: "The whole game's sound, before Windows' own volume. Above 100% makes a quiet game louder; very loud scenes are kept from clipping into noise.",
        section: Section::Audio,
        kind: Kind::Slider {
            min: 0,
            max: 300,
            step: 10,
            unit: "%",
        },
        get: |c| c.overrides.get("LARP_AUDIO_VOLUME").cloned().unwrap_or_else(|| "100".into()),
        set: |c, v| {
            if v.trim() == "100" {
                c.overrides.remove("LARP_AUDIO_VOLUME");
            } else {
                c.overrides.insert("LARP_AUDIO_VOLUME".into(), v.trim().into());
            }
        },
    },
    Row {
        key: "audio_buffer",
        title: "Crackle protection",
        help: "Gives the sound card a longer buffer so a slow frame doesn't crackle. Higher adds a little sound delay.",
        section: Section::Audio,
        kind: Kind::Choice(&[
            ("off", "Off"),
            ("40", "Low (40 ms)"),
            ("80", "Medium (80 ms)"),
            ("120", "High (120 ms)"),
        ]),
        get: |c| c.overrides.get("LARP_AUDIO_DEVICE_MS").cloned().unwrap_or_else(|| "off".into()),
        set: |c, v| {
            if v == "off" {
                c.overrides.remove("LARP_AUDIO_DEVICE_MS");
            } else {
                c.overrides.insert("LARP_AUDIO_DEVICE_MS".into(), v.into());
            }
        },
    },
    Row {
        key: "ds_speaker",
        title: "Controller speaker",
        help: "Plays phone calls and effects through the controller speaker.",
        section: Section::Audio,
        kind: Kind::Toggle,
        get: |c| flag(c.controls.ds_speaker),
        set: |c, v| c.controls.ds_speaker = on(v),
    },
    Row {
        key: "ds_speaker_gain",
        title: "Controller speaker volume",
        help: "Makes the controller speaker louder or quieter.",
        section: Section::Audio,
        kind: Kind::Slider {
            min: -12,
            max: 12,
            step: 1,
            unit: " dB",
        },
        get: |c| c.controls.ds_speaker_gain.to_string(),
        set: |c, v| c.controls.ds_speaker_gain = num(v),
    },
    Row {
        key: "ds_police_radio",
        title: "Police radio on controller",
        help: "Plays police scanner chatter through the controller speaker.",
        section: Section::Audio,
        kind: Kind::Toggle,
        get: |c| flag(c.controls.ds_police_radio),
        set: |c, v| c.controls.ds_police_radio = on(v),
    },
    Row {
        key: "ds_lightbar",
        title: "Lightbar",
        help: "Lights the controller to match the game.",
        section: Section::DualSense,
        kind: Kind::Toggle,
        get: |c| flag(c.controls.ds_lightbar),
        set: |c, v| c.controls.ds_lightbar = on(v),
    },
    Row {
        key: "ds_touchpad_map",
        title: "DualSense touchpad map",
        help: "Swipe to pan and pinch to zoom on the map with the touchpad.",
        section: Section::DualSense,
        kind: Kind::Toggle,
        get: |c| flag(c.controls.ds_touchpad_map),
        set: |c, v| c.controls.ds_touchpad_map = on(v),
    },
    Row {
        key: "overlay_style",
        title: "In-game menu style",
        help: "Quick Panel keeps the game visible; Full Menu opens every setting. Press F10 in game.",
        section: Section::Overlay,
        kind: Kind::Choice(&[("quick", "Quick Panel"), ("full", "Full Menu")]),
        get: |c| c.ui.overlay_style.clone(),
        set: |c, v| c.ui.overlay_style = v.into(),
    },
    Row {
        key: "pad_chord",
        title: "Start + Select F10 chord",
        help: "Opens the F10 menu with Start + Select. Off keeps Start and Map lag-free.",
        section: Section::Overlay,
        kind: Kind::Toggle,
        get: |c| flag(c.ui.pad_chord),
        set: |c, v| c.ui.pad_chord = on(v),
    },
    Row {
        key: "perf_overlay",
        title: "Performance HUD",
        help: "Shows frame rate and timing on screen. Press F9 in game to cycle.",
        section: Section::Overlay,
        kind: Kind::Choice(&[("off", "Off"), ("mini", "Compact"), ("medium", "Detailed")]),
        get: |c| c.ui.perf_overlay.clone(),
        set: |c, v| c.ui.perf_overlay = v.into(),
    },
    Row {
        key: "hud_specs",
        title: "Show hardware specs on HUD",
        help: "Adds GPU, driver, build and resolution to the performance HUD.",
        section: Section::Overlay,
        kind: Kind::Toggle,
        get: |c| flag(c.ui.hud_specs),
        set: |c, v| c.ui.hud_specs = on(v),
    },
    Row {
        key: "ui_theme",
        title: "UI theme",
        help: "Applies immediately here and to the HUD, F10 menu and shader bar on next game launch.",
        section: Section::Overlay,
        kind: Kind::Choice(larp_settings::theme::CHOICES),
        get: |c| c.ui.ui_theme.clone(),
        set: |c, v| c.ui.ui_theme = v.into(),
    },
    Row {
        key: "skip_splash",
        title: "Skip startup screen",
        help: "Go straight to the launcher or setup without pressing Start.",
        section: Section::Overlay,
        kind: Kind::Toggle,
        get: |c| flag(c.ui.skip_splash),
        set: |c, v| c.ui.skip_splash = on(v),
    },
    Row {
        key: "reduce_motion",
        title: "Reduce motion",
        help: "Turns off launcher animations.",
        section: Section::Overlay,
        kind: Kind::Toggle,
        get: |c| flag(c.ui.reduce_motion),
        set: |c, v| c.ui.reduce_motion = on(v),
    },
    Row {
        key: "exposure",
        title: "Exposure",
        help: "Brightens or darkens the whole picture (engine exposure offset).",
        section: Section::Visuals,
        kind: Kind::Choice(&[
            ("-2.0", "-2.0"), ("-1.5", "-1.5"), ("-1.0", "-1.0"), ("-0.75", "-0.75"),
            ("-0.5", "-0.5"), ("-0.25", "-0.25"), ("0.0", "Default"), ("0.25", "+0.25"),
            ("0.5", "+0.5"), ("0.75", "+0.75"), ("1.0", "+1.0"), ("1.5", "+1.5"), ("2.0", "+2.0"),
        ]),
        get: |c| ov_get(c, "LARP_EXPOSURE", "0.0"),
        set: |c, v| ov_set(c, "LARP_EXPOSURE", "0.0", v),
    },
    Row {
        key: "texture_detail",
        title: "Texture detail",
        help: "Drops texture levels to save video memory on cards with 6 to 8 GB.",
        section: Section::Advanced,
        kind: Kind::Choice(&[("full", "Full"), ("1 level down", "1 level down"), ("2 levels down", "2 levels down")]),
        get: |c| ov_get(c, "LARP_TEXTURE_DETAIL", "full"),
        set: |c, v| ov_set(c, "LARP_TEXTURE_DETAIL", "full", v),
    },
    Row {
        key: "fg_hudless",
        title: "Clean frames for generation",
        help: "Generates frames from the picture without the HUD so the HUD stays sharp. Turn off if the HUD ghosts.",
        section: Section::Advanced,
        kind: Kind::Toggle,
        get: |c| if ov_get(c, "LARP_FG_HUDLESS", "1") == "0" { "off".into() } else { "on".into() },
        set: |c, v| ov_set(c, "LARP_FG_HUDLESS", "1", if v == "on" { "1" } else { "0" }),
    },
    Row {
        key: "hud_scale",
        title: "HUD size",
        help: "Scales the game's own HUD.",
        section: Section::Display,
        kind: Kind::Choice(&[("50%", "50%"), ("75%", "75%"), ("100%", "100%"), ("125%", "125%"), ("150%", "150%")]),
        get: |c| ov_get(c, "LARP_HUD_SCALE", "100%"),
        set: |c, v| ov_set(c, "LARP_HUD_SCALE", "100%", v),
    },
    Row {
        key: "hud_placement",
        title: "HUD placement",
        help: "Centered keeps the HUD in a 16:9 area on ultrawide screens; Screen edges pins it to the corners.",
        section: Section::Display,
        kind: Kind::Choice(&[("centered", "Centered"), ("screen edges", "Screen edges")]),
        get: |c| ov_get(c, "LARP_HUD_PLACEMENT", "centered"),
        set: |c, v| ov_set(c, "LARP_HUD_PLACEMENT", "centered", v),
    },
    Row {
        key: "mouse_sens",
        title: "Mouse sensitivity",
        help: "Camera speed with a mouse.",
        section: Section::Controls,
        kind: Kind::Choice(&[("0.25", "0.25x"), ("0.5", "0.5x"), ("0.75", "0.75x"), ("1.0", "1x"), ("1.25", "1.25x"), ("1.5", "1.5x"), ("2.0", "2x"), ("3.0", "3x")]),
        get: |c| ov_get(c, "LARP_MOUSE_SENS", "1.0"),
        set: |c, v| ov_set(c, "LARP_MOUSE_SENS", "1.0", v),
    },
    Row {
        key: "ads_sens",
        title: "Aiming sensitivity",
        help: "Mouse speed while aiming down sights.",
        section: Section::Controls,
        kind: Kind::Choice(SENSITIVITY),
        get: |c| ov_get(c, "LARP_ADS_SENS", "1.0"),
        set: |c, v| ov_set(c, "LARP_ADS_SENS", "1.0", v),
    },
    Row {
        key: "mouse_invert_y",
        title: "Invert mouse Y",
        help: "Moving the mouse up looks down.",
        section: Section::Controls,
        kind: Kind::Toggle,
        get: |c| if ov_get(c, "LARP_MOUSE_INVERT_Y", "0") == "1" { "on".into() } else { "off".into() },
        set: |c, v| ov_set(c, "LARP_MOUSE_INVERT_Y", "0", if v == "on" { "1" } else { "0" }),
    },
    Row {
        key: "vehicle_auto_center",
        title: "Vehicle camera auto-centre",
        help: "Returns the camera behind a vehicle when you stop moving the mouse.",
        section: Section::Controls,
        kind: Kind::Choice(&[("1", "On"), ("auto", "Auto"), ("0", "Off")]),
        get: |c| ov_get(c, "LARP_VEHICLE_AUTO_CENTER", "1"),
        set: |c, v| ov_set(c, "LARP_VEHICLE_AUTO_CENTER", "1", v),
    },
    Row {
        key: "walk_key",
        title: "Walk key",
        help: "Hold this key to walk slowly with the keyboard.",
        section: Section::Controls,
        kind: Kind::Choice(&[("off", "None"), ("G", "G"), ("Z", "Z"), ("X", "X"), ("C", "C")]),
        get: |c| ov_get(c, "LARP_WALK_KEY", "off"),
        set: |c, v| ov_set(c, "LARP_WALK_KEY", "off", v),
    },
    Row {
        key: "walk_scale",
        title: "Walk speed",
        help: "How far the walk key tilts the stick. Lower is slower.",
        section: Section::Controls,
        kind: Kind::Choice(&[("0.2", "20%"), ("0.3", "30%"), ("0.4", "40%"), ("0.5", "50%"), ("0.6", "60%")]),
        get: |c| ov_get(c, "LARP_WALK_SCALE", "0.4"),
        set: |c, v| ov_set(c, "LARP_WALK_SCALE", "0.4", v),
    },
    Row {
        key: "lmb_melee",
        title: "Left click melee",
        help: "Without TrueKeys: hit with the left mouse button when unarmed, so the pick up key isn't needed for it.",
        section: Section::Controls,
        kind: Kind::Toggle,
        get: |c| if ov_get(c, "LARP_LMB_MELEE", "0") == "1" { "on".into() } else { "off".into() },
        set: |c, v| ov_set(c, "LARP_LMB_MELEE", "0", if v == "on" { "1" } else { "0" }),
    },
    Row {
        key: "split_hit",
        title: "Separate hit and pick up",
        help: "With TrueKeys and empty hands: left click or K hits, R only picks up. Keys you chose yourself stay.",
        section: Section::Controls,
        kind: Kind::Toggle,
        get: |c| if ov_get(c, larp_launcher::truekeys::OVERRIDE, "1") == "0" { "off".into() } else { "on".into() },
        set: |c, v| ov_set(c, larp_launcher::truekeys::OVERRIDE, "1", if v == "on" { "1" } else { "0" }),
    },
    Row {
        key: "language",
        title: "Game language",
        help: "Language of the game's text and the in-game menus. Auto follows Windows.",
        section: Section::Overlay,
        kind: Kind::Choice(&[
            ("auto", "Auto"), ("en", "English"), ("de", "Deutsch"), ("fr", "Français"), ("es", "Español"),
            ("pl", "Polski"), ("pt-BR", "Português (BR)"), ("ru", "Русский"), ("tr", "Türkçe"),
            ("zh-CN", "简体中文"), ("zh-TW", "繁體中文"),
        ]),
        get: |c| ov_get(c, "LARP_LANGUAGE", "auto"),
        set: |c, v| ov_set(c, "LARP_LANGUAGE", "auto", v),
    },
    Row {
        key: "tree_tessellation_enabled",
        title: "Tree tessellation",
        help: "Can cause tree flicker and high GPU load. Restart required.",
        section: Section::Advanced,
        kind: Kind::Toggle,
        get: |c| flag(c.graphics.tree_tessellation_enabled),
        set: |c, v| c.graphics.tree_tessellation_enabled = on(v),
    },
    Row {
        key: "stretch",
        title: "Stretch image",
        help: "Fill the window even when its aspect ratio differs.",
        section: Section::Display,
        kind: Kind::Toggle,
        get: |c| flag(c.display.stretch),
        set: |c, v| c.display.stretch = on(v),
    },
    Row {
        key: "advisor",
        title: "Startup advisor",
        help: "Show startup hardware and driver advice.",
        section: Section::Overlay,
        kind: Kind::Toggle,
        get: |c| flag(c.ui.advisor),
        set: |c, v| c.ui.advisor = on(v),
    },
    Row {
        key: "console",
        title: "Console profile",
        help: "Select the base console for the next start.",
        section: Section::Display,
        kind: Kind::Choice(&[("series-s", "Series S"), ("series-x", "Series X")]),
        get: |c| c.meta.console.clone(),
        set: |c, v| c.meta.console = v.into(),
    },
    Row {
        key: "panel_corner",
        title: "Counter position",
        help: "Corner for the performance counter.",
        section: Section::Overlay,
        kind: Kind::Choice(&[("top-left", "Top Left"), ("top-right", "Top Right"), ("bottom-left", "Bottom Left"), ("bottom-right", "Bottom Right")]),
        get: |c| c.ui.panel_corner.clone(),
        set: |c, v| c.ui.panel_corner = v.into(),
    },
    Row {
        key: "panel_color",
        title: "Counter background",
        help: "Background color of the performance counter.",
        section: Section::Overlay,
        kind: Kind::Choice(&[("black", "Black"), ("plum", "Plum"), ("graphite", "Graphite"), ("navy", "Navy"), ("petrol", "Petrol"), ("forest", "Forest"), ("wine", "Wine"), ("violet", "Violet"), ("brown", "Brown"), ("midnight", "Midnight")]),
        get: |c| c.ui.panel_color.clone(),
        set: |c, v| c.ui.panel_color = v.into(),
    },
    Row {
        key: "stream_budget",
        title: "Streaming budget",
        help: "Leave on Default for automatic memory management.",
        section: Section::Advanced,
        kind: Kind::Choice(&[("0", "Default"), ("2000", "2000 MB"), ("3000", "3000 MB"), ("4000", "4000 MB"), ("5000", "5000 MB"), ("6000", "6000 MB")]),
        get: |c| c.graphics.stream_budget.to_string(),
        set: |c, v| c.graphics.stream_budget = num(v),
    },
    Row {
        key: "card_budget",
        title: "Video memory budget",
        help: "Leave on Default for automatic memory management.",
        section: Section::Advanced,
        kind: Kind::Choice(&[("0", "Default"), ("4096", "4096 MB"), ("6144", "6144 MB"), ("8192", "8192 MB"), ("10240", "10240 MB"), ("12288", "12288 MB")]),
        get: |c| c.graphics.card_budget.to_string(),
        set: |c, v| c.graphics.card_budget = num(v),
    },
    Row {
        key: "panel_scale",
        title: "Counter scale",
        help: "Counter scale for the in-game performance overlay.",
        section: Section::Overlay,
        kind: Kind::Choice(&[("50", "50%"), ("60", "60%"), ("70", "70%"), ("80", "80%"), ("90", "90%"), ("100", "100%"), ("110", "110%"), ("120", "120%"), ("130", "130%"), ("140", "140%"), ("150", "150%")]),
        get: |c| c.ui.panel_scale.to_string(),
        set: |c, v| c.ui.panel_scale = num(v),
    },
    Row {
        key: "panel_opacity",
        title: "Counter opacity",
        help: "Counter opacity for the in-game performance overlay.",
        section: Section::Overlay,
        kind: Kind::Choice(&[("0", "0%"), ("25", "25%"), ("50", "50%"), ("75", "75%"), ("100", "100%")]),
        get: |c| c.ui.panel_opacity.to_string(),
        set: |c, v| c.ui.panel_opacity = num(v),
    },
    Row {
        key: "style",
        title: "Full menu style",
        help: "Appearance of the full F10 menu.",
        section: Section::Overlay,
        kind: Kind::Choice(&[("new", "New"), ("classic", "Classic")]),
        get: |c| ui_value(c, "style", "new"),
        set: |c, v| set_ui_value(c, "style", v),
    },
    Row {
        key: "text",
        title: "Full menu text size",
        help: "Text size in the full F10 menu.",
        section: Section::Overlay,
        kind: Kind::Choice(&[("small", "Small"), ("medium", "Medium"), ("large", "Large"), ("xlarge", "Extra large")]),
        get: |c| ui_value(c, "text", "small"),
        set: |c, v| set_ui_value(c, "text", v),
    },
    Row {
        key: "see",
        title: "Full menu transparency",
        help: "How much of the picture shows through the menu.",
        section: Section::Overlay,
        kind: Kind::Choice(&[("20", "20%"), ("30", "30%"), ("40", "40%"), ("50", "50%"), ("60", "60%"), ("70", "70%"), ("80", "80%"), ("0", "0%"), ("10", "10%")]),
        get: |c| ui_value(c, "see", "20"),
        set: |c, v| set_ui_value(c, "see", v),
    },
    Row {
        key: "panel_small_detail",
        title: "Compact counter details",
        help: "Show frame time and 1% lows.",
        section: Section::Overlay,
        kind: Kind::Choice(&[("1", "On"), ("0", "Off")]),
        get: |c| ui_value(c, "panel_small_detail", "1"),
        set: |c, v| set_ui_value(c, "panel_small_detail", v),
    },
    Row {
        key: "overlay_hint",
        title: "F10 startup hint",
        help: "Show the menu shortcut when starting.",
        section: Section::Overlay,
        kind: Kind::Choice(&[("1", "On"), ("0", "Off")]),
        get: |c| ui_value(c, "overlay_hint", "1"),
        set: |c, v| set_ui_value(c, "overlay_hint", v),
    },
    Row {
        key: "controls",
        title: "Input device",
        help: "Choose automatic detection, mouse and keyboard or gamepad.",
        section: Section::Controls,
        kind: Kind::Choice(&[("auto", "Auto"), ("mnk", "Mouse and keyboard"), ("pad", "Gamepad")]),
        get: |c| ui_value(c, "controls", "auto"),
        set: |c, v| set_ui_value(c, "controls", v),
    },
    Row {
        key: "wheel_invert",
        title: "Invert mouse wheel",
        help: "Reverse mouse wheel scrolling.",
        section: Section::Controls,
        kind: Kind::Toggle,
        get: |c| flag(matches!(c.extra_keys.get("controls").and_then(|m| m.get("wheel_invert")), Some(TomlValue::Bool(true)))),
        set: |c, v| { c.extra_keys.entry("controls".into()).or_default().insert("wheel_invert".into(), TomlValue::Bool(on(v))); },
    },
    game_row!(Advanced, "rr_preset"),
    game_row!(Visuals, "upscaler_stabilise"),
    game_row!(Visuals, "texture_bias"),
    game_row!(Advanced, "nvapi_cvv"),
    game_row!(Hdr, "hdr_vignette"),
    game_row!(Hdr, "hdr_black_floor"),
    game_row!(Hdr, "hdr_exposure"),
    game_row!(Hdr, "hdr_highlights"),
    game_row!(Hdr, "hdr_shadows"),
    game_row!(Hdr, "hdr_contrast"),
    game_row!(Hdr, "hdr_saturation"),
    game_row!(Hdr, "hdr_highlight_saturation"),
    game_row!(Hdr, "hdr_blowout"),
    game_row!(Hdr, "hdr_hue_correction"),
    game_row!(Hdr, "hdr_grade_strength"),
    game_row!(Hdr, "hdr_white_clip"),
    game_row!(Hdr, "hdr_gamma_correction"),
    game_row!(Hdr, "hdr_hue_processor"),
    game_row!(Hdr, "hdr_per_channel"),
    game_row!(Hdr, "hdr_blowout_restoration"),
    game_row!(Hdr, "hdr_saturation_correction"),
    game_row!(Hdr, "hdr_grade_hue_correction"),
    game_row!(Hdr, "hdr_renodx_upgrade"),
    game_row!(Hdr, "hdr_dither"),
    game_row!(Display, "scaling_mode"),
    game_row!(Visuals, "taa"),
    game_row!(Visuals, "motion_blur_limit"),
    game_row!(Display, "gamma"),
    game_row!(Display, "sync_interval"),
    game_row!(Display, "desired_fps"),
    game_row!(Advanced, "directional_shadow_quality"),
    game_row!(Advanced, "global_illumination_quality"),
    game_row!(Advanced, "graphics_quality_preset"),
    game_row!(Advanced, "lighting_quality"),
    game_row!(Advanced, "local_shadow_quality"),
    game_row!(Advanced, "mirror_quality"),
    game_row!(Advanced, "particle_quality"),
    game_row!(Advanced, "reflection_quality"),
    game_row!(Advanced, "subsurface_scatter_quality"),
    game_row!(Advanced, "tessellation"),
    game_row!(Advanced, "texture_quality"),
    game_row!(Advanced, "volumetrics_quality"),
    game_row!(Advanced, "water_quality"),
    game_row!(Advanced, "async_compute_enabled"),
    game_row!(Advanced, "alpha_transmission"),
    game_row!(Advanced, "bvh_quality"),
    game_row!(Advanced, "damage_models_enabled"),
    game_row!(Advanced, "decal_quality"),
    game_row!(Advanced, "decoration_resolution_shift"),
    game_row!(Advanced, "deepsurface_quality"),
    game_row!(Advanced, "directional_screen_space_shadow_quality"),
    game_row!(Advanced, "fur_display_quality"),
    game_row!(Advanced, "grass_lod"),
    game_row!(Advanced, "hair_gpu_memory_budget"),
    game_row!(Advanced, "hair_simulation_quality"),
    game_row!(Advanced, "lod_scale"),
    game_row!(Advanced, "tex_lod_scale_global"),
    game_row!(Advanced, "tex_lod_scale_mat_high"),
    game_row!(Advanced, "tex_lod_scale_mat_med"),
    game_row!(Advanced, "tex_lod_scale_mat_low"),
    game_row!(Advanced, "tex_lod_scale_buildings"),
    game_row!(Advanced, "tex_lod_scale_objects"),
    game_row!(Advanced, "tex_lod_scale_hd"),
    game_row!(Advanced, "tex_lod_scale_orphan_hd"),
    game_row!(Advanced, "tex_lod_scale_lod"),
    game_row!(Advanced, "tex_lod_scale_slod1"),
    game_row!(Advanced, "tex_lod_scale_slod2"),
    game_row!(Advanced, "tex_lod_scale_slod3"),
    game_row!(Advanced, "tex_lod_scale_slod4"),
    game_row!(Advanced, "small_cull_threshold"),
    game_row!(Advanced, "max_tex_upgrades_per_frame"),
    game_row!(Advanced, "texture_streaming_quality"),
    game_row!(Advanced, "lens_flares_screen_res_div_exponent"),
    game_row!(Advanced, "ped_max_texture_quality"),
    game_row!(Advanced, "ped_prop_max_texture_quality"),
    game_row!(Advanced, "pom_quality"),
    game_row!(Advanced, "rt_directional_shadows"),
    game_row!(Advanced, "rt_local_shadows"),
    game_row!(Advanced, "rt_lod_light_shadows"),
    game_row!(Advanced, "rt_dynamic_shadows"),
    game_row!(Advanced, "shadow_alpha_shadow_quality"),
    game_row!(Advanced, "shadow_alpha_tinted_shadows"),
    game_row!(Advanced, "shadow_grass_shadows"),
    game_row!(Advanced, "shadow_long_shadows"),
    game_row!(Advanced, "shadow_particle_shadows"),
    game_row!(Advanced, "shadow_soft_shadows"),
    game_row!(Advanced, "sharpen_intensity"),
    game_row!(Advanced, "ssro_sample_count"),
    game_row!(Advanced, "transfer_queues_enabled"),
    game_row!(Advanced, "tree_quality"),
    game_row!(Advanced, "imposter_quality"),
    game_row!(Advanced, "vehicle_lod_bias"),
    game_row!(Advanced, "vehicle_max_texture_quality"),
    game_row!(Advanced, "vehicle_hd_count"),
    game_row!(Advanced, "volumetrics_lighting_quality"),
    game_row!(Advanced, "volumetrics_raymarch_resolution_unclamped"),
    game_row!(Advanced, "water_lighting_quality"),
    game_row!(Advanced, "water_reflection_res_x"),
    game_row!(Advanced, "water_reflection_res_y"),
    game_row!(Advanced, "water_reflection_ssr"),
    game_row!(Advanced, "water_simulation_quality"),
    game_row!(Advanced, "water_surface_wave_sim_quality"),
    game_row!(Advanced, "water_tessellation_quality"),
    game_row!(Advanced, "weapon_max_texture_quality"),
    game_row!(Advanced, "world_height_shadow_quality"),
    game_row!(Advanced, "map_msaa"),
    game_row!(Advanced, "vrs_enabled"),
    game_row!(Advanced, "timecycle_quality"),
    game_row!(Advanced, "manual_mip_bias"),
];

pub(crate) fn index(key: &str) -> usize {
    ROWS.iter()
        .position(|r| r.key == key)
        .unwrap_or_else(|| panic!("unknown row {key}"))
}

impl Row {
    pub(crate) fn choices(&self) -> &'static [(&'static str, &'static str)] {
        match self.kind {
            Kind::Choice(c) => c,
            Kind::FrameRate => FRAME_RATES,
            Kind::Toggle => &[("off", "Off"), ("on", "On")],
            _ => &[],
        }
    }

    pub(crate) fn label(&self, raw: &str) -> String {
        match self.kind {
            Kind::Toggle => if raw == "on" { "On" } else { "Off" }.into(),
            Kind::Slider { .. } if self.key == "hdr_brightness" => {
                format!("{:.2}×", num::<f32>(raw) / 100.0)
            }
            Kind::Slider { .. } if self.key == "first_person_fov" && raw == "59" => "Default".into(),
            Kind::Slider { unit, .. } => format!("{raw}{unit}"),
            Kind::Choice(_) if self.key == "dlss_preset" && raw == "j" => "J".into(),
            Kind::Choice(_) if self.key == "streamline" && raw == "auto" => "Automatic (legacy)".into(),
            Kind::FrameRate => FRAME_RATES
                .iter()
                .find(|(v, _)| *v == raw)
                .map(|(_, l)| (*l).to_string())
                .unwrap_or_else(|| format!("Custom {raw} fps")),
            Kind::Text => {
                if raw.is_empty() {
                    "None".into()
                } else {
                    raw.into()
                }
            }
            _ => self
                .choices()
                .iter()
                .find(|(v, _)| v.eq_ignore_ascii_case(raw))
                .map(|(_, l)| (*l).to_string())
                .unwrap_or_else(|| raw.to_string()),
        }
    }
}

pub(crate) fn valid_extra_ids(raw: &str) -> bool {
    raw.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .all(|s| (4..=20).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric()))
}

/// Crowd and traffic density choices (the engine's `crowd_density` / `traffic_density`).
const DENSITY: &[(&str, &str)] = &[
    ("0%", "0%"), ("10%", "10%"), ("25%", "25%"), ("40%", "40%"),
    ("50%", "50%"), ("65%", "65%"), ("75%", "75%"), ("85%", "85%"),
    ("100%", "100% (game)"),
    ("125%", "125%"),
    ("150%", "150%"),
];

#[test]
fn every_f10_setting_has_a_launcher_control() {
    fn check(key: &str) {
        let launcher = match key {
            "hdr_game_nits" => "hdr_paper_white",
            "upscaler_sharpening" => "sharpening",
            "motion_blur_scale" => "motion_blur",
            "display_mode" => "window_mode",
            "fg_backend" => "streamline",
            "sensitivity" => "mouse_sens",
            "invert_y" => "mouse_invert_y",
            // These are live actions. Before launch use the initial HUD and Home presets.
            "panel_shown" => "perf_overlay",
            "graphics_preset" => {
                assert!(!super::PRESETS.is_empty());
                return;
            }
            k => k,
        };
        assert!(ROWS.iter().any(|r| r.key == launcher), "Missing F10 setting {key}");
    }
    assert!(ROWS.len() <= (super::TITLE - super::ROW) as usize);
    for def in engine::SETTINGS {
        check(def.key);
    }
    let starts = include_str!("../../../../../crates/larp-hle/src/settings/extra.rs")
        .split_once("const STARTS:").unwrap().1.split_once("];").unwrap().0;
    for field in starts.split("key: ").skip(1) {
        check(field.split('"').nth(1).unwrap());
    }
    let quick = include_str!("../../../../../crates/larp-ingame-ui/src/settings.rs")
        .split_once("pub enum SettingId {").unwrap().1.split_once('}').unwrap().0;
    for id in quick.split(',').map(str::trim).filter(|id| !id.is_empty()) {
        check(match id {
            "Upscaler" | "RayReconstruction" => "upscaler",
            "UpscaleQuality" => "upscaler_mode",
            "DlssPreset" => "dlss_preset",
            "RrMode" => "rr_mode",
            "FrameGen" => "frame_generation",
            "StreamlineFg" => "streamline",
            "Reflex" => "reflex",
            "RtQuality" => "rt_ultra",
            "Refresh" => "frame_rate",
            "Hdr" => "hdr",
            "HdrPeak" => "hdr_peak_nits",
            "Sharpening" => "sharpening",
            "TextureDetail" => "texture_detail",
            "MotionBlur" => "motion_blur",
            "PerfHud" => "perf_overlay",
            "Prompts" => "prompts",
            "ReduceMotion" => "reduce_motion",
            "BootHint" => "overlay_hint",
            "MenuStyle" => "overlay_style",
            "PadChord" => "pad_chord",
            "FrameWarp" => "frame_warp",
            "DlssNr" => continue, // UNLISTED in the engine
            "HdrPaperWhite" => "hdr_paper_white",
            "KbmEnabled" => "kbm_enabled",
            "KeyboardDriving" => "keyboard_driving",
            "HeatHaze" => "heatwave",
            "DepthOfField" => "depth_of_field",
            "Vignette" => "vignette",
            "Resolution" => "resolution",
            "AdaptivePacing" => "adaptive_pacing",
            "Vsync" => "vsync",
            "RtGiUltra" => "rt_gi_ultra",
            "ControlPreset" => "preset",
            "FirstPerson" => "first_person",
            "TouchpadMap" => "ds_touchpad_map",
            "PadFirstPerson" => "pad_first_person",
            "WindowMode" => "window_mode",
            "HdrBrightness" => "hdr_brightness",
            "SharpenMode" => "sharpen_mode",
            "DsTriggers" => "ds_triggers",
            "DsHaptics" => "ds_haptics",
            "FirstPersonFov" => "first_person_fov",
            "Stabilise" => "upscaler_stabilise",
            _ => panic!("Map new F10 quick setting {id}"),
        });
    }
}
