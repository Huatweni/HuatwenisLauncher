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
//!
//! These textures are the flat pictures that stand for a tree or plant from a
//! distance on. Two of the title's settings make them come late, and both are
//! set here in the title's own variables, which its step reads each frame:
//!
//! - With the lowest `tree_quality` (what a Series S has) a kind under 3 m
//!   ([`at::LEAST_SIZE`]) gets no texture until a plant of it stands near,
//!   also where the card has just drawn it: in the same flight 24 of the 166
//!   kinds in view in a frame had none, so bushes and small palms were not
//!   there from a distance and appeared close by. The other qualities have no
//!   such limit, and none is kept here. The coarsest level is a few KB.
//!   `LARP_PLANT_SMALL=0`: as the title has it.
//! - The finer levels are asked for at [`at::BIAS`] over the level the screen
//!   can show; the title takes one off that from `imposter_quality` high on.
//!   Here half a level at the lower ones too, so each level comes at about 1.4
//!   times the distance, before it can be seen to be missing. (Once asked for they are
//!   there in 0.06 to 0.12 s: loading was not what was late.) While the card or
//!   the title's streaming pool is short the title's own counts.
//!   `LARP_PLANT_EARLY`: levels, 0 to 2, `0` for the title's own.
//!
//! The picture gives way to the model at a distance of the kind's own, times a
//! factor `tree_quality` sets ([`at::MODELS`]: 1, 1, 1.5, 2) and the common one
//! of all objects. That is 60 to 110 m ahead, where a flat clump is seen to
//! become a tree. Here the factor is at least [`FARTHER`]: the change comes
//! three times as far away, a ninth as big on the screen.
//! `LARP_PLANT_DISTANCE`: the factor, 1 to 6, `0` for the title's own.
//!
//! That setting alone leaves a gap, trees missing from where the picture ends
//! to where the model is drawn: how far a model is drawn has the common factor
//! only ([`at::RANGE`], asked through the object's table of functions). So a
//! plant's answer there is as much greater ([`range`]). (Raising the common
//! factor, as people do with the object distance at 4, moves both ends, but
//! those of every object: at 2 it took 37.5 ms a frame where 29.4 were.) In a
//! wood seen from one spot (RTX 3080, 1440p) the title's own took 25.6 ms, a
//! factor of 2, 3 and 4 with `super::plant_models` 29.1, 29.1 and 28.7: a far
//! model is a coarse one. The mean difference of the picture to the farthest was
//! 6 with the title's own and 1.5 to 3 with those, as between two looks at the
//! same. While the title's streaming pool is short or the card near its budget
//! both go back to at most [`SHORT_FARTHER`], slowly, and stay there: what goes
//! up and down with the memory is seen to change. (With the title's for both, 59 and 88 % of two long
//! drives on a 10 GB card had the trees change as before.)
//!
//! From that distance on, coming closer, the picture is dithered into the model
//! over 5 m, for every kind the same ([`at::FADE`]): at 60 km/h within 0.3 s,
//! and as the model has other leaves and another brightness
//! that is seen as a flicker of the tree. Here it takes [`FADE`] metres, and
//! the distance is as much greater as that is more than the title's 5
//! ([`distance`]): the change begins earlier and ends where the title's ends.
//! (Without the greater distance it was as soft, but came 20 m closer.) A tree
//! has the width from when it is made to its end. While memory is short only the
//! distance goes back, slowly: that loads models, the width loads none. (With
//! the title's 5 m then as well, the change was as before on a 10 GB card for
//! half of one drive and three quarters of another.)
//! `LARP_PLANT_FADE`: metres, 5 to 60, `0` for the title's own.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::Relaxed};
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
    /// The size (f32, metres) from which a kind has textures without one of it
    /// near: 3 at the lowest `tree_quality`, 0 at the others.
    pub(super) const LEAST_SIZE: usize = 0x767_6558;
    /// Added to the level wanted of a kind (f32, 0 the finest): 0, 0, -1, -1
    /// by `imposter_quality`. Its two readers are this step and its like for
    /// the plants near by.
    pub(super) const BIAS: usize = 0x767_6648;
    /// The factor (f32) on the distance up to which a plant is its model, read
    /// once a frame by title+0xDC5580.
    pub(super) const MODELS: usize = 0x68B_D138;
    /// The function that answers over how many metres (f32) a model fades,
    /// always 5, and its two calls: where a plant's drawable is made and where
    /// it is copied.
    pub(super) const FADE: usize = 0x55B_0330;
    pub(super) const FADE_CODE: [u8; 9] = [0xC5, 0xFA, 0x10, 0x05, 0x8C, 0x9F, 0xBA, 0x00, 0xC3];
    pub(super) const FADE_CALLS: [(usize, [u8; 5]); 2] =
        [(0xB_61E4, [0xE8, 0x47, 0xA1, 0x4F, 0x05]), (0xB_6E93, [0xE8, 0x98, 0x94, 0x4F, 0x05])];
    /// The factor (f32) as the title uses it, and the call of the function that
    /// answers it in the one that multiplies it with a kind's distance
    /// (title+0x4E67210): the kind is in `rcx` at both.
    pub(super) const FACTOR: usize = 0x767_6738;
    pub(super) const FACTOR_CALL: (usize, [u8; 5]) = (0x4E6_7224, [0xE8, 0x27, 0x00, 0x00, 0x00]);
    /// A kind's distance (f32) in it.
    pub(super) const DISTANCE: usize = 0x58;
    /// The radius (f32, metres) of its model; 0 before it was read.
    pub(super) const RADIUS: usize = 0x4C;
    /// The function that answers the factor (f32) on how far a drawn object is
    /// drawn, given the object, and its places in the tables of functions of
    /// the two sorts of them.
    pub(super) const RANGE: usize = 0x4E6_56E0;
    pub(super) const RANGE_SLOTS: [usize; 2] = [0x646_D1E0, 0x646_D850];
}

