use super::*;
use std::path::PathBuf;

/// (The settings and the panels are there once in a program.)
static ONE: Mutex<()> = Mutex::new(());

const GB: u64 = 1 << 30;

fn stands(size: [u32; 2]) -> Now {
    Now {
        drawn_for: Some([size[0] * 2 / 3, size[1] * 2 / 3, size[0], size[1]]),
        output: Some((size[0], size[1])),
        upscaler: tequila_overlay::DLSS,
        generated_each: 1,
        generator: Some("DLSS"),
        memory: Some([[15 * GB, 11 * GB], [31 * GB, GB]]),
        pools: [4 * GB, 3 * GB, GB, GB],
        card_memory: 16 * GB,
        card: "NVIDIA GeForce RTX 4080".into(),
        ..Now::default()
    }
}

struct Rig {
    own: Ours,
    now: Instant,
    size: [u32; 2],
    keys: Vec<u8>,
}

impl Rig {
    fn new(size: [u32; 2]) -> Rig {
        let folder = std::env::temp_dir().join(format!("huatweni-window-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        for file in ["settings.ini", kept::FILE] {
            let _ = std::fs::remove_file(folder.join(file));
        }
        settings::load(folder.join("settings.ini"));
        let mut rig = Rig { own: Ours::default(), now: Instant::now(), size, keys: Vec::new() };
        rig.run(0.1);
        rig
    }

    fn run(&mut self, seconds: f64) {
        for _ in 0..(seconds * 50.0) as u32 {
            self.now += Duration::from_millis(20);
            self.own.poll(&self.keys, self.now);
            self.own.turn(self.size, &stands(self.size), None, self.now);
        }
    }

    fn key(&mut self, vk: u8) {
        for down in [true, false] {
            self.keys.retain(|k| *k != vk);
            if down {
                self.keys.push(vk);
            }
            self.own.heard(&Event::Key { vk, down }, &self.keys, self.now);
            self.run(0.1);
        }
    }

    /// The panes as one picture over a plain blue; also as a file if somebody wants to see it.
    fn seen(&self, name: &str) -> Vec<u32> {
        let [w, h] = self.size;
        let mut all = vec![0u32; (w * h) as usize];
        for pane in self.own.panes() {
            assert!(pane.at[0] + pane.size[0] <= w && pane.at[1] + pane.size[1] <= h, "{name}: outside");
            for (y, line) in pane.texels.chunks_exact(pane.size[0] as usize).enumerate() {
                let at = ((pane.at[1] as usize + y) * w as usize) + pane.at[0] as usize;
                for (to, &over) in all[at..at + line.len()].iter_mut().zip(line) {
                    let left = 255 - (over >> 24);
                    *to = (0..4).fold(0, |t, c| t | ((over >> (8 * c) & 255) + (*to >> (8 * c) & 255) * left / 255).min(255) << (8 * c));
                }
            }
        }
        if let Some(to) = std::env::var_os("LARP_TEST_PICTURES").map(PathBuf::from) {
            let pane = Pane { at: [0, 0], size: self.size, texels: all.clone() };
            crate::panels::f1::tests::png(&to.join(format!("{name}.png")), self.size, &pane);
        }
        all
    }
}

fn covered(texels: &[u32]) -> usize {
    texels.iter().filter(|t| *t >> 24 > 128).count()
}

#[test]
fn the_window_opens_goes_through_its_tabs_and_closes() {
    let _one = lock(&ONE);
    for size in [[2560, 1440], [1920, 1080]] {
        let mut rig = Rig::new(size);
        assert!(!rig.own.is_open() && rig.own.panes().is_empty());
        rig.key(0x79);
        rig.run(1.0);
        assert!(rig.own.is_open());
        for tab in 0..8 {
            let picture = rig.seen(&format!("window-{}-{tab}", size[1]));
            assert!(covered(&picture) > (size[0] * size[1]) as usize / 8, "{tab}");
            rig.key(b'E');
            rig.key(0x09);
            rig.run(0.6);
        }
        // To the keys: up from the first row is the last of the footer's buttons, and left of it the one for them.
        rig.key(0x26);
        rig.key(0x25);
        rig.key(0x0d);
        rig.run(0.6);
        rig.seen(&format!("window-{}-keys", size[1]));
        rig.key(0x1b);
        rig.run(1.0);
        assert!(!rig.own.is_open() && rig.own.panes().is_empty() && !rig.own.poll(&[], rig.now));
    }
}

#[test]
fn what_is_chosen_is_kept_in_the_settings() {
    let _one = lock(&ONE);
    let mut rig = Rig::new([1920, 1080]);
    let key = "upscaler_mode";
    let pick = || settings::shown().into_iter().find(|o| o.def.key == key).unwrap().pick;
    assert_eq!(pick(), None);
    rig.key(0x79);
    let row = rig.own.host.extras().rows().iter().find(|r| r.key == key).cloned().expect("shown");
    assert_eq!((row.value, row.pending), (row.default, false));
    assert_eq!(rig.own.host.set_extra(row.key, 1, true), Ok(When::Reset));
    assert!(pick().is_some());
    let row = rig.own.host.extras().rows().iter().find(|r| r.key == key).cloned().unwrap();
    assert_eq!(row.value, 1);
    assert_eq!(rig.own.host.set_extra(row.key, row.default, true), Ok(When::Reset));
    assert_eq!(pick(), None, "the usual one is no choice");
    // Every row is told apart, and none is lost for want of room.
    let extras = rig.own.host.extras();
    assert!(extras.rows().len() > 100 && extras.rows().len() < larp_ingame_ui::extra::MAX_EXTRAS, "{}", extras.rows().len());
}

#[test]
fn the_counter_and_the_messages_are_seen_without_the_window() {
    let _one = lock(&ONE);
    let mut rig = Rig::new([2560, 1440]);
    let mut covers = Vec::new();
    for name in ["counter-small", "counter-large", "counter-none"] {
        rig.key(0x78);
        rig.run(1.0);
        covers.push(covered(&rig.seen(name)));
    }
    assert!(covers[0] > 0 && covers[1] > covers[0] && covers[2] == 0, "{covers:?}");
    let now = rig.now;
    rig.own.say("Screenshot: Huatweni_2026-12-26.png", true, Duration::from_secs(3), now);
    rig.run(0.5);
    assert!(covered(&rig.seen("message")) > 0);
    // (The longest a warning gets.)
    let now = rig.now;
    rig.own.say("The card's memory is full (15.9 of 16.0 GB). Lower Texture detail in F10, or close other programs.", false, Duration::from_secs(3), now);
    rig.run(0.5);
    rig.seen("warning");
    achieved(AchievementNotice { title: Line::format(format_args!("A long way")), subtitle: Line::format(format_args!("Achievement unlocked")), gamerscore: 20, ..Default::default() });
    rig.run(0.6);
    assert!(covered(&rig.seen("achievement")) > 0);
    rig.run(12.0);
    assert!(rig.own.panes().is_empty() && rig.own.wait().is_none());
    // The start's bar.
    let size = rig.size;
    for n in 0..60 {
        rig.now += Duration::from_millis(100);
        rig.own.turn(size, &stands(size), Some((300 + n, 900)), rig.now);
    }
    assert!(covered(&rig.seen("start")) > 0);
}

#[test]
fn a_click_reaches_what_it_was_meant_for() {
    let _one = lock(&ONE);
    let mut rig = Rig::new([1920, 1080]);
    rig.key(0x79);
    rig.run(1.0);
    // Beside the window is the way out.
    for down in [true, false] {
        let now = rig.now;
        rig.own.heard(&Event::Mouse(Mouse::Button { at: [0.004, 0.996], down }), &[], now);
    }
    rig.run(1.0);
    assert!(!rig.own.is_open());
}
