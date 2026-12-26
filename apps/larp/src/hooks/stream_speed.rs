//! Texture detail while driving: which band (0 the coarsest, 3 the finest,
//! one mip level each) the title asks for a streamed texture in.
//!
//! The title chooses the band from the distance now, and from 28 m/s
//! (100 km/h) up `tex_stream_band_motion_demote_q` holds a rising band back:
//! objects under 7 m stay at band 0, larger ones at 2 (1 looking sideways).
//! So on a fast road the finer levels are asked for late or not before the
//! car slows down, and each one is seen to arrive. Here instead:
//!
//! - The speed rule is off ([`Rule`]). While the card is past its memory
//!   budget it holds back as the title's does, without undoing what is
//!   there. The idea of a limit on this one decision, with the shared speed
//!   threshold left alone, is Vodka's `stream_speed.rs` (GPL-3.0-or-later),
//!   after Jarvis-69 and the bogdy fork.
//! - Look-ahead ([`Lead`]): a texture's distance is the least it will have
//!   on the way of the next moment, not the one it has now. Only what the
//!   car drives towards is asked for earlier; what is beside and behind
//!   keeps the title's distance.
//! - A band is given up only a tenth past the distance it was asked for at,
//!   so a texture at the edge does not go back and forth.
//! - The distances at which objects change their model do not shrink on the
//!   way ([`Objects`]). The title has a factor on all of them for the place
//!   and the hour: 0.77 to 1.00 along one 75 s flight over the city. Where it
//!   falls everything in view changes closer to the player, and back where it
//!   rises. Beside it the place has a value of its own for each kind of object
//!   in three sets; the one of small objects that stand alone fell from 0.80 to
//!   0.32 in the same flight. None goes below the title's default for it.
//! - Small objects that stand alone (fountains, benches, signs: what has no
//!   coarse model of its own for the distance) are drawn [`Alone`] times as
//!   far as the title has them: they are the ones that are not there at all
//!   and then appear. With them the other kinds of things a Series S shows
//!   later than a Series X ([`at::OBJECTS_X`]) come as early as there.
//! - Grass, small plants and litter on the ground stand in groups with a
//!   factor of their own ([`at::GRASS`], 0.5 on a Series S, 0.8 on a Series
//!   X), which the function that answers how far such a group is drawn
//!   (title+0x4EDF480) multiplies with the common one. It is [`Alone::GRASS`] times as
//!   much here. The title's setting `grass_lod`, which every port changes, has
//!   no reader: from 0.25 to 8 the same lawn looked the same.

use std::cell::Cell;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::time::Instant;

use larp_hle::cardmem;

/// Offsets in the title's image; the band function's callers by the address
/// each returns to, where the registers and the stack are as [`probe`] reads
/// them. All of one exact build.
mod at {
    /// The factor on the distances at which objects change their model, written every frame by
    /// title+0x3E571F0: the place's and the hour's value, the view distance and the zoom.
    pub(super) const OBJECTS: usize = 0xA15_E100;
    /// The place's and the hour's part of it (f32), its writer's one direct
    /// call and that writer (no arguments, nothing answered).
    pub(super) const OBJECTS_PLACE: usize = 0xAB4_A20C;
    pub(super) const OBJECTS_CALL: usize = 0x80_D263;
    pub(super) const OBJECTS_CALL_CODE: [u8; 5] = [0xE8, 0x88, 0x9F, 0x64, 0x03];
    pub(super) const OBJECTS_STEP: usize = 0x3E5_71F0;
    /// The place's values for the kinds of objects (f32), and the title's
    /// default that stands for each where the place has exactly 1. The first
    /// set is the distances', the other two scale it further. Kinds in the
    /// place's order: near model, alone, then the five coarser ones.
    pub(super) const OBJECTS_KINDS: [(usize, usize); 21] = [
        (0xAB4_A210, 0xA15_E0AC),
        (0xAB4_A214, 0xA15_E0C0),
        (0xAB4_A218, 0xA15_E0B0),
        (0xAB4_A21C, 0xA15_E0B4),
        (0xAB4_A220, 0xA15_E0B8),
        (0xAB4_A224, 0xA15_E0BC),
        (0xAB4_A228, 0xA15_E0C4),
        (0xAB4_A22C, 0xA15_E0C8),
        (0xAB4_A230, 0xA15_E0DC),
        (0xAB4_A234, 0xA15_E0CC),
        (0xAB4_A238, 0xA15_E0D0),
        (0xAB4_A23C, 0xA15_E0D4),
        (0xAB4_A240, 0xA15_E0D8),
        (0xAB4_A244, 0xA15_E0E0),
        (0xAB4_A248, 0xA15_E0E4),
        (0xAB4_A24C, 0xA15_E0F8),
        (0xAB4_A250, 0xA15_E0E8),
        (0xAB4_A254, 0xA15_E0EC),
        (0xAB4_A258, 0xA15_E0F0),
        (0xAB4_A25C, 0xA15_E0F4),
        (0xAB4_A260, 0xA15_E0FC),
    ];
    /// The defaults a Series X has for the kinds from the eighth on, in the
    /// same order (title+0x5EFEEE0; a Series S has 0.3 to 0.8 of the first six,
    /// 0.4 to 0.7 of most others).
    pub(super) const OBJECTS_X: [f32; 14] = [0.5, 0.9, 0.8, 0.8, 0.8, 0.8, 1.0, 0.8, 0.8, 0.6, 0.5, 0.5, 0.85, 1.0];
    /// Of those the distances of objects that stand alone.
    pub(super) const OBJECTS_ALONE: usize = 0xAB4_A214;
    /// The title's default factor (f32) for groups of grass and small plants,
    /// put there once and read by [`OBJECTS_STEP`] only.
    pub(super) const GRASS: usize = 0xA15_E090;
    pub const DEMOTE: usize = 0x4FC_AB50;
    pub const DEMOTE_ENTRY: &[u8] = &[0x38, 0xD1, 0x77, 0x03, 0x89, 0xC8, 0xC3, 0x80, 0x3D, 0xBF, 0xCC, 0x90, 0x04, 0x01];
    /// The band of a drawable's nearest mesh (twelve arguments, one caller).
    pub const MESHES: usize = 0x4F4_FBD0;
    pub const MESHES_ENTRY: &[u8] = &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55];
    pub const FROM_ENTITY: usize = 0x4FC_AC98;
    pub const FROM_OBJECT: usize = 0x4FD_0575;
    pub const FROM_SIZED: usize = 0x25_4346;
    pub const FROM_DRAWABLE: usize = 0x548_E5DC;
    /// What the drawable path multiplies its squared distance by (f32).
    pub const DRAWABLE_FACTOR: usize = 0x712_9138;
    /// In a viewport: the position stream distances are from, and the scale
    /// of the squared distance (f32).
    pub const VIEW_POSITION: usize = 0xBE0;
    pub const VIEW_SCALE: usize = 0xC3C;
}