/// How many times as far a plant keeps its finer models (`super::plant_models`).
pub(super) const MODELS: f32 = 1.5;

/// How long a level stays after it was last asked for, in ms.
const HOLD: u64 = 20_000;
/// The same while the card is near its budget, where a 10 GB card is nearly
/// all of a long drive; and past it.
const NEAR: u64 = 12_000;
const SHORT: u64 = 3_000;
/// More sets than the title can have: something else is there.
const MOST: usize = 16_384;
const NONE: u8 = 4;

/// How many levels early the finer ones are asked for.
const EARLY: f32 = 0.5;
/// The least factor on the distance of the models, and its change in a second
/// once the first step has set it.
const FARTHER: f32 = 3.0;
const FARTHER_RATE: f32 = 0.05;
/// Up to how many times its radius a plant is a model at most.
const SIZE: f32 = 50.0;
const MOST_FARTHER: f32 = 6.0;
/// The most of it while the title's streaming pool is short or the card near its
/// budget or past it. Three spots with plants (RTX 3080, 1440p, ms a frame more
/// than with 1): 1.5 took 1.1 to 2.3, 2 took 2.5 to 4, 3 took 3.5 to 4.
const SHORT_FARTHER: f32 = 1.5;
/// Over how many metres a model fades, the title's own and here.
const OWN_FADE: f32 = 5.0;
const FADE: f32 = 25.0;
/// The change in a second of what is added to the distance, metres.
const PLUS_RATE: f32 = 2.0;
/// The part of the title's streaming pool in use from which on it is short, and
/// up to which it has to fall to be so no more.
const POOL_SHORT: f32 = 0.93;
const POOL_FREE: f32 = 0.85;

static BASE: AtomicUsize = AtomicUsize::new(0);
static HELD: OnceLock<u64> = OnceLock::new();
static AHEAD: OnceLock<Ahead> = OnceLock::new();
/// The width of the fades of the plants made now (f32 bits).
static FADE_NOW: AtomicU32 = AtomicU32::new(OWN_FADE.to_bits());
/// Metres added to the distance of every kind now (f32 bits).
static PLUS_NOW: AtomicU32 = AtomicU32::new(0);
/// By how much more than the title's own factor the models reach now (f32 bits).
pub(super) static REACH_NOW: AtomicU32 = AtomicU32::new(0x3F80_0000);
/// Up to how many times its radius a plant is a model at most (f32 bits); 0: the same factor for all.
static SIZE_NOW: AtomicU32 = AtomicU32::new(SIZE.to_bits());
/// The least factor a test gives at once (f32 bits, `super::plant_models`); 0: none does.
pub(super) static TEST: AtomicU32 = AtomicU32::new(0);
/// The plants made since the last report with the wide fade and with the title's.
static FADES: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];
/// Set where the models can be drawn farther than the title has it.
pub(super) static REACHES: AtomicBool = AtomicBool::new(false);
/// Set where the models could not be made to be drawn farther.
static FARTHER_OFF: AtomicBool = AtomicBool::new(false);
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

