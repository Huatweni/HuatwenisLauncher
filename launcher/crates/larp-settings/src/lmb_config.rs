//! Zero-dependency `lmb.toml` (`schema_version = 1`) parser, serializer, and typed schema.
//!
//! Matches `LMB-TOML-CONTRACT.md`:
//! - Strict valid TOML v1.0 output with deterministic section order and literal `'...'`
//!   strings for Windows paths containing backslashes.
//! - Tolerant Notepad-friendly reader: strips UTF-8 BOM, supports `#` and `;` comments,
//!   tolerates unescaped Windows drive/path backslashes inside double quotes, accepts
//!   `true`/`false`/`on`/`off`/`1`/`0` booleans, and preserves unknown keys and sections
//!   losslessly.

use crate::Map;
use anyhow::{Result, bail, ensure};
use serde::{Deserialize, Serialize};

pub const SCHEMA_VERSION: u32 = 1;

/// Canonical keys owned by `[display]` or `[graphics]` that must not be duplicated in
/// `[graphics.game]`.
pub const CANONICAL_GAME_KEYS: &[&str] = &[
    "resolution",
    "upscaler",
    "upscaler_mode",
    "rr_mode",
    "frame_generator",
    "frame_generation",
    "reflex",
    "frame_rate",
    "vram_limit",
    "depth_of_field",
    "tree_tessellation_enabled",
    "hdr_peak_nits",
    "borderless",
    "first_person",
];

const LEGACY_PAD_CHORD_KEY: &str = "overlay_pad_chord";

