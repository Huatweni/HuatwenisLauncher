//! New texture detail faded in (`LARP_MIP_FADE`, on by default; `0` = off).
//!
//! When a texture on the screen gets sharper levels, its views went from the
//! old finest level to the new one within one frame: seen as a texture that
//! snaps sharp while the player drives up to it. Here a handle's new texture
//! is first shown at the level that was visible before, and its views move to
//! the new finest level over a third to half of a second.
//!
//! **What moves.** Only the views' first level and minimum level clamp
//! (`crate::texevents` `find_entry`): the visible level is a number of
//! [`STEPS`]ths of a level above the texture's first one. Its whole part goes
//! into the view's most detailed level, its fraction into the clamp. (The clamp
//! alone would do for a sampled texture, but a texel fetch or a gather of a
//! level finer than the clamp reads zeros: measured on an RTX 3080 and on
//! Microsoft's software device. With the whole part in the view's first level
//! they read what they read of the coarser texture before.) The texture, its
//! copies and every other word of the view stay, so a list that reads a slot
//! while it is written reads the same texture before or after the step.
//!
//! **What was visible before** is known by content (the mip file and the
//! texture's index in it), not by handle: a level set the title loads whole
//! comes under a handle of its own while the old one is still shown. A texture
//! whose content no handle showed within [`GONE_MS`] was not on the screen and
//! is shown sharp at once, as is everything before the world is entered, a
//! texture under [`LEAST_TEXELS`], and what comes past [`MOST`] fades running,
//! [`MOST_WAITING`] with those not asked for yet or [`MOST_NEW`] new in a frame (a cut or a teleport brings hundreds).
//! A softer level set is shown at once.
//!
//! **Detail is faded in once, not each time it comes back.** The title lets a
//! texture's finest levels go when it leaves the view and asks for them again
//! when the camera turns back, hundreds of times a second in a city, and often
//! has two handles of one content for some frames. A fade from the level of the
//! last exchange blurred a texture that had been sharp a moment before: seen by
//! the owner as textures flicking between pixelated and normal (2.1.9-test1).
//! So a fade begins at the finest level any handle shows of the content, or
//! showed within [`RECENT_MS`], and there is none if the new texture is no
//! finer than that ([`Seen::finest`]).
//!
//! **The clock** starts at the first view that asks for a level the fade keeps
//! out, once the new texture's copies run before every list that can read a
//! slot, which is when the slots are let off the old texture
//! (`crate::texevents::hold`). The title shows a level set under a handle of
//! its own at the old finest level first, and at the new one only when the old
//! range is given back, frames later (`tex_mip_release_levels_q`): a clock
//! from the exchange on had run a part of the fade, or all of it, by then. A
//! frame writes at most [`SLOTS`] slots; what is left over catches up in the
//! next.
//!
//! Lock order: the handles' lock, then this module's, then the registry's.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

/// Steps of a level.
pub(crate) const STEPS: u32 = 8;
/// A fade by one level, each level more, and the longest, in ms.
const FADE_MS: u64 = 300;
const LEVEL_MS: u64 = 50;
const LONGEST_MS: u64 = 450;
/// How long after its last handle's release a content counts as still shown.
const GONE_MS: u64 = 250;
/// How long after it was last shown a level is not faded in again.
const RECENT_MS: u64 = 30_000;
/// Within how long a level let go and shown again counts as back and forth.
const FLICK_MS: u64 = 2_000;
/// A new texture no view asked the new levels of after this is shown as it is.
const WAIT_MS: u64 = 2_000;
/// The longer side, in texels, of the smallest finest level worth a fade.
const LEAST_TEXELS: u32 = 128;
/// Fades running at once, with those waiting for their first view, new in one
/// frame, and slots written in one frame.
/// (With 384, 1,024, 64 and 256 a flight at 200 km/h showed 3 to 4 in 100 of its
/// new textures sharp at once, most of them for the 64 of one frame.)
const MOST: usize = 640;
const MOST_WAITING: usize = 1_536;
const MOST_NEW: usize = 192;
const SLOTS: usize = 384;
/// Contents known before the first look for ones long gone.
const SEEN_LOOK: usize = 8_192;

/// What a texture is known by over its handles.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Key {
    /// A mip file's path hash and the texture's index in it.
    Content(u32, u32),
    /// A handle with no such name.
    Handle(u64),
}

