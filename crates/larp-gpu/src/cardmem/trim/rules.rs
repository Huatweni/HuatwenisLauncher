//! Proactive age-tiered VRAM trim policy rules: 5-tier pressure curve,
//! downward hysteresis, precise byte goal, candidate selection, and thrash
//! backoff (`stretch`).
//!
//! Adapted from Kelvaroq's `card_budget/trim/rules.rs` (GPL-3.0-or-later),
//! with zero-work `Calm` gating below target so large-VRAM GPUs with headroom
//! incur zero steady-state eviction work, and per-tier byte goals across all
//! active pressure tiers.

/// 5-tier VRAM pressure curve over card VRAM usage vs effective OS budget.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub(crate) enum Tier {
    /// `< 70%` of budget (below target: `goal == 0`, zero work).
    Calm = 0,
    /// `>= 70%` of budget: trim items untouched for `60 s`.
    Steady,
    /// `>= 80%` of budget: trim items untouched for `20 s`.
    Warm,
    /// `>= 88%` of budget: trim items untouched for `5 s`.
    Critical,
    /// `>= 100%` of budget (or draining back to target): trim items untouched
    /// for `2 s`, bypassing thrash backoff.
    Over,
}

impl Tier {
    pub(crate) const ALL: [Tier; 5] = [
        Tier::Calm,
        Tier::Steady,
        Tier::Warm,
        Tier::Critical,
        Tier::Over,
    ];

    pub(crate) fn of(level: u8) -> Tier {
        Tier::ALL[usize::from(level).min(Tier::ALL.len() - 1)]
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Tier::Calm => "calm",
            Tier::Steady => "steady",
            Tier::Warm => "warm",
            Tier::Critical => "critical",
            Tier::Over => "over-budget",
        }
    }

    /// Entry percentage threshold of effective budget.
    pub(crate) const fn entry(self) -> u64 {
        match self {
            Tier::Calm => 0,
            Tier::Steady => 70,
            Tier::Warm => 80,
            Tier::Critical => 88,
            Tier::Over => 100,
        }
    }

    /// [`entry`](Self::entry) for a card whose budget is `budget` bytes: a
    /// roomy budget ([`roomy`]) lets the cache fill a little further before the
    /// warm and critical tiers start, so the textures near the player are not
    /// dropped only to be asked for again. The other tiers are unchanged.
    pub(crate) const fn entry_for(self, budget: u64) -> u64 {
        match (self, roomy(budget)) {
            (Tier::Warm, true) => 84,
            (Tier::Critical, true) => 92,
            _ => self.entry(),
        }
    }

    /// [`pass`](Self::pass) for a card whose budget is `budget` bytes: on a
    /// roomy budget the critical tier waits twice as long before it drops a
    /// texture nobody used. Urgent recovery (`Over`) is the same everywhere.
    pub(crate) const fn pass_for(self, budget: u64) -> Pass {
        let mut pass = self.pass();
        if matches!(self, Tier::Critical) && roomy(budget) {
            pass.idle_ms = 10_000;
            pass.idle_frames = 300;
        }
        pass
    }

    /// Per-pass age threshold, per-pass eviction caps, and tick cadence.
    pub(crate) const fn pass(self) -> Pass {
        const MB: u64 = 1 << 20;
        match self {
            Tier::Calm => Pass {
                idle_ms: 300_000,
                idle_frames: 9_000,
                most: 4,
                most_bytes: 64 * MB,
                every: 4,
            },
            Tier::Steady => Pass {
                idle_ms: 60_000,
                idle_frames: 1_800,
                most: 8,
                most_bytes: 64 * MB,
                every: 4,
            },
            Tier::Warm => Pass {
                idle_ms: 20_000,
                idle_frames: 600,
                most: 16,
                most_bytes: 128 * MB,
                every: 2,
            },
            Tier::Critical => Pass {
                idle_ms: 5_000,
                idle_frames: 150,
                most: 32,
                most_bytes: 256 * MB,
                every: 1,
            },
            Tier::Over => Pass {
                idle_ms: 2_000,
                idle_frames: 60,
                most: 64,
                most_bytes: 512 * MB,
                every: 1,
            },
        }
    }
}

