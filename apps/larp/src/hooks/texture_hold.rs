//! Texture detail given back late, not at once.
//!
//! The title gives a texture's finer levels back as soon as nothing asks for
//! them any more: 500 ms after the last thing that showed it was drawn, at the
//! step the camera goes past a distance, when an object changes to a model
//! that shares the texture, when a plant stops standing in the nearest group.
//! In a city hundreds of textures a second are asked for again within two
//! seconds of that, and the one on the screen is soft until the levels are
//! back: seen as textures going sharp, soft and sharp again, most of all on
//! plants, whose few textures many objects share.
//!
//! All of these end in one place: the request to have fewer levels waits in a
//! list, and each step of the streaming asks `tex_mip_request_eligible_q`
//! whether it can go into a job now. A request it answers no for stays in the
//! list and is asked about again, and one whose levels are wanted again is
//! dropped. So here the answer to a request for fewer levels is no until it is
//! [`Hold::MOST`] old, and the levels stay on the card meanwhile. Requests for
//! more levels are answered as the title does.
//!
//! **Memory.** The time is only as long as there is room ([`Hold::room`]):
//! all of it while under [`Hold::FREE`] of the title's own streaming pool is
//! used, less the fuller it is, none from [`Hold::FULL`] on, while the title is
//! short of memory or the card is past its budget. The pool's size is not
//! changed. What is let go goes in the order the title asked for it.
//!
//! `LARP_TEXTURE_HOLD`: seconds, `0` = as the title is.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::time::Instant;

use larp_hle::cardmem;

/// Offsets in the title's image, of one exact build.
mod at {
    /// The one call of `tex_mip_request_eligible_q(class, slot, job, target,
    /// force)`, in the loop that fills a job from a list of requests.
    pub(super) const ELIGIBLE_CALL: (usize, [u8; 5]) = (0x4F9_A4C8, [0xE8, 0x33, 0x2A, 0x16, 0xFB]);
    /// The call of that loop, `tex_mip_job_fill_from_requests_q(&taken, job,
    /// list, force)`, for the second of the four lists: the requests for fewer
    /// levels, the one that grows long here.
    pub(super) const FILL_CALL: (usize, [u8; 5]) = (0x1B_2C4D, [0xE8, 0x7E, 0x77, 0xDE, 0x04]);
    pub(super) const FILL: usize = 0x4F9_A3D0;
    /// In a mip slot (16 bytes): the count of levels it has or has asked for.
    pub(super) const SLOT_LEVELS: usize = 13;
}

struct Title {
    fill: usize,
    eligible: usize,
    slots: usize,
    starved: usize,
    pressure: usize,
    used: usize,
    budget: usize,
    /// The longest a request waits, in ms.
    most: f32,
}

static TITLE: OnceLock<Title> = OnceLock::new();

/// How long a request for fewer levels waits.
struct Hold;

impl Hold {
    /// Seconds.
    const MOST: f32 = 8.0;
    /// The part of the pool in use up to which it is all of that, and from
    /// which on nothing.
    const FREE: f32 = 0.82;
    const FULL: f32 = 0.95;
    /// A request not asked about for this long, in ms, was taken back: the next
    /// of its slot is a new one.
    const TAKEN_BACK: u32 = 300;

    fn parse(value: Option<&str>) -> f32 {
        match value.map(str::trim) {
            None | Some("" | "on" | "true") => Self::MOST,
            Some("off" | "false" | "no" | "title") => 0.0,
            Some(v) => v.parse::<f32>().ok().filter(|v| v.is_finite()).map_or(Self::MOST, |v| v.clamp(0.0, 30.0)),
        }
    }

    /// The part of the time the memory allows.
    fn room(used: u64, budget: u64, short: bool, level: u32, past: bool) -> f32 {
        if budget == 0 || short || level >= 3 {
            return 0.0;
        }
        let part = used as f32 / budget as f32;
        let pool = ((Self::FULL - part) / (Self::FULL - Self::FREE)).clamp(0.0, 1.0);
        // A second or two still spares the quickest changes, for little memory.
        if past || level >= 1 { pool * 0.2 } else { pool }
    }