/// A fade as an entry of the registry carries it: which one, and how many
/// [`STEPS`]ths of a level above its finest the entry is shown at.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Shown {
    pub(crate) id: u64,
    pub(crate) above: u32,
}

/// A [`Shown`] in its entry, with whether a view asked for a level it keeps out.
#[derive(Debug, Default)]
pub(crate) struct Held {
    pub(crate) id: u64,
    pub(crate) above: u32,
    pub(crate) asked: AtomicBool,
}

impl From<Shown> for Held {
    fn from(s: Shown) -> Held {
        Held { id: s.id, above: s.above, asked: AtomicBool::new(false) }
    }
}

/// What the registry has for a handle's fade.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum State {
    /// The handle's entry is still the texture before it, lists sent before
    /// its copies may still run, or no view asked for its new levels yet.
    Waiting,
    Ready,
    Gone,
}

/// The registry's entries, as [`Fades::step`] uses them.
pub(crate) trait Entries {
    fn state(&self, handle: u64, id: u64) -> State;
    /// Shows the handle's entry `above` steps over its finest level: the
    /// title slots to be written for it.
    fn set(&mut self, handle: u64, above: u32) -> usize;
}

#[derive(Clone, Copy, Debug)]
struct Fade {
    id: u64,
    first: u32,
    /// Where it began and where it is, in steps above `first`.
    from: u32,
    at: u32,
    opened: u64,
    since: Option<u64>,
}

fn length(from: u32) -> u64 {
    (FADE_MS + LEVEL_MS * u64::from(from.div_ceil(STEPS).saturating_sub(1))).min(LONGEST_MS)
}

/// The steps left of `from` after `ms`: `from` at 0, none from [`length`] on,
/// never more than before.
fn left(from: u32, ms: u64) -> u32 {
    let all = length(from);
    (u64::from(from) * all.saturating_sub(ms)).div_ceil(all) as u32
}

/// What is and was shown of a content, in steps above its level 0.
#[derive(Default)]
struct Seen {
    /// The handles showing it, with the first level each has.
    live: Vec<(u64, u32)>,
    /// What was shown until when: each entry finer and older than the next.
    past: Vec<(u32, u64)>,
    /// The first level of the last exchange.
    last: u32,
    /// Since when no handle shows it.
    gone: Option<u64>,
}

impl Seen {
    /// `at` was shown until `now`.
    fn was(&mut self, at: u32, now: u64) {
        self.past.retain(|&(s, t)| s < at && now.saturating_sub(t) <= RECENT_MS);
        self.past.push((at, now));
    }

    /// The finest shown within [`RECENT_MS`], and how long ago that was.
    fn finest(&self, now: u64, running: &HashMap<u64, Fade>) -> Option<(u32, u64)> {
        let live = self.live.iter().map(|&(handle, first)| (shown_at(running, handle, first), 0));
        let past = self.past.iter().map(|&(at, t)| (at, now.saturating_sub(t))).filter(|p| p.1 <= RECENT_MS);
        live.chain(past).min()
    }
}

/// Where the texture of `handle` from level `first` on is shown.
fn shown_at(running: &HashMap<u64, Fade>, handle: u64, first: u32) -> u32 {
    first * STEPS + running.get(&handle).filter(|f| f.first == first).map_or(0, |f| f.at)
}

#[derive(Default)]
struct Fades {
    seen: HashMap<Key, Seen>,
    /// The content each handle shows.
    keys: HashMap<u64, Key>,
    look_at: usize,
    running: HashMap<u64, Fade>,
    last_id: u64,
    /// The frame of the last fade begun and how many began in it.
    begun: (u64, usize),
}

/// A handle's texture from title level `first` on is about to be shown.
#[derive(Clone, Copy)]
struct Change {
    key: Key,
    handle: u64,
    first: u32,
    /// The longer side of level `first`.
    texels: u32,
}