/// Seconds of the way the look-ahead covers, and the most metres.
const LEAD_SECONDS: f32 = 1.25;
const LEAD_MOST: f32 = 60.0;
/// Under this speed (m/s) the camera hardly moves on: no look-ahead.
const LEAD_FROM_SPEED: f32 = 1.5;
/// From this speed (m/s) up the camera's own way counts where the player does
/// not move: a flight, a scene. Slower is a camera turning around the player.
const CAMERA_FROM_SPEED: f32 = 8.0;
/// Farther than this between two frames (m/s) the camera was put elsewhere.
const CAMERA_CUT: f32 = 250.0;
/// How fast a lead that is not needed any more goes back, metres a second.
const LEAD_BACK: f32 = 20.0;
/// A band is held while 0.9 of the distance would still ask for it (squared).
const HOLD: f32 = 0.81;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rule {
    /// The title's: every rising band limited from the speed threshold up.
    Title,
    /// One band finer than the title's.
    Soft,
    Off,
}

impl Rule {
    fn parse(value: Option<&str>) -> Self {
        match value.map(str::trim) {
            Some("title" | "0") => Self::Title,
            Some("soft") => Self::Soft,
            _ => Self::Off,
        }
    }

    /// The band asked for in place of a rising `wanted` at speed.
    /// `short`: the card is past its budget.
    fn limit(self, wanted: u8, current: u8, large: bool, side: bool, short: bool) -> u8 {
        let title = match (large, side) {
            (false, _) => 0,
            (true, true) => 1,
            (true, false) => wanted.min(2),
        };
        match self {
            Self::Title => title,
            // What is there already is not dropped to be loaded again later.
            _ if short => title.max(current).min(wanted),
            Self::Soft => wanted.min(if large { 3 } else { 2 }),
            Self::Off => wanted,
        }
    }
}

/// The addresses in the mapped title, and what is on.
struct Title {
    base: usize,
    /// The least object distance factor asked for ([`Objects`]).
    objects: f32,
    /// How many times as far grass and small plants are drawn ([`Alone`]).
    grass: f32,
    /// How many times as far objects that stand alone are drawn ([`Alone`]).
    alone: f32,
    motion: usize,
    starved: usize,
    pressure: usize,
    used: usize,
    budget: usize,
    rule: Rule,
    /// Seconds of look-ahead, 0 off.
    lead: f32,
    hold: bool,
}

static TITLE: OnceLock<Title> = OnceLock::new();
/// The title's mesh band function as it was.
static MESHES: AtomicUsize = AtomicUsize::new(0);

/// The way ahead: its direction (a unit vector) and length in metres.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Lead {
    dir: [f32; 3],
    metres: f32,
}

static LEAD: [AtomicU32; 4] = [const { AtomicU32::new(0) }; 4];

fn lead() -> Lead {
    // Four loads that may straddle a frame's store: a direction between two
    // frames' is as good.
    let [x, y, z, metres] = LEAD.each_ref().map(|v| f32::from_bits(v.load(Relaxed)));
    Lead { dir: [x, y, z], metres }
}

impl Lead {
    /// The lead a frame later: `velocity` in m/s, `seconds` of it, `room`
    /// the part of it the memory allows. It grows at once and goes back
    /// slowly, so braking does not drop what was just asked for.
    fn step(self, velocity: [f32; 3], seconds: f32, room: f32, dt: f32) -> Self {
        let speed = dot(velocity, velocity).sqrt();
        let moving = speed.is_finite() && speed >= LEAD_FROM_SPEED && speed < 400.0;
        let most = LEAD_MOST * room;
        let target = if moving { (speed * seconds).min(LEAD_MOST) * room } else { 0.0 };
        let back = (self.metres - LEAD_BACK * dt).min(most.max(target));
        Self { dir: if moving { velocity.map(|v| v / speed) } else { self.dir }, metres: target.max(back).max(0.0) }
    }

    fn store(self) {
        let [x, y, z] = self.dir;
        for (to, v) in LEAD.iter().zip([x, y, z, self.metres]) {
            to.store(v.to_bits(), Relaxed);
        }
    }
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// What a texture's distance is measured to: a box, or its centre.
#[derive(Clone, Copy, Debug)]
struct Target {
    low: [f32; 3],
    high: [f32; 3],
    centre: bool,
}

impl Target {
    /// From `p` to the nearest point, along each axis.
    fn offset(&self, p: [f32; 3]) -> [f32; 3] {
        std::array::from_fn(|i| {
            let (a, b) = (self.low[i].min(self.high[i]), self.low[i].max(self.high[i]));
            if self.centre { (a + b) * 0.5 - p[i] } else { (a - p[i]).max(0.0) + (b - p[i]).min(0.0) }
        })
    }

    fn squared(&self, p: [f32; 3]) -> f32 {
        let d = self.offset(p);
        dot(d, d)
    }

