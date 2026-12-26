use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use tequila_overlay::Now;

use super::*;

/// The tests of the imported menu want its keys.
pub(in crate::panels) static OTHERS: AtomicBool = AtomicBool::new(false);
/// (The panels are there once in a program.)
static ONE: Mutex<()> = Mutex::new(());

pub(in crate::panels) struct Theirs;

impl Theirs {
    pub(in crate::panels) fn new() -> Self {
        OTHERS.store(true, Relaxed);
        Self
    }
}

impl Drop for Theirs {
    fn drop(&mut self) {
        OTHERS.store(false, Relaxed);
    }
}

#[test]
fn a_warning_comes_by_itself_and_is_said_once() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    const GB: u64 = 1 << 30;
    let run = |millis: u64| {
        for n in 0..millis / 16 {
            tequila_overlay::generated_frame();
            tequila_overlay::frame(n * 5000);
            if n % 60 == 59 {
                tequila_overlay::second(Some(97.0));
            }
            std::thread::sleep(Duration::from_millis(16));
        }
    };
    let mut panels = Tequila::default();
    run(700);
    assert_eq!(panels.warns(), None);
    // The card's memory is over what Windows gives for longer than an alert waits: it comes by itself, and goes with the memory.
    let full = |used: u64| tequila_overlay::tell(Now { output: Some((3840, 2160)), memory: Some([[15 * GB, used], [31 * GB, GB]]), card_memory: 16 * GB, world_for: Some(Duration::from_secs(90)), ..Now::default() });
    full(17 * GB);
    run(9000);
    let said = panels.warns().expect("a warning");
    assert!(said.contains("17.0 of 15.0 GB") && said.contains("Texture detail in F10"), "{said}");
    assert_eq!(panels.warns(), None);
    full(9 * GB);
    run(6000);
    assert!(panels.warns().is_none() && panels.warned.is_none());
}

#[test]
fn every_warning_is_short_and_plain() {
    use advisor::{Usage, VramFix};
    let usage = Usage { used: 15 << 30, budget: 16 << 30 };
    let mut panels = Tequila::default();
    for cause in [Cause::Vram { usage, fix: VramFix::TextureDetail }, Cause::LowCommit { left: 1 << 30 }, Cause::SharedFull { usage }, Cause::Shaders { left: 120 }] {
        let said = panels.warned_of(Some(cause)).unwrap();
        assert!(said.chars().count() <= 110, "{said}");
        assert!(panels.warned_of(Some(cause)).is_none());
    }
    // The figures may change while it stands: that is no other warning.
    assert!(panels.warned_of(Some(Cause::Shaders { left: 90 })).is_none());
}

#[test]
fn the_start_shows_how_many_pipelines_there_are() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let mut starts = Starts::default();
    assert!(!starts.look(100, 5, false, true), "a few come all the time");
    assert!(starts.look(100, 900, false, true) && starts.look(400, 600, false, true));
    assert_eq!(starts.shown, Some((300, 900)));
    assert!(!starts.look(500, 500, true, true), "not over the world");
    assert_eq!(starts.shown, None);
    assert!(!starts.look(1000, 0, false, true));
    // Hide Pipeline Banner: they are made all the same, and nothing is shown.
    assert!(starts.look(100, 900, false, false) && starts.look(400, 600, false, false));
    assert_eq!(starts.shown, None);
}

/// The panels say which Tequila this is.
#[test]
fn the_panels_have_the_programs_version() {
    let root = include_str!("../../../../../../Cargo.toml");
    let own = include_str!("../../../../tequila-overlay/Cargo.toml");
    let version = |text: &str| text.lines().find_map(|l| l.strip_prefix("version = ").map(|v| v.trim().to_owned())).unwrap();
    assert_eq!(version(own), version(root));
}