/// The budget from which the trim tiers use their roomy lines: about 7.75 GiB,
/// so the 10 GB cards (budget 8 to 9 GB) qualify and the 8 GB cards (budget
/// under 7.5 GB) keep the tight lines.
pub(crate) const ROOMY_BUDGET: u64 = 7936 << 20;

pub(crate) const fn roomy(budget: u64) -> bool {
    budget >= ROOMY_BUDGET
}

/// Downward hysteresis margin in percentage points so boundary noise never
/// chatters between adjacent tiers.
pub(crate) const GAP: u64 = 4;

/// Background worker park interval in milliseconds.
pub(crate) const TICK_MS: u64 = 250;

/// Per-tier pass parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Pass {
    pub(crate) idle_ms: u64,
    pub(crate) idle_frames: u64,
    pub(crate) most: usize,
    pub(crate) most_bytes: u64,
    pub(crate) every: u32,
}

/// Instantaneous VRAM load sample evaluated by [`tier`] and [`goal`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Load {
    pub(crate) used: u64,
    pub(crate) kept: u64,
    pub(crate) budget: u64,
}

impl Load {
    /// Percentage of effective budget currently in use (`0..=u64::MAX`).
    pub(crate) fn used_pct(&self) -> u64 {
        if self.budget == 0 {
            return 0;
        }
        (u128::from(self.used).saturating_mul(100) / u128::from(self.budget)) as u64
    }

    /// Card memory target matching `cardmem::Figures::target()`.
    pub(crate) fn target(&self) -> u64 {
        self.budget
            .saturating_sub((self.budget / 16).max(super::super::MARGIN_LEAST))
    }
}

#[inline]
fn pct_bytes(budget: u64, pct: u64) -> u64 {
    (u128::from(budget).saturating_mul(u128::from(pct)) / 100) as u64
}

/// Computes the next pressure tier with clean downward hysteresis.
pub(crate) fn tier(load: &Load, was: Tier) -> Tier {
    if load.budget == 0 {
        return Tier::Calm;
    }
    let target = load.target();
    if load.used >= load.budget || (was == Tier::Over && load.used > target) {
        return Tier::Over;
    }
    let pct = load.used_pct();
    let reached = [Tier::Critical, Tier::Warm, Tier::Steady]
        .into_iter()
        .find(|t| pct >= t.entry_for(load.budget))
        .unwrap_or(Tier::Calm);
    let held = was.min(Tier::Critical);
    if reached < held && pct.saturating_add(GAP) >= held.entry_for(load.budget) {
        held
    } else {
        reached
    }
}

/// Computes how many bytes a trim pass should reclaim to bring usage back to
/// the tier's hysteresis target line.
///
/// In `Tier::Calm` below target (e.g., 16-32 GB GPUs with ample headroom),
/// returns `0` so the trimmer performs zero candidate scans and zero evictions.
pub(crate) fn goal(load: &Load, tier: Tier) -> u64 {
    if load.budget == 0 {
        return 0;
    }
    let line = |pct: u64| load.used.saturating_sub(pct_bytes(load.budget, pct));
    let target = load.target();
    match tier {
        Tier::Calm => load.used.saturating_sub(target),
        Tier::Steady | Tier::Warm | Tier::Critical => line(tier.entry_for(load.budget).saturating_sub(GAP)),
        Tier::Over => load
            .used
            .saturating_sub(target)
            .max(line(Tier::Critical.entry_for(load.budget).saturating_sub(GAP))),
    }
}

