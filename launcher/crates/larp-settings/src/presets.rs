//! Quality presets: four built-ins plus user presets stored as `.toml` files next to `lmb.toml`.
//!
//! A user preset file is a normal `lmb.toml` body (graphics, display, overrides, console) with an
//! extra `[preset]` section carrying its name. One format for save, export and import.
use crate::lmb_config::{LmbConfig, TomlValue};
use anyhow::{Context, Result, bail, ensure};
use std::path::{Path, PathBuf};

/// Built-in presets: (key, display name, one-line description). Keys match `LmbConfig::apply_profile`.
pub const BUILTINS: [(&str, &str, &str); 4] = [
    ("low-end", "Low End PC", "6-8 GB cards: lowest cost, steadiest frame rate"),
    ("series-s", "Xbox Series S", "Console look at 30 fps, the safe default"),
    ("series-x", "Xbox Series X", "Console quality at 30 fps with more detail"),
    ("ps5-pro", "PS5 Pro", "Highest detail, DLSS ray reconstruction"),
];

/// Prefix of `meta.profile` while a user preset is the active one.
pub const USER_PREFIX: &str = "user:";
pub const EXT: &str = "toml";
const MAX_FILE: u64 = 256 * 1024;

#[derive(Clone, Debug, PartialEq)]
pub struct UserPreset {
    pub bundled: bool,
    pub key: String,
    pub name: String,
    pub description: String,
    pub cfg: LmbConfig,
}

/// Folder holding user presets: `presets` next to `lmb.toml`.
pub fn user_dir(config_dir: &Path) -> PathBuf {
    config_dir.join("presets")
}

/// File-name-safe key from a display name.
pub fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.trim().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    out.trim_end_matches('-').chars().take(48).collect()
}

fn is_builtin_name(name: &str) -> bool {
    let k = slug(name);
    BUILTINS.iter().any(|(key, n, _)| *key == k || slug(n) == k)
}

fn get<'a>(cfg: &'a LmbConfig, key: &str) -> Option<&'a str> {
    match cfg.extra_sections.get("preset")?.get(key)? {
        TomlValue::Str(s) => Some(s),
        _ => None,
    }
}

impl UserPreset {
    /// Snapshot the preset-owned settings of `cfg`.
    pub fn capture(name: &str, description: &str, cfg: &LmbConfig) -> Result<Self> {
        let name = name.trim();
        ensure!(!name.is_empty(), "Give the preset a name");
        ensure!(name.chars().count() <= 40, "Preset name is too long (40 characters max)");
        let key = slug(name);
        ensure!(!key.is_empty(), "Preset name needs letters or digits");
        ensure!(!is_builtin_name(name), "That name belongs to a built-in preset");
        // Keep only what a preset owns; machine and personal paths stay out of shared files.
        let mut c = LmbConfig::default();
        c.meta.console = cfg.meta.console.clone();
        c.graphics = cfg.graphics.clone();
        c.overrides = cfg.overrides.clone();
        let d = &cfg.display;
        c.display.frame_rate = d.frame_rate;
        c.display.frame_pacing = d.frame_pacing.clone();
        c.display.vsync = d.vsync;
        c.display.no_tearing = d.no_tearing;
        let mut sec = std::collections::BTreeMap::new();
        sec.insert("name".to_string(), TomlValue::Str(name.to_string()));
        sec.insert("description".to_string(), TomlValue::Str(description.trim().chars().take(120).collect()));
        sec.insert("format".to_string(), TomlValue::Int(1));
        c.extra_sections.insert("preset".into(), sec);
        Ok(Self { bundled: false, key, name: name.into(), description: description.trim().into(), cfg: c })
    }

    pub fn to_toml(&self) -> String {
        self.cfg.serialize()
    }

    pub fn from_toml(text: &str) -> Result<Self> {
        let cfg = LmbConfig::parse(text).context("not a preset file")?;
        let name = get(&cfg, "name").map(str::trim).filter(|n| !n.is_empty()).context("preset file has no [preset] name")?.to_string();
        let description = get(&cfg, "description").unwrap_or("").to_string();
        let key = slug(&name);
        ensure!(!key.is_empty(), "preset name needs letters or digits");
        Ok(Self { bundled: false, key, name, description, cfg })
    }

    /// Apply to a live config. Personal presets preserve the user's output resolution.
    pub fn apply(&self, live: &mut LmbConfig) {
        let p = &self.cfg;
        if live.display.frame_pacing == "auto_vrr" {
            live.display.vsync = live.display.vsync_before_auto;
        }
        live.graphics = p.graphics.clone();
        live.overrides = p.overrides.clone();
        live.meta.console = p.meta.console.clone();
        live.display.frame_rate = p.display.frame_rate;
        live.display.frame_pacing = p.display.frame_pacing.clone();
        if live.display.frame_pacing == "auto_vrr" {
            live.display.vsync_before_auto = live.display.vsync;
        }
        // Only the bundled video profile requests a specific output size.
        if self.bundled && p.display.resolution != "match_monitor" {
            live.set_resolution(&p.display.resolution);
        }
        live.display.vsync = p.display.vsync;
        live.display.no_tearing = p.display.no_tearing;
        live.meta.profile = format!("{USER_PREFIX}{}", self.key);
    }
}