    /// The least squared distance on the way from `p` along `lead`.
    fn nearest(&self, p: [f32; 3], lead: Lead) -> f32 {
        let on = |s: f32| std::array::from_fn(|i| p[i] + lead.dir[i] * s);
        // The squared distance is convex along the way: its slope changes
        // sign once. 60 m halved ten times is 6 cm.
        let (mut a, mut b) = (0.0, lead.metres);
        if dot(self.offset(on(b)), lead.dir) >= 0.0 {
            return self.squared(on(b));
        }
        for _ in 0..10 {
            let middle = (a + b) * 0.5;
            if dot(self.offset(on(middle)), lead.dir) > 0.0 { a = middle } else { b = middle }
        }
        self.squared(on(a)).min(self.squared(p))
    }
}

/// The least squared distance on a way of `metres`, from the squared
/// distances at its two ends: exact for a point, and no more than the true
/// one for several things or a large one.
fn between(start: f32, end: f32, metres: f32) -> f32 {
    let slope = (end - start - metres * metres) / (2.0 * metres);
    let s = (-slope).clamp(0.0, metres);
    (start + 2.0 * s * slope + s * s).clamp(0.0, start.min(end))
}

/// The title's band of a squared distance, times the caller's scale: 3
/// below the first of the thresholds, one less for each it is not below.
fn band_of(x: f32, thresholds: &[f32]) -> u32 {
    3u32.saturating_sub(thresholds.iter().position(|&t| t > x).unwrap_or(thresholds.len()) as u32)
}

/// [`band_of`] less what the texture detail and the pressure take off; with
/// no thresholds the title's is 3.
fn band_at(x: f32, thresholds: &[f32]) -> u32 {
    let band = band_of(x, thresholds);
    band.saturating_sub(cardmem::band_drop(band))
}

/// What the last band chosen on this thread was made of, for
/// [`rising`]: the title's band, the one answered, and the one to hold.
#[derive(Clone, Copy, Default)]
struct Choice {
    own: u8,
    answered: u8,
    held: u8,
}

thread_local! {
    static CHOICE: Cell<Choice> = const { Cell::new(Choice { own: 0, answered: 0, held: 0 }) };
}

/// The answer for the distance `x` now and `near` on the way ahead.
fn answer(x: f32, near: f32, thresholds: &[f32]) -> u32 {
    let own = band_at(x, thresholds);
    let ahead = if near < x { band_at(near, thresholds).max(own) } else { own };
    let held = band_at(near.min(x) * HOLD, thresholds).max(ahead);
    CHOICE.set(Choice { own: own as u8, answered: ahead as u8, held: held as u8 });
    if ahead > own {
        COUNTS.asked_ahead.fetch_add(1, Relaxed);
    }
    ahead
}

/// The caller's registers at the band function's entry.
#[repr(C)]
struct Caller {
    rax: usize,
    rcx: usize,
    rdi: usize,
    r14: usize,
    /// The address of the return address.
    rsp: usize,
}

/// In place of `tex_stream_band_from_thresholds(d2, thresholds, n, scale)`,
/// a leaf that kept every register but `rax`, `rcx`, `xmm0` and `xmm1`: the
/// caller's registers go to [`band`] with the arguments. Those the calling
/// convention lets a function change are changed, as every caller expects of
/// a call.
#[unsafe(naked)]
pub(super) extern "C" fn band_entry() {
    core::arch::naked_asm!(
        "sub rsp, 0x68",
        "mov [rsp + 0x30], rax",
        "mov [rsp + 0x38], rcx",
        "mov [rsp + 0x40], rdi",
        "mov [rsp + 0x48], r14",
        "lea rax, [rsp + 0x68]",
        "mov [rsp + 0x50], rax",
        "lea rax, [rsp + 0x30]",
        "mov [rsp + 0x20], rax",
        "call {band}",
        "add rsp, 0x68",
        "ret",
        band = sym band,
    )
}

extern "system" fn band(d2: f32, thresholds: *const f32, n: u32, scale: f32, caller: &Caller) -> u32 {
    let thresholds = if n == 0 {
        // With none the title reads nothing (the pointer need not be one).
        &[][..]
    } else {
        // SAFETY: the title's `n` thresholds, as the function replaced reads them.
        unsafe { std::slice::from_raw_parts(thresholds, n as usize) }
    };
    let x = d2 * scale;
    let near = match (TITLE.get(), lead()) {
        (Some(title), lead) if title.lead > 0.0 && lead.metres > 0.5 && band_of(x, thresholds) < 3 => {
            // SAFETY: the registers and stack of the caller, waiting in its call.
            unsafe { ahead(title, d2, lead, caller) }.map_or(x, |near| near * scale)
        }
        _ => x,
    };
    answer(x, near, thresholds)
}

/// The squared distance `d2` as it will be at its least on the way ahead, in
/// the caller's measure; `None` where the caller is not known, or where what
/// was read is not what the caller measured.
///
/// # Safety
/// `caller` is of a call the title makes now.
unsafe fn ahead(title: &Title, d2: f32, lead: Lead, caller: &Caller) -> Option<f32> {
    // SAFETY: the return address, on the caller's stack.
    let from = unsafe { (caller.rsp as *const usize).read() }.wrapping_sub(title.base);
    // SAFETY: by the function's contract.
    let (position, target, factor) = unsafe { probe(title, from, caller) }?;
    let mine = target.squared(position) * factor;
    // The rest of the way is measured as the start was. The title sums and
    // halves in another order, so not to the last bit.
    if !(mine - d2).abs().le(&(0.05 + d2.abs() * 0.002)) {
        COUNTS.unlike.fetch_add(1, Relaxed);
        return None;
    }
    Some(target.nearest(position, lead) * factor)
}

/// Where the caller that returns to `from` measured, to what, and the factor
/// it put on the squared distance.
///
/// # Safety
/// As [`ahead`]; the offsets are those of the exact build.
unsafe fn probe(title: &Title, from: usize, caller: &Caller) -> Option<([f32; 3], Target, f32)> {
    type Bounds = extern "system" fn(usize, *mut Aligned) -> usize;
    #[repr(C, align(32))]
    struct Aligned([[f32; 4]; 2]);
    let stack = caller.rsp + 8;
    let xyz = |v: [f32; 4]| [v[0], v[1], v[2]];
    // SAFETY (each read below): the caller's live locals and the live objects
    // it holds pointers to in the registers given, read as it reads them.
    let vector = |at: usize| xyz(unsafe { (at as *const [f32; 4]).read_unaligned() });
    let same_space = |p: [f32; 3], view: usize| {
        // A position in an object's own space has no way ahead in the world's.
        let v = vector(view + at::VIEW_POSITION);
        (0..3).all(|i| (p[i] - v[i]).abs() < 0.5)
    };
    let boxed = |low, high, centre| Target { low, high, centre };
    match from {
        at::FROM_ENTITY => {
            let position = vector(stack + 0x70);
            let target = boxed(vector(stack + 0x50), vector(stack + 0x60), true);
            same_space(position, caller.r14).then_some((position, target, 1.0))
        }
        at::FROM_OBJECT => {
            let object = caller.rdi;
            // SAFETY: the object whose bounds the caller asked for the same
            // way just before; its type at +0x30, 9 measured to the centre.
            let (kind, bounds) = unsafe {
                let table = (object as *const usize).read();
                ((object as *const u8).add(0x30).read(), ((table + 0x238) as *const usize).read())
            };
            let mut out = Aligned([[0.0; 4]; 2]);
            // SAFETY: the object's own function for its bounds.
            let bounds = unsafe { std::mem::transmute::<usize, Bounds>(bounds) };
            bounds(object, &mut out);
            Some((vector(stack + 0x30), boxed(xyz(out.0[0]), xyz(out.0[1]), kind == 9), 1.0))
        }
        at::FROM_SIZED => {
            let position = vector(caller.rax);
            let target = boxed(vector(caller.rcx), vector(caller.rcx + 0x10), false);
            same_space(position, caller.r14).then_some((position, target, 1.0))
        }
        at::FROM_DRAWABLE => {
            // SAFETY: as above.
            let (bounds, factor) = unsafe {
                let owner = ((stack + 0x98) as *const usize).read();
                (((owner + 0x20) as *const usize).read(), ((title.base + at::DRAWABLE_FACTOR) as *const f32).read_volatile())
            };
            let position = vector(caller.rdi + at::VIEW_POSITION);
            Some((position, boxed(vector(bounds + 0x30), vector(bounds + 0x40), false), factor))
        }
        _ => None,
    }
}

type Meshes =
    extern "system" fn(usize, usize, usize, usize, usize, *const [f32; 4], usize, usize, usize, *const Thresholds, *mut f32, usize) -> u32;

#[repr(C)]
struct Thresholds {
    first: *const f32,
    count: u32,
}

/// In place of the title's band of a drawable's nearest mesh: asked again
/// from the end of the way ahead, and the least distance between taken from
/// the two ([`between`]). What it writes (the distance, which orders the
/// loads) stays that of the distance now.
#[allow(clippy::too_many_arguments)]
extern "system" fn meshes(
    a: usize,
    b: usize,
    c: usize,
    d: usize,
    e: usize,
    position: *const [f32; 4],
    g: usize,
    h: usize,
    view: usize,
    thresholds: *const Thresholds,
    distance: *mut f32,
    l: usize,
) -> u32 {
    // SAFETY: the function as it was, with its twelve arguments.
    let original: Meshes = unsafe { std::mem::transmute(MESHES.load(std::sync::atomic::Ordering::Acquire)) };
    let now = original(a, b, c, d, e, position, g, h, view, thresholds, distance, l);
    let lead = lead();
    if now & 0xFF >= 3 {
        // At once, from the first mesh near enough: the band function is not asked.
        CHOICE.set(Choice { own: 3, answered: 3, held: 3 });
        return now;
    }
    if lead.metres <= 0.5 {
        return now;
    }
    #[repr(C, align(16))]
    struct Position([f32; 4]);
    // SAFETY: the caller's arguments, which the call above read.
    let (start, mut end, scale, list) = unsafe {
        let t = &*thresholds;
        (
            distance.read(),
            Position(position.read()),
            ((view + at::VIEW_SCALE) as *const f32).read(),
            if t.count == 0 { &[][..] } else { std::slice::from_raw_parts(t.first, t.count as usize) },
        )
    };
    for (v, dir) in end.0.iter_mut().zip(lead.dir) {
        *v += dir * lead.metres;
    }
    let mut there = 0f32;
    original(a, b, c, d, e, &raw const end.0, g, h, view, thresholds, &raw mut there, l);
    if !(start.is_finite() && there.is_finite()) {
        return now;
    }
    answer(start * scale, between(start, there, lead.metres) * scale, list)
}

/// Whether a vehicle is driven, at the title's speed threshold or over it.
fn at_speed(motion: usize) -> bool {
    // SAFETY: the title's motion state in its mapped image, aligned.
    unsafe {
        ((motion + 0x1D) as *const u8).read_volatile() == 1
            && ((motion + 0x10) as *const f32).read_volatile() >= ((motion + 0x30) as *const f32).read_volatile()
    }
}

/// In place of `tex_stream_band_motion_demote_q(wanted, current, object)`:
/// the band asked for of a texture that has `current` (4 none).
extern "system" fn rising(wanted: u8, current: u8, object: usize) -> u32 {
    let Some(title) = TITLE.get() else { return u32::from(wanted) };
    let choice = CHOICE.get();
    let known = choice.answered == wanted;
    if wanted <= current {
        if wanted < current && title.hold && known && choice.held >= current {
            COUNTS.held.fetch_add(1, Relaxed);
            return u32::from(current);
        }
        return u32::from(wanted);
    }
    let count = if known && choice.own <= current { &COUNTS.early } else { &COUNTS.late };
    count.fetch_add(1, Relaxed);
    if !at_speed(title.motion) {
        return u32::from(wanted);
    }
    // SAFETY: the title's object, or null; its radius at +0xC8. Its unordered
    // comparison takes the large arm for a NaN.
    let large = object != 0 && !unsafe { ((object + 0xC8) as *const f32).read_unaligned() }.lt(&7.0);
    // SAFETY: the motion state's flag for a view not along the way.
    let side = unsafe { ((title.motion + 0x20) as *const u8).read_volatile() != 0 };
    if Rule::Title.limit(wanted, current, large, side, false) < wanted {
        COUNTS.ruled.fetch_add(1, Relaxed);
    }
    u32::from(title.rule.limit(wanted, current, large, side, cardmem::pressure_level() >= 3))
}

/// The least the title's factor for the place and the hour counts as
/// (`LARP_OBJECT_DISTANCE_LEAST`, 1; `0` or `title`: as the title has it).
/// More than that is the title's to give. While the card is past its memory
/// budget the least goes down to [`Objects::SHORT`] of it, slowly, so that
/// nothing changes all at once.
struct Objects;

/// The least now, and the title's own factor at its last step.
static OBJECTS_LEAST: AtomicU32 = AtomicU32::new(0);
static OBJECTS_TITLE: AtomicU32 = AtomicU32::new(0);
/// The least part of its default a kind of object had from the title at the last step.
static OBJECTS_KIND: AtomicU32 = AtomicU32::new(0);

impl Objects {
    const SHORT: f32 = 0.7;
    /// A second's change of the least.
    const RATE: f32 = 0.05;