impl Fades {
    /// The fade the new texture begins with; none: shown sharp at once.
    fn begin(&mut self, c: Change, now: u64, frame: u64, live: bool) -> Option<Shown> {
        let to = c.first * STEPS;
        // What the handle showed until now is past; of another content, gone.
        self.end(c.handle, now, Some(c.key));
        self.running.remove(&c.handle);
        let seen = self.seen.entry(c.key).or_default();
        let before = seen
            .finest(now, &self.running)
            .filter(|_| seen.gone.is_none_or(|t| now.saturating_sub(t) <= GONE_MS));
        // (By the last exchange alone it would be new detail.)
        let sharper = seen.last > c.first;
        seen.last = c.first;
        seen.gone = None;
        seen.live.push((c.handle, c.first));
        self.keys.insert(c.handle, c.key);
        self.forget_gone(now);
        let Some((before, ago)) = before else {
            count(UNSEEN);
            return None;
        };
        if before <= to {
            if sharper {
                count(match ago {
                    0 => STILL_SHOWN,
                    ..=FLICK_MS => BACK_AND_FORTH,
                    _ => SHOWN_BEFORE,
                });
            }
            return None;
        }
        if !live || c.texels < LEAST_TEXELS {
            count(SMALL);
            return None;
        }
        if self.begun.0 != frame {
            self.begun = (frame, 0);
        }
        if self.running.len() >= MOST_WAITING || self.begun.1 >= MOST_NEW {
            count(CROWDED);
            return None;
        }
        self.begun.1 += 1;
        self.last_id += 1;
        let from = before - to;
        self.running.insert(c.handle, Fade { id: self.last_id, first: c.first, from, at: from, opened: now, since: None });
        count(BEGUN);
        Some(Shown { id: self.last_id, above: from })
    }

    fn forget_gone(&mut self, now: u64) {
        if self.seen.len() < self.look_at.max(SEEN_LOOK) {
            return;
        }
        self.seen.retain(|_, s| s.gone.is_none_or(|t| now.saturating_sub(t) <= RECENT_MS));
        self.look_at = self.seen.len() * 2;
    }

    /// What `handle` showed until `now` is past. A content no handle shows is
    /// gone, but for `next`, which the handle is about to show again.
    fn end(&mut self, handle: u64, now: u64, next: Option<Key>) {
        let Some(key) = self.keys.remove(&handle) else { return };
        let Some(seen) = self.seen.get_mut(&key) else { return };
        if let Some(i) = seen.live.iter().position(|l| l.0 == handle) {
            let (_, first) = seen.live.swap_remove(i);
            seen.was(shown_at(&self.running, handle, first), now);
        }
        if seen.live.is_empty() && next != Some(key) {
            match key {
                Key::Content(..) => seen.gone = Some(now),
                // (No other handle is ever of its key.)
                Key::Handle(_) => drop(self.seen.remove(&key)),
            }
        }
    }

    /// `handle` shows nothing from now on.
    fn released(&mut self, handle: u64, now: u64) {
        self.end(handle, now, None);
        self.running.remove(&handle);
    }

    fn of(&self, handle: u64) -> Shown {
        self.running.get(&handle).map_or(Shown::default(), |f| Shown { id: f.id, above: f.at })
    }

    /// Moves every fade to where it is at `now`, those furthest behind first,
    /// until the entries say `slots` slots are to be written.
    fn step(&mut self, now: u64, slots: usize, entries: &mut impl Entries) {
        let mut behind: Vec<(u32, u64, u32, usize)> = Vec::new();
        let mut clocked = self.running.values().filter(|f| f.since.is_some()).count();
        self.running.retain(|&handle, f| match entries.state(handle, f.id) {
            State::Gone => false,
            State::Waiting if now.saturating_sub(f.opened) > WAIT_MS => {
                // Never leave a texture soft for a fade that does not come.
                behind.push((f.at, handle, 0, GIVEN_UP));
                true
            }
            State::Waiting => true,
            State::Ready if f.since.is_none() && clocked >= MOST => {
                behind.push((f.at, handle, 0, CROWDED));
                true
            }
            State::Ready => {
                clocked += usize::from(f.since.is_none());
                let to = left(f.from, now.saturating_sub(*f.since.get_or_insert(now)));
                if to < f.at {
                    behind.push((f.at - to, handle, to, STEPPED));
                }
                true
            }
        });
        MOST_RUNNING.fetch_max(clocked as u64, Relaxed);
        behind.sort_unstable_by(|a, b| b.cmp(a));
        let mut written = 0;
        for (_, handle, to, why) in behind {
            if written >= slots {
                break;
            }
            written += entries.set(handle, to).max(1);
            count(why);
            if to == 0 {
                self.running.remove(&handle);
                if why == STEPPED {
                    count(DONE);
                }
            } else if let Some(f) = self.running.get_mut(&handle) {
                f.at = to;
            }
        }
        SLOTS_WRITTEN.fetch_add(written as u64, Relaxed);
    }
}

