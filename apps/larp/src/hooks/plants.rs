//! Which level (0 the coarsest, 3 the finest, 4 none) the title asks for the
//! textures of a kind of tree or plant in.
//!
//! These do not go through the title's distance bands (`super::stream_speed`)
//! but through a step of their own, title+0xC70280: once a frame each kind
//! gets the level the frame before was seen to need, and the coarsest at once
//! when no plant of the kind was seen in it, or none at all when none stands
//! in the world. There is no room at the edges and no memory of what was
//! there. A 85 s flight over the city changed the levels of 800 kinds 12,500
//! times, 8,900 of them back to the level of less than 3 s before: every one
//! a texture read again and seen to go soft and sharp.
//!
//! Here a kind keeps the finest level it was asked in for [`HOLD`] after it
//! was last asked for, then goes to the finest asked for since. Finer levels
//! are taken at once, as the title does, and none is asked for that the title
//! did not ask for itself. While the card is past its memory budget the time
//! is short or nothing. `LARP_PLANT_HOLD`: seconds, `0` for the title's own.

use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use larp_hle::cardmem;

/// Offsets in the title's image, all of one exact build.
mod at {
    /// The step's last call, which puts the levels it chose in place, and that function.
    pub(super) const CALL: usize = 0xC7_03ED;
    pub(super) const CALL_CODE: [u8; 5] = [0xE8, 0x4E, 0xC3, 0x1C, 0x04];
    pub(super) const COMMIT: usize = 0x4E3_C740;
    /// The texture sets of the kinds: how many (u32) and where (pointer).
    pub(super) const COUNT: usize = 0x767_65E4;
    pub(super) const SETS: usize = 0x767_65E8;
    /// In a set: its first texture's name, the level asked for, who uses it.
    pub(super) const SET: usize = 0x38;
    pub(super) const LEVEL: usize = 0x28;
    pub(super) const USERS: usize = 0x30;
}

/// How long a level stays after it was last asked for, in ms.
const HOLD: u64 = 20_000;
/// The same while the card is near its budget.
const SHORT: u64 = 3_000;
/// More sets than the title can have: something else is there.
const MOST: usize = 16_384;
const NONE: u8 = 4;

static BASE: AtomicUsize = AtomicUsize::new(0);
static HELD: OnceLock<u64> = OnceLock::new();
static STATE: Mutex<State> = Mutex::new(State::new());