    /// The time a frame later: down over a second at the least, so that what
    /// was kept does not all go in one step, and up over four.
    fn step(was: f32, target: f32, most: f32, dt: f32) -> f32 {
        was + (target - was).clamp(-most * dt, most * 0.25 * dt)
    }
}

/// The requests waiting, by the index of their mip slot: when each was first
/// and last asked about, in ms ([`Waiting::asked`] alone writes them, on the
/// thread that fills the jobs). 0: none.
struct Waiting {
    first: [AtomicU32; SLOTS],
    last: [AtomicU32; SLOTS],
}

/// An index is 16 bits.
const SLOTS: usize = 1 << 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Answer {
    /// It waits, from now on or still.
    New,
    Waits,
    /// It may go.
    Goes,
}

impl Waiting {
    const fn new() -> Self {
        Self { first: [const { AtomicU32::new(0) }; SLOTS], last: [const { AtomicU32::new(0) }; SLOTS] }
    }

    /// A request of `slot` for fewer levels is asked about at `now` (not 0),
    /// where one waits `most`.
    fn asked(&self, slot: u16, now: u32, most: u32) -> Answer {
        let (first, last) = (&self.first[usize::from(slot)], &self.last[usize::from(slot)]);
        let since = first.load(Relaxed);
        let waiting = since != 0 && now.wrapping_sub(last.load(Relaxed)) <= Hold::TAKEN_BACK;
        last.store(now, Relaxed);
        if !waiting {
            first.store(now, Relaxed);
        }
        match (waiting, now.wrapping_sub(first.load(Relaxed)) >= most) {
            (_, true) => Answer::Goes,
            (true, false) => Answer::Waits,
            (false, false) => Answer::New,
        }
    }

    /// The request of `slot` went into a job. (Until then it has waited: a job
    /// that is full does not start its time again.)
    fn went(&self, slot: u16) {
        self.first[usize::from(slot)].store(0, Relaxed);
    }
}

static WAITING: Waiting = Waiting::new();
/// The time at the last frame, and how long a request waits, in ms.
static NOW: AtomicU32 = AtomicU32::new(1);
static MOST: AtomicU32 = AtomicU32::new(0);

/// Requests that began to wait and that went after it; the questions answered no
/// in this look through the list, in the last one and in the longest.
static BEGUN: AtomicU64 = AtomicU64::new(0);
static WENT: AtomicU64 = AtomicU64::new(0);
static ASKED: AtomicUsize = AtomicUsize::new(0);
static HELD: AtomicUsize = AtomicUsize::new(0);
static HELD_MOST: AtomicUsize = AtomicUsize::new(0);

/// The list is looked through again after this many times the time it took,
/// so that thousands of waiting requests cost the thread a twentieth at most,
/// and after this many microseconds at the latest. Sooner while some of them
/// have waited their time, as a job takes only so many.
const REST: u64 = 20;
const LONGEST_REST_US: u64 = 100_000;
const REST_BUSY: u64 = 4;
const LONGEST_REST_BUSY_US: u64 = 16_000;
/// A request in this look had waited its time.
static BUSY: AtomicBool = AtomicBool::new(false);

/// The looks through the list since the last line, the time they took, in
/// us, and when the next one is due, in us since the first; one thread's.
static LOOKS: AtomicU64 = AtomicU64::new(0);
static LOOKED_US: AtomicU64 = AtomicU64::new(0);
static NEXT_LOOK_US: AtomicU64 = AtomicU64::new(0);
static EPOCH: OnceLock<Instant> = OnceLock::new();

/// When to look again after a look from `begun` to `ended`.
fn next_look(begun: u64, ended: u64, busy: bool) -> u64 {
    let (times, longest) = if busy { (REST_BUSY, LONGEST_REST_BUSY_US) } else { (REST, LONGEST_REST_US) };
    ended + (ended.saturating_sub(begun) * times).min(longest)
}

type Fill = extern "system" fn(*mut u32, usize, u8, u8) -> u8;