fn path_for(dir: &Path, key: &str) -> PathBuf {
    dir.join(format!("{key}.{EXT}"))
}

// Keep defaults inside the executable so updating cannot replace personal files.
const BUNDLED: &[&str] = &[
    include_str!("../presets/huatweni-1-native-best.toml"),
    include_str!("../presets/huatweni-2-best-look-fg.toml"),
    include_str!("../presets/huatweni-3-smooth-120.toml"),
    include_str!("../presets/huatweni-4-max-graphics.toml"),
    include_str!("../presets/huatweni-5-most-stable.toml"),
    include_str!("../presets/huatweni-6-native-quality.toml"),
    include_str!("../presets/huatweni-7-native-fps-vrr.toml"),
    include_str!("../presets/huatweni-8-stable-30.toml"),
    include_str!("../presets/youtube1.toml"),
];

/// Keep personal presets first and in their usual order. Personal copies win.
pub fn catalog(dir: &Path) -> Vec<UserPreset> {
    let mut out = list(dir);
    for text in BUNDLED {
        let mut preset = UserPreset::from_toml(text).expect("tested bundled preset");
        if !out.iter().any(|p| p.key == preset.key) {
            preset.bundled = true;
            out.push(preset);
        }
    }
    out
}

/// All user presets, sorted by name. Unreadable files are skipped.
pub fn list(dir: &Path) -> Vec<UserPreset> {
    let mut out: Vec<UserPreset> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case(EXT)))
        .filter(|e| e.metadata().is_ok_and(|m| m.len() <= MAX_FILE))
        .filter_map(|e| std::fs::read_to_string(e.path()).ok())
        .filter_map(|t| UserPreset::from_toml(&t).ok())
        .collect();
    out.sort_by_key(|p| p.name.to_lowercase());
    out
}

pub fn find(dir: &Path, key: &str) -> Option<UserPreset> {
    let key = key.strip_prefix(USER_PREFIX).unwrap_or(key);
    catalog(dir).into_iter().find(|p| p.key == key)
}

pub fn save(dir: &Path, p: &UserPreset) -> Result<PathBuf> {
    std::fs::create_dir_all(dir).with_context(|| format!("create {}", dir.display()))?;
    let path = path_for(dir, &p.key);
    std::fs::write(&path, p.to_toml()).with_context(|| format!("write {}", path.display()))?;
    Ok(path)
}

pub fn delete(dir: &Path, key: &str) -> Result<()> {
    let key = key.strip_prefix(USER_PREFIX).unwrap_or(key);
    let path = path_for(dir, &slug(key));
    ensure!(path.is_file(), "Preset not found");
    std::fs::remove_file(&path).with_context(|| format!("delete {}", path.display()))
}

/// Copy a preset to any chosen file (`dest`).
pub fn export(dir: &Path, key: &str, dest: &Path) -> Result<()> {
    let p = find(dir, key).context("Preset not found")?;
    std::fs::write(dest, p.to_toml()).with_context(|| format!("write {}", dest.display()))
}

/// Import a preset file into `dir`. Returns the preset; an existing one with the same name is replaced.
pub fn import(dir: &Path, src: &Path) -> Result<UserPreset> {
    let meta = std::fs::metadata(src).with_context(|| format!("read {}", src.display()))?;
    if meta.len() > MAX_FILE {
        bail!("File is too large to be a preset");
    }
    let text = std::fs::read_to_string(src).with_context(|| format!("read {}", src.display()))?;
    let p = UserPreset::from_toml(&text)?;
    ensure!(!is_builtin_name(&p.name), "That name belongs to a built-in preset");
    save(dir, &p)?;
    Ok(p)
}

/// Built-in preset that fits the hardware best.
/// `vram_mb` 0 means unknown (treated by GPU name only).
pub fn recommend(gpu: &str, vram_mb: u32, ram_gb: u32, threads: u32) -> &'static str {
    let g = gpu.to_ascii_lowercase();
    let vram = if vram_mb > 0 { vram_mb } else { guess_vram_mb(&g) };
    if vram > 0 && vram < 6000 || (ram_gb > 0 && ram_gb < 12) {
        "low-end"
    } else if vram < 9000 {
        if vram >= 7000 && ram_gb >= 16 && threads >= 12 && is_new_arch(&g) { "series-x" } else { "series-s" }
    } else if vram < 12000 {
        "series-x"
    } else if threads >= 12 && ram_gb >= 24 {
        "ps5-pro"
    } else {
        "series-x"
    }
}

fn is_new_arch(g: &str) -> bool {
    ["rtx 40", "rtx 50", "rx 7", "rx 9"].iter().any(|s| g.contains(s))
}

fn guess_vram_mb(g: &str) -> u32 {
    if g.contains("intel") && !g.contains("arc") || g.contains("radeon graphics") || g.contains("vega") {
        return 2000;
    }
    0
}

