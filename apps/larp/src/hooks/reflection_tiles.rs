//! Restore separate reflection lists after leaving Ultra GI (Vodka #5188/#5189, man4red).
use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering};

const KINDS: usize = 3;
const SLOTS: [(usize, usize); 2] = [(0x876_E680, 0x876_E640), (0x876_E6A0, 0x876_E660)];
const SETUP: usize = 0x1EE_A9E0;
const ENTRY: &[u8] = &[0x55, 0x41, 0x57, 0x41, 0x56, 0x41, 0x55];

/// The setup of the title's reflections as it was.
static REFLECTION_SETUP: AtomicUsize = AtomicUsize::new(0);
/// The addresses of the reflections' tile list slots, first list and second.
static REFLECTION_TILES: std::sync::OnceLock<[(usize, usize); 2]> = std::sync::OnceLock::new();
/// The second list's own objects while its slots hold the first list's.
static OWN_TILES: [TileSlots; 2] = [const { [const { AtomicUsize::new(0) }; KINDS] }; 2];

type TileSlots = [AtomicUsize; KINDS];

/// Runs `setup` with the slots of `second` that hold the object of the same
/// slot of `first` given back what they held before that, or nothing. An
/// object of its own that `setup` leaves for the first list's goes to `own`.
/// How many slots were shared.
fn with_own_tiles(lists: &[(&TileSlots, &TileSlots, &TileSlots)], setup: impl FnOnce()) -> usize {
    let each = || lists.iter().flat_map(|&(first, second, own)| first.iter().zip(second).zip(own));
    let shares = |a: &AtomicUsize, b: &AtomicUsize| {
        let object = b.load(Ordering::Relaxed);
        object != 0 && object == a.load(Ordering::Relaxed)
    };
    let mut shared = 0;
    for ((a, b), own) in each() {
        if shares(a, b) {
            b.store(own.swap(0, Ordering::Relaxed), Ordering::Relaxed);
            shared += 1;
        }
    }
    let before: Vec<usize> = each().map(|((_, b), _)| b.load(Ordering::Relaxed)).collect();
    setup();
    for (((a, b), own), before) in each().zip(before) {
        if before != 0 && shares(a, b) {
            own.store(before, Ordering::Relaxed);
        }
    }
    shared
}

/// The title makes each tile list from the object its slot holds. A second
/// list that shared the first one's at the last level would be made from it
/// too: one buffer for both, or the first list's released under it. At a
/// level that needs both the passes then read tiles of the other list. So the
/// second list gets its own object back first. Called by the frame reset and
/// once by the title's start.
extern "system" fn reflection_setup(reset: *const c_void) {
    larp_hle::rtultra::before_reset();
    // SAFETY: the function as it was, with its argument.
    let original: extern "system" fn(*const c_void) = unsafe { std::mem::transmute(REFLECTION_SETUP.load(Ordering::Acquire)) };
    let Some(slots) = REFLECTION_TILES.get() else { return original(reset) };
    // SAFETY: aligned pointer slots in the title's data, `KINDS` of each (the table is for this
    // image). Nothing draws while the setup, which writes them itself, runs.
    let at = |address: usize| unsafe { &*(address as *const TileSlots) };
    let lists = [0, 1].map(|i| (at(slots[i].0), at(slots[i].1), &OWN_TILES[i]));
    let shared = with_own_tiles(&lists, || original(reset));
    if shared != 0 {
        tracing::info!("reflections: {shared} shared tile list slots separated");
    }
}

/// Detours the setup of the reflections in the image at `base`, if it is a
/// build we have it for. Call before the title runs and before `super::rt_ultra`,
/// which has work at the same entry: it is called from here then.
pub(crate) fn install(hash: &str, base: usize) {
    if hash != super::RETAIL_BUILD || std::env::var("LARP_GI_TILE_RESTORE").as_deref() == Ok("0") {
        return;
    }
    let slots = SLOTS.map(|(first, second)| (base + first, base + second));
    if REFLECTION_TILES.set(slots).is_err() {
        return;
    }
    // SAFETY: the exact image is mapped and its threads have not started.
    // detour verifies the four pushes in ENTRY before modifying the function.
    let result = unsafe {
        larp_loader::detour(base + SETUP, ENTRY, &[], reflection_setup as *const () as usize, &REFLECTION_SETUP)
    };
    match result {
        Ok(()) => {
            larp_hle::rtultra::leave_reset_hook();
            tracing::info!("reflections: each tile list keeps its own objects (LARP_GI_TILE_RESTORE=0 for the game's own)");
        }
        Err(e) => tracing::warn!("reflections: tile list restoration unavailable: {e}"),
    }
}

#[cfg(test)]
mod reflection_tile_tests {
    use super::*;

    /// The title's setup: each list from the object in its slot, or from a
    /// new one; at the screen's size the second slots get the first's.
    fn title(first: &TileSlots, second: &TileSlots, full: bool, next: &AtomicUsize) {
        for (a, b) in first.iter().zip(second) {
            for slot in [a, b] {
                if slot.load(Ordering::Relaxed) == 0 && !(full && std::ptr::eq(slot, b)) {
                    slot.store(next.fetch_add(0x10, Ordering::Relaxed), Ordering::Relaxed);
                }
            }
            if full {
                b.store(a.load(Ordering::Relaxed), Ordering::Relaxed);
            }
        }
    }

    #[test]
    fn the_second_list_keeps_its_own_objects_over_a_level_that_shares() {
        let slots = || [const { AtomicUsize::new(0) }; 3];
        let (first, second, own, next) = (slots(), slots(), slots(), AtomicUsize::new(0x100));
        let values = |s: &TileSlots| s.each_ref().map(|v| v.load(Ordering::Relaxed));
        let run = |full| with_own_tiles(&[(&first, &second, &own)], || title(&first, &second, full, &next));
        assert_eq!(run(false), 0);
        let (a, b) = (values(&first), values(&second));
        assert!(a.iter().all(|v| !b.contains(v)));
        for _ in 0..3 {
            assert_eq!(run(true), 0);
            assert_eq!((values(&second), values(&own)), (a, b));
            // Another reset at the same level.
            assert_eq!(run(true), 3);
            assert_eq!((values(&second), values(&own)), (a, b));
            assert_eq!(run(false), 3);
            assert_eq!((values(&first), values(&second), values(&own)), (a, b, [0; 3]));
        }
        // No object was made or lost on the way.
        assert_eq!(next.load(Ordering::Relaxed), 0x100 + 6 * 0x10);
    }

    #[test]
    fn a_start_at_the_level_that_shares_gets_a_second_list_after_it() {
        let slots = || [const { AtomicUsize::new(0) }; 3];
        let (first, second, own, next) = (slots(), slots(), slots(), AtomicUsize::new(0x100));
        let run = |full| with_own_tiles(&[(&first, &second, &own)], || title(&first, &second, full, &next));
        assert_eq!(run(true), 0);
        assert_eq!(run(false), 3);
        assert!(first.iter().zip(&second).all(|(a, b)| a.load(Ordering::Relaxed) != b.load(Ordering::Relaxed)));
    }

    #[test]
    fn the_slots_are_four_sets_apart() {
        let mut sets = SLOTS.map(|(a, b)| [a, b]).concat();
        sets.sort_unstable();
        assert!(sets.iter().all(|at| at % 8 == 0));
        assert!(sets.windows(2).all(|w| w[1] - w[0] >= KINDS * 8));
    }
}
