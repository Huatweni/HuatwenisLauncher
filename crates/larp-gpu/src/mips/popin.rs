//! Pop-in trace (`LARP_POPIN_TRACE`, on by default; `0` = off): how long the
//! title waits, on the layer's side, for the levels it asked for.
//!
//! Every change of a mip handle ([`super::hand_out`], [`super::set_levels`])
//! is counted by its class (a first load, a sharper level set, a softer
//! one) and by whether the kept store answered it (no read) or it was
//! read. From its opening to its completion (every read landed and
//! detiled, `super::complete`) is its wait; the waits of read changes go
//! into a histogram per class. Every 30 s, at a submission, one line says
//! the counts and the waits of the last 30 s and of the run, with the kept
//! store's bytes against its limit, the changes made of a finer kept texture,
//! the kept textures dropped that a finer one covered, and the fades of new
//! detail ([`super::fade`]). Nothing here touches a texture: off, each call is
//! one relaxed load.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// What a change does to its handle's level set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Class {
    /// The handle's first levels (a hand-out).
    First = 0,
    /// More levels: a sharper texture.
    Sharper = 1,
    /// Fewer levels (or the same).
    Softer = 2,
}

const CLASSES: usize = 3;
/// Upper bounds of the wait buckets in ms; the last bucket is everything above.
const BOUNDS_MS: [u64; 9] = [8, 16, 33, 66, 133, 266, 533, 1066, 2133];
const BUCKETS: usize = BOUNDS_MS.len() + 1;
const EVERY_MS: u64 = 30_000;

struct Counts {
    /// Per class: opened, answered by the store, read and completed.
    opened: [AtomicU64; CLASSES],
    found: [AtomicU64; CLASSES],
    read_done: [AtomicU64; CLASSES],
    waits: [[AtomicU64; BUCKETS]; CLASSES],
    wait_max: [AtomicU64; CLASSES],
}

impl Counts {
    const fn new() -> Self {
        Self {
            opened: [const { AtomicU64::new(0) }; CLASSES],
            found: [const { AtomicU64::new(0) }; CLASSES],
            read_done: [const { AtomicU64::new(0) }; CLASSES],
            waits: [const { [const { AtomicU64::new(0) }; BUCKETS] }; CLASSES],
            wait_max: [const { AtomicU64::new(0) }; CLASSES],
        }
    }
}

/// The last 30 s (taken at each line) and the run.
static WINDOW: Counts = Counts::new();
static RUN: Counts = Counts::new();
static NEXT_LINE: AtomicU64 = AtomicU64::new(0);

pub(super) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        parse_on(std::env::var("LARP_POPIN_TRACE").ok().as_deref())
    })
}

/// On unless turned off.
fn parse_on(value: Option<&str>) -> bool {
    !value.is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "false" | "off" | "no"))
}

fn now_ms() -> u64 {
    // Never 0, so 0 can mean "not traced" in a change.
    crate::host::now_ms().max(1)
}

/// A change was opened: the moment to keep with it (0 with the trace off).
pub(super) fn opened(class: Class) -> u64 {
    if !on() {
        return 0;
    }
    for c in [&WINDOW, &RUN] {
        c.opened[class as usize].fetch_add(1, Relaxed);
    }
    now_ms()
}

/// A change opened at `since` ([`opened`]; 0: not traced) completed,
/// answered by the store (`found`) or read.
pub(super) fn completed(class: Class, found: bool, since: u64) {
    if since == 0 {
        return;
    }
    record(class, found, now_ms().saturating_sub(since));
}

fn bucket(wait_ms: u64) -> usize {
    BOUNDS_MS.iter().position(|&b| wait_ms < b).unwrap_or(BOUNDS_MS.len())
}

fn record(class: Class, found: bool, wait_ms: u64) {
    let i = class as usize;
    for c in [&WINDOW, &RUN] {
        if found {
            c.found[i].fetch_add(1, Relaxed);
        } else {
            c.read_done[i].fetch_add(1, Relaxed);
            c.waits[i][bucket(wait_ms)].fetch_add(1, Relaxed);
            c.wait_max[i].fetch_max(wait_ms, Relaxed);
        }
    }
}

/// The upper bound (ms) of the bucket the `pct`th percentile of `hist` lies
/// in; `None` with nothing counted, `u64::MAX` past the last bound.
fn percentile(hist: &[u64; BUCKETS], pct: u64) -> Option<u64> {
    let total: u64 = hist.iter().sum();
    if total == 0 {
        return None;
    }
    let want = (total * pct).div_ceil(100).max(1);
    let mut seen = 0;
    for (i, &n) in hist.iter().enumerate() {
        seen += n;
        if seen >= want {
            return Some(BOUNDS_MS.get(i).copied().unwrap_or(u64::MAX));
        }
    }
    Some(u64::MAX)
}

fn shown(bound: Option<u64>) -> String {
    match bound {
        None => "-".into(),
        Some(u64::MAX) => format!(">{}", BOUNDS_MS[BOUNDS_MS.len() - 1]),
        Some(b) => format!("<{b}"),
    }
}