/// `load` without the kept mip textures, for the goals below `Critical` on a
/// roomy budget (`enabled`: `LARP_KEPT_ROOM`): they fill room nothing else
/// uses and give it up by themselves at the reserve (`crate::mips`
/// `Store::trim`). Counted as pressure they were dropped here after 20 s with
/// a gigabyte free: of 1,771 dropped in 150 s of play 792 came back within 30 s.
///
/// With `full` (`LARP_KEPT_FULL`) in `Critical` too, while the use is under the target: that tier starts at 92%
/// of the budget and drains to 88%, which emptied the cache of what was older than ten seconds with 700 MB free.
pub(crate) fn without_cache(load: Load, tier: Tier, enabled: bool, full: bool) -> Load {
    let counted = match tier {
        Tier::Steady | Tier::Warm => false,
        Tier::Critical => !full || load.used > load.target(),
        _ => true,
    };
    if enabled && !counted && roomy(load.budget) {
        return Load { used: load.used.saturating_sub(load.kept), ..load };
    }
    load
}

#[test]
fn a_cache_in_free_room_is_no_pressure_until_critical_or_on_a_small_card() {
    const MIB: u64 = 1 << 20;
    let load = Load { used: 7_171 * MIB, kept: 900 * MIB, budget: 8_395 * MIB };
    let at = tier(&load, Tier::Calm);
    assert_eq!(at, Tier::Warm);
    assert!(goal(&load, at) > 400 * MIB);
    assert_eq!(goal(&without_cache(load, at, true, false), at), 0);
    assert_eq!(without_cache(load, at, false, false), load);
    // What is not cache is trimmed as before.
    let full = Load { kept: 100 * MIB, ..load };
    assert_eq!(goal(&without_cache(full, at, true, false), at), goal(&full, at) - 100 * MIB);
    for tier in [Tier::Calm, Tier::Critical, Tier::Over] {
        assert_eq!(without_cache(load, tier, true, false), load);
    }
    // Critical, still under the target: the cache is no pressure with the full cache on.
    let near = Load { used: 8_150 * MIB, kept: 900 * MIB, budget: 8_800 * MIB };
    assert_eq!(tier(&near, Tier::Calm), Tier::Critical);
    assert!(goal(&near, Tier::Critical) > 400 * MIB);
    assert_eq!(goal(&without_cache(near, Tier::Critical, true, true), Tier::Critical), 0);
    let past = Load { used: near.target() + MIB, ..near };
    assert_eq!(without_cache(past, Tier::Critical, true, true), past);
    let small = Load { used: 5_900 * MIB, kept: 500 * MIB, budget: 7_000 * MIB };
    assert_eq!(without_cache(small, Tier::Critical, true, true), small);
    assert_eq!(without_cache(small, Tier::Warm, true, false), small);
}

/// Coordinated VRAM trim sources.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub(crate) enum Kind {
    Texture = 0,
    Shadow = 1,
    Mips = 2,
}

impl Kind {
    pub(crate) const ALL: [Kind; 3] = [Kind::Texture, Kind::Shadow, Kind::Mips];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Kind::Texture => "textures",
            Kind::Shadow => "shadows",
            Kind::Mips => "kept-mips",
        }
    }
}

/// One candidate object offered by a trim source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Candidate {
    pub(crate) kind: Kind,
    pub(crate) key: [u64; 2],
    pub(crate) used: u64,
    pub(crate) bytes: u64,
    pub(crate) held: bool,
    pub(crate) back: bool,
}

/// Extra idle-age protection granted to objects that previously had to be
/// re-created after a trim.
pub(crate) const PROTECT_MS: u64 = 60_000;
pub(crate) const PROTECT_FRAMES: u64 = 1_800;
/// Reduced (non-zero) protection floor at `Tier::Over` so emergency reclaim can
/// still drop genuinely stale objects without thrashing active road textures every 2 s.
pub(crate) const OVER_PROTECT_MS: u64 = 15_000;
pub(crate) const OVER_PROTECT_FRAMES: u64 = 450;

/// Minimum age floor for kept mip textures below `Tier::Over`.
pub(crate) const KEPT_FLOOR_MS: u64 = 10_000;
/// Reduced (non-zero) kept-mip age floor at `Tier::Over`.
pub(crate) const OVER_KEPT_FLOOR_MS: u64 = 5_000;