static FADES: Mutex<Option<Fades>> = Mutex::new(None);
/// Whether a fade runs: with none a drain takes no lock here.
static RUNNING: AtomicBool = AtomicBool::new(false);
static STEPPED_FRAME: AtomicU64 = AtomicU64::new(u64::MAX);

fn with_fades<R>(f: impl FnOnce(&mut Fades) -> R) -> R {
    let mut g = FADES.lock().unwrap_or_else(|e| e.into_inner());
    let fades = g.get_or_insert_with(Fades::default);
    let out = f(fades);
    RUNNING.store(!fades.running.is_empty(), Relaxed);
    out
}

fn parse_on(value: Option<&str>) -> bool {
    !value.is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "false" | "off" | "no"))
}

pub(super) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = parse_on(std::env::var("LARP_MIP_FADE").ok().as_deref());
        tracing::info!(on, "textures: new detail fades in over {FADE_MS}-{LONGEST_MS} ms (LARP_MIP_FADE, default on)");
        on
    })
}

/// `handle`'s texture of `key`'s content, levels from `first` on, is about to
/// be shown (`size`: the full texture's width and height): the fade its entry
/// starts with.
pub(super) fn begin(key: Key, handle: u64, first: u32, size: (u32, u32)) -> Shown {
    if !on() {
        return Shown::default();
    }
    let texels = size.0.max(size.1).checked_shr(first).unwrap_or(0);
    let change = Change { key, handle, first, texels };
    let live = crate::host::world_entered();
    with_fades(|f| f.begin(change, crate::host::now_ms(), crate::frame::current(), live)).unwrap_or_default()
}

/// The fade `handle` is in (its texture moved to another place in the card's
/// memory keeps it).
pub(super) fn of(handle: u64) -> Shown {
    if !RUNNING.load(Relaxed) {
        return Shown::default();
    }
    with_fades(|f| f.of(handle))
}

pub(super) fn released(handle: u64) {
    if on() {
        with_fades(|f| f.released(handle, crate::host::now_ms()));
    }
}

/// At a submission, once a frame: the title slots to make again.
pub(crate) fn step() -> Vec<u64> {
    if !RUNNING.load(Relaxed) {
        return Vec::new();
    }
    let frame = crate::frame::current();
    if STEPPED_FRAME.swap(frame, Relaxed) == frame {
        return Vec::new();
    }
    let now = crate::host::now_ms();
    with_fades(|f| crate::texevents::fade_entries(|entries| f.step(now, SLOTS, entries)))
}

const BEGUN: usize = 0;
const DONE: usize = 1;
const UNSEEN: usize = 2;
const SMALL: usize = 3;
const CROWDED: usize = 4;
const GIVEN_UP: usize = 5;
const STEPPED: usize = 6;
/// Detail not faded in again: another handle shows it, it was let go within
/// [`FLICK_MS`], within [`RECENT_MS`].
const STILL_SHOWN: usize = 7;
const BACK_AND_FORTH: usize = 8;
const SHOWN_BEFORE: usize = 9;
const COUNTED: usize = 10;
static COUNTS: [AtomicU64; COUNTED] = [const { AtomicU64::new(0) }; COUNTED];
static SLOTS_WRITTEN: AtomicU64 = AtomicU64::new(0);
static MOST_RUNNING: AtomicU64 = AtomicU64::new(0);

fn count(i: usize) {
    COUNTS[i].fetch_add(1, Relaxed);
}