/// In place of the title's look through its list of requests for fewer levels.
extern "system" fn fill(taken: *mut u32, job: usize, list: u8, force: u8) -> u8 {
    let Some(title) = TITLE.get() else { return 0 };
    let us = || EPOCH.get_or_init(Instant::now).elapsed().as_micros() as u64;
    let begun = us();
    if force == 0 && MOST.load(Relaxed) != 0 && begun < NEXT_LOOK_US.load(Relaxed) {
        // As with an empty list: none taken (the caller's count is 0), go on.
        return 1;
    }
    // SAFETY: the function this site called, with its arguments.
    let original: Fill = unsafe { std::mem::transmute(title.fill) };
    ASKED.store(0, Relaxed);
    let answer = original(taken, job, list, force);
    let waiting = ASKED.load(Relaxed);
    HELD.store(waiting, Relaxed);
    HELD_MOST.fetch_max(waiting, Relaxed);
    let ended = us();
    NEXT_LOOK_US.store(next_look(begun, ended, BUSY.swap(false, Relaxed)), Relaxed);
    LOOKS.fetch_add(1, Relaxed);
    LOOKED_US.fetch_add(ended - begun, Relaxed);
    answer
}

type Eligible = extern "system" fn(u32, u16, usize, u8, u8) -> u8;

/// In place of the title's question whether a request can go into the job now.
extern "system" fn eligible(class: u32, slot: u16, job: usize, target: u8, force: u8) -> u8 {
    let Some(title) = TITLE.get() else { return 0 };
    let less = fewer(title, slot, target);
    if less && force == 0 {
        match WAITING.asked(slot, NOW.load(Relaxed), MOST.load(Relaxed)) {
            Answer::Goes => BUSY.store(true, Relaxed),
            waits => {
                if waits == Answer::New {
                    BEGUN.fetch_add(1, Relaxed);
                }
                ASKED.fetch_add(1, Relaxed);
                return 0;
            }
        }
    }
    // SAFETY: the function this site called, with its arguments.
    let original: Eligible = unsafe { std::mem::transmute(title.eligible) };
    let answer = original(class, slot, job, target, force);
    if less && answer != 0 {
        WAITING.went(slot);
        WENT.fetch_add(1, Relaxed);
    }
    answer
}

/// Whether `target` is fewer levels than the slot has.
fn fewer(title: &Title, slot: u16, target: u8) -> bool {
    // SAFETY: the title's array of 16-byte slots, which the function asked
    // reads at the same index.
    unsafe {
        let slots = (title.slots as *const usize).read_volatile();
        slots != 0 && target < ((slots + 16 * usize::from(slot) + at::SLOT_LEVELS) as *const u8).read_volatile()
    }
}

struct Watch {
    start: Instant,
    last: Instant,
    said: Instant,
    most: f32,
    /// The least and the most since the last line.
    given: (f32, f32),
}

static WATCH: std::sync::Mutex<Option<Watch>> = std::sync::Mutex::new(None);
/// The hook is in place.
static ON: AtomicBool = AtomicBool::new(false);