/// Effective thrash-backoff stretch multiplier (`1x..=STRETCH_MOST`).
/// Preserved at `Tier::Over` too so active thrashing backs off (`2 s -> 4 s -> 8 s`)
/// while un-thrashed emergency passes still start at `1x` (`2 s`).
pub(crate) fn effective_stretch(_tier: Tier, stretch: u64) -> u64 {
    stretch.clamp(1, STRETCH_MOST)
}

/// Returns whether packed `(frame << 32) | tenths` timestamp `used` is at
/// least `ms` milliseconds and `frames` frames older than `now`.
pub(crate) fn idle(now: u64, used: u64, ms: u64, frames: u64) -> bool {
    let tenths = (now & 0xffff_ffff).saturating_sub(used & 0xffff_ffff);
    (now >> 32).saturating_sub(used >> 32) >= frames && tenths.saturating_mul(100) >= ms
}

// Start smaller, earlier critical passes ahead of an FG burst. Do
// not synthesize an Over event or relax held/remade/kept protections.
pub(crate) fn burst_pass(tier: Tier, load: Load, normal: Pass, burst: u64) -> Pass {
    if burst > 0 && tier == Tier::Critical && load.budget <= 12 << 30
        && load.budget.saturating_sub(load.used) < (400 << 20) + burst
    {
        return Pass { idle_ms: 3_000, idle_frames: 75, most: 4, most_bytes: 32 << 20, every: 1 };
    }
    normal
}

#[test]
fn burst_pass_reclaims_cold_copies_but_skips_busy_remade_and_recent_mips() {
    let budget = 9 << 30;
    let load = Load { budget, used: budget - (500 << 20), kept: 0 };
    let normal = Tier::Critical.pass_for(budget);
    let pass = burst_pass(Tier::Critical, load, normal, 192 << 20);
    let cold = Candidate { kind: Kind::Texture, key: [1, 0], used: 0, bytes: 1 << 20, held: false, back: false };
    let offered = [cold, Candidate { held: true, ..cold }, Candidate { back: true, ..cold },
        Candidate { kind: Kind::Mips, ..cold }];
    let select = |pass| choose_pass(&offered, (100 << 32) | 40, Tier::Critical, 1, budget, pass);
    assert_eq!(select(pass), [cold]);
    assert!(select(burst_pass(Tier::Critical, load, normal, 0)).is_empty());
    assert_eq!(burst_pass(Tier::Over, load, Tier::Over.pass(), 192 << 20), Tier::Over.pass());
}

// A/B trial for sustained low headroom. Keep the usual thrash backoff,
// recently remade protection and kept-mip floor. Never slow urgent recovery.
pub(crate) fn pressure_pass(tier: Tier, load: Load, enabled: bool) -> Pass {
    if enabled && tier == Tier::Critical && roomy(load.budget)
        && load.used < load.budget && load.budget - load.used < 400 << 20
    {
        return Pass { most: 8, most_bytes: 64 << 20, ..tier.pass() };
    }
    tier.pass_for(load.budget)
}

#[test]
fn low_room_trial_only_shortens_roomy_critical_passes_below_400_mib() {
    let budget = 9 << 30;
    let low = Load { budget, used: budget - (399 << 20), kept: 0 };
    let normal = Tier::Critical.pass_for(budget);
    let trial = pressure_pass(Tier::Critical, low, true);
    assert_eq!((trial.idle_ms, trial.idle_frames), (5000, 150));
    assert_eq!((trial.most, trial.most_bytes), (8, 64 << 20));
    let cold = Candidate {
        kind: Kind::Texture, key: [1, 0], used: 0, bytes: 1 << 20, held: false, back: false,
    };
    let offered = [
        cold,
        Candidate { kind: Kind::Mips, ..cold },
        Candidate { back: true, ..cold },
        Candidate { held: true, ..cold },
    ];
    let six_seconds = (180 << 32) | 60;
    let select = |pass, stretch| choose_pass(&offered, six_seconds, Tier::Critical, stretch, budget, pass);
    assert!(select(normal, 1).is_empty());
    assert_eq!(select(trial, 1), [cold]);
    assert!(select(trial, 2).is_empty());
    assert_eq!(pressure_pass(Tier::Critical, low, false), normal);
    let edge = Load { used: budget - (400 << 20), ..low };
    assert_eq!(pressure_pass(Tier::Critical, edge, true), normal);
    for tier in [Tier::Warm, Tier::Over] {
        assert_eq!(pressure_pass(tier, low, true), tier.pass_for(budget));
    }
    let small = Load { budget: 6 << 30, used: (6 << 30) - 1, kept: 0 };
    assert_eq!(pressure_pass(Tier::Critical, small, true), Tier::Critical.pass_for(small.budget));
}