/// Short reason line for the "fits your GPU" card.
pub fn builtin_name(key: &str) -> &'static str {
    BUILTINS.iter().find(|(k, _, _)| *k == key).map_or("Xbox Series S", |(_, n, _)| n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_apply() {
        let mut cfg = LmbConfig::default();
        cfg.apply_profile("series-s").unwrap();
        cfg.overrides.insert("LARP_FRAME_CAP".into(), "60".into());
        let p = UserPreset::capture("My Rig!", "test", &cfg).unwrap();
        assert_eq!(p.key, "my-rig");
        let back = UserPreset::from_toml(&p.to_toml()).unwrap();
        assert_eq!(back.name, "My Rig!");
        let mut live = LmbConfig::default();
        live.display.resolution = "2560x1440".into();
        back.apply(&mut live);
        assert_eq!(live.display.resolution, "2560x1440");
        assert_eq!(live.overrides.get("LARP_FRAME_CAP").map(String::as_str), Some("60"));
        assert_eq!(live.meta.profile, "user:my-rig");
    }

    #[test]
    fn builtin_names_are_reserved_and_dir_ops_work() {
        assert!(UserPreset::capture("Xbox Series S", "", &LmbConfig::default()).is_err());
        let dir = std::env::temp_dir().join(format!("presets-test-{}", std::process::id()));
        let p = UserPreset::capture("Mine", "d", &LmbConfig::default()).unwrap();
        save(&dir, &p).unwrap();
        assert_eq!(list(&dir).len(), 1);
        let out = std::env::temp_dir().join(format!("preset-out-{}.toml", std::process::id()));
        export(&dir, "mine", &out).unwrap();
        delete(&dir, "mine").unwrap();
        assert!(list(&dir).iter().all(|x| x.key != "mine"));
        import(&dir, &out).unwrap();
        assert!(find(&dir, "user:mine").is_some());
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_file(&out);
    }

    #[test]
    fn bundled_profiles_load_apply_and_respect_personal_files() {
        let dir = std::env::temp_dir().join(format!("bundled-test-{}", std::process::id()));
        let profiles = catalog(&dir);
        assert_eq!(profiles.len(), 9);
        for p in profiles {
            let mut cfg = LmbConfig::default();
            cfg.display.resolution = "1920x1080".into();
            cfg.display.vsync = true;
            p.apply(&mut cfg);
            assert_eq!(cfg.meta.console, p.cfg.meta.console);
            assert_eq!(cfg.display.resolution, if p.key == "youtube1" { "2560x1440" } else { "1920x1080" });
            match p.key.as_str() {
                "youtube1" => {
                    assert_eq!(cfg.graphics.frame_generation, "2x");
                    assert_eq!(cfg.graphics.sharpen_mode, "nis");
                    assert_eq!(cfg.graphics.upscaler, "dlss");
                    assert_eq!(cfg.graphics.upscaler_mode, "quality");
                    assert_eq!(cfg.graphics.dlss_preset, "k");
                    assert_eq!(cfg.graphics.frame_warp, "on");
                    assert_eq!(cfg.overrides["LARP_SECONDARY_MIP_BIAS"], "raw");
                    assert_eq!(cfg.overrides["LARP_RAIN_FIX"], "1");
                    assert!(cfg.graphics.frame_warp_with_fg);
                    assert_eq!(cfg.display.frame_rate, 60);
                    assert_eq!(cfg.overrides["LARP_FRAME_CAP"], "120");
                    assert!(!cfg.display.no_tearing && !cfg.display.vsync);
                }
                "huatweni-7-native-fps-vrr" => {
                    assert_eq!(cfg.display.frame_pacing, "auto_vrr");
                    assert!(cfg.display.vsync_before_auto);
                }
                "huatweni-8-stable-30" => {
                    assert_eq!(cfg.display.frame_rate, 30);
                    assert_eq!(cfg.graphics.frame_generation, "off");
                    assert_eq!(cfg.graphics.upscaler_mode, "quality");
                }
                _ => {}
            }
        }
        let custom = UserPreset::capture("YouTube1", "mine", &LmbConfig::default()).unwrap();
        save(&dir, &custom).unwrap();
        assert_eq!(catalog(&dir).len(), 9);
        assert_eq!(find(&dir, "youtube1").unwrap().description, "mine");
        delete(&dir, "youtube1").unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn recommend_tiers() {
        assert_eq!(recommend("NVIDIA GeForce RTX 3080", 10240, 32, 28), "series-x");
        assert_eq!(recommend("NVIDIA GeForce RTX 3060 Ti", 8192, 32, 12), "series-s");
        assert_eq!(recommend("NVIDIA GeForce GTX 1060", 6144, 16, 8), "series-s");
        assert_eq!(recommend("GTX 1650", 4096, 16, 8), "low-end");
        assert_eq!(recommend("NVIDIA GeForce RTX 4090", 24576, 64, 32), "ps5-pro");
    }
}