/// Once a frame of the title's, as it begins (`super::stream_speed`'s step, or
/// by itself where that is off).
pub(super) fn frame() {
    if !ON.load(Relaxed) {
        return;
    }
    let (Some(title), Ok(mut watch)) = (TITLE.get(), WATCH.try_lock()) else { return };
    let now = Instant::now();
    let w = watch.get_or_insert_with(|| Watch { start: now, last: now, said: now, most: 0.0, given: (f32::INFINITY, 0.0) });
    let dt = (now - w.last).as_secs_f32().min(0.25);
    w.last = now;
    // SAFETY: the title's globals in its mapped image, aligned.
    let (short, used, budget) = unsafe {
        (
            (title.starved as *const u8).read_volatile() != 0 || (title.pressure as *const u8).read_volatile() != 0,
            (title.used as *const u64).read_volatile(),
            (title.budget as *const u64).read_volatile(),
        )
    };
    let room = Hold::room(used, budget, short, cardmem::pressure_level(), cardmem::past_target());
    w.most = Hold::step(w.most, title.most * room, title.most, dt);
    w.given = (w.given.0.min(w.most), w.given.1.max(w.most));
    MOST.store(w.most as u32, Relaxed);
    NOW.store(((now - w.start).as_millis() as u32).max(1), Relaxed);
    if (now - w.said).as_secs() < 30 {
        return;
    }
    let (looks, us) = (LOOKS.swap(0, Relaxed), LOOKED_US.swap(0, Relaxed));
    let (begun, went) = (BEGUN.swap(0, Relaxed), WENT.swap(0, Relaxed));
    if begun + went != 0 {
        tracing::info!(
            "texture hold: the last 30 s: {begun} textures kept their detail when the game was about to give it back, {went} \
             gave it back; {} kept now, {} at the most; kept for {:.1} to {:.1} s, \
             {:.1} s now; streamed pool {} of {} MB; the waiting ones looked through {looks} times in {:.0} us each",
            HELD.load(Relaxed),
            HELD_MOST.swap(0, Relaxed),
            w.given.0 / 1e3,
            w.given.1 / 1e3,
            w.most / 1e3,
            used >> 20,
            budget >> 20,
            us as f32 / looks.max(1) as f32,
        );
    }
    (w.said, w.given) = (now, (w.most, w.most));
}