#[cfg(test)]
pub(crate) fn choose(
    offered: &[Candidate],
    now: u64,
    tier: Tier,
    stretch: u64,
    goal: u64,
    budget: u64,
) -> Vec<Candidate> {
    choose_pass(offered, now, tier, stretch, goal, tier.pass_for(budget))
}

/// Selects oldest, largest eligible candidates up to `goal`, `pass.most_bytes`,
/// and `pass.most`.
pub(crate) fn choose_pass(
    offered: &[Candidate],
    now: u64,
    tier: Tier,
    stretch: u64,
    goal: u64,
    pass: Pass,
) -> Vec<Candidate> {
    if goal == 0 {
        return Vec::new();
    }
    let over = tier == Tier::Over;
    let stretch = effective_stretch(tier, stretch);
    let (protect_ms, protect_frames) = if over {
        (OVER_PROTECT_MS, OVER_PROTECT_FRAMES)
    } else {
        (PROTECT_MS, PROTECT_FRAMES)
    };
    let kept_floor_ms = if over { OVER_KEPT_FLOOR_MS } else { KEPT_FLOOR_MS };
    let (ms, frames) = (
        pass.idle_ms.saturating_mul(stretch),
        pass.idle_frames.saturating_mul(stretch),
    );
    let (protect_ms, protect_frames) = if over {
        (OVER_PROTECT_MS, OVER_PROTECT_FRAMES)
    } else {
        (PROTECT_MS, PROTECT_FRAMES)
    };
    let kept_floor_ms = if over { OVER_KEPT_FLOOR_MS } else { KEPT_FLOOR_MS };
    let mut eligible: Vec<Candidate> = offered
        .iter()
        .copied()
        .filter(|c| {
            !c.held
                && idle(now, c.used, ms, frames)
                && (!c.back || idle(now, c.used, protect_ms, protect_frames))
                && (c.kind != Kind::Mips || idle(now, c.used, kept_floor_ms, 0))
        })
        .collect();
    eligible.sort_by(|a, b| a.used.cmp(&b.used).then(b.bytes.cmp(&a.bytes)));
    let (mut chosen, mut bytes) = (Vec::new(), 0u64);
    for c in eligible {
        if bytes >= goal || bytes >= pass.most_bytes || chosen.len() >= pass.most {
            break;
        }
        bytes = bytes.saturating_add(c.bytes);
        chosen.push(c);
    }
    chosen
}

/// Maximum thrash-backoff idle multiplier (`1x -> 2x -> 4x`).
pub(crate) const STRETCH_MOST: u64 = 4;
/// A re-creation within this window after eviction counts as `back_soon`.
pub(crate) const SOON_MS: u64 = 30_000;
/// Rolling window (in seconds) over which `let_go` vs `back_soon` is evaluated.
pub(crate) const WINDOW_S: usize = 10;
/// Quiet seconds without `back_soon` events before `stretch` decays by half.
pub(crate) const EASE_S: u64 = 30;

/// Updates the thrash-backoff multiplier (`1x -> 2x -> 4x`) from rolling
/// window counts and quiet seconds. Returns `(next_stretch, eased_down)`.
pub(crate) fn stretch(was: u64, let_go: u64, back: u64, quiet_s: u64) -> (u64, bool) {
    let was = was.clamp(1, STRETCH_MOST);
    if back >= 4 && back.saturating_mul(4) >= let_go {
        ((was.saturating_mul(2)).min(STRETCH_MOST), false)
    } else if quiet_s >= EASE_S && was > 1 {
        ((was / 2).max(1), true)
    } else {
        (was, false)
    }
}
