//! Import the launcher's active TrueKeys choices without loading its console DLL,
//! modifying either INI, or touching the pad. Native menus retain their own keys.
use std::sync::{OnceLock, atomic::{AtomicU32, Ordering::Relaxed}};
use crate::native_actions::joaat;

#[derive(Default)]
pub(crate) struct Layout {
    pub foot: Vec<(u8, Vec<u32>)>,
    pub horn: Option<u8>,
    pub quick_throw: Option<u8>,
    pub detonate: Option<u8>,
    pub headlights: Option<u8>,
    pub handbrake: Option<u8>,
    speed: Option<f32>,
    aim: Option<f32>,
    vehicle: Option<f32>,
    pub wheel: Option<f32>,
}

fn speeds(value: &str) -> Option<f32> {
    value.parse::<f32>().ok().filter(|v| v.is_finite() && *v > 0.0).map(|v| v.clamp(0.01, 20.0))
}

fn parse(text: &str) -> Layout {
    let mut out = Layout::default();
    let mut section = "";
    let mut use_key = None;
    let mut pickup = None;
    for line in text.lines() {
        let line = line.split(['#', ';']).next().unwrap_or("").trim();
        if line.starts_with('[') {
            section = line.trim_matches(['[', ']']).trim();
            continue;
        }
        let Some((key, value)) = line.split_once('=') else { continue };
        let value = value.trim();
        if section == "mouse" {
            match key.trim() {
                "sensitivity" => out.speed = speeds(value),
                "aim_sensitivity" => out.aim = speeds(value),
                "vehicle_sensitivity" => out.vehicle = speeds(value),
                "wheel_sensitivity" => out.wheel = speeds(value),
                _ => {}
            }
            continue;
        }
        let Some(vk) = crate::mnk::key(key) else { continue };
        if section == "foot" {
            match value {
                "key:F21" => pickup = Some(vk),
                "key:F22" => use_key = Some(vk),
                _ => {}
            }
        }
        if section == "native" && !key.trim().starts_with('@') {
            for name in value.split_whitespace() {
                match name {
                    "VEH_HORN" => out.horn = Some(vk),
                    "QUICK_THROW" => out.quick_throw = Some(vk),
                    "DETONATE" => out.detonate = Some(vk),
                    "VEH_HEADLIGHT_NEXT" => out.headlights = Some(vk),
                    "VEH_HANDBRAKE" => out.handbrake = Some(vk),
                    _ => {}
                }
                if matches!(name, "PHONE" | "MAP" | "SELECT_RADAR_MODE" | "MAINTAIN_RADAR_MODE" | "REVEAL_HUD") {
                    out.foot.push((vk, vec![joaat(&format!("INPUT_{name}"))]));
                }
            }
        }
    }
    // Both lines must exist. With the combined tap/hold binding the normal
    // pad mapping stays in charge, including at prompts and in minigames.
    if let (Some(take), Some(gun)) = (use_key, pickup) && take != gun {
        out.foot.push((gun, vec![joaat("INPUT_PICKUP")]));
        out.foot.push((take, ["CONTEXT", "CONTEXT_Y", "LOOT", "TALK", "INTERACT_LOCKON_Y", "DYNAMIC_SCENARIO", "LOOT2", "ROBBERY_INSPECT"]
            .map(|name| joaat(&format!("INPUT_{name}"))).to_vec()));
    }
    out
}

pub(crate) fn layout() -> &'static Layout {
    static LAYOUT: OnceLock<Layout> = OnceLock::new();
    LAYOUT.get_or_init(|| {
        if std::env::var_os("HUATWENI_ROOT").is_none() || std::env::var("LARP_TRUEKEYS").as_deref() == Ok("0") {
            return Layout::default();
        }
        let Some(path) = std::env::var_os("LARP_GAME_DIR").map(|dir| std::path::PathBuf::from(dir).join("truekeys.ini")) else { return Layout::default() };
        match std::fs::read_to_string(path) {
            Ok(text) => {
                let layout = parse(&text);
                tracing::info!(actions = layout.foot.len(), "launcher: imported on-foot controls and mouse speeds");
                layout
            }
            Err(e) => {
                tracing::warn!("launcher: using native controls (truekeys.ini: {e})");
                Layout::default()
            }
        }
    })
}

static SPEED: AtomicU32 = AtomicU32::new(1f32.to_bits());

pub(crate) fn update(aim: bool, vehicle: bool) {
    let l = layout();
    let speed = l.speed.unwrap_or(1.0) * if aim { l.aim.unwrap_or(1.0) } else { 1.0 }
        * if vehicle { l.vehicle.unwrap_or(1.0) } else { 1.0 };
    SPEED.store(speed.to_bits(), Relaxed);
}

pub(crate) fn speed() -> f32 {
    f32::from_bits(SPEED.load(Relaxed))
}

#[test]
fn separate_pickup_requires_a_pair_and_ignores_comments() {
    let text = "[mouse]\naim_sensitivity = 1.7\nvehicle_sensitivity = NaN\n[foot]\n# J = key:F21\nE = key:F22\n";
    assert!(parse(text).foot.is_empty());
    let keys = parse("[native]\nG = QUICK_THROW QUICK_THROW_AIM\nV = VEH_HORN\nT = DETONATE\n@A = VEH_HORN");
    assert_eq!((keys.quick_throw, keys.detonate, keys.horn), (Some(b'G'), Some(b'T'), Some(b'V')));
    let l = parse(&format!("{text}K = key:F21 # moved\n[vehicle]\nE = key:F21"));
    assert_eq!(l.aim, Some(1.7));
    assert_eq!(l.vehicle, None);
    assert_eq!(l.foot[0], (b'K', vec![joaat("INPUT_PICKUP")]));
    assert_eq!(l.foot[1].0, b'E');
    assert!(!l.foot[1].1.contains(&joaat("INPUT_PICKUP")));
}