    fn parse(value: Option<&str>) -> f32 {
        match value.map(str::trim) {
            None | Some("" | "on" | "true") => 1.0,
            Some("title" | "off" | "false") => 0.0,
            Some(v) => v.parse::<f32>().ok().filter(|v| v.is_finite()).map_or(1.0, |v| v.clamp(0.0, 2.0)),
        }
    }

    fn step(was: f32, asked: f32, level: u32, dt: f32) -> f32 {
        let to = if level >= 4 { asked * Self::SHORT } else { asked };
        was + (to - was).clamp(-Self::RATE * dt, Self::RATE * dt)
    }

    /// What the title's `own` factor counts as. One it cannot mean (before the
    /// world, broken) is left alone.
    fn held(own: f32, least: f32) -> f32 {
        if own > 0.05 && own < 100.0 { own.max(least) } else { own }
    }

    /// The same for one kind of object, whose measure is the title's `default`.
    fn kind(own: f32, default: f32, least: f32) -> f32 {
        if default > 0.05 && default < 100.0 { Self::held(own, default * least.min(1.0)) } else { own }
    }
}

/// How many times as far as the title has it an object that stands alone is
/// drawn (`LARP_OBJECT_ALONE`, 1 to 4; `1`, `0` or `title`: as the title has it),
/// and the same for grass and small plants (`LARP_GRASS_DISTANCE`).
/// While the card stays past its memory budget both go back to half of what is
/// more than 1, slowly.
struct Alone;

static ALONE: AtomicU32 = AtomicU32::new(0x3F80_0000);
static GRASS: AtomicU32 = AtomicU32::new(0x3F80_0000);

impl Alone {
    const FARTHER: f32 = 2.0;
    /// Of grass: a Series S so has the distance of a Series X. On two lawns
    /// (RTX 3080, 1440p) twice took 2.5 and 3 ms a frame more than once, four
    /// times 8 and 9.
    const GRASS: f32 = 1.6;
    const MOST: f32 = 4.0;

    fn parse(value: Option<&str>, farther: f32) -> f32 {
        match value.map(str::trim) {
            None | Some("" | "on" | "true") => farther,
            Some("title" | "off" | "false") => 1.0,
            Some(v) => v.parse::<f32>().ok().filter(|v| v.is_finite()).map_or(farther, |v| v.clamp(1.0, Self::MOST)),
        }
    }

    fn step(was: f32, asked: f32, level: u32, dt: f32) -> f32 {
        let to = if level >= 4 { 1.0 + (asked - 1.0) * 0.5 } else { asked };
        was + (to - was).clamp(-Objects::RATE * dt, Objects::RATE * dt)
    }

