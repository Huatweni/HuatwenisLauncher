//! The keys of the settings window, the performance counter and the screenshot, as the player
//! chose them. The host sets them once at its start; the window only names them.

use core::sync::atomic::{AtomicBool, AtomicU8, Ordering};

/// The keys they are on when nothing else is chosen: F10, F9, F11.
pub const STOCK: [u8; 3] = [0x79, 0x78, 0x7A];

static KEYS: [AtomicU8; 3] = [const { AtomicU8::new(0) }; 3];

/// The keys offered, as virtual key and name. (F4 is the mod menu's.)
pub const CHOICES: [(u8, &str); 10] = [
    (0x79, "F10"),
    (0x78, "F9"),
    (0x7A, "F11"),
    (0x70, "F1"),
    (0x71, "F2"),
    (0x72, "F3"),
    (0x76, "F7"),
    (0x2D, "Insert"),
    (0x24, "Home"),
    (0x23, "End"),
];

fn vk(name: &str) -> Option<u8> {
    CHOICES.iter().find(|(_, n)| n.eq_ignore_ascii_case(name.trim())).map(|(vk, _)| *vk)
}

/// The keys for what was asked, in the order menu, counter, screenshot. No two share one: the
/// later one takes its own key, or the first free one.
pub fn resolve(asked: [Option<&str>; 3]) -> [u8; 3] {
    let mut out = [0; 3];
    for i in 0..3 {
        let wanted = asked[i].and_then(vk);
        let free = |k: &u8| !out[..i].contains(k);
        let own = Some(STOCK[i]);
        out[i] = wanted.into_iter().chain(own).chain(STOCK).find(free).unwrap_or(STOCK[i]);
    }
    out
}

/// A mod draws the game's key pictures over the pad's, so the prompts setting says nothing about
/// what the player holds: the window goes by the last thing touched.
static BY_TOUCH: AtomicBool = AtomicBool::new(false);

pub fn hints_by_touch(on: bool) {
    BY_TOUCH.store(on, Ordering::Relaxed);
}

pub(crate) fn by_touch() -> bool {
    BY_TOUCH.load(Ordering::Relaxed)
}

pub fn set(keys: [u8; 3]) {
    for (at, key) in KEYS.iter().zip(keys) {
        at.store(key, Ordering::Relaxed);
    }
}

fn now(i: usize) -> u8 {
    match KEYS[i].load(Ordering::Relaxed) {
        0 => STOCK[i],
        key => key,
    }
}

pub fn menu() -> u8 {
    now(0)
}

pub fn counter() -> u8 {
    now(1)
}

pub fn screenshot() -> u8 {
    now(2)
}

pub fn name(key: u8) -> &'static str {
    CHOICES.iter().find(|(vk, _)| *vk == key).map_or("F10", |(_, n)| n)
}

/// What a pressed key is to the engine, which knows these three by their stock keys: `None` for
/// a stock key whose place was given to another.
pub fn stock(key: u8, chosen: [u8; 3]) -> Option<u8> {
    match chosen.iter().position(|k| *k == key) {
        Some(i) => Some(STOCK[i]),
        None => (!STOCK.contains(&key)).then_some(key),
    }
}

pub fn chosen() -> [u8; 3] {
    [menu(), counter(), screenshot()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chosen_keys_never_clash() {
        assert_eq!(resolve([None; 3]), STOCK);
        assert_eq!(resolve([Some("insert"), None, Some(" F1 ")]), [0x2D, 0x78, 0x70]);
        // The menu on the counter's key: the counter moves over.
        assert_eq!(resolve([Some("F9"), None, None]), [0x78, 0x79, 0x7A]);
        assert_eq!(resolve([Some("Home"), Some("Home"), Some("Home")]), [0x24, 0x78, 0x7A]);
        assert_eq!(resolve([Some("Q"), Some(""), None]), STOCK, "only the keys offered");
        for a in CHOICES {
            for b in CHOICES {
                for c in CHOICES {
                    let [x, y, z] = resolve([Some(a.1), Some(b.1), Some(c.1)]);
                    assert!(x == a.0 && x != y && y != z && x != z);
                }
            }
        }
    }

    #[test]
    fn a_press_reaches_what_it_was_chosen_for() {
        let keys = resolve([Some("Insert"), Some("F10"), None]);
        assert_eq!(stock(0x2D, keys), Some(0x79));
        assert_eq!(stock(0x79, keys), Some(0x78), "F10 is the counter now");
        assert_eq!(stock(0x78, keys), None, "F9 is nothing");
        assert_eq!(stock(0x7A, keys), Some(0x7A));
        assert_eq!(stock(0x57, keys), Some(0x57));
        assert_eq!(name(keys[0]), "Insert");
    }
}