pub const ADDON_ULTIMATE_EDITION: &str = "9PN4LLBR8RCH";
pub const ADDON_VICE_CITY_PACK: &str = "9PLVSSH8849X";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum TomlValue {
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    Array(Vec<String>),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MetaConfig {
    pub schema_version: u32,
    pub profile: String,
    pub console: String,
    pub game_dir: String,
    pub setup_done: bool,
    pub cache_dir: String,
    pub shader_replace_version: String,
    pub cache_epoch: String,
    pub shader_hash: String,
    pub last_version: String,
    pub cache_slot: String,
    pub old_cache_dir: String,
}

impl Default for MetaConfig {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            profile: "auto".into(),
            console: "series-x".into(),
            game_dir: String::new(),
            setup_done: false,
            cache_dir: String::new(),
            shader_replace_version: String::new(),
            cache_epoch: String::new(),
            shader_hash: String::new(),
            last_version: String::new(),
            cache_slot: String::new(),
            old_cache_dir: String::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DisplayConfig {
    pub monitor: String,
    pub resolution: String,
    pub window_mode: String,
    pub frame_pacing: String,
    pub vsync_before_auto: bool,
    pub frame_rate: u32,
    pub vsync: bool,
    pub no_tearing: bool,
    pub hdr: bool,
    pub hdr_auto: bool,
    pub hdr_tonemap: String,
    pub hdr_peak_nits: u32,
    pub hdr_paper_white: u32,
    #[serde(default = "default_hdr_brightness")]
    pub hdr_brightness: f32,
    /// Distinguishes an explicit 1.0 from the inherited runtime default.
    #[serde(default)]
    hdr_brightness_default_explicit: bool,
    pub background_fps: u32,
    pub stretch: bool,
}

impl Default for DisplayConfig {
    fn default() -> Self {
        Self {
            monitor: "primary".into(),
            resolution: "match_monitor".into(),
            window_mode: "borderless".into(),
            frame_pacing: "manual".into(),
            vsync_before_auto: false,
            frame_rate: 0,
            vsync: false,
            no_tearing: false,
            hdr: false,
            hdr_auto: true,
            hdr_tonemap: "renodrt".into(),
            hdr_peak_nits: 1000,
            hdr_paper_white: 200,
            hdr_brightness: default_hdr_brightness(),
            hdr_brightness_default_explicit: false,
            background_fps: 30,
            stretch: false,
        }
    }
}

fn default_hdr_brightness() -> f32 {
    1.0
}

impl DisplayConfig {
    pub fn set_hdr_brightness(&mut self, value: f32) {
        if !value.is_nan() {
            self.hdr_brightness = value.clamp(0.25, 4.0);
            self.hdr_brightness_default_explicit = self.hdr_brightness == default_hdr_brightness();
        }
    }

    pub fn hdr_brightness_override(&self) -> Option<f32> {
        let value = self.hdr_brightness.clamp(0.25, 4.0);
        (value.is_finite()
            && (value != default_hdr_brightness() || self.hdr_brightness_default_explicit))
            .then_some(value)
    }
}

fn default_sharpen_mode() -> String {
    "nis".into()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GraphicsConfig {
    pub upscaler: String,
    pub upscaler_mode: String,
    pub rr_mode: String,
    pub dlss_preset: String,
    #[serde(default = "default_sharpen_mode")]
    pub sharpen_mode: String,
    pub frame_generator: String,
    pub frame_generation: String,
    pub streamline: String,
    pub mfg_unlocker: String,
    pub xess_fg: String,
    pub reflex: String,
    pub frame_warp: String,
    pub frame_warp_with_fg: bool,
    pub dlss_nr: bool,
    pub dlss_nr_build: String,
    pub dlss_nr_intensity: u32,
    pub dlss_nr_structure: u32,
    pub dlss_nr_tone: u32,
    pub dlss_nr_skin: u32,
    pub rt_ultra: String,
    pub rt_gi_ultra: bool,
    pub depth_of_field: bool,
    pub vignette: bool,
    pub heatwave: bool,
    pub view_distance: String,
    /// Crowd and traffic density, "0%" to "150%" (the engine's `crowd_density` /
    /// `traffic_density`, live in F10 as well).
    pub crowd_density: String,
    pub traffic_density: String,
    pub movies: String,
    pub tree_tessellation_enabled: bool,
    pub hair_tile_shadows: bool,
    pub rr_rt_blend: String,
    pub aniso_16: bool,
    pub weather_fix: bool,
    pub ui_half: String,
    pub low_memory: String,
    pub prewarm_tier: String,
    pub vram_limit: String,
    pub shader_replace: String,
    pub stream_budget: u32,
    pub card_budget: u32,
    pub game: Map<String>,
}

impl Default for GraphicsConfig {
    fn default() -> Self {
        Self {
            upscaler: "dlss-rr".into(),
            upscaler_mode: "balanced".into(),
            rr_mode: "default".into(),
            dlss_preset: "default".into(),
            sharpen_mode: default_sharpen_mode(),
            frame_generator: "dlss".into(),
            frame_generation: "off".into(),
            streamline: "auto".into(),
            mfg_unlocker: "auto".into(),
            xess_fg: "auto".into(),
            reflex: "on".into(),
            frame_warp: "off".into(),
            frame_warp_with_fg: false,
            dlss_nr: false,
            dlss_nr_build: "auto".into(),
            dlss_nr_intensity: 100,
            dlss_nr_structure: 50,
            dlss_nr_tone: 50,
            dlss_nr_skin: 50,
            rt_ultra: "off".into(),
            rt_gi_ultra: false,
            depth_of_field: true,
            vignette: true,
            heatwave: true,
            view_distance: "1.00".into(),
            crowd_density: "100%".into(),
            traffic_density: "100%".into(),
            movies: "intro".into(),
            tree_tessellation_enabled: false,
            hair_tile_shadows: true,
            rr_rt_blend: "off".into(),
            aniso_16: true,
            weather_fix: true,
            ui_half: "default".into(),
            low_memory: "auto".into(),
            prewarm_tier: "full".into(),
            vram_limit: "off".into(),
            shader_replace: "auto".into(),
            stream_budget: 0,
            card_budget: 0,
            game: Map::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ControlsConfig {
    pub first_person_fov: u32,
    pub kbm_enabled: bool,
    pub keyboard_driving: bool,
    pub mixed_input: bool,
    pub prompts: String,
    pub preset: String,
    pub sensitivity: f32,
    pub invert_y: bool,
    pub native_aim: bool,
    pub menu_mouse: bool,
    pub first_person: bool,
    pub pad_first_person: String,
    pub ds_haptics: bool,
    pub ds_haptics_gain: i32,
    pub ds_triggers: bool,
    pub ds_trigger_strength: u32,
    pub ds_trigger_rumble: bool,
    pub ds_speaker: bool,
    pub ds_speaker_gain: i32,
    pub ds_police_radio: bool,
    pub ds_lightbar: bool,
    pub ds_touchpad_map: bool,
    pub bindings: Map<String>,
}

impl Default for ControlsConfig {
    fn default() -> Self {
        Self {
            first_person_fov: 0,
            kbm_enabled: true,
            keyboard_driving: false,
            mixed_input: true,
            prompts: "auto".into(),
            preset: "default".into(),
            sensitivity: 1.0,
            invert_y: false,
            native_aim: true,
            menu_mouse: true,
            first_person: false,
            pad_first_person: "off".into(),
            ds_haptics: true,
            ds_haptics_gain: 0,
            ds_triggers: true,
            ds_trigger_strength: 100,
            ds_trigger_rumble: true,
            ds_speaker: true,
            ds_speaker_gain: 0,
            ds_police_radio: true,
            ds_lightbar: true,
            ds_touchpad_map: true,
            bindings: Map::new(),
        }
    }
}

impl ControlsConfig {
    pub fn set_pad_first_person(&mut self, raw: &str) -> bool {
        let choice = raw.trim().to_ascii_lowercase();
        if matches!(choice.as_str(), "off" | "stick_clicks" | "steam_grip") {
            self.pad_first_person = choice;
            true
        } else {
            false
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AddonsConfig {
    pub ultimate_edition: bool,
    pub vice_city_pack: bool,
    pub extra_ids: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UiConfig {
    pub overlay_style: String,
    pub perf_overlay: String,
    pub hud_specs: bool,
    pub pad_chord: bool,
    pub panel_corner: String,
    pub panel_opacity: u32,
    pub panel_scale: u32,
    pub ui_theme: String,
    pub skip_splash: bool,
    pub test_builds: bool,
    pub update_feed: String,
    pub panel_color: String,
    pub advisor: bool,
    pub reduce_motion: bool,
    pub check_updates: bool,
}

impl Default for UiConfig {
    fn default() -> Self {
        Self {
            overlay_style: "quick".into(),
            perf_overlay: "off".into(),
            hud_specs: false,
            pad_chord: true,
            panel_corner: "top-right".into(),
            panel_opacity: 75,
            panel_scale: 100,
            ui_theme: "graphite".into(),
            skip_splash: false,
            test_builds: false,
            update_feed: "github:Huatweni/HuatwenisLauncher".into(),
            panel_color: "graphite".into(),
            advisor: true,
            reduce_motion: false,
            check_updates: true,
        }
    }
}

/// Game settings of the Huatweni preset (see `apply_profile`).
/// v1.6: the console's own graphics (Series S profile) plus our flicker fixes only. The raised
/// reflections and shadows of 1.3-1.5 filled the 10 GB card: textures thinned to their lowest
/// level and the frame rate sank from 30 to 19 over 15 minutes. VODKA 0.8.1's way (Series S,
/// DLSS Quality, 80% detail distance, game defaults) held 30 with 1 GB to spare.
pub const HUATWENI_GAME: &[(&str, &str)] = &[
    // v1.5.3: no sun screen-space shadows: 2 dithered at DLSS's input size (grainy shadows).
    ("directional_screen_space_shadow_quality", "0"),
    // No ray-traced shadows of moving objects: rebuilt every frame for each car and boat,
    // they flickered on yachts and took GPU time in the busiest scenes.
    ("rt_dynamic_shadows", "off"),
    // The engine holds these at Low whatever is asked (glowing hair, blocky lamp tiles).
    ("rt_directional_shadows", "low"),
    ("rt_local_shadows", "low"),
];

/// Engine variables the Huatweni preset sets through `[overrides]`.
/// - `LARP_FRAME_CAP=60`: shown-frame cap; with 2x generation the game renders 30.
/// - `LARP_CORES=tiers`: three-tier placement for the 8P+12E hybrid CPU.
/// - `LARP_CARD_CLOCK=1`: GPU busy-time in the log, so tuning works from data.
/// Texture sharpness stays on the engine's auto curve: NVIDIA's guide (`LARP_TEXTURE_BIAS=nvidia`,
/// 1.4.0) sat 0.8 of a level sharper at Balanced and made leaves, wires and window frames crawl.
pub const HUATWENI_OVERRIDES: &[(&str, &str)] = &[
    ("LARP_FRAME_CAP", "60"),
    ("LARP_CORES", "tiers"),
    ("LARP_CARD_CLOCK", "1"),
];

// These command-line trials suggest fixed refresh rates but never change the monitor.
const PACING_TRIALS: &[(&str, u32, &str)] = &[
    ("pace-30", 30, "60, 120 or 180 Hz"),
    ("pace-40", 40, "80 or 160 Hz"),
    ("pace-45", 45, "90 or 180 Hz"),
];

fn pacing_trial(name: &str) -> Option<(&'static str, u32, &'static str)> {
    PACING_TRIALS.iter().copied().find(|(key, _, _)| name.trim().eq_ignore_ascii_case(key))
}

/// Game settings of the "For my love" preset: Ryzen 5 7600X + RTX 3060 Ti 8 GB at
/// 1440p 180 Hz fixed refresh (see `apply_profile`). v1.6: the same as Huatweni (console
/// graphics plus the flicker fixes); 1.5's raised settings locked an 8 GB card at 10 fps in
/// busy scenes once its memory ran out.
pub const LOVE_GAME: &[(&str, &str)] = HUATWENI_GAME;

/// Engine variables the "For my love" preset sets through `[overrides]`.
/// - `LARP_FRAME_CAP=60`: 60 shown fps from a 30 fps base with 2x generation: three
///   refreshes of 180 Hz each, so motion stays even without G-Sync.
/// - `LARP_CARD_CLOCK=1`: GPU use in the F9 HUD.
/// No `LARP_CORES=tiers`: the 7600X's six equal Zen 4 cores have no tiers to place.
/// Texture sharpness stays on the engine's auto curve (see [`HUATWENI_OVERRIDES`]).
pub const LOVE_OVERRIDES: &[(&str, &str)] = &[
    ("LARP_FRAME_CAP", "60"),
    ("LARP_CARD_CLOCK", "1"),
];

/// Engine switches for one diagnostic run (flight recorder, slow-submission and audio
/// profiling): they cost frames, so picking a preset clears them whatever their value.
/// A copied install kept `LARP_FLIGHT_RECORDER=1` from a test session and an 8 GB card
/// paid for it in every frame.
pub const DIAGNOSTIC_OVERRIDES: &[&str] = &[
    "LARP_FLIGHT_RECORDER",
    "LARP_FLIGHT_MOUSE",
    "LARP_SLOW_SUBMIT_MS",
    "LARP_AUDIO_SPATIAL_PCM",
    "LARP_KEPT_AGAIN",
];

/// The Rockstar intro is the launcher's Tools switch alone (`graphics.movies`): presets
/// before 1.5 also set this override, which a preset switch now clears.
const OLD_INTRO_OVERRIDE: (&str, &str) = ("LARP_SKIP_INTRO", "1");
/// NVIDIA's texture sharpness, set by the 1.4 presets; it made fine detail flicker. A preset
/// switch clears it.
const OLD_BIAS_OVERRIDE: (&str, &str) = ("LARP_TEXTURE_BIAS", "nvidia");

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LmbConfig {
    pub meta: MetaConfig,
    pub display: DisplayConfig,
    pub graphics: GraphicsConfig,
    pub controls: ControlsConfig,
    pub addons: AddonsConfig,
    pub ui: UiConfig,
    pub overrides: Map<String>,
    /// Unknown keys inside known sections, preserved losslessly across round-trips.
    pub extra_keys: Map<Map<TomlValue>>,
    /// Unknown sections, preserved losslessly across round-trips.
    pub extra_sections: Map<Map<TomlValue>>,
}

impl LmbConfig {
    pub fn parse(input: &str) -> Result<Self> {
        let mut cfg = Self::default();
        let text = input.strip_prefix('\u{feff}').unwrap_or(input);
        let mut section = String::new();
        let mut pad_chord_written = false;

        for (idx, raw_line) in text.lines().enumerate() {
            let line_no = idx + 1;
            let stripped = strip_comment(raw_line).trim();
            if stripped.is_empty() {
                continue;
            }
            if stripped.starts_with('[') {
                ensure!(
                    stripped.ends_with(']') && stripped.len() >= 3,
                    "lmb.toml:{line_no}: malformed section header"
                );
                let name = stripped[1..stripped.len() - 1].trim();
                ensure!(
                    !name.is_empty() && !name.contains(['[', ']']),
                    "lmb.toml:{line_no}: invalid section header"
                );
                section = name.to_ascii_lowercase();
                continue;
            }
            let Some((raw_key, raw_val)) = split_key_value(stripped) else {
                bail!("lmb.toml:{line_no}: expected key = value");
            };
            let key = unquote_key(raw_key.trim());
            ensure!(!key.is_empty(), "lmb.toml:{line_no}: empty key");
            let val = parse_value(raw_val.trim(), line_no)?;
            pad_chord_written |= section == "ui" && key.eq_ignore_ascii_case("pad_chord");
            cfg.apply_parsed_entry(&section, &key, val);
        }

        cfg.adopt_legacy_pad_chord(pad_chord_written);
        cfg.dedup_canonical_game_keys();
        Ok(cfg)
    }

    pub fn serialize(&self) -> String {
        let mut out = String::with_capacity(4096);
        let mut copy = self.clone();
        copy.dedup_canonical_game_keys();

        // [meta]
        out.push_str("[meta]\n");
        write_u32(&mut out, "schema_version", copy.meta.schema_version);
        write_str(&mut out, "profile", &copy.meta.profile);
        write_str(&mut out, "console", &copy.meta.console);
        write_str(&mut out, "game_dir", &copy.meta.game_dir);
        write_bool(&mut out, "setup_done", copy.meta.setup_done);
        write_str(&mut out, "cache_dir", &copy.meta.cache_dir);
        write_str(
            &mut out,
            "shader_replace_version",
            &copy.meta.shader_replace_version,
        );
        for (key, value) in [
            ("cache_epoch", &copy.meta.cache_epoch),
            ("shader_hash", &copy.meta.shader_hash),
            ("last_version", &copy.meta.last_version),
            ("cache_slot", &copy.meta.cache_slot),
            ("old_cache_dir", &copy.meta.old_cache_dir),
        ] {
            if !value.is_empty() {
                write_str(&mut out, key, value);
            }
        }
        write_extras(&mut out, copy.extra_keys.get("meta"));

        // [display]
        out.push_str("\n[display]\n");
        write_str(&mut out, "monitor", &copy.display.monitor);
        write_str(&mut out, "resolution", &copy.display.resolution);
        write_str(&mut out, "window_mode", &copy.display.window_mode);
        write_str(&mut out, "frame_pacing", &copy.display.frame_pacing);
        write_bool(
            &mut out,
            "vsync_before_auto",
            copy.display.vsync_before_auto,
        );
        if let Some((_, base, rates)) = pacing_trial(&copy.meta.profile) {
            if copy.display.frame_rate == base && copy.graphics.frame_generation == "2x" {
                out.push_str(&format!("# {base} real fps at 2x targets {} shown. Suggested refresh: {rates}.\n", base * 2));
            }
        }
        write_u32(&mut out, "frame_rate", copy.display.frame_rate);
        write_bool(&mut out, "vsync", copy.display.vsync);
        write_bool(&mut out, "no_tearing", copy.display.no_tearing);
        write_bool(&mut out, "hdr", copy.display.hdr);
        write_bool(&mut out, "hdr_auto", copy.display.hdr_auto);
        write_str(&mut out, "hdr_tonemap", &copy.display.hdr_tonemap);
        write_u32(&mut out, "hdr_peak_nits", copy.display.hdr_peak_nits);
        write_u32(&mut out, "hdr_paper_white", copy.display.hdr_paper_white);
        if let Some(value) = copy.display.hdr_brightness_override() {
            out.push_str(&format!("hdr_brightness = {value:?}\n"));
        }
        write_u32(&mut out, "background_fps", copy.display.background_fps);
        write_bool(&mut out, "stretch", copy.display.stretch);
        write_extras(&mut out, copy.extra_keys.get("display"));

        // [graphics]
        out.push_str("\n[graphics]\n");
        write_str(&mut out, "upscaler", &copy.graphics.upscaler);
        write_str(&mut out, "upscaler_mode", &copy.graphics.upscaler_mode);
        write_str(&mut out, "rr_mode", &copy.graphics.rr_mode);
        write_str(&mut out, "dlss_preset", &copy.graphics.dlss_preset);
        write_str(&mut out, "sharpen_mode", &copy.graphics.sharpen_mode);
        write_str(&mut out, "frame_generator", &copy.graphics.frame_generator);
        write_str(
            &mut out,
            "frame_generation",
            &copy.graphics.frame_generation,
        );
        write_str(&mut out, "streamline", &copy.graphics.streamline);
        write_str(&mut out, "mfg_unlocker", &copy.graphics.mfg_unlocker);
        write_str(&mut out, "xess_fg", &copy.graphics.xess_fg);
        write_str(&mut out, "reflex", &copy.graphics.reflex);
        write_str(&mut out, "frame_warp", &copy.graphics.frame_warp);
        write_bool(
            &mut out,
            "frame_warp_with_fg",
            copy.graphics.frame_warp_with_fg,
        );
        write_bool(&mut out, "dlss_nr", copy.graphics.dlss_nr);
        write_str(&mut out, "dlss_nr_build", &copy.graphics.dlss_nr_build);
        write_u32(
            &mut out,
            "dlss_nr_intensity",
            copy.graphics.dlss_nr_intensity,
        );
        write_u32(
            &mut out,
            "dlss_nr_structure",
            copy.graphics.dlss_nr_structure,
        );
        write_u32(&mut out, "dlss_nr_tone", copy.graphics.dlss_nr_tone);
        write_u32(&mut out, "dlss_nr_skin", copy.graphics.dlss_nr_skin);
        write_str(&mut out, "rt_ultra", &copy.graphics.rt_ultra);
        write_bool(&mut out, "rt_gi_ultra", copy.graphics.rt_gi_ultra);
        write_bool(&mut out, "depth_of_field", copy.graphics.depth_of_field);
        write_bool(&mut out, "vignette", copy.graphics.vignette);
        write_bool(&mut out, "heatwave", copy.graphics.heatwave);
        write_str(&mut out, "view_distance", &copy.graphics.view_distance);
        write_str(&mut out, "crowd_density", &copy.graphics.crowd_density);
        write_str(&mut out, "traffic_density", &copy.graphics.traffic_density);
        write_str(&mut out, "movies", &copy.graphics.movies);
        write_bool(
            &mut out,
            "tree_tessellation_enabled",
            copy.graphics.tree_tessellation_enabled,
        );
        write_bool(
            &mut out,
            "hair_tile_shadows",
            copy.graphics.hair_tile_shadows,
        );
        write_str(&mut out, "rr_rt_blend", &copy.graphics.rr_rt_blend);
        write_bool(&mut out, "aniso_16", copy.graphics.aniso_16);
        write_bool(&mut out, "weather_fix", copy.graphics.weather_fix);
        write_str(&mut out, "ui_half", &copy.graphics.ui_half);
        write_str(&mut out, "low_memory", &copy.graphics.low_memory);
        write_str(&mut out, "prewarm_tier", &copy.graphics.prewarm_tier);
        write_str(&mut out, "vram_limit", &copy.graphics.vram_limit);
        write_str(&mut out, "shader_replace", &copy.graphics.shader_replace);
        write_u32(&mut out, "stream_budget", copy.graphics.stream_budget);
        write_u32(&mut out, "card_budget", copy.graphics.card_budget);
        write_extras(&mut out, copy.extra_keys.get("graphics"));

        // [graphics.game]
        out.push_str("\n[graphics.game]\n");
        for (k, v) in &copy.graphics.game {
            write_str(&mut out, k, v);
        }

        // [controls]
        out.push_str("\n[controls]\n");
        write_u32(&mut out, "first_person_fov", copy.controls.first_person_fov);
        write_bool(&mut out, "kbm_enabled", copy.controls.kbm_enabled);
        write_bool(&mut out, "keyboard_driving", copy.controls.keyboard_driving);
        write_bool(&mut out, "mixed_input", copy.controls.mixed_input);
        write_str(&mut out, "prompts", &copy.controls.prompts);
        write_str(&mut out, "preset", &copy.controls.preset);
        write_f32(&mut out, "sensitivity", copy.controls.sensitivity);
        write_bool(&mut out, "invert_y", copy.controls.invert_y);
        write_bool(&mut out, "native_aim", copy.controls.native_aim);
        write_bool(&mut out, "menu_mouse", copy.controls.menu_mouse);
        write_bool(&mut out, "first_person", copy.controls.first_person);
        write_str(
            &mut out,
            "pad_first_person",
            &copy.controls.pad_first_person,
        );
        write_bool(&mut out, "ds_haptics", copy.controls.ds_haptics);
        write_i32(&mut out, "ds_haptics_gain", copy.controls.ds_haptics_gain);
        write_bool(&mut out, "ds_triggers", copy.controls.ds_triggers);
        write_u32(
            &mut out,
            "ds_trigger_strength",
            copy.controls.ds_trigger_strength,
        );
        write_bool(
            &mut out,
            "ds_trigger_rumble",
            copy.controls.ds_trigger_rumble,
        );
        write_bool(&mut out, "ds_speaker", copy.controls.ds_speaker);
        write_i32(&mut out, "ds_speaker_gain", copy.controls.ds_speaker_gain);
        write_bool(&mut out, "ds_police_radio", copy.controls.ds_police_radio);
        write_bool(&mut out, "ds_lightbar", copy.controls.ds_lightbar);
        write_bool(&mut out, "ds_touchpad_map", copy.controls.ds_touchpad_map);
        write_extras(&mut out, copy.extra_keys.get("controls"));

        // [controls.bindings]
        out.push_str("\n[controls.bindings]\n");
        for (k, v) in &copy.controls.bindings {
            write_str(&mut out, k, v);
        }

        // [addons]
        out.push_str("\n[addons]\n");
        write_bool(&mut out, "ultimate_edition", copy.addons.ultimate_edition);
        write_bool(&mut out, "vice_city_pack", copy.addons.vice_city_pack);
        write_array(&mut out, "extra_ids", &copy.addons.extra_ids);
        write_extras(&mut out, copy.extra_keys.get("addons"));

        // [ui]
        out.push_str("\n[ui]\n");
        write_str(&mut out, "overlay_style", &copy.ui.overlay_style);
        write_str(&mut out, "perf_overlay", &copy.ui.perf_overlay);
        write_bool(&mut out, "hud_specs", copy.ui.hud_specs);
        write_bool(&mut out, "pad_chord", copy.ui.pad_chord);
        write_str(&mut out, "panel_corner", &copy.ui.panel_corner);
        write_u32(&mut out, "panel_opacity", copy.ui.panel_opacity);
        write_u32(&mut out, "panel_scale", copy.ui.panel_scale);
        write_str(&mut out, "ui_theme", &copy.ui.ui_theme);
        write_bool(&mut out, "skip_splash", copy.ui.skip_splash);
        write_bool(&mut out, "test_builds", copy.ui.test_builds);
        write_str(&mut out, "update_feed", &copy.ui.update_feed);
        write_str(&mut out, "panel_color", &copy.ui.panel_color);
        write_bool(&mut out, "advisor", copy.ui.advisor);
        write_bool(&mut out, "reduce_motion", copy.ui.reduce_motion);
        write_bool(&mut out, "check_updates", copy.ui.check_updates);
        write_extras(&mut out, copy.extra_keys.get("ui"));

        // [overrides]
        out.push_str("\n[overrides]\n");
        for (k, v) in &copy.overrides {
            write_str(&mut out, k, v);
        }
        const HELPFUL_OVERRIDES: &[(&str, &str)] = &[
            (
                "LARP_TEXTURE_BIAS",
                "# IN CASE YOU'RE EXPERIENCING FLICKER WITH RR, UNCOMMENT THIS:\n# LARP_TEXTURE_BIAS = \"nvidia\"\n",
            ),
            (
                "LARP_DLSS_RR_PRESET",
                "# LARP_DLSS_RR_PRESET = \"d\"       # try \"d\" or \"e\" if default RR model shimmers\n",
            ),
            (
                "LARP_RR_HIT_DISTANCE",
                "# LARP_RR_HIT_DISTANCE = \"0\"      # disables reflection hit-distance guide for RR\n",
            ),
            (
                "LARP_DLSS_JITTER_32",
                "# LARP_DLSS_JITTER_32 = \"0\"       # disables 32-phase jitter if distant lights shimmer\n",
            ),
            (
                "LARP_OVERLAY_LEGACY",
                "# LARP_OVERLAY_LEGACY = \"1\"       # classic compact FPS counter (or press Shift+F9 in-game)\n",
            ),
            (
                "LARP_DETAIL_DISTANCE",
                "# LARP_DETAIL_DISTANCE = \"0\"  # restore original building and object texture distances\n",
            ),
            (
                "LARP_DSTORAGE_MIP_PRIORITY",
                "# LARP_DSTORAGE_MIP_PRIORITY = \"0\"  # disable the DirectStorage mip scheduling boost\n",
            ),
            (
                "LARP_DSTORAGE_TRACE",
                "# LARP_DSTORAGE_TRACE = \"1\"  # log DirectStorage queue and read times\n",
            ),
            (
                "LARP_KEPT_MID_LIMIT",
                "# LARP_KEPT_MID_LIMIT = \"0\"  # restore the smaller midrange texture cache\n",
            ),
            (
                "LARP_KEPT_DETAIL",
                "# LARP_KEPT_DETAIL = \"1\"  # give recent fine mip levels a second chance in the cache\n",
            ),
            (
                "LARP_DSTORAGE_BARRIER_PRIO",
                "# LARP_DSTORAGE_BARRIER_PRIO = \"1\"  # prioritize final reads at stalled barriers\n",
            ),
            (
                "LARP_SHADOW_TRACE",
                "# LARP_SHADOW_TRACE = \"1\"  # log texture slot waits and releases every 30 seconds\n",
            ),
            (
                "LARP_POPIN_TRACE",
                "# LARP_POPIN_TRACE = \"1\"  # log texture changes and waits every 30 seconds\n",
            ),
            (
                "LARP_PREWARM_TIER",
                "# LARP_PREWARM_TIER = \"fast\"      # faster boot once cache is warm\n",
            ),
        ];
        if !copy.overrides.contains_key("LARP_TEXTURE_BIAS") {
            out.push_str(HELPFUL_OVERRIDES[0].1);
        }
        let missing_helpful: Vec<&str> = HELPFUL_OVERRIDES[1..]
            .iter()
            .filter(|(key, _)| !copy.overrides.contains_key(*key))
            .map(|(_, line)| *line)
            .collect();
        if !missing_helpful.is_empty() {
            out.push_str("# Helpful optional overrides (uncomment as needed):\n");
            for line in missing_helpful {
                out.push_str(line);
            }
        }

        // Unknown sections preserved losslessly
        for (sec, kvs) in &copy.extra_sections {
            out.push('\n');
            out.push('[');
            out.push_str(sec);
            out.push_str("]\n");
            write_extras(&mut out, Some(kvs));
        }

        out
    }

    // TEST7 setup preserves lmb.toml. Upgrade only the unedited owner preset on Play.
    pub fn upgrade_stock_huatweni(&mut self) -> Result<bool> {
        if self.meta.profile != "huatweni" || self.meta.console != "series-s" {
            return Ok(false);
        }
        let mut old = Self::default();
        old.apply_profile("console-like")?;
        old.graphics.view_distance = "0.80".into();
        if self.graphics != old.graphics || self.overrides != old.overrides
            || self.display.resolution != old.display.resolution || self.display.frame_rate != 30
            || self.display.frame_pacing != "manual" || !self.display.no_tearing {
            return Ok(false);
        }
        self.apply_profile("huatweni")?;
        Ok(true)
    }

    /// Canonicalize profile name from UI/CLI aliases (`"PS5 Pro"`, `"High End PC"`, `"Cinematic"`, etc.).
    pub fn canonical_profile_name(name: &str) -> Option<&'static str> {
        if let Some((key, _, _)) = pacing_trial(name) {
            return Some(key);
        }
        match name.trim().to_ascii_lowercase().as_str() {
            "low-end" | "low-end pc" | "low-end (6 gb)" | "low" => Some("low-end"),
            "series-s" | "series s" | "series s (xss)" | "xss" => Some("series-s"),
            "series-x" | "series x" | "series x (xsx)" | "xsx" => Some("series-x"),
            "ps5-pro" | "ps5 pro" => Some("ps5-pro"),
            "huatweni" | "huatweni's" | "huatweni (rtx 3080)" | "rtx-3080" => Some("huatweni"),
            "console-like" => Some("console-like"),
            "for-my-love" | "for my love" | "for my love." | "love" | "rtx-3060-ti" => Some("for-my-love"),
            "high-end" | "high-end pc" | "high end pc" | "cinematic" | "ultra" => Some("high-end"),
            "default" | "auto" => Some("ps5-pro"),
            "custom" => Some("custom"),
            _ => None,
        }
    }

    /// Apply a named quality profile while preserving display resolution and visual preferences.
    /// Restore `vsync` if leaving `auto_vrr`
    /// and avoid the old `Cinematic` `sync_interval = 2` + `alpha_transmission = ultra` self-conflict.
    pub fn apply_profile(&mut self, name: &str) -> Result<()> {
        let profile = Self::canonical_profile_name(name)
            .ok_or_else(|| anyhow::anyhow!("Unknown profile: {name}"))?;

        // Always restore vsync when leaving auto_vrr via a preset switch!
        if self.display.frame_pacing == "auto_vrr" {
            self.display.vsync = self.display.vsync_before_auto;
            self.display.frame_pacing = "manual".into();
        }

        let leaving_owner = self.meta.profile == "huatweni" && profile != "huatweni";
        let previous_trial = pacing_trial(&self.meta.profile);
        let was_huatweni = previous_trial.is_some()
            || ["huatweni", "for-my-love", "console-like"].iter().any(|p| self.meta.profile.eq_ignore_ascii_case(p));
        self.meta.profile = profile.into();
        if profile == "custom" {
            return Ok(());
        }
        if let Some((_, base, _)) = previous_trial {
            if self.overrides.get("LARP_FRAME_CAP").is_some_and(|v| v == &(base * 2).to_string()) {
                self.overrides.remove("LARP_FRAME_CAP");
            }
        }
        // Change cadence on the current scene settings without applying a graphics preset.
        if let Some((_, base, _)) = pacing_trial(profile) {
            self.display.frame_rate = base;
            self.display.frame_pacing = "manual".into();
            self.display.no_tearing = true;
            self.graphics.frame_generator = "dlss".into();
            self.graphics.frame_generation = "2x".into();
            self.graphics.reflex = "boost".into();
            for key in ["LARP_FRAME_RATE", "LARP_FRAME_PACING", "LARP_FRAME_GENERATOR", "LARP_FRAME_GENERATION", "LARP_REFLEX"] {
                self.overrides.remove(key);
            }
            self.overrides.insert("LARP_FRAME_CAP".into(), (base * 2).to_string());
            self.dedup_canonical_game_keys();
            return Ok(());
        }
        if leaving_owner {
            // Do not carry the 3080 settings into another GPU's preset.
            let defaults = Self::default();
            if self.graphics.mfg_unlocker == "on" {
                self.graphics.mfg_unlocker = defaults.graphics.mfg_unlocker;
            }
            if self.graphics.streamline == "on" {
                self.graphics.streamline = defaults.graphics.streamline;
            }
            if self.graphics.xess_fg == "off" {
                self.graphics.xess_fg = defaults.graphics.xess_fg;
            }
            if self.graphics.sharpen_mode == "rcas" {
                self.graphics.sharpen_mode = defaults.graphics.sharpen_mode;
            }
            if self.graphics.game.get("upscaler_sharpening").is_some_and(|v| v == "0.2") {
                self.graphics.game.remove("upscaler_sharpening");
            }
        }
        // Engine switches owned by the Huatweni preset. Only values that still
        // match the preset's own are removed, so a hand-edited override stays.
        for &(key, value) in HUATWENI_OVERRIDES.iter().chain(LOVE_OVERRIDES).chain([&OLD_INTRO_OVERRIDE, &OLD_BIAS_OVERRIDE]) {
            if self.overrides.get(key).is_some_and(|v| v == value) {
                self.overrides.remove(key);
            }
        }
        for key in DIAGNOSTIC_OVERRIDES {
            self.overrides.remove(*key);
        }
        if was_huatweni {
            self.display.no_tearing = false;
        }

        const HIGH_END_GAME: &[(&str, &str)] = &[
            ("particle_quality", "ultra"),
            ("subsurface_scatter_quality", "ultra"),
            ("tessellation", "ultra"),
            ("texture_quality", "ultra"),
            ("volumetrics_quality", "ultra"),
            ("water_quality", "high"),
            ("async_compute_enabled", "off"),
            ("damage_models_enabled", "on"),
            ("decal_quality", "ultra"),
            ("deepsurface_quality", "ultra"),
            ("fur_display_quality", "ultra"),
            ("hair_gpu_memory_budget", "ultra"),
            ("hair_simulation_quality", "ultra"),
            ("tex_lod_scale_global", "4"),
            ("tex_lod_scale_mat_high", "1"),
            ("tex_lod_scale_mat_med", "2"),
            ("tex_lod_scale_mat_low", "2"),
            ("tex_lod_scale_buildings", "2"),
            ("tex_lod_scale_objects", "2"),
            ("tex_lod_scale_hd", "4"),
            ("tex_lod_scale_orphan_hd", "4"),
            ("tex_lod_scale_lod", "8"),
            ("tex_lod_scale_slod1", "16"),
            ("tex_lod_scale_slod2", "32"),
            ("tex_lod_scale_slod3", "64"),
            ("tex_lod_scale_slod4", "128"),
            ("small_cull_threshold", "4"),
            ("max_tex_upgrades_per_frame", "40"),
            ("texture_streaming_quality", "ultra"),
            ("ped_max_texture_quality", "ultra"),
            ("ped_prop_max_texture_quality", "ultra"),
            ("pom_quality", "ultra"),
            ("shadow_alpha_shadow_quality", "ultra"),
            ("shadow_grass_shadows", "ultra"),
            ("shadow_long_shadows", "on"),
            ("shadow_particle_shadows", "on"),
            ("ssro_sample_count", "8"),
            ("vehicle_lod_bias", "-0.5"),
            ("vehicle_max_texture_quality", "ultra"),
            ("vehicle_hd_count", "8"),
            ("volumetrics_lighting_quality", "ultra"),
            ("volumetrics_raymarch_resolution_unclamped", "on"),
            ("water_lighting_quality", "ultra"),
            ("water_simulation_quality", "ultra"),
            ("water_surface_wave_sim_quality", "ultra"),
            ("water_tessellation_quality", "ultra"),
            ("weapon_max_texture_quality", "ultra"),
            ("vrs_enabled", "off"),
            ("timecycle_quality", "ultra"),
            ("manual_mip_bias", "0"),
            ("bvh_quality", "ultra+"),
            ("directional_shadow_quality", "ultra"),
            ("local_shadow_quality", "ultra"),
            ("shadow_soft_shadows", "ultra"),
        ];
        const PS5_PRO_GAME: &[(&str, &str)] = &[
            ("lighting_quality", "high"),
            ("particle_quality", "high"),
            ("subsurface_scatter_quality", "high"),
            ("tessellation", "high"),
            ("texture_quality", "high"),
            ("volumetrics_quality", "high"),
            ("water_quality", "high"),
            ("async_compute_enabled", "off"),
            ("damage_models_enabled", "on"),
            ("decal_quality", "high"),
            ("decoration_resolution_shift", "0"),
            ("deepsurface_quality", "high"),
            ("fur_display_quality", "high"),
            ("hair_gpu_memory_budget", "high"),
            ("hair_simulation_quality", "high"),
            ("texture_streaming_quality", "medium"),
            ("ped_max_texture_quality", "high"),
            ("ped_prop_max_texture_quality", "high"),
            ("pom_quality", "high"),
            ("shadow_alpha_shadow_quality", "high"),
            ("shadow_alpha_tinted_shadows", "on"),
            ("shadow_grass_shadows", "high"),
            ("shadow_long_shadows", "on"),
            ("shadow_particle_shadows", "on"),
            ("vehicle_max_texture_quality", "ultra"),
            ("vehicle_hd_count", "2"),
            ("volumetrics_lighting_quality", "medium"),
            ("volumetrics_raymarch_resolution_unclamped", "on"),
            ("water_lighting_quality", "high"),
            ("water_simulation_quality", "high"),
            ("water_surface_wave_sim_quality", "high"),
            ("weapon_max_texture_quality", "medium"),
            ("map_msaa", "on"),
            ("vrs_enabled", "off"),
            ("timecycle_quality", "medium"),
            ("bvh_quality", "ultra"),
            ("rt_directional_shadows", "low"),
            ("rt_lod_light_shadows", "on"),
            ("rt_dynamic_shadows", "on"),
            ("global_illumination_quality", "high"),
            ("reflection_quality", "high"),
            ("mirror_quality", "high"),
            ("directional_shadow_quality", "low"),
            ("local_shadow_quality", "low"),
            ("shadow_soft_shadows", "high"),
            ("directional_screen_space_shadow_quality", "2"),
        ];
        // Reset only preset-owned keys. Visual preferences such as motion blur
        // share this table with the preset's quality overrides.
        for &(key, _) in HIGH_END_GAME.iter().chain(PS5_PRO_GAME).chain(HUATWENI_GAME).chain(LOVE_GAME) {
            self.graphics.game.remove(key);
        }
        // Keys the 1.3-1.5 Huatweni and "For my love" presets set and v1.6 leaves to the title.
        for key in [
            "shadow_quality", "sync_interval", "alpha_transmission",
            "world_height_shadow_quality", "reflection_quality", "directional_shadow_quality",
            "local_shadow_quality", "shadow_soft_shadows",
        ] {
            self.graphics.game.remove(key);
        }
        self.graphics.tree_tessellation_enabled = false;
        self.graphics.stream_budget = 0;
        self.graphics.card_budget = 0;
        self.graphics.rt_ultra = "off".into();
        self.graphics.rt_gi_ultra = false;
        self.graphics.rr_mode = "default".into();
        self.graphics.rr_rt_blend = "off".into();
        self.graphics.hair_tile_shadows = true;
        self.graphics.aniso_16 = true;
        self.graphics.weather_fix = true;
        self.graphics.dlss_preset = "default".into();
        self.graphics.vram_limit = "off".into();
        self.graphics.view_distance = "1.00".into();
        self.graphics.crowd_density = "100%".into();
        self.graphics.traffic_density = "100%".into();

        match profile {
            "low-end" => {
                self.meta.console = "series-s".into();
                self.display.frame_rate = 30;
                self.graphics.upscaler = "dlss".into();
                self.graphics.upscaler_mode = "perf".into();
                self.graphics.frame_generator = "dlss".into();
                self.graphics.frame_generation = "off".into();
                self.graphics.reflex = "on".into();
                self.graphics.low_memory = "auto".into();
                self.graphics.ui_half = "off".into();
            }
            "series-s" => {
                self.meta.console = "series-s".into();
                self.display.frame_rate = 0;
                self.graphics.upscaler = "dlss".into();
                self.graphics.upscaler_mode = "balanced".into();
                self.graphics.frame_generator = "dlss".into();
                self.graphics.frame_generation = "2x".into();
                self.graphics.reflex = "on".into();
                self.graphics.low_memory = "auto".into();
                self.graphics.ui_half = "default".into();
            }
            "series-x" => {
                self.meta.console = "series-x".into();
                self.display.frame_rate = 0;
                self.graphics.upscaler = "dlss".into();
                self.graphics.upscaler_mode = "quality".into();
                self.graphics.frame_generator = "dlss".into();
                self.graphics.frame_generation = "2x".into();
                self.graphics.reflex = "boost".into();
                self.graphics.low_memory = "auto".into();
                self.graphics.ui_half = "default".into();
            }
            "ps5-pro" => {
                self.meta.console = "series-x".into();
                self.display.frame_rate = 0;
                self.graphics.upscaler = "dlss-rr".into();
                self.graphics.upscaler_mode = "balanced".into();
                self.graphics.frame_generator = "dlss".into();
                self.graphics.frame_generation = "2x".into();
                self.graphics.reflex = "boost".into();
                self.graphics.low_memory = "auto".into();
                self.graphics.ui_half = "default".into();
                self.graphics.game.extend(
                    PS5_PRO_GAME
                        .iter()
                        .map(|&(key, value)| (key.into(), value.into())),
                );
            }
            "huatweni" | "console-like" => {
                // Series S leaves headroom for DLSS Quality on a 10 GB RTX 3080.
                // Pace 30 rendered frames at the source, cap generated output at 60.
                self.meta.console = "series-s".into();
                self.display.frame_rate = 30;
                self.display.no_tearing = true;
                self.graphics.upscaler = "dlss".into();
                self.graphics.upscaler_mode = "quality".into();
                // DLSS 310.9 would pick its 2nd-gen model (M) on its own, which is
                // slow on RTX 30 cards; K is the sharp transformer that suits Ampere.
                self.graphics.dlss_preset = "k".into();
                // Console draw distance, below the earlier 125% experiment.
                self.graphics.view_distance = "1.00".into();
                for key in ["LARP_LOD_SCALE_DEFAULT", "LARP_UPSCALER", "LARP_UPSCALER_SCALE",
                            "LARP_DLSS_PRESET", "LARP_TEXTURE_BIAS"] {
                    self.overrides.remove(key);
                }
                if profile == "huatweni" {
                    // The v0.7 engine does not request the external DLL in auto mode.
                    self.graphics.streamline = "on".into();
                    self.graphics.mfg_unlocker = "on".into();
                    self.graphics.xess_fg = "off".into();
                    self.graphics.frame_warp = "off".into();
                    self.graphics.frame_warp_with_fg = false;
                    self.graphics.sharpen_mode = "rcas".into();
                    for (key, value) in [
                        ("upscaler_sharpening", "0.2"), ("motion_blur", "off"),
                        ("directional_shadow_quality", "high"), ("shadow_soft_shadows", "low"),
                        ("shadow_alpha_shadow_quality", "high"), ("shadow_long_shadows", "on"),
                    ] {
                        self.graphics.game.insert(key.into(), value.into());
                    }
                    for key in ["LARP_MFG_UNLOCKER", "LARP_FG_BACKEND", "LARP_FRAME_GENERATOR",
                                "LARP_FRAME_GENERATION", "LARP_FRAME_WARP", "LARP_XESS_FG",
                                "LARP_FRAME_RATE", "LARP_REFLEX", "LARP_SHARPEN_MODE"] {
                        self.overrides.remove(key);
                    }
                }
                // The blur fix the owner confirmed on this PC: no depth of field, no heatwave.
                self.graphics.depth_of_field = false;
                self.graphics.heatwave = false;
                self.graphics.crowd_density = "75%".into();
                self.graphics.traffic_density = "75%".into();
                // Streaming budget on the engine's own value (reset above): 4400 MiB
                // (1.4-1.5) let the pool outgrow the card.
                self.graphics.frame_generator = "dlss".into();
                self.graphics.frame_generation = "2x".into();
                self.graphics.reflex = "boost".into();
                self.graphics.low_memory = "auto".into();
                self.graphics.ui_half = "default".into();
                self.graphics.game.extend(
                    HUATWENI_GAME
                        .iter()
                        .map(|&(key, value)| (key.into(), value.into())),
                );
                self.overrides.extend(
                    HUATWENI_OVERRIDES
                        .iter()
                        .map(|&(key, value)| (key.into(), value.into())),
                );
            }
            "for-my-love" => {
                // Tuned for a Ryzen 5 7600X + RTX 3060 Ti 8 GB + 1440p 180 Hz fixed refresh.
                // Same pacing as Huatweni: a 30 fps base doubled by DLSS frame generation
                // to 60 shown, three refreshes of 180 Hz each. v1.6: the Series S profile
                // like Huatweni, with DLSS Balanced (1485x835): the 3060 Ti has ~70% of the
                // 3080's speed and 2 GB less memory. Streaming and card budgets stay on the
                // engine's own 8 GB auto values.
                self.meta.console = "series-s".into();
                self.display.frame_rate = 30;
                self.display.no_tearing = true;
                self.graphics.upscaler = "dlss".into();
                self.graphics.upscaler_mode = "balanced".into();
                self.graphics.dlss_preset = "k".into();
                self.graphics.view_distance = "0.80".into();
                // Same blur fix as Huatweni: no depth of field, no heatwave.
                self.graphics.depth_of_field = false;
                self.graphics.heatwave = false;
                self.graphics.crowd_density = "75%".into();
                self.graphics.traffic_density = "75%".into();
                self.graphics.frame_generator = "dlss".into();
                self.graphics.frame_generation = "2x".into();
                self.graphics.reflex = "boost".into();
                self.graphics.low_memory = "auto".into();
                self.graphics.ui_half = "default".into();
                self.graphics.game.extend(
                    LOVE_GAME
                        .iter()
                        .map(|&(key, value)| (key.into(), value.into())),
                );
                self.overrides.extend(
                    LOVE_OVERRIDES
                        .iter()
                        .map(|&(key, value)| (key.into(), value.into())),
                );
            }
            "high-end" => {
                self.meta.console = "series-x".into();
                self.display.frame_rate = 0;
                self.graphics.upscaler = "dlss-rr".into();
                self.graphics.upscaler_mode = "balanced".into();
                self.graphics.frame_generator = "dlss".into();
                self.graphics.frame_generation = "2x".into();
                self.graphics.reflex = "boost".into();
                self.graphics.low_memory = "auto".into();
                self.graphics.ui_half = "default".into();
                // NOTE: Deliberately omits sync_interval = 2 (conflicts with FG 2x)
                // and omits clamped alpha_transmission = ultra!
                self.graphics.game.extend(
                    HIGH_END_GAME
                        .iter()
                        .map(|&(key, value)| (key.into(), value.into())),
                );
            }
            _ => unreachable!(),
        }
        self.dedup_canonical_game_keys();
        Ok(())
    }

    /// Set frame pacing mode (`"manual"` or `"auto_vrr"`), saving and restoring `vsync`.
    pub fn set_frame_pacing(&mut self, mode: &str) {
        let next = if mode.eq_ignore_ascii_case("auto_vrr") || mode.eq_ignore_ascii_case("auto") {
            "auto_vrr"
        } else {
            "manual"
        };
        if next == "auto_vrr" && self.display.frame_pacing != "auto_vrr" {
            self.display.vsync_before_auto = self.display.vsync;
            self.display.vsync = false;
            self.display.frame_rate = 0;
        } else if next != "auto_vrr" && self.display.frame_pacing == "auto_vrr" {
            self.display.vsync = self.display.vsync_before_auto;
        }
        self.display.frame_pacing = next.into();
    }

    /// Set display resolution and clear any conflicting entry in `[graphics.game]`.
    pub fn set_resolution(&mut self, res: &str) {
        let normalized = match res.trim().to_ascii_lowercase().as_str() {
            "" | "default" | "monitor" | "match_monitor" => "match_monitor".to_string(),
            other => other.to_string(),
        };
        self.display.resolution = normalized;
        self.graphics.game.remove("resolution");
    }

    /// Apply a controls preset (`"default"`, `"vodka"`, `"classic"`).
    pub fn apply_controls_preset(&mut self, preset: &str) {
        let p = match preset.trim().to_ascii_lowercase().as_str() {
            "vodka" => "vodka",
            "classic" => "classic",
            _ => "default",
        };
        self.controls.preset = p.into();
        self.controls.bindings.clear();
        if p == "vodka" {
            self.controls.bindings.insert("Y".into(), "F".into());
            self.controls.bindings.insert("X".into(), "E".into());
            self.controls
                .bindings
                .insert("HalfTrigger".into(), "LeftAlt".into());
            self.controls
                .bindings
                .insert("WalkRunSprint".into(), "LeftShift".into());
        } else if p == "classic" {
            self.controls.bindings.insert("Y".into(), "F".into());
            self.controls.bindings.insert("X".into(), "R".into());
        }
    }

    /// Compute deduplicated `LARP_OWNED` addon IDs from `[addons]`.
    pub fn owned_addon_ids(&self) -> Vec<String> {
        let mut out = Vec::new();
        let mut push = |id: &str| {
            let norm = id.trim().to_ascii_uppercase();
            if !norm.is_empty() && norm != "NONE" && !out.contains(&norm) {
                out.push(norm);
            }
        };
        if self.addons.ultimate_edition {
            push(ADDON_ULTIMATE_EDITION);
        }
        if self.addons.vice_city_pack {
            push(ADDON_VICE_CITY_PACK);
        }
        for extra in &self.addons.extra_ids {
            for part in extra.split(',') {
                push(part);
            }
        }
        out
    }

    pub fn effective_console(&self) -> &str {
        if self.meta.console.eq_ignore_ascii_case("series-s") {
            "series-s"
        } else {
            "series-x"
        }
    }

    /// Build a short human-readable summary of differences from `previous` (for snapshot history).
    pub fn diff_summary(&self, previous: &Self) -> String {
        let mut changes = Vec::new();
        if self.meta.profile != previous.meta.profile {
            changes.push(format!("profile -> {}", self.meta.profile));
        }
        if self.display.resolution != previous.display.resolution {
            changes.push(format!("resolution -> {}", self.display.resolution));
        }
        if self.display.frame_pacing != previous.display.frame_pacing {
            changes.push(format!("pacing -> {}", self.display.frame_pacing));
        }
        if self.display.vsync != previous.display.vsync {
            changes.push(format!("vsync -> {}", self.display.vsync));
        }
        if self.display.hdr != previous.display.hdr {
            changes.push(format!("hdr -> {}", self.display.hdr));
        }
        if self.graphics.upscaler != previous.graphics.upscaler {
            changes.push(format!("upscaler -> {}", self.graphics.upscaler));
        }
        if self.graphics.frame_generator != previous.graphics.frame_generator {
            changes.push(format!(
                "frame_generator -> {}",
                self.graphics.frame_generator
            ));
        }
        if self.graphics.frame_generation != previous.graphics.frame_generation {
            changes.push(format!(
                "frame_generation -> {}",
                self.graphics.frame_generation
            ));
        }
        if self.graphics.frame_warp != previous.graphics.frame_warp {
            changes.push(format!("frame_warp -> {}", self.graphics.frame_warp));
        }
        if self.graphics.dlss_nr != previous.graphics.dlss_nr {
            changes.push(format!("dlss_nr -> {}", self.graphics.dlss_nr));
        }
        if self.controls.preset != previous.controls.preset {
            changes.push(format!("controls -> {}", self.controls.preset));
        }
        if self.overrides != previous.overrides {
            changes.push("overrides updated".into());
        }
        if changes.is_empty() {
            "Settings updated".into()
        } else if changes.len() <= 3 {
            changes.join(", ")
        } else {
            format!("{}, +{} more", changes[..2].join(", "), changes.len() - 2)
        }
    }

    fn adopt_legacy_pad_chord(&mut self, pad_chord_written: bool) {
        let Some(ui) = self.extra_keys.get_mut("ui") else {
            return;
        };
        let legacy = ui.remove(LEGACY_PAD_CHORD_KEY);
        if ui.is_empty() {
            self.extra_keys.remove("ui");
        }
        if pad_chord_written {
            return;
        }
        if let Some(enabled) = legacy.as_ref().and_then(as_bool) {
            self.ui.pad_chord = enabled;
        }
    }

    fn dedup_canonical_game_keys(&mut self) {
        for k in CANONICAL_GAME_KEYS {
            self.graphics.game.remove(*k);
        }
    }

    fn apply_parsed_entry(&mut self, section: &str, key: &str, val: TomlValue) {
        let lower_key = key.to_ascii_lowercase();
        match section {
            "meta" => match lower_key.as_str() {
                "schema_version" => {
                    if let Some(n) = as_u32(&val) {
                        self.meta.schema_version = n;
                    }
                }
                "profile" => self.meta.profile = as_string(&val),
                "console" => self.meta.console = as_string(&val).to_ascii_lowercase(),
                "game_dir" => self.meta.game_dir = as_string(&val),
                "setup_done" => {
                    if let Some(b) = as_bool(&val) {
                        self.meta.setup_done = b;
                    }
                }
                "cache_dir" => self.meta.cache_dir = as_string(&val),
                "shader_replace_version" => self.meta.shader_replace_version = as_string(&val),
                "cache_epoch" => self.meta.cache_epoch = as_string(&val),
                "shader_hash" => self.meta.shader_hash = as_string(&val),
                "last_version" => self.meta.last_version = as_string(&val),
                "cache_slot" => self.meta.cache_slot = as_string(&val),
                "old_cache_dir" => self.meta.old_cache_dir = as_string(&val),
                _ => {
                    self.extra_keys
                        .entry("meta".into())
                        .or_default()
                        .insert(key.into(), val);
                }
            },
            "display" => match lower_key.as_str() {
                "monitor" => self.display.monitor = as_string(&val),
                "resolution" => {
                    let s = as_string(&val).to_ascii_lowercase();
                    self.display.resolution = if s == "monitor" || s == "default" || s.is_empty() {
                        "match_monitor".into()
                    } else {
                        s
                    };
                }
                "window_mode" => self.display.window_mode = as_string(&val).to_ascii_lowercase(),
                "frame_pacing" => self.display.frame_pacing = as_string(&val).to_ascii_lowercase(),
                "vsync_before_auto" => {
                    if let Some(b) = as_bool(&val) {
                        self.display.vsync_before_auto = b;
                    }
                }
                "frame_rate" => {
                    if let Some(n) = as_u32(&val) {
                        self.display.frame_rate = n;
                    }
                }
                "vsync" => {
                    if let Some(b) = as_bool(&val) {
                        self.display.vsync = b;
                    }
                }
                "no_tearing" => {
                    if let Some(b) = as_bool(&val) {
                        self.display.no_tearing = b;
                    }
                }
                "hdr" => {
                    if let Some(b) = as_bool(&val) {
                        self.display.hdr = b;
                    }
                }
                "hdr_auto" => {
                    if let Some(b) = as_bool(&val) {
                        self.display.hdr_auto = b;
                    }
                }
                "hdr_tonemap" => self.display.hdr_tonemap = as_string(&val).to_ascii_lowercase(),
                "hdr_peak_nits" => {
                    if let Some(n) = as_u32(&val) {
                        self.display.hdr_peak_nits = n;
                    }
                }
                "hdr_paper_white" => {
                    if let Some(n) = as_u32(&val) {
                        self.display.hdr_paper_white = n;
                    }
                }
                "hdr_brightness" => {
                    if let Some(value) = as_f32(&val) {
                        self.display.set_hdr_brightness(value);
                    }
                }
                "background_fps" => {
                    if let Some(n) = as_u32(&val) {
                        self.display.background_fps = n;
                    }
                }
                "stretch" => {
                    if let Some(b) = as_bool(&val) {
                        self.display.stretch = b;
                    }
                }
                _ => {
                    self.extra_keys
                        .entry("display".into())
                        .or_default()
                        .insert(key.into(), val);
                }
            },
            "graphics" => match lower_key.as_str() {
                "upscaler" => self.graphics.upscaler = as_string(&val).to_ascii_lowercase(),
                "upscaler_mode" => {
                    self.graphics.upscaler_mode = as_string(&val).to_ascii_lowercase()
                }
                "rr_mode" => self.graphics.rr_mode = as_string(&val).to_ascii_lowercase(),
                "dlss_preset" => self.graphics.dlss_preset = as_string(&val).to_ascii_lowercase(),
                "sharpen_mode" => {
                    let mode = as_string(&val).trim().to_ascii_lowercase();
                    if matches!(mode.as_str(), "nis" | "cas" | "rcas") {
                        self.graphics.sharpen_mode = mode;
                    }
                }
                "frame_generator" => {
                    self.graphics.frame_generator = as_string(&val).to_ascii_lowercase()
                }
                "frame_generation" => {
                    self.graphics.frame_generation = as_string(&val).to_ascii_lowercase()
                }
                "streamline" => self.graphics.streamline = as_string(&val).to_ascii_lowercase(),
                "mfg_unlocker" => self.graphics.mfg_unlocker = as_string(&val).to_ascii_lowercase(),
                "xess_fg" => self.graphics.xess_fg = as_string(&val).to_ascii_lowercase(),
                "reflex" => self.graphics.reflex = as_string(&val).to_ascii_lowercase(),
                "frame_warp" => self.graphics.frame_warp = as_string(&val).to_ascii_lowercase(),
                "frame_warp_with_fg" => {
                    if let Some(b) = as_bool(&val) {
                        self.graphics.frame_warp_with_fg = b;
                    }
                }
                "dlss_nr" => {
                    if let Some(b) = as_bool(&val) {
                        self.graphics.dlss_nr = b;
                    }
                }
                "dlss_nr_build" => {
                    self.graphics.dlss_nr_build = as_string(&val).to_ascii_lowercase()
                }
                "dlss_nr_intensity" => {
                    if let Some(n) = as_u32(&val) {
                        self.graphics.dlss_nr_intensity = n;
                    }
                }
                "dlss_nr_structure" => {
                    if let Some(n) = as_u32(&val) {
                        self.graphics.dlss_nr_structure = n;
                    }
                }
                "dlss_nr_tone" => {
                    if let Some(n) = as_u32(&val) {
                        self.graphics.dlss_nr_tone = n;
                    }
                }
                "dlss_nr_skin" => {
                    if let Some(n) = as_u32(&val) {
                        self.graphics.dlss_nr_skin = n;
                    }
                }
                "rt_ultra" => self.graphics.rt_ultra = as_string(&val).to_ascii_lowercase(),
                "rt_gi_ultra" => {
                    if let Some(b) = as_bool(&val) {
                        self.graphics.rt_gi_ultra = b;
                    }
                }
                "depth_of_field" => {
                    if let Some(b) = as_bool(&val) {
                        self.graphics.depth_of_field = b;
                    }
                }
                "vignette" => {
                    if let Some(b) = as_bool(&val) {
                        self.graphics.vignette = b;
                    }
                }
                "heatwave" => {
                    if let Some(b) = as_bool(&val) {
                        self.graphics.heatwave = b;
                    }
                }
                "view_distance" => self.graphics.view_distance = as_string(&val),
                "crowd_density" => self.graphics.crowd_density = density_text(&val),
                "traffic_density" => self.graphics.traffic_density = density_text(&val),
                "movies" => self.graphics.movies = as_string(&val).to_ascii_lowercase(),
                "tree_tessellation_enabled" => {
                    if let Some(b) = as_bool(&val) {
                        self.graphics.tree_tessellation_enabled = b;
                    }
                }
                "hair_tile_shadows" => {
                    if let Some(b) = as_bool(&val) {
                        self.graphics.hair_tile_shadows = b;
                    }
                }
                "rr_rt_blend" => self.graphics.rr_rt_blend = as_string(&val).to_ascii_lowercase(),
                "aniso_16" => {
                    if let Some(b) = as_bool(&val) {
                        self.graphics.aniso_16 = b;
                    }
                }
                "weather_fix" => {
                    if let Some(b) = as_bool(&val) {
                        self.graphics.weather_fix = b;
                    }
                }
                "ui_half" => self.graphics.ui_half = as_string(&val).to_ascii_lowercase(),
                "low_memory" => self.graphics.low_memory = as_string(&val).to_ascii_lowercase(),
                "prewarm_tier" => self.graphics.prewarm_tier = as_string(&val).to_ascii_lowercase(),
                "vram_limit" => self.graphics.vram_limit = as_string(&val).to_ascii_lowercase(),
                "shader_replace" => {
                    self.graphics.shader_replace = as_string(&val).to_ascii_lowercase()
                }
                "stream_budget" => {
                    if let Some(n) = as_u32(&val) {
                        self.graphics.stream_budget = n;
                    }
                }
                "card_budget" => {
                    if let Some(n) = as_u32(&val) {
                        self.graphics.card_budget = n;
                    }
                }
                _ => {
                    self.extra_keys
                        .entry("graphics".into())
                        .or_default()
                        .insert(key.into(), val);
                }
            },
            "graphics.game" => {
                if lower_key == "first_person" {
                    if let Some(b) = as_bool(&val) {
                        self.controls.first_person = b;
                    }
                } else if !CANONICAL_GAME_KEYS.contains(&lower_key.as_str()) {
                    self.graphics.game.insert(lower_key, as_string(&val));
                }
            }
            "controls" => match lower_key.as_str() {
                "first_person_fov" => {
                    self.controls.first_person_fov =
                        as_u32(&val).filter(|v| (60..=120).contains(v)).unwrap_or(0);
                }
                "kbm_enabled" => {
                    if let Some(b) = as_bool(&val) {
                        self.controls.kbm_enabled = b;
                    }
                }
                "keyboard_driving" => {
                    if let Some(b) = as_bool(&val) {
                        self.controls.keyboard_driving = b;
                    }
                }
                "mixed_input" => {
                    if let Some(b) = as_bool(&val) {
                        self.controls.mixed_input = b;
                    }
                }
                "prompts" => self.controls.prompts = canonical_prompts(&as_string(&val)),
                "preset" => self.controls.preset = as_string(&val).to_ascii_lowercase(),
                "sensitivity" => {
                    if let Some(f) = as_f32(&val) {
                        self.controls.sensitivity = f;
                    }
                }
                "invert_y" => {
                    if let Some(b) = as_bool(&val) {
                        self.controls.invert_y = b;
                    }
                }
                "native_aim" => {
                    if let Some(b) = as_bool(&val) {
                        self.controls.native_aim = b;
                    }
                }
                "menu_mouse" => {
                    if let Some(b) = as_bool(&val) {
                        self.controls.menu_mouse = b;
                    }
                }
                "first_person" => {
                    if let Some(b) = as_bool(&val) {
                        self.controls.first_person = b;
                    }
                }
                "pad_first_person" => {
                    self.controls.set_pad_first_person(&as_string(&val));
                }
                "ds_touchpad_map" => {
                    if let Some(b) = as_bool(&val) {
                        self.controls.ds_touchpad_map = b;
                    }
                }
                "ds_haptics" => {
                    if let Some(b) = as_bool(&val) {
                        self.controls.ds_haptics = b;
                    }
                }
                "ds_haptics_gain" => {
                    if let Some(n) = as_i32(&val) {
                        self.controls.ds_haptics_gain = n;
                    }
                }
                "ds_triggers" => {
                    if let Some(b) = as_bool(&val) {
                        self.controls.ds_triggers = b;
                    }
                }
                "ds_trigger_strength" => {
                    if let Some(n) = as_u32(&val) {
                        self.controls.ds_trigger_strength = n.min(100);
                    }
                }
                "ds_trigger_rumble" => {
                    if let Some(b) = as_bool(&val) {
                        self.controls.ds_trigger_rumble = b;
                    }
                }
                "ds_speaker" => {
                    if let Some(b) = as_bool(&val) {
                        self.controls.ds_speaker = b;
                    }
                }
                "ds_speaker_gain" => {
                    if let Some(n) = as_i32(&val) {
                        self.controls.ds_speaker_gain = n;
                    }
                }
                "ds_police_radio" => {
                    if let Some(b) = as_bool(&val) {
                        self.controls.ds_police_radio = b;
                    }
                }
                "ds_lightbar" => {
                    if let Some(b) = as_bool(&val) {
                        self.controls.ds_lightbar = b;
                    }
                }
                _ => {
                    self.extra_keys
                        .entry("controls".into())
                        .or_default()
                        .insert(key.into(), val);
                }
            },
            "controls.bindings" => {
                self.controls.bindings.insert(key.into(), as_string(&val));
            }
            "addons" => match lower_key.as_str() {
                "ultimate_edition" => {
                    if let Some(b) = as_bool(&val) {
                        self.addons.ultimate_edition = b;
                    }
                }
                "vice_city_pack" => {
                    if let Some(b) = as_bool(&val) {
                        self.addons.vice_city_pack = b;
                    }
                }
                "extra_ids" => {
                    self.addons.extra_ids = as_array(&val);
                }
                _ => {
                    self.extra_keys
                        .entry("addons".into())
                        .or_default()
                        .insert(key.into(), val);
                }
            },
            "ui" => match lower_key.as_str() {
                "overlay_style" => {
                    let s = as_string(&val).to_ascii_lowercase();
                    self.ui.overlay_style = match s.as_str() {
                        "quick" => "quick".into(),
                        "full" | "classic" | "modern" => "full".into(),
                        _ => s,
                    };
                }
                "perf_overlay" => self.ui.perf_overlay = as_string(&val).to_ascii_lowercase(),
                "hud_specs" => {
                    if let Some(b) = as_bool(&val) {
                        self.ui.hud_specs = b;
                    }
                }
                "pad_chord" => {
                    if let Some(b) = as_bool(&val) {
                        self.ui.pad_chord = b;
                    }
                }
                "panel_corner" => self.ui.panel_corner = as_string(&val).to_ascii_lowercase(),
                "panel_opacity" => {
                    if let Some(n) = as_u32(&val) {
                        self.ui.panel_opacity = n;
                    }
                }
                "panel_scale" => {
                    if let Some(n) = as_u32(&val) {
                        self.ui.panel_scale = n;
                    }
                }
                "ui_theme" => self.ui.ui_theme = as_string(&val),
                "skip_splash" => if let Some(b) = as_bool(&val) { self.ui.skip_splash = b; },
                "test_builds" => if let Some(b) = as_bool(&val) { self.ui.test_builds = b; },
                "update_feed" => self.ui.update_feed = as_string(&val),
                "panel_color" => self.ui.panel_color = as_string(&val).to_ascii_lowercase(),
                "advisor" => {
                    if let Some(b) = as_bool(&val) {
                        self.ui.advisor = b;
                    }
                }
                "reduce_motion" => {
                    if let Some(b) = as_bool(&val) {
                        self.ui.reduce_motion = b;
                    }
                }
                "check_updates" => {
                    if let Some(b) = as_bool(&val) {
                        self.ui.check_updates = b;
                    }
                }
                _ => {
                    self.extra_keys
                        .entry("ui".into())
                        .or_default()
                        .insert(key.into(), val);
                }
            },
            "overrides" => {
                self.overrides
                    .insert(key.to_ascii_uppercase(), as_string(&val));
            }
            other => {
                self.extra_sections
                    .entry(other.into())
                    .or_default()
                    .insert(key.into(), val);
            }
        }
    }
}

pub fn canonical_prompts(raw: &str) -> String {
    let lowered = raw.trim().to_ascii_lowercase();
    match lowered.as_str() {
        "" => "auto",
        "ps" | "ps4" | "ps5" | "dualsense" => "playstation",
        "keycaps" | "keyboard" | "kb" | "kbm" | "mnk" => "keys",
        "steamdeck" | "sc" => "steam",
        _ => return lowered,
    }
    .into()
}

fn strip_comment(line: &str) -> &str {
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    for (i, ch) in line.char_indices() {
        if in_double {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_double = false;
            }
        } else if in_single {
            if ch == '\'' {
                in_single = false;
            }
        } else {
            match ch {
                '\'' => in_single = true,
                '"' => in_double = true,
                '#' | ';' => return &line[..i],
                _ => {}
            }
        }
    }
    line
}

fn split_key_value(line: &str) -> Option<(&str, &str)> {
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    for (i, ch) in line.char_indices() {
        if in_double {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_double = false;
            }
        } else if in_single {
            if ch == '\'' {
                in_single = false;
            }
        } else {
            match ch {
                '\'' => in_single = true,
                '"' => in_double = true,
                '=' => return Some((&line[..i], &line[i + 1..])),
                _ => {}
            }
        }
    }
    None
}

fn unquote_key(raw: &str) -> String {
    if raw.len() >= 2
        && ((raw.starts_with('"') && raw.ends_with('"'))
            || (raw.starts_with('\'') && raw.ends_with('\'')))
    {
        raw[1..raw.len() - 1].to_string()
    } else {
        raw.to_string()
    }
}

fn parse_double_quoted(raw: &str, line_no: usize) -> Result<String> {
    ensure!(
        raw.len() >= 2 && raw.starts_with('"') && raw.ends_with('"'),
        "lmb.toml:{line_no}: unterminated double-quoted string"
    );
    let inner = &raw[1..raw.len() - 1];
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.peek().copied() {
                Some('"') => {
                    chars.next();
                    out.push('"');
                }
                Some('\\') => {
                    chars.next();
                    out.push('\\');
                }
                Some('n') => {
                    chars.next();
                    out.push('\n');
                }
                Some('r') => {
                    chars.next();
                    out.push('\r');
                }
                Some('t') => {
                    chars.next();
                    out.push('\t');
                }
                // Tolerate unescaped Windows paths like "D:\Games\Cache"
                Some(other) => {
                    chars.next();
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    Ok(out)
}

fn parse_array(raw: &str, line_no: usize) -> Result<Vec<String>> {
    ensure!(
        raw.starts_with('[') && raw.ends_with(']'),
        "lmb.toml:{line_no}: malformed array"
    );
    let inner = raw[1..raw.len() - 1].trim();
    if inner.is_empty() {
        return Ok(Vec::new());
    }
    let mut items = Vec::new();
    let mut start = 0;
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    for (i, ch) in inner.char_indices() {
        if in_double {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_double = false;
            }
        } else if in_single {
            if ch == '\'' {
                in_single = false;
            }
        } else {
            match ch {
                '\'' => in_single = true,
                '"' => in_double = true,
                ',' => {
                    let elem = inner[start..i].trim();
                    if !elem.is_empty() {
                        items.push(as_string(&parse_value(elem, line_no)?));
                    }
                    start = i + 1;
                }
                _ => {}
            }
        }
    }
    let tail = inner[start..].trim();
    if !tail.is_empty() {
        items.push(as_string(&parse_value(tail, line_no)?));
    }
    Ok(items)
}

fn parse_value(raw: &str, line_no: usize) -> Result<TomlValue> {
    if raw.is_empty() {
        return Ok(TomlValue::Str(String::new()));
    }
    if raw.starts_with('\'') {
        ensure!(
            raw.len() >= 2 && raw.ends_with('\''),
            "lmb.toml:{line_no}: unterminated single-quoted literal string"
        );
        return Ok(TomlValue::Str(raw[1..raw.len() - 1].to_string()));
    }
    if raw.starts_with('"') {
        return Ok(TomlValue::Str(parse_double_quoted(raw, line_no)?));
    }
    if raw.starts_with('[') {
        return Ok(TomlValue::Array(parse_array(raw, line_no)?));
    }
    match raw.to_ascii_lowercase().as_str() {
        "true" => return Ok(TomlValue::Bool(true)),
        "false" => return Ok(TomlValue::Bool(false)),
        _ => {}
    }
    if let Ok(i) = raw.parse::<i64>() {
        return Ok(TomlValue::Int(i));
    }
    if raw.contains('.')
        && let Ok(f) = raw.parse::<f64>()
        && f.is_finite()
    {
        return Ok(TomlValue::Float(f));
    }
    Ok(TomlValue::Str(raw.to_string()))
}

fn as_bool(v: &TomlValue) -> Option<bool> {
    match v {
        TomlValue::Bool(b) => Some(*b),
        TomlValue::Int(0) => Some(false),
        TomlValue::Int(1) => Some(true),
        TomlValue::Str(s) => match s.trim().to_ascii_lowercase().as_str() {
            "true" | "on" | "1" | "yes" => Some(true),
            "false" | "off" | "0" | "no" => Some(false),
            _ => None,
        },
        _ => None,
    }
}

fn as_u32(v: &TomlValue) -> Option<u32> {
    match v {
        TomlValue::Int(i) => u32::try_from(*i).ok(),
        TomlValue::Str(s) => s.trim().parse::<u32>().ok(),
        _ => None,
    }
}

fn as_i32(v: &TomlValue) -> Option<i32> {
    match v {
        TomlValue::Int(i) => i32::try_from(*i).ok(),
        TomlValue::Str(s) => s.trim().parse::<i32>().ok(),
        _ => None,
    }
}

fn as_f32(v: &TomlValue) -> Option<f32> {
    match v {
        TomlValue::Float(f) => Some(*f as f32),
        TomlValue::Int(i) => Some(*i as f32),
        TomlValue::Str(s) => s.trim().parse::<f32>().ok().filter(|f| f.is_finite()),
        _ => None,
    }
}

fn as_string(v: &TomlValue) -> String {
    match v {
        TomlValue::Str(s) => s.clone(),
        TomlValue::Bool(b) => if *b { "true" } else { "false" }.into(),
        TomlValue::Int(i) => i.to_string(),
        TomlValue::Float(f) => format!("{f:.2}"),
        TomlValue::Array(a) => a.join(","),
    }
}

fn as_array(v: &TomlValue) -> Vec<String> {
    match v {
        TomlValue::Array(a) => a.clone(),
        TomlValue::Str(s) if s.trim().is_empty() => Vec::new(),
        TomlValue::Str(s) => s
            .split(',')
            .map(|p| p.trim().to_string())
            .filter(|p| !p.is_empty())
            .collect(),
        _ => Vec::new(),
    }
}

fn format_key(k: &str) -> String {
    if !k.is_empty()
        && k.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        k.to_string()
    } else {
        format_toml_string(k)
    }
}

pub fn format_toml_string(s: &str) -> String {
    let has_bs = s.contains('\\');
    let has_sq = s.contains('\'');
    let has_ctrl = s
        .chars()
        .any(|c| c == '\n' || c == '\r' || c == '\t' || c.is_control());
    if has_bs && !has_sq && !has_ctrl {
        format!("'{s}'")
    } else {
        let mut out = String::with_capacity(s.len() + 2);
        out.push('"');
        for ch in s.chars() {
            match ch {
                '\\' => out.push_str("\\\\"),
                '"' => out.push_str("\\\""),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                other => out.push(other),
            }
        }
        out.push('"');
        out
    }
}

fn write_str(out: &mut String, k: &str, v: &str) {
    out.push_str(&format_key(k));
    out.push_str(" = ");
    out.push_str(&format_toml_string(v));
    out.push('\n');
}

fn write_bool(out: &mut String, k: &str, v: bool) {
    out.push_str(&format_key(k));
    out.push_str(if v { " = true\n" } else { " = false\n" });
}

fn write_u32(out: &mut String, k: &str, v: u32) {
    out.push_str(&format!("{} = {v}\n", format_key(k)));
}

fn write_i32(out: &mut String, k: &str, v: i32) {
    out.push_str(&format!("{} = {v}\n", format_key(k)));
}

fn write_f32(out: &mut String, k: &str, v: f32) {
    out.push_str(&format!("{} = {v:.2}\n", format_key(k)));
}

fn write_array(out: &mut String, k: &str, items: &[String]) {
    out.push_str(&format_key(k));
    out.push_str(" = [");
    for (i, item) in items.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        out.push_str(&format_toml_string(item));
    }
    out.push_str("]\n");
}

fn write_extras(out: &mut String, extras: Option<&Map<TomlValue>>) {
    let Some(map) = extras else { return };
    for (k, v) in map {
        match v {
            TomlValue::Bool(b) => write_bool(out, k, *b),
            TomlValue::Int(i) => out.push_str(&format!("{} = {i}\n", format_key(k))),
            TomlValue::Float(f) => out.push_str(&format!("{} = {f:.2}\n", format_key(k))),
            TomlValue::Str(s) => write_str(out, k, s),
            TomlValue::Array(a) => write_array(out, k, a),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_windows_paths() {
        let mut cfg = LmbConfig::default();
        cfg.meta.game_dir = r"D:\Games\GTA6\Content".into();
        cfg.meta.cache_dir = r"E:\Cache\v07".into();
        cfg.meta.setup_done = true;
        cfg.addons.ultimate_edition = true;
        cfg.addons.extra_ids = vec!["9PN4LLBR8RCH".into(), "ABCD1234".into()];
        cfg.overrides.insert("LARP_DEBUG".into(), "1".into());
        cfg.controls.bindings.insert("Y".into(), "F".into());

        let text = cfg.serialize();
        assert!(text.contains(r"game_dir = 'D:\Games\GTA6\Content'"));
        assert!(text.contains(r"cache_dir = 'E:\Cache\v07'"));
        assert!(text.contains("movies = \"intro\""));

        let parsed = LmbConfig::parse(&text).unwrap();
        assert_eq!(parsed, cfg);
    }

    #[test]
    fn update_tracking_meta_round_trips_and_stays_out_of_untouched_files() {
        let plain = LmbConfig::default().serialize();
        for key in [
            "cache_epoch",
            "shader_hash",
            "last_version",
            "cache_slot",
            "old_cache_dir",
        ] {
            assert!(!plain.contains(key), "{key} written while empty");
        }
        let mut cfg = LmbConfig::default();
        cfg.meta.cache_epoch = "v070-a".into();
        cfg.meta.shader_hash = "370024dc".into();
        cfg.meta.last_version = "v0.7.0".into();
        cfg.meta.cache_slot = "v070-a".into();
        cfg.meta.old_cache_dir = r"C:\Users\me\AppData\Local\larp-more-better\cache-v07".into();
        let text = cfg.serialize();
        assert!(text.contains("cache_epoch = \"v070-a\""));
        assert!(text.contains("last_version = \"v0.7.0\""));
        let parsed = LmbConfig::parse(&text).unwrap();
        assert_eq!(parsed, cfg);
        assert!(!parsed.extra_keys.contains_key("meta"));
    }

    #[test]
    fn tolerant_reader_bom_comments_backslashes_and_unknown_preservation() {
        let raw = "\u{feff}# top comment\n\
; semicolon comment\n\
[meta]\n\
game_dir = \"D:\\Games\\New\\Title\" # trailing comment\n\
future_meta_flag = true\n\
[display]\n\
hdr = on ; hand-edited boolean\n\
resolution = 2560x1440\n\
[graphics]\n\
dlss_preset = m\n\
[graphics.game]\n\
resolution = \"1920x1080\"\n\
texture_quality = \"ultra\"\n\
[custom.section]\n\
my_key = \"keep_me\"\n\
my_list = [\"a\", \"b\"]\n";
        let cfg = LmbConfig::parse(raw).unwrap();
        assert_eq!(cfg.meta.game_dir, r"D:\Games\New\Title");
        assert!(cfg.display.hdr);
        assert_eq!(cfg.display.resolution, "2560x1440");
        assert_eq!(cfg.graphics.dlss_preset, "m");
        // Duplicate canonical key stripped from [graphics.game]
        assert!(!cfg.graphics.game.contains_key("resolution"));
        assert_eq!(cfg.graphics.game["texture_quality"], "ultra");
        // Unknown key & section preserved across serialize/parse
        let out = cfg.serialize();
        assert!(out.contains("future_meta_flag = true"));
        assert!(out.contains("[custom.section]"));
        assert!(out.contains("my_key = \"keep_me\""));
        let reparsed = LmbConfig::parse(&out).unwrap();
        assert_eq!(reparsed, cfg);
    }

    #[test]
    fn auto_vrr_restores_vsync_on_leave_and_preset_switch() {
        let mut cfg = LmbConfig::default();
        cfg.display.vsync = true;
        cfg.set_frame_pacing("auto_vrr");
        assert!(!cfg.display.vsync);
        assert!(cfg.display.vsync_before_auto);
        assert_eq!(cfg.display.frame_pacing, "auto_vrr");

        // Switching presets must restore vsync!
        cfg.apply_profile("PS5 Pro").unwrap();
        assert_eq!(cfg.display.frame_pacing, "manual");
        assert!(cfg.display.vsync);

        // And leaving auto_vrr directly also restores vsync.
        cfg.display.vsync = false;
        cfg.set_frame_pacing("auto_vrr");
        cfg.set_frame_pacing("manual");
        assert!(!cfg.display.vsync);
    }

    #[test]
    fn high_end_profile_has_no_sync_interval_or_clamped_alpha_transmission() {
        let mut cfg = LmbConfig::default();
        cfg.apply_profile("High End PC").unwrap();
        assert_eq!(cfg.meta.profile, "high-end");
        assert_eq!(cfg.graphics.frame_generation, "2x");
        assert!(!cfg.graphics.game.contains_key("sync_interval"));
        assert!(!cfg.graphics.game.contains_key("alpha_transmission"));
        assert_eq!(cfg.graphics.rr_mode, "default");
    }

    #[test]
    fn default_and_presets_keep_rr_mode_default_so_it_follows_upscaler_mode() {
        let mut cfg = LmbConfig::default();
        assert_eq!(cfg.graphics.rr_mode, "default");
        cfg.apply_profile("PS5 Pro").unwrap();
        assert_eq!(cfg.graphics.upscaler_mode, "balanced");
        assert_eq!(cfg.graphics.rr_mode, "default");
        cfg.apply_profile("High End PC").unwrap();
        assert_eq!(cfg.graphics.rr_mode, "default");
        for preset in PRESET_NAMES {
            cfg.graphics.rr_mode = "perf".into();
            cfg.apply_profile(preset).unwrap();
            assert_eq!(cfg.graphics.rr_mode, "default", "{preset}");
        }
    }

    const PRESET_NAMES: [&str; 7] =
        ["low-end", "series-s", "series-x", "ps5-pro", "high-end", "huatweni", "for-my-love"];
    const PS5_PRO_QUALITY: &str = "\
        lighting_quality=high particle_quality=high subsurface_scatter_quality=high tessellation=high \
        texture_quality=high volumetrics_quality=high water_quality=high async_compute_enabled=off \
        damage_models_enabled=on decal_quality=high decoration_resolution_shift=0 deepsurface_quality=high \
        fur_display_quality=high hair_gpu_memory_budget=high hair_simulation_quality=high \
        texture_streaming_quality=medium ped_max_texture_quality=high ped_prop_max_texture_quality=high \
        pom_quality=high shadow_alpha_shadow_quality=high shadow_alpha_tinted_shadows=on shadow_grass_shadows=high \
        shadow_long_shadows=on shadow_particle_shadows=on vehicle_max_texture_quality=ultra vehicle_hd_count=2 \
        volumetrics_lighting_quality=medium volumetrics_raymarch_resolution_unclamped=on \
        water_lighting_quality=high water_simulation_quality=high water_surface_wave_sim_quality=high \
        weapon_max_texture_quality=medium map_msaa=on vrs_enabled=off timecycle_quality=medium bvh_quality=ultra \
        rt_directional_shadows=low rt_lod_light_shadows=on rt_dynamic_shadows=on global_illumination_quality=high \
        reflection_quality=high mirror_quality=high directional_shadow_quality=low local_shadow_quality=low \
        shadow_soft_shadows=high directional_screen_space_shadow_quality=2";
    const HIGH_END_QUALITY: &str = "\
        particle_quality=ultra subsurface_scatter_quality=ultra tessellation=ultra texture_quality=ultra \
        volumetrics_quality=ultra water_quality=high async_compute_enabled=off damage_models_enabled=on \
        decal_quality=ultra deepsurface_quality=ultra fur_display_quality=ultra hair_gpu_memory_budget=ultra \
        hair_simulation_quality=ultra tex_lod_scale_global=4 tex_lod_scale_mat_high=1 tex_lod_scale_mat_med=2 \
        tex_lod_scale_mat_low=2 tex_lod_scale_buildings=2 tex_lod_scale_objects=2 tex_lod_scale_hd=4 \
        tex_lod_scale_orphan_hd=4 tex_lod_scale_lod=8 tex_lod_scale_slod1=16 tex_lod_scale_slod2=32 \
        tex_lod_scale_slod3=64 tex_lod_scale_slod4=128 small_cull_threshold=4 max_tex_upgrades_per_frame=40 \
        texture_streaming_quality=ultra ped_max_texture_quality=ultra ped_prop_max_texture_quality=ultra \
        pom_quality=ultra shadow_alpha_shadow_quality=ultra shadow_grass_shadows=ultra shadow_long_shadows=on \
        shadow_particle_shadows=on ssro_sample_count=8 vehicle_lod_bias=-0.5 vehicle_max_texture_quality=ultra \
        vehicle_hd_count=8 volumetrics_lighting_quality=ultra volumetrics_raymarch_resolution_unclamped=on \
        water_lighting_quality=ultra water_simulation_quality=ultra water_surface_wave_sim_quality=ultra \
        water_tessellation_quality=ultra weapon_max_texture_quality=ultra vrs_enabled=off timecycle_quality=ultra \
        manual_mip_bias=0 bvh_quality=ultra+ directional_shadow_quality=ultra local_shadow_quality=ultra \
        shadow_soft_shadows=ultra";

    fn quality(pairs: &str) -> Map<String> {
        pairs
            .split_whitespace()
            .map(|pair| {
                let (key, value) = pair.split_once('=').unwrap();
                (key.to_string(), value.to_string())
            })
            .collect()
    }

    #[test]
    fn the_home_presets_turn_off_depth_of_field_and_heatwave_and_other_presets_do_not() {
        for name in PRESET_NAMES {
            let mut cfg = LmbConfig::default();
            cfg.apply_profile(name).unwrap();
            let blur_fix = matches!(name, "huatweni" | "for-my-love");
            assert_eq!(cfg.graphics.depth_of_field, !blur_fix, "{name}");
            assert_eq!(cfg.graphics.heatwave, !blur_fix, "{name}");
        }
    }

    #[test]
    fn switching_away_from_home_never_forces_blur_back_on() {
        let mut cfg = LmbConfig::default();
        cfg.apply_profile("for-my-love").unwrap();
        cfg.apply_profile("High End PC").unwrap();
        assert!(!cfg.graphics.depth_of_field && !cfg.graphics.heatwave);
    }

    #[test]
    fn presets_match_the_shipped_launcher_presets() {
        for (name, shipped) in [
            ("low-end", "series-s 30 dlss perf off on off"),
            ("series-s", "series-s 0 dlss balanced 2x on default"),
            ("series-x", "series-x 0 dlss quality 2x boost default"),
            ("ps5-pro", "series-x 0 dlss-rr balanced 2x boost default"),
            ("high-end", "series-x 0 dlss-rr balanced 2x boost default"),
        ] {
            let mut shipped = shipped.split(' ');
            let mut next = || shipped.next().unwrap();
            let mut want = LmbConfig::default();
            want.meta.profile = name.into();
            want.meta.console = next().into();
            want.display.frame_rate = next().parse().unwrap();
            want.graphics.upscaler = next().into();
            want.graphics.upscaler_mode = next().into();
            want.graphics.rr_mode = "default".into();
            want.graphics.frame_generator = "dlss".into();
            want.graphics.frame_generation = next().into();
            want.graphics.reflex = next().into();
            want.graphics.low_memory = "auto".into();
            want.graphics.ui_half = next().into();
            assert_eq!(shipped.next(), None, "{name}");
            want.graphics.stream_budget = 0;
            want.graphics.card_budget = 0;
            want.graphics.tree_tessellation_enabled = false;
            want.graphics.game = match name {
                "ps5-pro" => quality(PS5_PRO_QUALITY),
                "high-end" => quality(HIGH_END_QUALITY),
                _ => Map::new(),
            };
            let mut cfg = LmbConfig::default();
            cfg.apply_profile(name).unwrap();
            assert_eq!(cfg, want, "{name}");
        }
        assert_eq!(quality(PS5_PRO_QUALITY).len(), 46);
        assert_eq!(quality(HIGH_END_QUALITY).len(), 54);
    }

    #[test]
    fn switching_presets_leaves_nothing_behind_from_the_previous_preset() {
        for from in PRESET_NAMES {
            for to in PRESET_NAMES {
                let mut want = LmbConfig::default();
                want.graphics
                    .game
                    .insert("motion_blur".into(), "off".into());
                let mut cfg = want.clone();
                cfg.apply_profile(from).unwrap();
                // Non-home profiles preserve the player's current blur preferences.
                want.graphics.depth_of_field = cfg.graphics.depth_of_field;
                want.graphics.heatwave = cfg.graphics.heatwave;
                want.apply_profile(to).unwrap();
                cfg.graphics.stream_budget = 4096;
                cfg.graphics.card_budget = 512;
                cfg.graphics.low_memory = "on".into();
                cfg.graphics.ui_half = "half".into();
                cfg.graphics.rr_mode = "quality".into();
                for key in ["shadow_quality", "sync_interval", "alpha_transmission"] {
                    cfg.graphics.game.insert(key.into(), "stale".into());
                }
                cfg.apply_profile(to).unwrap();
                assert_eq!(cfg, want, "{from} -> {to}");
                assert_eq!(cfg.graphics.game["motion_blur"], "off", "{from} -> {to}");
            }
        }
    }

    #[test]
    fn vodka_controls_preset_and_addons() {
        let mut cfg = LmbConfig::default();
        cfg.apply_controls_preset("vodka");
        assert_eq!(cfg.controls.preset, "vodka");
        assert_eq!(cfg.controls.bindings["Y"], "F");
        assert_eq!(cfg.controls.bindings["X"], "E");
        assert_eq!(cfg.controls.bindings["HalfTrigger"], "LeftAlt");

        cfg.addons.ultimate_edition = true;
        cfg.addons.vice_city_pack = true;
        cfg.addons.extra_ids = vec!["9pn4llbr8rch".into(), "EXTRA123".into()];
        assert_eq!(
            cfg.owned_addon_ids(),
            vec!["9PN4LLBR8RCH", "9PLVSSH8849X", "EXTRA123"]
        );
    }

    #[test]
    fn controller_polish_defaults_match_the_engine() {
        let cfg = LmbConfig::default();
        assert!(cfg.controls.ds_touchpad_map);
        assert!(!cfg.controls.first_person);
        assert_eq!(cfg.controls.pad_first_person, "off");
        assert!(cfg.ui.pad_chord);
        let text = cfg.serialize();
        for line in [
            "ds_touchpad_map = true",
            "first_person = false",
            "pad_first_person = \"off\"",
            "pad_chord = true",
        ] {
            assert_eq!(text.lines().filter(|l| *l == line).count(), 1, "{line}");
        }
        assert!(!text.contains("pad_chord = false"));
    }

    #[test]
    fn pad_chord_is_on_unless_a_file_turns_it_off() {
        for absent in ["", "[ui]\n", "[ui]\noverlay_style = \"full\"\n"] {
            assert!(LmbConfig::parse(absent).unwrap().ui.pad_chord, "{absent:?}");
        }
        for off in [
            "[ui]\npad_chord = false\n",
            "[ui]\npad_chord = \"off\"\n",
            "[ui]\npad_chord = 0\n",
            "[ui]\noverlay_pad_chord = \"0\"\n",
            "[ui]\noverlay_pad_chord = 0\n",
            "[ui]\noverlay_pad_chord = \"off\"\n",
            "[ui]\noverlay_pad_chord = false\n",
        ] {
            let cfg = LmbConfig::parse(off).unwrap();
            assert!(!cfg.ui.pad_chord, "{off:?}");
            let out = cfg.serialize();
            assert_eq!(
                out.lines()
                    .filter(|l| l.contains("pad_chord"))
                    .collect::<Vec<_>>(),
                ["pad_chord = false"],
                "{off:?}"
            );
            assert_eq!(LmbConfig::parse(&out).unwrap(), cfg, "{off:?}");
        }
        let unreadable = LmbConfig::parse("[ui]\noverlay_pad_chord = \"maybe\"\n").unwrap();
        assert!(unreadable.ui.pad_chord);
        assert!(!unreadable.serialize().contains("overlay_pad_chord"));
    }

    #[test]
    fn dlss_sharpening_filters_round_trip_without_changing_strength() -> Result<()> {
        for filter in ["nis", "cas", "rcas"] {
            let cfg = LmbConfig::parse(&format!(
                "[graphics]\nsharpen_mode = '{}'\n[graphics.game]\nupscaler_sharpening = '0.2'", filter.to_ascii_uppercase()
            ))?;
            assert_eq!(cfg.graphics.sharpen_mode, filter);
            let saved = LmbConfig::parse(&cfg.serialize())?;
            assert_eq!(saved.graphics.sharpen_mode, filter);
            assert_eq!(saved.graphics.game["upscaler_sharpening"], "0.2");
        }
        Ok(())
    }

    #[test]
    fn rc1_display_and_graphics_round_trip() -> Result<()> {
        let default = LmbConfig::parse("[display]\n[graphics]\n[controls]")?;
        assert_eq!(default.display.hdr_brightness, 1.0);
        assert_eq!(default.display.hdr_brightness_override(), None);
        assert!(!default.serialize().contains("hdr_brightness"));
        assert_eq!(default.graphics.sharpen_mode, "nis");
        assert_eq!(default.controls.pad_first_person, "off");

        for (input, expected) in [
            ("0.1", 0.25),
            ("1", 1.0),
            ("1.234567", 1.234567),
            ("9", 4.0),
        ] {
            let cfg = LmbConfig::parse(&format!(
                "[display]\nhdr_brightness = {input}\n[graphics]\nsharpen_mode = 'CAS'\n[controls]\npad_first_person = 'off'"
            ))?;
            assert_eq!(cfg.display.hdr_brightness, expected);
            assert_eq!(cfg.display.hdr_brightness_override(), Some(expected));
            assert_eq!(cfg.graphics.sharpen_mode, "cas");
            assert_eq!(cfg.controls.pad_first_person, "off");
            assert_eq!(LmbConfig::parse(&cfg.serialize())?, cfg);
        }

        let invalid = LmbConfig::parse(
            "[display]\nhdr_brightness = 'NaN'\n[graphics]\nsharpen_mode = 'unknown'\n[controls]\npad_first_person = ''",
        )?;
        assert_eq!(invalid, default);
        Ok(())
    }

    #[test]
    fn controller_polish_keys_round_trip_with_unknown_keys() {
        let raw = "[controls]\n\
prompts = \"steam\"\n\
ds_touchpad_map = false\n\
first_person = true\n\
pad_first_person = \"steam_grip\"\n\
future_pad_flag = 7\n\
[ui]\n\
pad_chord = true\n\
future_ui_flag = \"keep\"\n";
        let cfg = LmbConfig::parse(raw).unwrap();
        assert_eq!(cfg.controls.prompts, "steam");
        assert!(!cfg.controls.ds_touchpad_map);
        assert!(cfg.controls.first_person);
        assert_eq!(cfg.controls.pad_first_person, "steam_grip");
        assert!(cfg.ui.pad_chord);
        let out = cfg.serialize();
        for line in [
            "prompts = \"steam\"",
            "ds_touchpad_map = false",
            "first_person = true",
            "pad_first_person = \"steam_grip\"",
            "future_pad_flag = 7",
            "pad_chord = true",
            "future_ui_flag = \"keep\"",
        ] {
            assert_eq!(out.lines().filter(|l| *l == line).count(), 1, "{line}");
        }
        assert_eq!(LmbConfig::parse(&out).unwrap(), cfg);
    }

    #[test]
    fn prompt_aliases_fold_to_the_engine_choices() {
        for (raw, want) in [
            ("Steam", "steam"),
            ("steamdeck", "steam"),
            ("sc", "steam"),
            ("PS5", "playstation"),
            ("keyboard", "keys"),
            ("", "auto"),
            ("xbox", "xbox"),
            ("future-pad", "future-pad"),
        ] {
            let cfg = LmbConfig::parse(&format!("[controls]\nprompts = \"{raw}\"\n")).unwrap();
            assert_eq!(cfg.controls.prompts, want, "{raw}");
        }
    }

    #[test]
    fn legacy_pad_chord_and_game_first_person_move_to_their_canonical_keys() {
        let legacy = LmbConfig::parse(
            "[graphics.game]\nfirst_person = \"on\"\n[ui]\noverlay_pad_chord = \"1\"\n",
        )
        .unwrap();
        assert!(legacy.ui.pad_chord && legacy.controls.first_person);
        assert!(!legacy.graphics.game.contains_key("first_person"));
        let out = legacy.serialize();
        assert!(out.contains("\npad_chord = true\n") && !out.contains("overlay_pad_chord"));
        assert_eq!(LmbConfig::parse(&out).unwrap(), legacy);

        let canonical_wins = LmbConfig::parse(
            "[graphics.game]\nfirst_person = on\n[controls]\nfirst_person = false\n\
[ui]\noverlay_pad_chord = 1\npad_chord = false\n",
        )
        .unwrap();
        assert!(!canonical_wins.ui.pad_chord && !canonical_wins.controls.first_person);
        let either_order =
            LmbConfig::parse("[ui]\npad_chord = true\noverlay_pad_chord = 0\n").unwrap();
        assert!(either_order.ui.pad_chord);
    }

    #[test]
    fn pacing_trials_pair_the_caps_without_resetting_the_scene() {
        let mut cfg = LmbConfig::default();
        cfg.apply_profile("huatweni").unwrap();
        cfg.graphics.view_distance = "1.50".into();
        cfg.graphics.game.insert("rt_dynamic_shadows".into(), "on".into());
        let scene = cfg.graphics.clone();
        for (profile, base, shown, refresh) in [
            ("pace-30", 30, "60", "180 Hz"),
            ("pace-40", 40, "80", "160 Hz"),
            ("pace-45", 45, "90", "180 Hz"),
        ] {
            cfg.set_frame_pacing("auto_vrr");
            cfg.overrides.insert("LARP_FRAME_RATE".into(), "25".into());
            cfg.overrides.insert("LARP_REFLEX".into(), "off".into());
            cfg.apply_profile(profile).unwrap();
            let saved = cfg.serialize();
            assert!(saved.contains(refresh));
            cfg = LmbConfig::parse(&saved).unwrap();
            assert_eq!(cfg.meta.profile, profile);
            assert_eq!(cfg.display.frame_rate, base);
            assert_eq!(cfg.display.frame_pacing, "manual");
            assert_eq!(cfg.overrides["LARP_FRAME_CAP"], shown);
            assert!(!cfg.overrides.contains_key("LARP_FRAME_RATE"));
            assert!(!cfg.overrides.contains_key("LARP_REFLEX"));
            assert_eq!(cfg.graphics, scene);
            assert_eq!(cfg.overrides["LARP_CORES"], "tiers");
        }
        cfg.apply_profile("series-s").unwrap();
        assert!(!cfg.overrides.contains_key("LARP_FRAME_CAP"));
        assert!(!cfg.display.no_tearing);
    }

    #[test]
    fn stock_owner_update_enables_ampere_fg_once_and_preserves_custom_settings() {
        let mut cfg = LmbConfig::default();
        cfg.apply_profile("console-like").unwrap();
        cfg.meta.profile = "huatweni".into();
        cfg.graphics.view_distance = "0.80".into();
        let mut custom = cfg.clone();
        custom.graphics.mfg_unlocker = "off".into();
        assert!(!custom.upgrade_stock_huatweni().unwrap());
        assert!(cfg.upgrade_stock_huatweni().unwrap());
        let mut saved = LmbConfig::parse(&cfg.serialize()).unwrap();
        assert!(!saved.upgrade_stock_huatweni().unwrap());
        assert_eq!(saved.graphics.mfg_unlocker, "on");
        assert_eq!(saved.graphics.streamline, "on");
        assert_eq!(saved.graphics.sharpen_mode, "rcas");
        assert_eq!(saved.graphics.game["upscaler_sharpening"], "0.2");
        assert_eq!(saved.display.resolution, "match_monitor");
        assert_eq!(saved.graphics.view_distance, "1.00");
    }

    #[test]
    fn console_trial_is_explicit_and_survives_reload() {
        let mut cfg = LmbConfig::default();
        cfg.apply_profile("huatweni").unwrap();
        assert_eq!(cfg.graphics.view_distance, "1.00");
        cfg.graphics.view_distance = "1.50".into();
        cfg.graphics.stream_budget = 4400;
        cfg.overrides.insert("LARP_LOD_SCALE_DEFAULT".into(), "1.50".into());
        cfg.overrides.insert("LARP_TEXTURE_BIAS".into(), "-1".into());
        cfg.overrides.insert("LARP_AUDIO_VOLUME".into(), "200".into());
        let mut cfg = LmbConfig::parse(&cfg.serialize()).unwrap();
        assert_eq!(cfg.graphics.view_distance, "1.50");
        cfg.apply_profile("console-like").unwrap();
        let mut cfg = LmbConfig::parse(&cfg.serialize()).unwrap();
        assert_eq!(cfg.meta.profile, "console-like");
        assert_eq!(cfg.meta.console, "series-s");
        assert_eq!(cfg.graphics.view_distance, "1.00");
        assert_eq!(cfg.graphics.stream_budget, 0);
        assert_eq!(cfg.graphics.upscaler_mode, "quality");
        assert_eq!(cfg.graphics.dlss_preset, "k");
        assert_eq!(cfg.display.frame_rate, 30);
        assert_eq!(cfg.graphics.frame_generation, "2x");
        assert_eq!(cfg.overrides["LARP_FRAME_CAP"], "60");
        assert_eq!(cfg.overrides["LARP_AUDIO_VOLUME"], "200");
        assert!(!cfg.overrides.contains_key("LARP_LOD_SCALE_DEFAULT"));
        assert!(!cfg.overrides.contains_key("LARP_TEXTURE_BIAS"));
        cfg.apply_profile("series-s").unwrap();
        assert!(!cfg.display.no_tearing);
        assert!(!cfg.overrides.contains_key("LARP_FRAME_CAP"));
    }

    #[test]
    fn love_memory_trial_stays_out_of_the_shipping_preset() {
        // Draft only until a long 1440p Performance run establishes a baseline.
        let mut cfg = LmbConfig::default();
        cfg.apply_profile("for-my-love").unwrap();
        cfg.graphics.upscaler_mode = "perf".into();
        cfg.graphics.stream_budget = 2200;
        let mut trial = LmbConfig::parse(&cfg.serialize()).unwrap();
        assert_eq!(trial.graphics.upscaler_mode, "perf");
        assert_eq!(trial.graphics.stream_budget, 2200);
        trial.apply_profile("for-my-love").unwrap();
        assert_eq!(trial.graphics.upscaler_mode, "balanced");
        assert_eq!(trial.graphics.stream_budget, 0);
    }

    #[test]
    fn for_my_love_over_an_old_copied_config_lands_on_the_v16_preset() {
        // An RTX 3060 Ti install copied from a 1.5 test folder (the 3-10 fps report).
        let old = "[meta]\nschema_version = 1\nprofile = \"for-my-love\"\nconsole = \"series-x\"\n\n[graphics]\nupscaler = \"dlss\"\nupscaler_mode = \"performance\"\nview_distance = \"1.00\"\ncrowd_density = \"100%\"\ntraffic_density = \"100%\"\n\n[graphics.game]\ndirectional_shadow_quality = \"medium\"\nlocal_shadow_quality = \"medium\"\nreflection_quality = \"medium\"\nrt_directional_shadows = \"off\"\nrt_local_shadows = \"off\"\nshadow_soft_shadows = \"high\"\nworld_height_shadow_quality = \"3\"\nmotion_blur = \"off\"\n\n[overrides]\nLARP_AUDIO_VOLUME = \"200\"\nLARP_FLIGHT_RECORDER = \"1\"\nLARP_SLOW_SUBMIT_MS = \"12\"\nLARP_FRAME_CAP = \"60\"\n";
        let mut cfg = LmbConfig::parse(old).unwrap();
        cfg.apply_profile("for-my-love").unwrap();
        assert_eq!(cfg.meta.console, "series-s");
        assert_eq!(cfg.graphics.upscaler_mode, "balanced");
        assert_eq!(cfg.graphics.view_distance, "0.80");
        assert_eq!((cfg.graphics.crowd_density.as_str(), cfg.graphics.traffic_density.as_str()), ("75%", "75%"));
        for gone in ["world_height_shadow_quality", "reflection_quality", "directional_shadow_quality", "local_shadow_quality", "shadow_soft_shadows"] {
            assert!(!cfg.graphics.game.contains_key(gone), "{gone} kept");
        }
        assert_eq!(cfg.graphics.game.get("rt_local_shadows").map(String::as_str), Some("low"));
        assert_eq!(cfg.graphics.game.get("motion_blur").map(String::as_str), Some("off"), "a visual preference stays");
        assert!(!cfg.overrides.contains_key("LARP_FLIGHT_RECORDER") && !cfg.overrides.contains_key("LARP_SLOW_SUBMIT_MS"));
        assert_eq!(cfg.overrides.get("LARP_AUDIO_VOLUME").map(String::as_str), Some("200"), "her volume stays");
        assert_eq!(cfg.overrides.get("LARP_FRAME_CAP").map(String::as_str), Some("60"));
        // What the launcher writes reads back the same.
        assert_eq!(LmbConfig::parse(&cfg.serialize()).unwrap().graphics.view_distance, "0.80");
    }

    #[test]
    fn rr_rt_blend_defaults_off_and_overrides_include_commented_guide() {
        let mut cfg = LmbConfig::default();
        assert_eq!(cfg.graphics.rr_rt_blend, "off");
        let out = cfg.serialize();
        assert!(out.contains("rr_rt_blend = \"off\""));
        assert!(out.contains("# IN CASE YOU'RE EXPERIENCING FLICKER WITH RR, UNCOMMENT THIS:"));
        assert!(out.contains("# LARP_TEXTURE_BIAS = \"nvidia\""));
        assert!(out.contains("# LARP_DLSS_RR_PRESET = \"d\""));
        assert!(out.contains("# LARP_PREWARM_TIER = \"fast\""));
        assert!(out.contains("# LARP_DETAIL_DISTANCE = \"0\""));
        assert!(out.contains("# LARP_DSTORAGE_MIP_PRIORITY = \"0\""));
        assert!(out.contains("# LARP_DSTORAGE_TRACE = \"1\""));
        assert!(out.contains("# LARP_KEPT_DETAIL = \"1\""));
        assert!(out.contains("# LARP_DSTORAGE_BARRIER_PRIO = \"1\""));
        assert!(out.contains("# LARP_SHADOW_TRACE = \"1\""));
        assert!(out.contains("# LARP_POPIN_TRACE = \"1\""));
        assert!(out.contains("# LARP_KEPT_MID_LIMIT = \"0\""));
        assert_eq!(LmbConfig::parse(&out).unwrap(), cfg);

        for preset in PRESET_NAMES {
            cfg.graphics.rr_rt_blend = "on".into();
            cfg.apply_profile(preset).unwrap();
            assert_eq!(cfg.graphics.rr_rt_blend, "off", "{preset}");
        }

        cfg.overrides
            .insert("LARP_TEXTURE_BIAS".into(), "nvidia".into());
        let with_bias = cfg.serialize();
        assert!(with_bias.contains("LARP_TEXTURE_BIAS = \"nvidia\"\n"));
        assert!(!with_bias.contains("# LARP_TEXTURE_BIAS = \"nvidia\""));
        assert!(with_bias.contains("# LARP_DLSS_RR_PRESET = \"d\""));
        assert_eq!(LmbConfig::parse(&with_bias).unwrap(), cfg);
    }
}

/// A density as the engine reads it: `75` or `0.75` or `"75%"` become `"75%"`.
fn density_text(val: &TomlValue) -> String {
    let n = match val {
        TomlValue::Int(i) => Some(*i as f64),
        TomlValue::Float(f) => Some(if *f <= 2.0 { f * 100.0 } else { *f }),
        TomlValue::Str(t) => {
            let t = t.trim().trim_end_matches('%').trim();
            t.parse::<f64>().ok().map(|v| if v <= 2.0 && !t.is_empty() && t.contains('.') { v * 100.0 } else { v })
        }
        _ => None,
    };
    match n {
        Some(v) if v.is_finite() => format!("{}%", v.clamp(0.0, 150.0).round() as u32),
        _ => "100%".into(),
    }
}

#[test]
fn ui_preferences_round_trip() {
    let mut cfg = LmbConfig::parse("").unwrap();
    assert_eq!(cfg.ui.ui_theme, "graphite");
    assert!(!cfg.ui.skip_splash && !cfg.ui.test_builds);
    cfg.ui.skip_splash = true;
    cfg.ui.test_builds = true;
    cfg.ui.update_feed = "C:/Builds".into();
    for theme in crate::theme::THEMES {
        cfg.ui.ui_theme = theme.id.into();
        assert_eq!(LmbConfig::parse(&cfg.serialize()).unwrap().ui, cfg.ui);
    }
}