/// What is asked for beyond the title's, and where its pool's figures are.
struct Ahead {
    /// Levels, 0 the title's own.
    early: f32,
    small: bool,
    /// The least factor on the models' distance, 1 the title's own.
    farther: f32,
    /// Metres a model fades over, [`OWN_FADE`] the title's own.
    fade: f32,
    /// `used` and `budget` (u64), 0 where not known.
    pool: (usize, usize),
}

/// One of the title's settings, held at another value: the title's own is
/// what is there and was not put there by us.
#[derive(Clone, Copy, Default)]
struct Setting {
    own: f32,
    put: Option<f32>,
}

impl Setting {
    /// The value to write in place of `there`, if another.
    fn step(&mut self, there: f32, want: impl Fn(f32) -> f32) -> Option<f32> {
        if self.put.is_none_or(|p| p.to_bits() != there.to_bits()) {
            self.own = there;
        }
        let to = want(self.own);
        self.put = Some(to);
        (to.to_bits() != there.to_bits()).then_some(to)
    }
}

/// The bias for the title's `own`: `early` levels less, but not past the least
/// the title has itself.
fn bias(own: f32, early: f32, short: bool) -> f32 {
    if short || early <= 0.0 { own } else { own.min((own - early).max(-early.max(1.0))) }
}

/// Whether the pool is short, where it `was` or was not a frame before.
fn pool_short(was: bool, used: u64, budget: u64) -> bool {
    budget != 0 && used as f32 / budget as f32 >= if was { POOL_FREE } else { POOL_SHORT }
}

struct State {
    start: Option<Instant>,
    short: bool,
    /// Frames of those counted in which it was.
    shorts: u32,
    least: Setting,
    bias: Setting,
    models: Setting,
    /// The factor asked for now, and when it and what follows were last changed.
    farther: f32,
    /// Metres added to the distance now.
    plus: f32,
    moved: Option<Instant>,
    kinds: Vec<Kept>,
    said: u64,
    frames: u32,
    /// Changes the title asked for and those made.
    title: u32,
    made: u32,
}

impl State {
    const fn new() -> State {
        State { start: None, short: false, shorts: 0, least: Setting { own: 0.0, put: None }, bias: Setting { own: 0.0, put: None }, models: Setting { own: 0.0, put: None }, farther: 1.0, plus: 0.0, moved: None, kinds: Vec::new(), said: 0, frames: 0, title: 0, made: 0 }
    }
}