/// One class's figures, and whether to clear them (the window).
fn class_text(c: &Counts, i: usize, take: bool) -> String {
    let load = |a: &AtomicU64| if take { a.swap(0, Relaxed) } else { a.load(Relaxed) };
    let opened = load(&c.opened[i]);
    let found = load(&c.found[i]);
    let read = load(&c.read_done[i]);
    let mut hist = [0u64; BUCKETS];
    for (h, a) in hist.iter_mut().zip(&c.waits[i]) {
        *h = load(a);
    }
    let max = load(&c.wait_max[i]);
    let hit = if found + read == 0 { 0 } else { found * 1000 / (found + read) };
    format!(
        "opened {opened}, kept hits {found} ({}.{}%), read {read}, read wait p50 {} p95 {} ms, max {max} ms",
        hit / 10,
        hit % 10,
        shown(percentile(&hist, 50)),
        shown(percentile(&hist, 95)),
    )
}

static DEFERRED: AtomicU64 = AtomicU64::new(0);
static FROM_FINER: AtomicU64 = AtomicU64::new(0);
static COVERED_DROPPED: AtomicU64 = AtomicU64::new(0);

/// A change's levels are copied from a finer kept texture, not read.
pub(super) fn made_from_finer() {
    FROM_FINER.fetch_add(1, Relaxed);
}

/// A kept texture a finer one of the store covers was dropped.
pub(super) fn covered_dropped() {
    COVERED_DROPPED.fetch_add(1, Relaxed);
}

/// `LARP_KEPT_DETAIL` (default on; `0` = off): a kept texture of a finest
/// level let go under 45 frames ago is passed over for the next, at most four
/// a frame and never past the limit.
pub(super) fn detail_enabled() -> bool {
    static DETAIL: OnceLock<bool> = OnceLock::new();
    *DETAIL.get_or_init(|| {
        let enabled = parse_on(std::env::var("LARP_KEPT_DETAIL").ok().as_deref());
        if enabled {
            tracing::info!("LARP_KEPT_DETAIL (default on): bounded second chance for recent fine mip levels");
        }
        enabled
    })
}

pub(super) fn detail_deferred() {
    DEFERRED.fetch_add(1, Relaxed);
}

/// At a submission: the line, every 30 s, with the trace on.
pub(super) fn tick(kept_bytes: u64, kept_limit: u64) {
    if !on() {
        return;
    }
    let now = now_ms();
    let next = NEXT_LINE.load(Relaxed);
    if next == 0 {
        let _ = NEXT_LINE.compare_exchange(0, now + EVERY_MS, Relaxed, Relaxed);
        return;
    }
    if now < next || NEXT_LINE.compare_exchange(next, now + EVERY_MS, Relaxed, Relaxed).is_err() {
        return;
    }
    let names = ["first", "sharper", "softer"];
    let part = |c: &Counts, take: bool| {
        names.iter().enumerate().map(|(i, n)| format!("{n}: {}", class_text(c, i, take))).collect::<Vec<_>>().join("; ")
    };
    tracing::info!(
        "pop-in trace (LARP_POPIN_TRACE): kept {} / {} MB; the last 30 s: {}; made of a finer kept texture {}, kept ones \
         covered by a finer one dropped {}; {}; the run: {}; detail deferrals: {}",
        kept_bytes >> 20,
        kept_limit >> 20,
        part(&WINDOW, true),
        FROM_FINER.swap(0, Relaxed),
        COVERED_DROPPED.swap(0, Relaxed),
        super::fade::line(),
        part(&RUN, false),
        DEFERRED.load(Relaxed),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trace_is_on_unless_turned_off() {
        assert!(parse_on(None));
        assert!(!parse_on(Some("0")));
        assert!(!parse_on(Some(" Off ")));
        assert!(parse_on(Some("1")));
        assert!(parse_on(Some(" ON ")));
    }

    #[test]
    fn waits_fall_in_the_first_bucket_whose_bound_is_above_them() {
        assert_eq!(bucket(0), 0);
        assert_eq!(bucket(7), 0);
        assert_eq!(bucket(8), 1);
        assert_eq!(bucket(40), 3);
        assert_eq!(bucket(2132), 8);
        assert_eq!(bucket(2133), 9);
        assert_eq!(bucket(u64::MAX), 9);
    }

    #[test]
    fn percentiles_name_the_bucket_bound() {
        let empty = [0u64; BUCKETS];
        assert_eq!(percentile(&empty, 50), None);
        let mut h = [0u64; BUCKETS];
        h[0] = 50;
        h[4] = 45;
        h[9] = 5;
        assert_eq!(percentile(&h, 50), Some(8));
        assert_eq!(percentile(&h, 95), Some(133));
        assert_eq!(percentile(&h, 99), Some(u64::MAX));
        assert_eq!(shown(Some(u64::MAX)), ">2133");
        assert_eq!(shown(None), "-");
    }

    #[test]
    fn untraced_changes_record_nothing() {
        let before = RUN.read_done[Class::Sharper as usize].load(Relaxed);
        completed(Class::Sharper, false, 0);
        assert_eq!(RUN.read_done[Class::Sharper as usize].load(Relaxed), before);
    }
}