/// 0 for no texture, 1 to 4 from the coarsest level to the finest.
fn rank(level: u8) -> u8 {
    if level >= NONE { 0 } else { level + 1 }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Kept {
    name: u64,
    /// The [`rank`] kept, when it was last asked for, and the finest asked for since.
    rank: u8,
    asked: u64,
    below: u8,
    /// The rank the title asked for last.
    title: u8,
}

impl Kept {
    /// The rank for the title's `wanted` at `now`.
    fn step(&mut self, name: u64, wanted: u8, now: u64, hold: u64) -> u8 {
        if self.name != name {
            *self = Kept { name, rank: wanted, asked: now, below: 0, title: wanted };
        } else if wanted >= self.rank {
            (self.rank, self.asked, self.below) = (wanted, now, 0);
        } else {
            self.below = self.below.max(wanted);
            if now.saturating_sub(self.asked) >= hold {
                (self.rank, self.asked, self.below) = (self.below, now, 0);
            }
        }
        self.title = wanted;
        self.rank
    }
}

struct State {
    start: Option<Instant>,
    kinds: Vec<Kept>,
    said: u64,
    frames: u32,
    /// Changes the title asked for and those made.
    title: u32,
    made: u32,
}

impl State {
    const fn new() -> State {
        State { start: None, kinds: Vec::new(), said: 0, frames: 0, title: 0, made: 0 }
    }
}

/// The time to hold a level for with the card's memory as it is.
fn time(hold: u64, pressure: u32, past_target: bool) -> u64 {
    match pressure {
        3.. => 0,
        2 => hold.min(SHORT),
        _ if past_target => hold.min(SHORT),
        _ => hold,
    }
}

/// `LARP_PLANT_HOLD` in ms.
fn parse(value: Option<&str>) -> u64 {
    match value.map(str::trim) {
        None | Some("" | "on" | "true") => HOLD,
        Some("off" | "false" | "title") => 0,
        Some(v) => v.parse::<f64>().ok().filter(|v| v.is_finite()).map_or(HOLD, |v| (v.clamp(0.0, 120.0) * 1000.0) as u64),
    }
}

/// In place of the step's call of the function that puts the levels in place.
extern "system" fn commit() {
    let base = BASE.load(Relaxed);
    if let Ok(mut state) = STATE.try_lock() {
        // SAFETY: the title's globals in its mapped image, aligned; the thread
        // that calls this has just written the levels and reads them next.
        let (count, sets) = unsafe {
            (
                ((base + at::COUNT) as *const u32).read_volatile() as usize,
                ((base + at::SETS) as *const usize).read_volatile(),
            )
        };
        if sets != 0 && count <= MOST {
            levels(&mut state, sets, count);
        }
    }
    // SAFETY: the function called here before, without arguments.
    let own: extern "system" fn() = unsafe { std::mem::transmute(base + at::COMMIT) };
    own();
}

fn levels(state: &mut State, sets: usize, count: usize) {
    let now = state.start.get_or_insert_with(Instant::now).elapsed().as_millis() as u64;
    let hold = time(HELD.get().copied().unwrap_or(0), cardmem::pressure_level(), cardmem::past_target());
    state.kinds.resize(count, Kept::default());
    let (mut title, mut made) = (0, 0);
    let mut held = 0;
    for (i, kind) in state.kinds.iter_mut().enumerate() {
        let set = sets + i * at::SET;
        // SAFETY: `count` sets of this size lie at `sets`, the title's own
        // loop after this one goes over the same.
        let (name, wanted, users) = unsafe {
            (
                (set as *const u64).read_volatile(),
                ((set + at::LEVEL) as *const u8).read_volatile(),
                ((set + at::USERS) as *const u32).read_volatile(),
            )
        };
        // A set nobody uses any more is the title's to let go.
        if users == 0 {
            *kind = Kept::default();
            continue;
        }
        let was = *kind;
        let rank = kind.step(name, rank(wanted), now, hold);
        if was.name == name {
            title += u32::from(was.title != kind.title);
            made += u32::from(was.rank != rank);
        }
        if rank != self::rank(wanted) {
            held += 1;
            // SAFETY: as above.
            unsafe { ((set + at::LEVEL) as *mut u8).write_volatile(rank - 1) };
        }
    }
    state.title += title;
    state.made += made;
    state.frames += 1;
    if now - state.said >= 30_000 {
        if state.title != 0 {
            let mut by = [0u32; 5];
            for k in &state.kinds {
                by[usize::from(k.rank.min(4))] += 1;
            }
            tracing::info!(
                "plants: the last {} frames: the game wanted to change the texture level of a kind {} times, {} were made; \
                 {held} of {count} kept finer than it asks now (for {} s); without textures {}, by level 0-3: {:?} \
                 (LARP_PLANT_HOLD=0: the game's own)",
                state.frames,
                state.title,
                state.made,
                hold / 1000,
                by[0],
                &by[1..]
            );
        }
        (state.said, state.frames, state.title, state.made) = (now, 0, 0, 0);
    }
}

/// Puts the hold in place in the image at `base`, if it is the build it is
/// known in. Call before the title runs.
pub(crate) fn install(hash: &str, base: usize) {
    let var = |name: &str| std::env::var(name).ok();
    let hold = parse(var("LARP_PLANT_HOLD").as_deref());
    if hold == 0 || var("LARP_DRIVING_DETAIL").is_some_and(|v| matches!(v.trim(), "0" | "off" | "false" | "no")) {
        tracing::info!("plants: texture levels are the game's own (LARP_PLANT_HOLD, LARP_DRIVING_DETAIL)");
        return;
    }
    if hash != super::RETAIL_BUILD {
        tracing::warn!("plants: not known in this build, the game's own texture levels are kept");
        return;
    }
    let _ = HELD.set(hold);
    BASE.store(base, Relaxed);
    // SAFETY: the exact image, mapped at `base`, no title thread yet; the
    // call's five bytes are compared before they are changed.
    match unsafe { larp_loader::call_site(base + at::CALL, &at::CALL_CODE, commit as *const () as usize) } {
        Ok(()) => tracing::info!("plants: fine textures of trees and plants stay for {} s (LARP_PLANT_HOLD=0: the game's own)", hold / 1000),
        Err(e) => tracing::warn!("plants: texture levels stay the game's own: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_level_stays_until_it_was_not_asked_for_long_enough() {
        let mut k = Kept::default();
        assert_eq!(k.step(7, 1, 0, 1000), 1);
        // Finer at once.
        assert_eq!(k.step(7, 3, 10, 1000), 3);
        // Out of view for some frames, and nearly again.
        assert_eq!(k.step(7, 1, 20, 1000), 3);
        assert_eq!(k.step(7, 2, 500, 1000), 3);
        assert_eq!(k.step(7, 0, 1009, 1000), 3);
        // Then to the finest asked for since, not to the last.
        assert_eq!(k.step(7, 0, 1010, 1000), 2);
        assert_eq!(k.step(7, 0, 2009, 1000), 2);
        assert_eq!(k.step(7, 0, 2010, 1000), 0);
        // Asked for again within the time: the time starts again.
        k.step(7, 4, 3000, 1000);
        k.step(7, 1, 3900, 1000);
        k.step(7, 4, 3950, 1000);
        assert_eq!(k.step(7, 1, 4900, 1000), 4);
    }

    #[test]
    fn another_kind_in_the_place_and_no_time_are_the_titles() {
        let mut k = Kept::default();
        k.step(7, 4, 0, 1000);
        assert_eq!(k.step(8, 1, 1, 1000), 1);
        k.step(8, 4, 2, 0);
        assert_eq!(k.step(8, 0, 3, 0), 0);
    }

    #[test]
    fn memory_shortens_the_time_and_the_setting_is_seconds() {
        assert_eq!([time(HOLD, 0, false), time(HOLD, 1, false), time(HOLD, 0, true), time(HOLD, 2, false), time(HOLD, 3, false)], [HOLD, HOLD, SHORT, SHORT, 0]);
        assert_eq!(time(1000, 2, false), 1000);
        for (text, ms) in [(None, HOLD), (Some("0"), 0), (Some("off"), 0), (Some("5"), 5000), (Some("999"), 120_000), (Some("x"), HOLD)] {
            assert_eq!(parse(text), ms, "{text:?}");
        }
        assert_eq!([rank(4), rank(0), rank(3), rank(200)], [0, 1, 4, 0]);
    }

    #[test]
    fn the_levels_in_the_titles_sets_are_held() {
        let mut sets = [[0u64; at::SET / 8]; 3];
        for (i, s) in sets.iter_mut().enumerate() {
            s[0] = 100 + i as u64;
            s[at::USERS / 8] = u64::from(i != 2);
            s[at::LEVEL / 8] = 3;
        }
        let level = |s: &[u64; at::SET / 8]| s[at::LEVEL / 8] as u8;
        let _ = HELD.set(HOLD);
        let mut state = State::new();
        levels(&mut state, sets.as_mut_ptr() as usize, 3);
        // The byte beside the level is the title's.
        for s in &mut sets {
            s[at::LEVEL / 8] = 0x0204;
        }
        levels(&mut state, sets.as_mut_ptr() as usize, 3);
        assert_eq!(sets.each_ref().map(level), [3, 3, 4]);
        assert_eq!(sets[0][at::LEVEL / 8], 0x0203);
        assert_eq!((state.title, state.made), (2, 0));
    }
}