/// Puts the longer wait in place in the image at `base`, if it is the build it
/// is known in. Call before the title runs, after `super::stream_speed`'s.
pub(crate) fn install(hash: &str, base: usize) {
    let most = Hold::parse(std::env::var("LARP_TEXTURE_HOLD").ok().as_deref());
    if most <= 0.0 {
        tracing::info!("texture hold: off (LARP_TEXTURE_HOLD)");
        return;
    }
    let Some(m) = (hash == super::RETAIL_BUILD).then(|| larp_game::hooks::hooks(hash).and_then(|h| h.mip_counts)).flatten() else {
        tracing::warn!("texture hold: not known in this build, textures give their detail back as the game says");
        return;
    };
    let _ = TITLE.set(Title {
        fill: base + at::FILL,
        eligible: base + m.eligible.rva,
        slots: base + m.slots,
        starved: base + m.starved,
        pressure: base + m.pressure,
        used: base + m.used,
        budget: base + m.budget,
        most: most * 1e3,
    });
    let sites = [(at::FILL_CALL, fill as *const () as usize), (at::ELIGIBLE_CALL, eligible as *const () as usize)];
    for ((rva, code), hook) in sites {
        // SAFETY: the exact image, mapped at `base`, no title thread yet; the
        // call's five bytes are compared before they are changed, and the
        // hooks have the signatures of the functions called there. (The first
        // alone does as the title does.)
        if let Err(e) = unsafe { larp_loader::call_site(base + rva, &code, hook) } {
            tracing::warn!("texture hold: textures give their detail back as the game says: {e}");
            return;
        }
    }
    ON.store(true, Relaxed);
    // (The first one set stays: with driving detail on, its step calls ours.)
    cardmem::on_frame(frame);
    tracing::info!(seconds = most, "texture hold: detail is given back late while memory allows (LARP_TEXTURE_HOLD=0: at once, as the game does)");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_switch() {
        for (v, s) in [(None, 8.0), (Some(""), 8.0), (Some("0"), 0.0), (Some("off"), 0.0), (Some("3"), 3.0), (Some("99"), 30.0), (Some("x"), 8.0), (Some("-1"), 0.0)] {
            assert_eq!(Hold::parse(v), s, "{v:?}");
        }
    }

    #[test]
    fn the_calls_name_the_functions_they_are_said_to() {
        let to = |(rva, code): (usize, [u8; 5])| {
            assert_eq!(code[0], 0xE8);
            (rva + 5).wrapping_add_signed(i32::from_le_bytes(code[1..].try_into().unwrap()) as isize)
        };
        let m = larp_game::hooks::hooks(super::super::RETAIL_BUILD).unwrap().mip_counts.unwrap();
        assert_eq!(to(at::ELIGIBLE_CALL), m.eligible.rva);
        assert_eq!(to(at::FILL_CALL), at::FILL);
        // The question is one the loop asks.
        assert!((at::FILL..at::FILL + 0x226).contains(&at::ELIGIBLE_CALL.0));
    }

    #[test]
    fn a_long_list_is_looked_through_less_often() {
        assert_eq!(next_look(1_000, 1_010, false), 1_210);
        assert_eq!(next_look(1_000, 2_000, false), 22_000);
        assert_eq!(next_look(0, 50_000, false), 50_000 + LONGEST_REST_US);
        assert_eq!(next_look(1_000, 2_000, true), 6_000);
        assert_eq!(next_look(0, 50_000, true), 50_000 + LONGEST_REST_BUSY_US);
        assert_eq!(next_look(5, 5, false), 5);
        // Never so long that a waiting request counts as taken back.
        assert!(LONGEST_REST_US / 1_000 * 2 < u64::from(Hold::TAKEN_BACK));
    }

    #[test]
    fn a_request_waits_its_time_and_then_goes() {
        let w = Box::new(Waiting::new());
        assert_eq!(w.asked(7, 100, 1_000), Answer::New);
        for now in (116..1_100).step_by(16) {
            assert_eq!(w.asked(7, now, 1_000), Answer::Waits, "{now}");
        }
        // The job may be full: it need not wait again.
        for now in (1_100..1_500).step_by(16) {
            assert_eq!(w.asked(7, now, 1_000), Answer::Goes, "{now}");
        }
        w.went(7);
        // The next one of the slot waits anew.
        assert_eq!(w.asked(7, 1_516, 1_000), Answer::New);
        assert_eq!(w.asked(8, 1_516, 1_000), Answer::New, "each slot its own");
    }

    #[test]
    fn a_request_taken_back_starts_anew() {
        let w = Box::new(Waiting::new());
        w.asked(7, 100, 1_000);
        w.asked(7, 900, 1_000);
        assert_eq!(w.asked(7, 901 + Hold::TAKEN_BACK, 1_000), Answer::New);
        assert_eq!(w.asked(7, 1_300, 1_000), Answer::Waits);
    }

    #[test]
    fn with_no_room_every_request_goes_at_once() {
        let w = Box::new(Waiting::new());
        assert_eq!(w.asked(7, 100, 0), Answer::Goes);
        w.asked(7, 116, 1_000);
        assert_eq!(w.asked(7, 132, 0), Answer::Goes);
        assert_eq!(w.asked(7, 148, 0), Answer::Goes);
        // The clock may wrap.
        assert_eq!(w.asked(9, u32::MAX - 5, 1_000), Answer::New);
        assert_eq!(w.asked(9, 200, 1_000), Answer::Waits);
    }

    #[test]
    fn the_time_shrinks_as_the_pool_fills_and_is_none_where_memory_is_short() {
        let room = |used, short, level, past| Hold::room(used, 1_000, short, level, past);
        assert_eq!(room(820, false, 0, false), 1.0);
        assert!((room(885, false, 0, false) - 0.5).abs() < 0.01);
        assert_eq!(room(950, false, 0, false), 0.0);
        assert_eq!(room(500, true, 0, false), 0.0);
        assert_eq!(room(500, false, 1, false), 0.2);
        assert_eq!(room(500, false, 1, true), 0.2);
        assert_eq!(room(500, false, 2, true), 0.2);
        assert_eq!(room(500, false, 3, false), 0.0);
        assert_eq!(room(500, false, 0, true), 0.2);
        assert_eq!(Hold::room(0, 0, false, 0, false), 0.0);
        let mut last = 1.0;
        for used in 0..1_100 {
            let now = room(used, false, 0, false);
            assert!(now <= last);
            last = now;
        }
    }

    #[test]
    fn the_time_goes_down_over_a_second_and_up_over_four() {
        let steps = |mut at: f32, to: f32| {
            let mut n = 0;
            while at != to {
                at = Hold::step(at, to, 8_000.0, 0.01);
                n += 1;
                assert!(n < 1_000 && (0.0..=8_000.0).contains(&at));
            }
            n
        };
        assert!((99..=102).contains(&steps(8_000.0, 0.0)));
        assert!((399..=402).contains(&steps(0.0, 8_000.0)));
    }
}