/// The figures since the last call, for the pop-in trace.
pub(super) fn line() -> String {
    if !on() {
        return "fades off".into();
    }
    let c: [u64; COUNTED] = std::array::from_fn(|i| COUNTS[i].swap(0, Relaxed));
    format!(
        "fades begun {}, finished {}, most at once {}, steps {} ({} slots written); shown at once: not on screen before {}, \
         small or before the world {}, too many {}, given up {}; not faded in again: still shown by another handle {}, \
         shown within {} s {}, within {} s {}",
        c[BEGUN],
        c[DONE],
        MOST_RUNNING.swap(0, Relaxed),
        c[STEPPED],
        SLOTS_WRITTEN.swap(0, Relaxed),
        c[UNSEEN],
        c[SMALL],
        c[CROWDED],
        c[GIVEN_UP],
        c[STILL_SHOWN],
        FLICK_MS / 1000,
        c[BACK_AND_FORTH],
        RECENT_MS / 1000,
        c[SHOWN_BEFORE],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const K: Key = Key::Content(7, 3);

    /// Handle: (the entry's fade, whether its lists are past the copy).
    #[derive(Default)]
    struct Shows {
        at: HashMap<u64, (Shown, bool)>,
        slots: usize,
        writes: Vec<(u64, u32)>,
    }

    impl Entries for Shows {
        fn state(&self, handle: u64, id: u64) -> State {
            match self.at.get(&handle) {
                None => State::Gone,
                Some((s, ready)) if s.id == id && *ready => State::Ready,
                Some(_) => State::Waiting,
            }
        }
        fn set(&mut self, handle: u64, above: u32) -> usize {
            self.at.get_mut(&handle).unwrap().0.above = above;
            self.writes.push((handle, above));
            self.slots
        }
    }

    fn change(handle: u64, first: u32) -> Change {
        Change { key: K, handle, first, texels: 512 }
    }

    #[test]
    fn the_switch_is_on_unless_turned_off() {
        assert!(parse_on(None) && parse_on(Some("1")) && parse_on(Some("")));
        assert!(!parse_on(Some("0")) && !parse_on(Some(" OFF ")));
    }

    #[test]
    fn a_fade_only_ever_sharpens_and_ends() {
        for from in 1..=STEPS * 12 {
            assert_eq!(left(from, 0), from);
            let mut last = from;
            for ms in 0..=LONGEST_MS {
                let now = left(from, ms);
                assert!(now <= last && last - now <= from.div_ceil(STEPS), "{from} at {ms}: {last} -> {now}");
                last = now;
            }
            assert_eq!(left(from, length(from)), 0);
            assert!((FADE_MS..=LONGEST_MS).contains(&length(from)));
        }
    }

    #[test]
    fn a_growth_in_place_starts_at_the_level_shown_and_steps_to_the_new_one() {
        let mut f = Fades::default();
        assert_eq!(f.begin(change(1, 3), 0, 1, true), None, "first seen: sharp at once");
        let s = f.begin(change(1, 2), 1_000, 2, true).unwrap();
        assert_eq!(s.above, STEPS);
        let mut e = Shows { slots: 2, ..Default::default() };
        // Not the entry yet, then lists before its copy still run: untouched.
        e.at.insert(1, (Shown::default(), true));
        f.step(1_050, SLOTS, &mut e);
        e.at.insert(1, (s, false));
        f.step(1_100, SLOTS, &mut e);
        assert!(e.writes.is_empty());
        // The clock starts when it is ready.
        e.at.get_mut(&1).unwrap().1 = true;
        f.step(1_150, SLOTS, &mut e);
        assert!(e.writes.is_empty());
        for ms in (1_150..=1_600).step_by(16) {
            f.step(ms, SLOTS, &mut e);
        }
        let seen: Vec<u32> = e.writes.iter().map(|w| w.1).collect();
        assert_eq!(seen, (0..STEPS).rev().collect::<Vec<_>>(), "every step once, down to sharp");
        assert!(f.running.is_empty());
        assert_eq!(f.of(1), Shown::default());
    }

    #[test]
    fn a_level_set_loaded_under_a_new_handle_goes_on_from_the_old_ones() {
        let mut f = Fades::default();
        f.begin(change(1, 4), 0, 1, true);
        assert_eq!(f.begin(change(2, 2), 10, 2, true).unwrap().above, 2 * STEPS);
        f.released(1, 20);
        assert!(f.seen[&K].gone.is_none(), "the old handle's release says nothing of the new one");
        // Half way, a still sharper one begins where the picture is.
        let mut e = Shows { slots: 1, ..Default::default() };
        e.at.insert(2, (f.of(2), true));
        f.step(100, SLOTS, &mut e);
        f.step(100 + length(2 * STEPS) / 2, SLOTS, &mut e);
        let at = f.of(2).above;
        assert!(at > 0 && at < 2 * STEPS);
        assert_eq!(f.begin(change(3, 1), 400, 3, true).unwrap().above, STEPS + at);
    }

    #[test]
    fn softer_unseen_small_and_early_changes_do_not_fade() {
        let mut f = Fades::default();
        f.begin(change(1, 1), 0, 1, true);
        assert_eq!(f.begin(change(1, 3), 1, 1, true), None, "softer");
        assert_eq!(f.begin(change(1, 3), 2, 1, true), None, "the same");
        assert_eq!(f.begin(change(1, 2), 3, 1, true), None, "sharp a moment ago: not blurred again");
        f.released(1, 100);
        assert_eq!(f.begin(change(2, 0), 101 + GONE_MS, 1, true), None, "gone from the screen");
        f.released(2, 1_000);
        assert!(f.running.is_empty());
        f.begin(change(3, 3), 5_000, 1, true);
        assert_eq!(f.begin(change(3, 2), 5_001, 1, false), None, "before the world");
        assert_eq!(f.begin(Change { texels: LEAST_TEXELS - 1, ..change(3, 1) }, 5_002, 1, true), None);
        assert!(f.running.is_empty());
    }

    #[test]
    fn detail_shown_lately_or_by_another_handle_is_not_faded_in_again() {
        // The camera turns away and back: levels go and come, by new handles.
        let mut f = Fades::default();
        f.begin(change(1, 1), 0, 1, true);
        let mut now = 0;
        for turn in 1..200u64 {
            now += 700;
            assert_eq!(f.begin(change(2 * turn, 4), now, turn, true), None, "softer");
            f.released(2 * turn - 1, now + 50);
            now += 700;
            assert_eq!(f.begin(change(2 * turn + 1, 1), now, turn, true), None, "sharp before");
            f.released(2 * turn, now + 50);
        }
        // Finer than ever: from the finest seen lately, not from the last one.
        f.begin(change(1_000, 4), now + 100, 1, true);
        f.released(399, now + 150);
        assert_eq!(f.begin(change(1_001, 0), now + 200, 1, true).unwrap().above, STEPS);
        // Two handles at once: the softer, later one says nothing of the first.
        let mut f = Fades::default();
        f.begin(change(1, 1), 0, 1, true);
        f.begin(change(2, 3), RECENT_MS, 1, true);
        assert_eq!(f.begin(change(3, 1), 2 * RECENT_MS, 1, true), None);
        // Long soft: new detail again.
        f.begin(change(1, 3), 2 * RECENT_MS, 1, true);
        f.begin(change(3, 3), 2 * RECENT_MS, 1, true);
        assert_eq!(f.begin(change(2, 1), 3 * RECENT_MS + 1, 1, true).unwrap().above, 2 * STEPS);
    }

    #[test]
    fn a_fade_cut_short_goes_on_where_it_was() {
        let mut f = Fades::default();
        f.begin(change(1, 3), 0, 1, true);
        let s = f.begin(change(1, 1), 10, 1, true).unwrap();
        let mut e = Shows { slots: 1, ..Default::default() };
        e.at.insert(1, (s, true));
        f.step(100, SLOTS, &mut e);
        f.step(100 + length(2 * STEPS) / 2, SLOTS, &mut e);
        let at = f.of(1).above;
        assert!(at > 0 && at < 2 * STEPS);
        // Softer in between, by another handle; then the fine one again.
        f.begin(change(2, 3), 400, 1, true);
        f.released(1, 410);
        assert_eq!(f.begin(change(3, 1), 420, 1, true).unwrap().above, at);
    }

    #[test]
    fn a_handle_of_another_content_leaves_the_old_one() {
        let mut f = Fades::default();
        f.begin(change(1, 0), 0, 1, true);
        f.begin(Change { key: Key::Content(8, 0), ..change(1, 2) }, 10, 1, true);
        assert!(f.seen[&K].live.is_empty() && f.seen[&K].gone == Some(10));
        f.released(1, 20);
        assert!(f.keys.is_empty() && f.seen.values().all(|s| s.gone.is_some()));
    }

    #[test]
    fn the_fades_at_once_begun_a_frame_and_slots_a_frame_are_bounded() {
        let mut f = Fades::default();
        let mut e = Shows { slots: 3, ..Default::default() };
        let many = 2 * MOST as u64;
        let burst = MOST_NEW + 36;
        let c = |h: u64, first| Change { key: Key::Content(h as u32, 0), ..change(h, first) };
        for h in 1..=many {
            f.begin(c(h, 2), 0, 0, true);
        }
        for h in 1..=many {
            // (All in one frame first, then a few a frame.)
            let frame = if h <= burst as u64 { 1 } else { h };
            if let Some(s) = f.begin(c(h, 1), 0, frame, true) {
                e.at.insert(h, (s, true));
            }
            if h == burst as u64 {
                assert_eq!(f.running.len(), MOST_NEW);
            }
        }
        assert_eq!(f.running.len(), many as usize - (burst - MOST_NEW));
        // Those over the most are sharp at once, as the slots allow.
        f.step(0, SLOTS, &mut e);
        assert_eq!(f.running.values().filter(|f| f.since.is_some()).count(), MOST);
        assert!(e.writes.iter().all(|w| w.1 == 0) && !e.writes.is_empty());
        let mut frames = 0;
        let mut now = FADE_MS;
        while !f.running.is_empty() {
            e.writes.clear();
            f.step(now, SLOTS, &mut e);
            assert!(e.writes.len() * e.slots < SLOTS + e.slots);
            now += 16;
            frames += 1;
            assert!(frames < 100);
        }
        assert!(e.at.values().all(|(s, _)| s.above == 0), "none is left soft");
    }

    #[test]
    fn those_waiting_for_a_view_are_bounded_and_take_no_place_of_the_running() {
        let mut f = Fades::default();
        let mut e = Shows { slots: 1, ..Default::default() };
        let c = |h: u64, first| Change { key: Key::Content(h as u32, 0), ..change(h, first) };
        for h in 1..=2 * MOST_WAITING as u64 {
            f.begin(c(h, 2), 0, 0, true);
            if let Some(s) = f.begin(c(h, 1), 0, h, true) {
                e.at.insert(h, (s, false));
            }
        }
        assert_eq!(f.running.len(), MOST_WAITING);
        f.step(1, SLOTS, &mut e);
        // The last one is asked for: it fades in full, whoever waits.
        let last = MOST_WAITING as u64;
        e.at.get_mut(&last).unwrap().1 = true;
        f.step(1_900, SLOTS, &mut e);
        assert_eq!((f.of(last).above, e.writes.len()), (STEPS, 0));
        // None of the others is left soft, a few a frame at the most.
        for now in (WAIT_MS + 1..WAIT_MS + 400).step_by(16) {
            e.writes.clear();
            f.step(now, SLOTS, &mut e);
            assert!(e.writes.len() <= SLOTS);
        }
        assert!(f.running.is_empty() && e.at.values().all(|(s, _)| s.above == 0));
    }

    #[test]
    fn a_texture_that_never_comes_is_not_left_soft_and_a_released_one_is_dropped() {
        let mut f = Fades::default();
        f.begin(change(1, 2), 0, 1, true);
        let s = f.begin(change(1, 1), 0, 1, true).unwrap();
        let mut e = Shows { slots: 1, ..Default::default() };
        e.at.insert(1, (Shown { id: s.id + 9, above: 5 }, true));
        f.step(WAIT_MS, SLOTS, &mut e);
        assert_eq!(f.running.len(), 1);
        f.step(WAIT_MS + 1, SLOTS, &mut e);
        assert!(f.running.is_empty());
        assert_eq!(e.at[&1].0.above, 0);
        f.begin(change(2, 0), WAIT_MS + 2, 9, true);
        assert_eq!(f.running.len(), 1);
        f.step(WAIT_MS + 3, SLOTS, &mut e);
        assert!(f.running.is_empty(), "no entry: gone");
    }

    #[test]
    fn contents_long_gone_are_forgotten() {
        let mut f = Fades::default();
        for h in 0..SEEN_LOOK as u64 - 1 {
            let key = Key::Content(h as u32, 0);
            f.begin(Change { key, ..change(h + 1, 1) }, 0, 0, true);
            if h % 2 == 0 {
                f.released(h + 1, 0);
            }
        }
        f.begin(change(1 << 20, 1), RECENT_MS + 1, 0, true);
        assert!(f.seen.len() <= SEEN_LOOK / 2 + 1);
        f.begin(Change { key: Key::Handle(9), ..change(9, 1) }, 0, 0, true);
        f.released(9, 1);
        assert!(!f.seen.contains_key(&Key::Handle(9)));
    }
}