/// The time to hold a level for with the card's memory as it is.
fn time(hold: u64, pressure: u32, short: bool) -> u64 {
    match pressure {
        4.. => 0,
        3 => hold.min(SHORT),
        2 => hold.min(NEAR),
        _ if short => hold.min(NEAR),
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

/// `LARP_PLANT_EARLY`: levels.
fn parse_early(value: Option<&str>) -> f32 {
    match value.map(str::trim) {
        None | Some("" | "on" | "true") => EARLY,
        Some("off" | "false" | "title") => 0.0,
        Some(v) => v.parse::<f32>().ok().filter(|v| v.is_finite()).map_or(EARLY, |v| v.clamp(0.0, 2.0)),
    }
}

/// `LARP_PLANT_DISTANCE`: the least factor, 1 for the title's own.
fn parse_farther(value: Option<&str>) -> f32 {
    match value.map(str::trim) {
        None | Some("" | "on" | "true") => FARTHER,
        Some("off" | "false" | "no" | "title") => 1.0,
        Some(v) => v.parse::<f32>().ok().filter(|v| v.is_finite()).map_or(FARTHER, |v| v.clamp(1.0, MOST_FARTHER)),
    }
}

/// `LARP_PLANT_SIZE`: how many times its radius, 0 for the same factor for all.
fn parse_size(value: Option<&str>) -> f32 {
    match value.map(str::trim) {
        None | Some("" | "on" | "true") => SIZE,
        Some("off" | "false" | "no") => 0.0,
        Some(v) => v.parse::<f32>().ok().filter(|v| v.is_finite()).map_or(SIZE, |v| v.clamp(0.0, 1000.0)),
    }
}

/// `LARP_PLANT_FADE`: metres.
fn parse_fade(value: Option<&str>) -> f32 {
    match value.map(str::trim) {
        None | Some("" | "on" | "true") => FADE,
        Some("off" | "false" | "title") => OWN_FADE,
        Some(v) => v.parse::<f32>().ok().filter(|v| v.is_finite()).map_or(FADE, |v| v.clamp(OWN_FADE, 60.0)),
    }
}

/// In place of the title's function that answers how wide a plant's fade is.
extern "system" fn fade() -> f32 {
    let now = f32::from_bits(FADE_NOW.load(Relaxed));
    FADES[usize::from(now <= OWN_FADE)].fetch_add(1, Relaxed);
    now
}

/// In place of the title's function that answers the factor on the distance of
/// `kind`: one that makes it [`PLUS_NOW`] greater. The picture and the model
/// of a tree both take their distance from there.
///
/// # Safety
/// `kind` is one of the title's kinds, as in the call replaced, after which
/// its distance has just been read.
unsafe extern "system" fn factor(kind: *const u8) -> f32 {
    // SAFETY: the title's f32 in its mapped image, aligned; `kind` is good.
    let (own, distance) = unsafe { (((BASE.load(Relaxed) + at::FACTOR) as *const f32).read_volatile(), kind.add(at::DISTANCE).cast::<f32>().read()) };
    // SAFETY: as above.
    let own = own * unsafe { share(kind) };
    farther_by(own, distance, f32::from_bits(PLUS_NOW.load(Relaxed)))
}

/// In place of the title's function that answers how much farther than its own
/// distance an object is drawn: for a tree or plant as much more as its flat
/// picture ends farther away.
///
/// # Safety
/// `object` is one of the title's drawn objects, as in the calls through its
/// table of functions.
unsafe extern "system" fn range(object: *const u8) -> f32 {
    // SAFETY: the title's function with its own argument, and a byte it reads
    // itself.
    unsafe {
        let own: unsafe extern "system" fn(*const u8) -> f32 = std::mem::transmute(BASE.load(Relaxed) + at::RANGE);
        let factor = own(object);
        let reach = f32::from_bits(REACH_NOW.load(Relaxed));
        match (reach > 1.0).then(|| super::plant_models::row(BASE.load(Relaxed), object)).flatten() {
            Some(kind) => factor * (reach * share(kind)).max(1.0),
            None => factor,
        }
    }
}

/// How much of the farther distance ([`REACH_NOW`]) the plants of `kind` get, 1 all of it.
///
/// The title changes a bush of 1 m and a tree of 20 m at nearly the same distance (70 and 110 m),
/// so with one factor for all a wood has hundreds of bushes as models that are a few pixels high
/// there. Here a kind is a model up to [`SIZE_NOW`] times its radius, never less than the title
/// has it and never more than the factor for all.
///
/// # Safety
/// `kind` is one of the title's rows of plant kinds.
pub(super) unsafe fn share(kind: *const u8) -> f32 {
    // SAFETY: the caller's; two f32 of the row.
    let (radius, distance) = unsafe { (kind.add(at::RADIUS).cast::<f32>().read_unaligned(), kind.add(at::DISTANCE).cast::<f32>().read_unaligned()) };
    share_of(radius, distance, f32::from_bits(SIZE_NOW.load(Relaxed)), f32::from_bits(REACH_NOW.load(Relaxed)))
}

/// [`share`] by the numbers. A kind whose size is not known gets all of it.
fn share_of(radius: f32, distance: f32, size: f32, reach: f32) -> f32 {
    if size <= 0.0 || reach <= 1.0 || !(0.05..1000.0).contains(&radius) || !(1.0..10_000.0).contains(&distance) {
        return 1.0;
    }
    (radius * size / distance).clamp(1.0, reach) / reach
}

/// The factor to go to of the one `asked` for: whether the title's pool is
/// `short`, and the `pressure` on the card's memory.
fn farther_for(asked: f32, short: bool, pressure: u32) -> f32 {
    match (pressure, short) {
        (2.., _) | (_, true) => asked.min(SHORT_FARTHER),
        _ => asked,
    }
}

/// The factor that makes `distance` times `own` greater by `plus`.
fn farther_by(own: f32, distance: f32, plus: f32) -> f32 {
    if distance > 1.0 { own + plus / distance } else { own }
}

/// The title's settings for its next step, and whether memory is short.
fn settings(state: &mut State, base: usize, ahead: &Ahead) {
    if ahead.pool.0 != 0 {
        // SAFETY: the title's globals in its mapped image, aligned.
        let (used, budget) = unsafe { ((ahead.pool.0 as *const u64).read_volatile(), (ahead.pool.1 as *const u64).read_volatile()) };
        state.short = pool_short(state.short, used, budget);
    }
    state.shorts += u32::from(state.short);
    let short = state.short || cardmem::pressure_level() >= 3;
    FADE_NOW.store(ahead.fade.to_bits(), Relaxed);
    // SAFETY (both): the title's f32 settings, aligned, read by the step that
    // calls this and, a stale value being as good, by what runs beside it.
    let hold = |setting: &mut Setting, rva: usize, want: &dyn Fn(f32) -> f32| {
        let at = (base + rva) as *mut f32;
        if let Some(to) = setting.step(unsafe { at.read_volatile() }, want) {
            unsafe { at.write_volatile(to) };
        }
    };
    if ahead.small {
        hold(&mut state.least, at::LEAST_SIZE, &|own| own.min(0.0));
    }
    if ahead.early > 0.0 {
        hold(&mut state.bias, at::BIAS, &|own| bias(own, ahead.early, short));
    }
    let now = Instant::now();
    let dt = match state.moved.replace(now) {
        Some(t) => (now - t).as_secs_f32().min(0.25),
        None => {
            // Behind the loading screen: nothing is seen to change yet.
            (state.farther, state.plus) = (ahead.farther, ahead.fade - OWN_FADE);
            0.0
        }
    };
    // A wide fade takes no memory: it stays whatever the card has left.
    let to = ahead.fade - OWN_FADE;
    state.plus += (to - state.plus).clamp(-PLUS_RATE * dt, PLUS_RATE * dt);
    PLUS_NOW.store(state.plus.to_bits(), Relaxed);
    let test = larp_core::live::value("LARP_PLANT_DISTANCE").unwrap_or_else(|| f32::from_bits(TEST.load(Relaxed)));
    super::plant_models::live();
    if let Some(size) = larp_core::live::value("LARP_PLANT_SIZE") {
        SIZE_NOW.store(size.to_bits(), Relaxed);
    }
    if (ahead.farther > 1.0 || test > 0.0) && !FARTHER_OFF.load(Relaxed) {
        let to = farther_for(ahead.farther, state.short, cardmem::pressure_level());
        state.farther += (to - state.farther).clamp(-FARTHER_RATE * dt, FARTHER_RATE * dt);
        if test > 0.0 {
            state.farther = test;
        }
        let farther = state.farther;
        hold(&mut state.models, at::MODELS, &|own| own.max(farther));
        let own = state.models.own;
        let reach = if own > 0.0 { (farther / own).clamp(1.0, MOST_FARTHER) } else { 1.0 };
        REACH_NOW.store(reach.to_bits(), Relaxed);
    }
}

/// In place of the step's call of the function that puts the levels in place.
extern "system" fn commit() {
    let base = BASE.load(Relaxed);
    if let Ok(mut state) = STATE.try_lock() {
        if let Some(ahead) = AHEAD.get() {
            settings(&mut state, base, ahead);
        }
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
    let hold = time(HELD.get().copied().unwrap_or(0), cardmem::pressure_level(), state.short || cardmem::past_target());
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
                 (LARP_PLANT_HOLD=0: the game's own); asked for {} levels early (LARP_PLANT_EARLY), small ones {} \
                 (LARP_PLANT_SMALL), short of streaming memory in {} frames; models up to at least {:.2} times their distance (LARP_PLANT_DISTANCE) \
                 and {:.0} m; made with a wide fade {}, with the game's {} (LARP_PLANT_FADE)",
                state.frames,
                state.title,
                state.made,
                hold / 1000,
                by[0],
                &by[1..],
                state.bias.put.map_or(0.0, |put| state.bias.own - put),
                if state.least.put.is_some() { "from afar" } else { "as the game has them" },
                state.shorts,
                state.farther,
                state.plus,
                FADES[0].swap(0, Relaxed),
                FADES[1].swap(0, Relaxed),
            );
        }
        (state.said, state.frames, state.title, state.made, state.shorts) = (now, 0, 0, 0, 0);
    }
}

/// Puts the hold in place in the image at `base`, if it is the build it is
/// known in. Call before the title runs.
pub(crate) fn install(hash: &str, base: usize) {
    let var = |name: &str| std::env::var(name).ok();
    let hold = parse(var("LARP_PLANT_HOLD").as_deref());
    let early = parse_early(var("LARP_PLANT_EARLY").as_deref());
    let small = !var("LARP_PLANT_SMALL").is_some_and(|v| matches!(v.trim(), "0" | "off" | "false" | "no" | "title"));
    let farther = parse_farther(var("LARP_PLANT_DISTANCE").as_deref());
    let fade_over = parse_fade(var("LARP_PLANT_FADE").as_deref());
    if hold == 0 && early <= 0.0 && !small && farther <= 1.0 && fade_over <= OWN_FADE || var("LARP_DRIVING_DETAIL").is_some_and(|v| matches!(v.trim(), "0" | "off" | "false" | "no")) {
        tracing::info!("plants: texture levels are the game's own (LARP_PLANT_HOLD, LARP_PLANT_EARLY, LARP_PLANT_SMALL, LARP_PLANT_DISTANCE, LARP_PLANT_FADE, LARP_DRIVING_DETAIL)");
        return;
    }
    if hash != super::RETAIL_BUILD {
        tracing::warn!("plants: not known in this build, the game's own texture levels are kept");
        return;
    }
    let _ = HELD.set(hold);
    SIZE_NOW.store(parse_size(var("LARP_PLANT_SIZE").as_deref()).to_bits(), Relaxed);
    let pool = larp_game::hooks::hooks(hash).and_then(|h| h.mip_counts).map_or((0, 0), |m| (base + m.used, base + m.budget));
    let _ = AHEAD.set(Ahead { early, small, farther, fade: fade_over, pool });
    BASE.store(base, Relaxed);
    // SAFETY: the exact image, mapped at `base`, no title thread yet; the
    // call's five bytes are compared before they are changed.
    match unsafe { larp_loader::call_site(base + at::CALL, &at::CALL_CODE, commit as *const () as usize) } {
        Ok(()) => tracing::info!(
            "plants: fine textures of trees and plants stay for {} s (LARP_PLANT_HOLD), are asked for {early} levels early \
             (LARP_PLANT_EARLY){}, models up to at least {farther} times their distance (LARP_PLANT_DISTANCE) (0: the game's own)",
            hold / 1000,
            if small { ", small ones have theirs from afar (LARP_PLANT_SMALL)" } else { "" }
        ),
        Err(e) => {
            tracing::warn!("plants: texture levels stay the game's own: {e}");
            return;
        }
    }
    if farther > 1.0 || var("LARP_PLANT_TURNS").is_some() {
        // SAFETY (both): the exact image, no title thread yet; each place is
        // compared before it is changed, and the function there stays in use.
        let there = at::RANGE_SLOTS.iter().all(|slot| unsafe { ((base + slot) as *const usize).read() } == base + at::RANGE);
        let put = |slot: &usize| unsafe { larp_loader::patch(base + slot, &(base + at::RANGE).to_le_bytes(), &(range as *const () as usize).to_le_bytes()) };
        if there && at::RANGE_SLOTS.iter().all(|slot| put(slot).is_ok()) {
            REACHES.store(true, Relaxed);
            tracing::info!("plants: the models of trees and plants are drawn as far as their flat pictures end");
        } else {
            // The pictures would end where there is no model yet.
            tracing::warn!("plants: the models' distance stays the game's own, the function for it is another");
            FARTHER_OFF.store(true, Relaxed);
        }
    }
    if fade_over <= OWN_FADE {
        tracing::info!("plants: models fade over the game's own 5 m (LARP_PLANT_FADE)");
        return;
    }
    // SAFETY: inside the exact image, as above.
    let known = unsafe { std::slice::from_raw_parts((base + at::FADE) as *const u8, at::FADE_CODE.len()) } == at::FADE_CODE;
    if !known {
        tracing::warn!("plants: models keep the game's own fade, its function is another");
        return;
    }
    // The distance first: wide fades alone would bring the change closer.
    let (call, code) = at::FACTOR_CALL;
    // SAFETY: as above; the kind is in `rcx` at this call, in the function that
    // has just read its distance, and the answer is a float.
    if let Err(e) = unsafe { larp_loader::call_site(base + call, &code, factor as *const () as usize) } {
        tracing::warn!("plants: models keep the game's own fade: {e}");
        return;
    }
    for (call, code) in at::FADE_CALLS {
        // SAFETY: as above; the function called takes a name this one needs not
        // and answers a float.
        match unsafe { larp_loader::call_site(base + call, &code, fade as *const () as usize) } {
            Ok(()) => tracing::info!("plants: models made at {call:#x} fade over {fade_over} m (LARP_PLANT_FADE=0: the game's own 5)"),
            Err(e) => tracing::warn!("plants: models made at {call:#x} keep the game's own fade: {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trees_stay_farther_while_only_the_streaming_pool_is_short() {
        assert_eq!(farther_for(3.0, false, 1), 3.0);
        assert_eq!(farther_for(3.0, true, 0), SHORT_FARTHER);
        assert_eq!(farther_for(1.2, true, 0), 1.2);
        assert_eq!(farther_for(3.0, false, 2), SHORT_FARTHER);
        assert_eq!(farther_for(3.0, true, 3), SHORT_FARTHER);
        assert_eq!(farther_for(3.0, true, 5), SHORT_FARTHER);
        assert_eq!(farther_for(1.0, true, 4), 1.0);
    }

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
        assert_eq!([time(HOLD, 0, false), time(HOLD, 1, false), time(HOLD, 0, true), time(HOLD, 2, false), time(HOLD, 3, false), time(HOLD, 4, false)], [HOLD, HOLD, NEAR, NEAR, SHORT, 0]);
        assert_eq!(time(1000, 2, false), 1000);
        for (text, ms) in [(None, HOLD), (Some("0"), 0), (Some("off"), 0), (Some("5"), 5000), (Some("999"), 120_000), (Some("x"), HOLD)] {
            assert_eq!(parse(text), ms, "{text:?}");
        }
        assert_eq!([rank(4), rank(0), rank(3), rank(200)], [0, 1, 4, 0]);
    }

    #[test]
    fn finer_levels_are_asked_for_early_while_there_is_memory() {
        assert_eq!([bias(0.0, 1.0, false), bias(-1.0, 1.0, false), bias(0.0, 0.5, false), bias(-1.0, 0.5, false)], [-1.0, -1.0, -0.5, -1.0]);
        assert_eq!([bias(0.0, 1.0, true), bias(-1.0, 1.0, true), bias(0.0, 0.0, false), bias(0.0, 2.0, false)], [0.0, -1.0, 0.0, -2.0]);
        for (text, levels) in [(None, EARLY), (Some("0"), 0.0), (Some("off"), 0.0), (Some("0.5"), 0.5), (Some("9"), 2.0), (Some("x"), EARLY)] {
            assert_eq!(parse_early(text), levels, "{text:?}");
        }
        for (text, factor) in [(None, FARTHER), (Some("on"), FARTHER), (Some("0"), 1.0), (Some("off"), 1.0), (Some("1.5"), 1.5), (Some("9"), 6.0), (Some("x"), FARTHER)] {
            assert_eq!(parse_farther(text), factor, "{text:?}");
        }
        for (text, metres) in [(None, FADE), (Some("0"), OWN_FADE), (Some("off"), OWN_FADE), (Some("40"), 40.0), (Some("999"), 60.0), (Some("x"), FADE)] {
            assert_eq!(parse_fade(text), metres, "{text:?}");
        }
        // 80 m times 1.5 and 20 more; a kind without a distance keeps the factor.
        assert_eq!((farther_by(1.5, 80.0, 20.0) * 80.0).round(), 140.0);
        assert_eq!([farther_by(1.5, 80.0, 0.0), farther_by(1.5, 0.0, 20.0), farther_by(1.5, -1.0, 20.0)], [1.5; 3]);
        // Short from 93% on, until under 85%; unknown is not short.
        assert_eq!([pool_short(false, 92, 100), pool_short(false, 93, 100), pool_short(true, 86, 100), pool_short(true, 84, 100), pool_short(true, 9, 0)], [false, true, true, false, false]);
    }

    #[test]
    fn short_of_memory_the_wide_fade_stays() {
        // The pool's figures, full. Nothing here is held in the title, so no image is read.
        let pool = [99u64, 100];
        let ahead = Ahead { early: 0.0, small: false, farther: 1.0, fade: FADE, pool: (&raw const pool[0] as usize, &raw const pool[1] as usize) };
        let mut state = State::new();
        state.plus = FADE - OWN_FADE;
        state.moved = Instant::now().checked_sub(std::time::Duration::from_millis(250));
        settings(&mut state, 0, &ahead);
        assert!(state.short);
        assert_eq!(state.plus, FADE - OWN_FADE);
        assert_eq!(f32::from_bits(FADE_NOW.load(Relaxed)), FADE);
    }

    #[test]
    fn the_farther_models_are_there_from_the_first_step_and_go_back_slowly() {
        let mut state = State::new();
        let mut ahead = Ahead { early: 0.0, small: false, farther: 1.0, fade: FADE, pool: (0, 0) };
        settings(&mut state, 0, &ahead);
        assert_eq!((state.farther, state.plus), (1.0, FADE - OWN_FADE));
        // The title's own factor, in an image of one.
        let mut own = [1.5f32];
        let own = &raw mut own[0];
        let base = (own as usize).wrapping_sub(at::MODELS);
        ahead.farther = 3.0;
        state = State::new();
        settings(&mut state, base, &ahead);
        assert_eq!((unsafe { own.read_volatile() }, state.models.own), (3.0, 1.5));
        assert_eq!(f32::from_bits(REACH_NOW.load(Relaxed)), 2.0);
        // Short of memory: both go back by the same.
        let pool = [99u64, 100];
        ahead.pool = (&raw const pool[0] as usize, &raw const pool[1] as usize);
        state.moved = Instant::now().checked_sub(std::time::Duration::from_millis(250));
        settings(&mut state, base, &ahead);
        let now = unsafe { own.read_volatile() };
        assert!(now < 3.0 && now > 2.9, "{now}");
        assert_eq!(f32::from_bits(REACH_NOW.load(Relaxed)), now / 1.5);
    }

    #[test]
    fn a_setting_goes_back_to_the_titles_and_follows_it() {
        let mut s = Setting::default();
        assert_eq!(s.step(3.0, |own| own.min(0.0)), Some(0.0));
        assert_eq!(s.step(0.0, |own| own.min(0.0)), None);
        assert_eq!(s.own, 3.0);
        assert_eq!(s.step(0.0, |own| own), Some(3.0));
        // The title sets it anew (a menu): that is its own now.
        assert_eq!(s.step(5.0, |own| own - 1.0), Some(4.0));
        assert_eq!((s.step(4.0, |own| own - 1.0), s.own), (None, 5.0));
    }

    #[test]
    fn small_plants_are_models_less_far() {
        for (text, size) in [(None, SIZE), (Some("0"), 0.0), (Some("off"), 0.0), (Some("30"), 30.0), (Some("-4"), 0.0), (Some("x"), SIZE)] {
            assert_eq!(parse_size(text), size, "{text:?}");
        }
        // A bush of 1 m stays at the title's 70 m, a tree of 5 m gets 250 m of its 330, a great one all.
        assert_eq!(share_of(1.0, 70.0, 50.0, 3.0) * 3.0, 1.0);
        assert!((share_of(5.0, 110.0, 50.0, 3.0) * 3.0 * 110.0 - 250.0).abs() < 0.1);
        assert_eq!(share_of(12.0, 110.0, 50.0, 3.0), 1.0);
        // Off, the title's own distance, and a kind that is not known: as before.
        assert_eq!(share_of(1.0, 70.0, 0.0, 3.0), 1.0);
        assert_eq!(share_of(1.0, 70.0, 50.0, 1.0), 1.0);
        assert_eq!(share_of(0.0, 70.0, 50.0, 3.0), 1.0);
        assert_eq!(share_of(f32::NAN, 70.0, 50.0, 3.0), 1.0);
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