    /// What stands in the place's stead: `held` is the value [`Objects::kind`]
    /// gives it, where exactly 1 is the title's word for its `default`.
    fn held(held: f32, default: f32, farther: f32) -> f32 {
        let own = if held == 1.0 { default } else { held };
        if farther > 1.0 && own > 0.05 && own < 100.0 { own * farther } else { held }
    }

    /// How many times its `default` a Series X has for the kind at `index` of
    /// [`at::OBJECTS_KINDS`], never less than once; in full from twice as far on.
    fn like_series_x(index: usize, default: f32, farther: f32) -> f32 {
        let Some(&x) = index.checked_sub(7).and_then(|i| at::OBJECTS_X.get(i)) else { return 1.0 };
        if !(default > 0.05 && default < x) {
            return 1.0;
        }
        1.0 + (x / default - 1.0) * (farther - 1.0).clamp(0.0, 1.0)
    }
}

/// In place of the title's one call of the function that makes the object
/// distances of the frame: the same with the held values in their place.
extern "system" fn objects_step() {
    let Some(title) = TITLE.get() else { return };
    // SAFETY: the function called here before, without arguments, in the
    // mapped image.
    let step: extern "system" fn() = unsafe { std::mem::transmute(title.base + at::OBJECTS_STEP) };
    let least = f32::from_bits(OBJECTS_LEAST.load(Relaxed));
    let at = |rva: usize| (title.base + rva) as *mut f32;
    // SAFETY: the title's globals, aligned; the thread that calls this is the
    // one that writes them, and only the function called below reads them.
    let read = |rva: usize| unsafe { at(rva).read_volatile() };
    // What goes back afterwards; nothing for a value left alone.
    let mut own = [None; at::OBJECTS_KINDS.len() + 1];
    let place = read(at::OBJECTS_PLACE);
    OBJECTS_TITLE.store(place.to_bits(), Relaxed);
    let mut part = 1.0f32;
    let farther = f32::from_bits(ALONE.load(Relaxed));
    let kinds = at::OBJECTS_KINDS.iter().enumerate().map(|(index, &(rva, default))| {
        let (value, default) = (read(rva), read(default));
        let farther = if rva == at::OBJECTS_ALONE { farther } else { Alone::like_series_x(index, default, farther) };
        let alone = |held: f32| Alone::held(held, default, farther);
        // Exactly 1 is the title's word for the default.
        if value == 1.0 {
            return (rva, value, alone(value));
        }
        if value > 0.05 && default > 0.05 {
            part = part.min(value / default);
        }
        (rva, value, alone(Objects::kind(value, default, least)))
    });
    for (own, (rva, value, held)) in own.iter_mut().zip(std::iter::once((at::OBJECTS_PLACE, place, Objects::held(place, least))).chain(kinds)) {
        if held > value {
            // SAFETY: as above.
            unsafe { at(rva).write_volatile(held) };
            *own = Some((rva, value));
        }
    }
    OBJECTS_KIND.store(part.to_bits(), Relaxed);
    let grass = read(at::GRASS);
    let farther = Alone::held(grass, grass, f32::from_bits(GRASS.load(Relaxed)));
    if farther != grass {
        // SAFETY: as above; the step is this value's only reader.
        unsafe { at(at::GRASS).write_volatile(farther) };
    }
    step();
    if farther != grass {
        // SAFETY: as above; the title's own is back before it goes on.
        unsafe { at(at::GRASS).write_volatile(grass) };
    }
    for (rva, value) in own.into_iter().flatten() {
        // SAFETY: as above; what the title put there is back before it goes on.
        unsafe { at(rva).write_volatile(value) };
    }
}

#[derive(Default)]
struct Counts {
    /// Choices the way ahead made finer than the distance now.
    asked_ahead: AtomicU64,
    /// Finer levels asked for before, and not before, the title would have.
    early: AtomicU64,
    late: AtomicU64,
    /// Of both, those the title's speed rule would have held back.
    ruled: AtomicU64,
    /// Bands held at their edge.
    held: AtomicU64,
    /// Measures that were not the caller's: no look-ahead for those.
    unlike: AtomicU64,
}

static COUNTS: Counts = Counts {
    asked_ahead: AtomicU64::new(0),
    early: AtomicU64::new(0),
    late: AtomicU64::new(0),
    ruled: AtomicU64::new(0),
    held: AtomicU64::new(0),
    unlike: AtomicU64::new(0),
};

/// The part of the way ahead the memory allows, a step nearer to what this
/// frame's figures ask for: down in half a second, up in five.
fn room(was: f32, level: u32, tight: bool, starved: bool, dt: f32) -> f32 {
    let target = match (level, tight || starved) {
        (2.., _) => 0.0,
        (1, _) | (0, true) => 0.4,
        (0, false) => 1.0,
    };
    if target < was { (was - 2.0 * dt).max(target) } else { (was + 0.2 * dt).min(target) }
}

/// The camera's velocity, smoothed over a third of a second: from where it was
/// `dt` seconds ago to where it is. A cut starts again from rest.
fn camera_velocity(was: [f32; 3], from: Option<[f32; 3]>, to: Option<[f32; 3]>, dt: f32) -> [f32; 3] {
    let (Some(from), Some(to)) = (from, to) else { return [0.0; 3] };
    if dt <= 0.0 {
        return was;
    }
    let now: [f32; 3] = std::array::from_fn(|i| (to[i] - from[i]) / dt);
    let speed = dot(now, now).sqrt();
    if !(speed < CAMERA_CUT) {
        return [0.0; 3];
    }
    let part = (dt * 3.0).min(1.0);
    std::array::from_fn(|i| was[i] + (now[i] - was[i]) * part)
}

/// The way that counts: the player's or the car's, else the camera's own
/// where it is fast.
fn way(player: [f32; 3], camera: [f32; 3]) -> [f32; 3] {
    let speed = |v: [f32; 3]| dot(v, v).sqrt();
    if speed(player) >= LEAD_FROM_SPEED || !(speed(camera) >= CAMERA_FROM_SPEED) { player } else { camera }
}

/// What the last frames were like, for [`frame`] alone.
struct Watch {
    last: Instant,
    camera: Option<[f32; 3]>,
    flight: [f32; 3],
    said: Instant,
    room: f32,
    frames: u32,
    starved: u32,
    fast: u32,
    speed: f32,
    metres: f32,
    level: u32,
    /// `larp_gpu::quad_draws` at the last line.
    fades: (u64, u64),
    /// The least and the most of the title's object distance factor ([`at::OBJECTS`]).
    objects: (f32, f32),
    /// The same of the title's own part of it for the place and the hour.
    place: (f32, f32),
    /// The least part of its default the title gave a kind of object.
    kind: f32,
}

static WATCH: std::sync::Mutex<Option<Watch>> = std::sync::Mutex::new(None);

/// Once a frame of the title's, as it begins.
fn frame() {
    super::texture_hold::frame();
    let Some(title) = TITLE.get() else { return };
    let Ok(mut watch) = WATCH.try_lock() else { return };
    let now = Instant::now();
    let w = watch.get_or_insert_with(|| Watch {
        last: now,
        camera: None,
        flight: [0.0; 3],
        said: now,
        room: 1.0,
        frames: 0,
        starved: 0,
        fast: 0,
        speed: 0.0,
        metres: 0.0,
        level: 0,
        fades: larp_gpu::quad_draws(),
        objects: (f32::INFINITY, 0.0),
        place: (f32::INFINITY, 0.0),
        kind: 1.0,
    });
    let dt = (now - w.last).as_secs_f32().min(0.25);
    w.last = now;
    // SAFETY: the title's globals in its mapped image, aligned. The motion
    // state begins with the velocity.
    let (velocity, starved) = unsafe {
        (
            ((title.motion) as *const [f32; 3]).read_volatile(),
            (title.starved as *const u8).read_volatile() != 0 || (title.pressure as *const u8).read_volatile() != 0,
        )
    };
    let camera = super::live_camera().map(|c| [c.matrix[3][0], c.matrix[3][1], c.matrix[3][2]]);
    w.flight = camera_velocity(w.flight, w.camera, camera, dt);
    w.camera = camera;
    let velocity = way(velocity, w.flight);
    let level = cardmem::pressure_level();
    w.room = room(w.room, level, cardmem::past_target(), starved, dt);
    let lead = lead().step(velocity, title.lead, w.room, dt);
    lead.store();
    let speed = dot(velocity, velocity).sqrt();
    w.frames += 1;
    w.starved += u32::from(starved);
    w.fast += u32::from(at_speed(title.motion));
    w.speed = w.speed.max(if speed.is_finite() { speed } else { 0.0 });
    w.metres = w.metres.max(lead.metres);
    w.level = w.level.max(level);
    // SAFETY: as above.
    let objects = unsafe { ((title.base + at::OBJECTS) as *const f32).read_volatile() };
    w.objects = (w.objects.0.min(objects), w.objects.1.max(objects));
    let place = f32::from_bits(OBJECTS_TITLE.load(Relaxed));
    w.place = (w.place.0.min(place), w.place.1.max(place));
    w.kind = w.kind.min(f32::from_bits(OBJECTS_KIND.load(Relaxed)));
    let least = f32::from_bits(OBJECTS_LEAST.load(Relaxed));
    OBJECTS_LEAST.store(Objects::step(least, title.objects, level, dt).to_bits(), Relaxed);
    let alone = f32::from_bits(ALONE.load(Relaxed));
    let alone = larp_core::live::value("LARP_OBJECT_ALONE").map_or_else(|| Alone::step(alone, title.alone, level, dt), |v| v.max(1.0));
    ALONE.store(alone.to_bits(), Relaxed);
    let grass = f32::from_bits(GRASS.load(Relaxed));
    let grass = larp_core::live::value("LARP_GRASS_DISTANCE").map_or_else(|| Alone::step(grass, title.grass, level, dt), |v| v.max(0.1));
    GRASS.store(grass.to_bits(), Relaxed);
    if (now - w.said).as_secs() < 30 {
        return;
    }
    let take = |c: &AtomicU64| c.swap(0, Relaxed);
    let [asked, early, late, ruled, held, unlike] =
        [&COUNTS.asked_ahead, &COUNTS.early, &COUNTS.late, &COUNTS.ruled, &COUNTS.held, &COUNTS.unlike].map(take);
    let fades = larp_gpu::quad_draws();
    // Menus and a standing player say nothing.
    if early + late + asked != 0 {
        // SAFETY: as above.
        let (used, budget) = unsafe { ((title.used as *const u64).read_volatile(), (title.budget as *const u64).read_volatile()) };
        tracing::info!(
            "driving detail: the last {} frames: most speed {:.0} km/h ({} frames over the game's limit of 100), look-ahead \
             up to {:.0} m (memory allows {:.0}% now); finer texture levels asked for early {early}, not before the game \
             would {late}; {ruled} of them the game's speed rule would have held back; {asked} choices made finer by the \
             look-ahead, {held} kept at the edge, {unlike} not measured alike; streamed pool {} of {} MB, short in {} \
             frames, pressure up to {}; draws of fading objects: {} with their pattern, {} whole for lack of it; object \
             distance factor {:.2} to {:.2} (the game's own for the place {:.2} to {:.2}, for a kind of object down to {:.2} of its \
             default)",
            w.frames,
            w.speed * 3.6,
            w.fast,
            w.metres,
            w.room * 100.0,
            used >> 20,
            budget >> 20,
            w.starved,
            w.level,
            fades.0.wrapping_sub(w.fades.0),
            fades.1.wrapping_sub(w.fades.1),
            w.objects.0,
            w.objects.1,
            w.place.0,
            w.place.1,
            w.kind,
        );
    }
    *w = Watch { said: now, room: w.room, last: now, camera: w.camera, flight: w.flight, frames: 0, starved: 0, fast: 0, speed: 0.0, metres: 0.0, level: 0, fades, objects: (f32::INFINITY, 0.0), place: (f32::INFINITY, 0.0), kind: 1.0 };
}

/// `LARP_STREAM_LOOK_AHEAD`: seconds, 0 off.
fn parse_lead(value: Option<&str>) -> f32 {
    match value.map(str::trim) {
        None | Some("" | "on" | "true") => LEAD_SECONDS,
        Some("off" | "false") => 0.0,
        Some(v) => v.parse::<f32>().ok().filter(|v| v.is_finite()).map_or(LEAD_SECONDS, |v| v.clamp(0.0, 4.0)),
    }
}

/// Puts the speed rule, the mesh band and the frame's step in place in the
/// image at `base`, if it is the build they are known in; the band function
/// itself is `super::stream_band_choice`'s. `LARP_DRIVING_DETAIL=0`: as the
/// title is. Call before the title runs.
pub(crate) fn install(hash: &str, base: usize) {
    let var = |name: &str| std::env::var(name).ok();
    if var("LARP_DRIVING_DETAIL").is_some_and(|v| matches!(v.trim(), "0" | "off" | "false" | "no")) {
        tracing::info!("driving detail: off (LARP_DRIVING_DETAIL)");
        return;
    }
    let Some(m) = (hash == super::RETAIL_BUILD).then(|| larp_game::hooks::hooks(hash).and_then(|h| h.mip_counts)).flatten() else {
        tracing::warn!("driving detail: not known in this build, the game's own is kept");
        return;
    };
    let rule = Rule::parse(var("LARP_STREAM_SPEED_RULE").as_deref());
    let mut seconds = parse_lead(var("LARP_STREAM_LOOK_AHEAD").as_deref());
    if seconds > 0.0 {
        // SAFETY: the exact image, mapped at `base`, no title thread yet; the
        // entry (three pushes) is compared by the call.
        if let Err(e) =
            unsafe { larp_loader::detour(base + at::MESHES, at::MESHES_ENTRY, &[], meshes as *const () as usize, &MESHES) }
        {
            tracing::warn!("driving detail: no look-ahead: {e}");
            seconds = 0.0;
        }
    }
    let hold = var("LARP_STREAM_BAND_HOLD").is_none_or(|v| v.trim() != "0");
    let objects = Objects::parse(var("LARP_OBJECT_DISTANCE_LEAST").as_deref());
    OBJECTS_LEAST.store(objects.to_bits(), Relaxed);
    let alone = Alone::parse(var("LARP_OBJECT_ALONE").as_deref(), Alone::FARTHER);
    ALONE.store(alone.to_bits(), Relaxed);
    let grass = Alone::parse(var("LARP_GRASS_DISTANCE").as_deref(), Alone::GRASS);
    GRASS.store(grass.to_bits(), Relaxed);
    let title = Title {
        base,
        objects,
        alone,
        grass,
        motion: base + m.motion,
        starved: base + m.starved,
        pressure: base + m.pressure,
        used: base + m.used,
        budget: base + m.budget,
        rule,
        lead: seconds,
        hold,
    };
    let _ = TITLE.set(title);
    if objects > 0.0 || alone > 1.0 || grass > 1.0 {
        // SAFETY: the exact image, mapped at `base`, no title thread yet; the
        // call's five bytes are compared before they are changed.
        match unsafe {
            larp_loader::call_site(base + at::OBJECTS_CALL, &at::OBJECTS_CALL_CODE, objects_step as *const () as usize)
        } {
            Ok(()) => tracing::info!(least = objects, "driving detail: object distances do not shrink with the place (LARP_OBJECT_DISTANCE_LEAST=0: as the game has them)"),
            Err(e) => tracing::warn!("driving detail: object distances stay the game's own: {e}"),
        }
    }
    // SAFETY: as above; CL and DL are bands, R8 the object, the band answered
    // in EAX (one caller passes the whole register on).
    match unsafe { larp_loader::replace(base + at::DEMOTE, at::DEMOTE_ENTRY, rising as *const () as usize) } {
        Ok(()) => tracing::info!(
            ?rule,
            look_ahead_s = seconds,
            hold,
            "driving detail: on (LARP_DRIVING_DETAIL=0 for the game's own)"
        ),
        Err(e) => tracing::warn!("driving detail: the game's speed rule stays: {e}"),
    }
    cardmem::on_frame(frame);
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: [f32; 3] = [100.0, 400.0, 1600.0];

    #[test]
    fn kinds_a_series_s_shows_late_come_as_on_a_series_x() {
        // 0.3 there, 0.5 here; a place's own part stays a part.
        assert!((Alone::held(1.0, 0.3, Alone::like_series_x(7, 0.3, 2.0)) - 0.5).abs() < 1e-6);
        assert!((Alone::held(0.15, 0.3, Alone::like_series_x(7, 0.3, 4.0)) - 0.25).abs() < 1e-6);
        assert!((Alone::like_series_x(9, 0.4, 1.5) - 1.5).abs() < 1e-6);
        // As the title has it, a Series X's own, the larger kinds, none.
        for (index, default, farther) in [(7, 0.3, 1.0), (7, 0.5, 2.0), (0, 0.5, 2.0), (6, 0.5, 2.0), (21, 0.5, 2.0), (7, 0.0, 2.0)] {
            assert_eq!(Alone::like_series_x(index, default, farther), 1.0);
        }
    }

    #[test]
    fn objects_that_stand_alone_are_drawn_farther_and_come_back_slowly_when_memory_is_short() {
        // Exactly 1 stands for the title's default.
        assert_eq!(Alone::held(1.0, 0.8, 2.0), 1.6);
        assert_eq!(Alone::held(0.8, 0.8, 2.0), 1.6);
        assert_eq!(Alone::held(1.0, 1.0, 1.0), 1.0);
        assert_eq!(Alone::held(0.0, 1.0, 2.0), 0.0);
        // Grass: its default on a Series S, and as the title has it.
        assert_eq!(Alone::held(0.5, 0.5, 2.0), 1.0);
        assert_eq!(Alone::held(0.5, 0.5, 1.0), 0.5);
        for (text, farther) in [(None, Alone::FARTHER), (Some("0"), 1.0), (Some("title"), 1.0), (Some("1.5"), 1.5), (Some("9"), Alone::MOST), (Some("x"), Alone::FARTHER)] {
            assert_eq!(Alone::parse(text, Alone::FARTHER), farther);
        }
        let mut now = 2.0;
        for _ in 0..10 {
            now = Alone::step(now, 2.0, 4, 0.1);
        }
        assert!((now - 1.95).abs() < 1e-4);
        for _ in 0..1000 {
            now = Alone::step(now, 2.0, 4, 0.1);
        }
        assert!((now - 1.5).abs() < 1e-4);
    }

    #[test]
    fn object_distances_never_shrink_with_the_place_and_let_go_slowly_when_memory_is_short() {
        assert_eq!(Objects::held(0.77, 1.0), 1.0);
        assert_eq!(Objects::held(1.4, 1.0), 1.4);
        assert_eq!(Objects::held(0.77, 0.0), 0.77);
        for own in [0.0, -1.0, 1e9, f32::INFINITY] {
            assert_eq!(Objects::held(own, 1.0), own);
        }
        assert!(Objects::held(f32::NAN, 1.0).is_nan());
        assert_eq!(Objects::kind(0.32, 0.8, 1.0), 0.8);
        assert_eq!(Objects::kind(0.32, 0.8, 0.0), 0.32);
        assert_eq!(Objects::kind(0.9, 0.8, 2.0), 0.9);
        assert_eq!(Objects::kind(0.3, 0.3, 1.0), 0.3);
        for (own, default) in [(0.0, 0.8), (0.32, 0.0), (0.32, f32::INFINITY), (0.32, -1.0)] {
            assert_eq!(Objects::kind(own, default, 1.0), own);
        }
        let places: std::collections::BTreeSet<_> = at::OBJECTS_KINDS.iter().map(|k| k.0).collect();
        let defaults: std::collections::BTreeSet<_> = at::OBJECTS_KINDS.iter().map(|k| k.1).collect();
        assert!(places.into_iter().eq((0xAB4_A210..=0xAB4_A260).step_by(4)));
        assert!(defaults.into_iter().eq((0xA15_E0AC..=0xA15_E0FC).step_by(4)));
        for (v, least) in [(None, 1.0), (Some("0"), 0.0), (Some("title"), 0.0), (Some("0.9"), 0.9), (Some("x"), 1.0), (Some("9"), 2.0)] {
            assert_eq!(Objects::parse(v), least);
        }
        let mut least = 1.0;
        least = Objects::step(least, 1.0, 4, 0.1);
        assert!((least - 0.995).abs() < 1e-6);
        for _ in 0..200 {
            least = Objects::step(least, 1.0, 4, 0.1);
        }
        assert!((least - Objects::SHORT).abs() < 1e-6);
        for _ in 0..200 {
            least = Objects::step(least, 1.0, 0, 0.1);
        }
        assert!((least - 1.0).abs() < 1e-6);
        assert_eq!(Objects::step(0.0, 0.0, 4, 0.1), 0.0);
    }

    #[test]
    fn the_bands_are_the_titles() {
        // The table of the function replaced: {3, 2, 1, 0} by the first threshold above.
        for (x, band) in [(0.0, 3), (99.9, 3), (100.0, 2), (399.0, 2), (400.0, 1), (1599.0, 1), (1600.0, 0), (f32::NAN, 0)] {
            assert_eq!(band_of(x, &T), band, "{x}");
        }
        assert_eq!(band_of(5.0, &[]), 3);
    }

    #[test]
    fn only_a_rising_band_at_speed_is_limited_and_the_default_does_not() {
        assert_eq!(Rule::parse(None), Rule::Off);
        assert_eq!(Rule::parse(Some("title")), Rule::Title);
        assert_eq!(Rule::parse(Some("0")), Rule::Title);
        assert_eq!(Rule::parse(Some(" soft ")), Rule::Soft);
        for (large, side, title) in [(false, false, 0), (false, true, 0), (true, false, 2), (true, true, 1)] {
            assert_eq!(Rule::Title.limit(3, 0, large, side, false), title);
            assert_eq!(Rule::Off.limit(3, 0, large, side, false), 3);
            // Past the budget: the title's limit, but nothing undone.
            assert_eq!(Rule::Off.limit(3, 2, large, side, true), title.max(2));
        }
        assert_eq!(Rule::Soft.limit(3, 0, false, false, false), 2);
        assert_eq!(Rule::Soft.limit(1, 0, false, false, false), 1);
    }

    #[test]
    fn what_is_on_the_way_is_near_and_what_is_behind_is_not() {
        let lead = Lead { dir: [0.0, 1.0, 0.0], metres: 40.0 };
        let post = |x: f32, y: f32| Target { low: [x - 0.5, y - 0.5, 0.0], high: [x + 0.5, y + 0.5, 2.0], centre: false };
        let p = [0.0, 0.0, 1.0];
        // Beside the road 30 m on: its distance from the road.
        assert!((post(5.0, 30.0).nearest(p, lead) - 4.5 * 4.5).abs() < 0.01);
        // Past the end: from the end.
        assert!((post(0.0, 60.5).nearest(p, lead) - 400.0).abs() < 0.1);
        // Behind, and level with the camera: as now.
        for behind in [post(3.0, -20.0), post(8.0, 0.0)] {
            assert!((behind.nearest(p, lead) - behind.squared(p)).abs() < 0.01);
        }
        // To the centre, against the closed form of two ends.
        let centre = Target { centre: true, ..post(5.0, 30.0) };
        let end = centre.squared([0.0, 40.0, 1.0]);
        assert!((centre.nearest(p, lead) - between(centre.squared(p), end, 40.0)).abs() < 0.1);
    }

    #[test]
    fn two_ends_never_give_more_than_either_nor_less_than_nothing() {
        assert_eq!(between(25.0, 25.0, 30.0), 0.0);
        assert_eq!(between(100.0, 400.0, 10.0), 100.0);
        assert!((between(1600.0, 100.0, 30.0) - 100.0).abs() < 1.0);
        assert!((between(1600.0, 1600.0, 30.0) - 1375.0).abs() < 0.01);
    }

    #[test]
    fn a_lead_grows_at_once_and_goes_back_slowly() {
        let still = Lead { dir: [1.0, 0.0, 0.0], metres: 0.0 };
        let fast = still.step([0.0, 32.0, 0.0], 1.25, 1.0, 0.033);
        assert_eq!(fast, Lead { dir: [0.0, 1.0, 0.0], metres: 40.0 });
        assert_eq!(still.step([0.0, 90.0, 0.0], 1.25, 1.0, 0.033).metres, LEAD_MOST);
        let braked = fast.step([0.0, 0.0, 0.0], 1.25, 1.0, 0.1);
        assert_eq!((braked.dir, braked.metres), ([0.0, 1.0, 0.0], 38.0));
        // No room, no lead, at once; nonsense is no motion.
        assert_eq!(fast.step([0.0, 32.0, 0.0], 1.25, 0.0, 0.033).metres, 0.0);
        assert!(fast.step([f32::NAN; 3], 1.25, 1.0, 0.1).metres < 40.0);
    }

    #[test]
    fn a_flight_counts_and_a_turn_around_the_player_or_a_cut_does_not() {
        // 40 m/s for a second at 30 fps.
        let (mut v, mut at) = ([0.0; 3], [0.0; 3]);
        for _ in 0..30 {
            let to = [at[0] + 40.0 / 30.0, 0.0, 0.0];
            v = camera_velocity(v, Some(at), Some(to), 1.0 / 30.0);
            at = to;
        }
        assert!((v[0] - 40.0).abs() < 3.0, "{v:?}");
        assert_eq!(way([0.0; 3], v), v);
        // The car's own way wins; a slow camera is no way.
        assert_eq!(way([0.0, 20.0, 0.0], v), [0.0, 20.0, 0.0]);
        assert_eq!(way([0.0; 3], [5.0, 0.0, 0.0]), [0.0; 3]);
        assert_eq!(camera_velocity(v, Some(at), Some([900.0, 0.0, 0.0]), 1.0 / 30.0), [0.0; 3]);
        assert_eq!(camera_velocity(v, None, Some(at), 1.0 / 30.0), [0.0; 3]);
    }

    #[test]
    fn the_memory_takes_the_lead_back_quickly_and_gives_it_slowly() {
        assert_eq!(room(1.0, 0, false, false, 0.1), 1.0);
        assert!((room(1.0, 2, false, false, 0.1) - 0.8).abs() < 1e-6);
        assert!((room(0.0, 0, false, false, 0.1) - 0.02).abs() < 1e-6);
        assert_eq!(room(0.45, 1, false, false, 0.1), 0.4);
        assert_eq!(room(0.45, 0, true, false, 0.1), 0.4);
    }

    #[test]
    fn a_band_is_held_a_tenth_past_its_edge() {
        // 10.5 m of 10: band 2, 3 held. 11.5 m: not held.
        assert_eq!(answer(10.5 * 10.5, 10.5 * 10.5, &T), 2);
        assert_eq!(CHOICE.get().held, 3);
        answer(11.5 * 11.5, 11.5 * 11.5, &T);
        assert_eq!(CHOICE.get().held, 2);
        // The way ahead makes it finer, and what the title's was is known.
        assert_eq!(answer(900.0, 90.0, &T), 3);
        assert_eq!((CHOICE.get().own, CHOICE.get().answered), (1, 3));
    }

    #[test]
    fn the_look_ahead_is_seconds() {
        for (text, seconds) in [(None, LEAD_SECONDS), (Some("0"), 0.0), (Some("off"), 0.0), (Some("2"), 2.0), (Some("99"), 4.0), (Some("x"), LEAD_SECONDS)] {
            assert_eq!(parse_lead(text), seconds, "{text:?}");
        }
    }
}
