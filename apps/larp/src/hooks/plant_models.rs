//! How far trees and plants keep their finest model.
//!
//! A tree's model has up to four meshes, each coarser than the one before, and
//! the title changes them close to the camera: a royal palm at 18, 30 and
//! 45 m, each dithered into the next over 5 m at most. (What
//! `super::plants` widens is the change before these, from the flat picture to
//! the model.) So a tree one walks or drives up to changes three times in the
//! last 45 m, which is where it is seen best.
//!
//! Here the distances of a plant's meshes grow ([`Ask`]), up to where the last
//! one ends, and the change between two takes up to [`WIDE`] metres. Only for
//! what the title has in its table of plant kinds, and in each place that
//! chooses a mesh: two selectors of the scene, the one that chooses again, the
//! bounds' and the distances the drawables give. The coarser meshes come with
//! the model, so nothing more is read or kept: the cost is triangles, and it
//! grows fast. In a wood at 1440p on an RTX 3080 the title's own took 26.4 ms
//! a frame, meshes 3 times as far as the title's 29.8 and 6 times 36.2.
//!
//! The title multiplies the ends of all meshes by the factor of the last one's
//! reach in some places and not in others. Here every place gets the same: the
//! factor of this module on the title's own distances.
//!
//! The places, and that a model's row is found by the handle at +0x100, are
//! from larp-more-better v0.8.1 ("tree v10") as Tequila 0.6.0 carries it in
//! `tree_quality.rs` (both GPL-3.0-or-later). That one grows the distances 1.5
//! or 2 times at the two highest `tree_quality`; here the factor is free, the
//! kinds are the title's whole table, and the fade is wider.
//!
//! `LARP_PLANT_MODELS`: the factor, 1 to 12, `full` for the finest mesh up to
//! the flat picture, `0` for the title's own. `LARP_PLANT_MODELS_FADE`: metres.
//! `LARP_PLANT_TRACE=1` counts every change by its distance.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

/// The pass bits of a mesh choice that goes by the distance alone.
const ANY: u32 = 7;

/// Offsets in the title's image, all of one exact build.
mod at {
    /// The plant kinds: the function that finds a handle's row, how many rows,
    /// the rows, the hash table's size and the table.
    pub(super) const LOOKUP: usize = 0x0529_0F80;
    pub(super) const COUNT: usize = 0x0767_65A4;
    pub(super) const ROWS: usize = 0x0767_65A8;
    pub(super) const GROUPS: usize = 0x0767_65B0;
    pub(super) const MAP: usize = 0x0767_65B8;
    pub(super) const ROW: usize = 0xE0;
    /// What chooses a mesh by the distance, the pass bits of an object's
    /// bounds, and two drawables' own distances.
    pub(super) const SCALAR: usize = 0x000B_0760;
    pub(super) const BOUNDS: usize = 0x0006_DFE0;
    pub(super) const DRAW: usize = 0x0557_9CE0;
    pub(super) const DRAW_ALT: usize = 0x04ED_F2B0;
    /// The factors (f32) on all objects' distances that [`SCALAR`] picks from.
    pub(super) const FACTORS: usize = 0x0A15_E080;
    /// `mov dword ptr [rsp + 48h], 1.0`: the last argument of the calls to [`SCALAR`].
    pub(super) const UNIT_ARG: [u8; 8] = [0xC7, 0x44, 0x24, 0x48, 0, 0, 0x80, 0x3F];
    pub(super) const GUARDS: [(usize, &[u8]); 11] = [
        (LOOKUP, &[0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x8B, 0x05, 0x24, 0x56, 0x3E, 0x02]),
        (SCALAR, &[0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53]),
        (BOUNDS, &[0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53]),
        (DRAW, &[0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x20, 0xC5]),
        (DRAW_ALT, &[0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x28]),
        // The object goes to rbx, rdi and r14 in the three functions below.
        (0x0005_1BE1, &[0x48, 0x89, 0xCB]),
        (0x0008_FE5E, &[0x48, 0x89, 0xCF]),
        (0x0509_3273, &[0x49, 0x89, 0xCE]),
        (0x0005_1C76, &UNIT_ARG),
        (0x0008_FF16, &UNIT_ARG),
        (0x0509_3F36, &UNIT_ARG),
    ];
    pub(super) const ORDINARY: (usize, [u8; 5]) = (0x0005_1C8C, [0xE8, 0xCF, 0xEA, 0x05, 0x00]);
    pub(super) const SHARED: (usize, [u8; 5]) = (0x0008_FF2C, [0xE8, 0x2F, 0x08, 0x02, 0x00]);
    pub(super) const RESELECT: (usize, [u8; 5]) = (0x0509_3F4A, [0xE8, 0x11, 0xC8, 0x01, 0xFB]);
    pub(super) const BOUNDS_CALLS: [(usize, [u8; 5]); 2] =
        [(0x04EC_70D1, [0xE8, 0x0A, 0x6F, 0x1A, 0xFB]), (0x0557_9B17, [0xE8, 0xC4, 0x44, 0xAF, 0xFA])];
    /// Places in the drawables' tables of functions, and which stands there.
    pub(super) const SLOTS: [(usize, usize); 3] = [(0x0646_D1E8, DRAW), (0x0646_D858, DRAW), (0x0646_DEB8, DRAW_ALT)];
}

/// How wide the title makes a change at most, and how wide it is here, metres.
const OWN: f32 = 5.0;
const WIDE: f32 = 25.0;
/// Which part of the last mesh's end the one before it may reach.
const ROOM: f32 = 0.96;
/// `full` as a factor: a mesh of 18 m would reach past every flat picture.
const FULL: f32 = 12.0;

static BASE: AtomicUsize = AtomicUsize::new(0);
/// The factor and the fade asked for (f32).
static ASK: AtomicU32 = AtomicU32::new(0x3F80_0000);
static FADE: AtomicU32 = AtomicU32::new(0);
/// `LARP_PLANT_TRACE`: the calls that came here, by call, and where [`plant`] said no, by check.
static CAME: [AtomicU32; 6] = [const { AtomicU32::new(0) }; 6];
static STEP: [AtomicU32; 6] = [const { AtomicU32::new(0) }; 6];
/// The same choices by the pass (its place in an object's pass bits) and the mesh they came to.
static PASS: [[AtomicU32; 4]; 11] = [const { [const { AtomicU32::new(0) }; 4] }; 11];
/// The factor a test gives one pass (f32 bits); 0: [`ASK`].
static PASS_ASK: [AtomicU32; 11] = [const { AtomicU32::new(0) }; 11];
static NO: [AtomicU32; 7] = [const { AtomicU32::new(0) }; 7];
static TRACE: OnceLock<Mutex<Trace>> = OnceLock::new();

type Ptr = *const u8;
type Lookup = unsafe extern "win64" fn(u32) -> u32;
type Scalar = unsafe extern "win64" fn(*mut u32, *mut i32, Ptr, u32, u32, u32, f32, u32, u8, f32);
type Bounds = unsafe extern "win64" fn(Ptr, Ptr, Ptr, f32, *mut u16);
type Draw = unsafe extern "win64" fn(Ptr, *mut f32, *mut f32) -> u32;

unsafe fn field<T: Copy>(p: Ptr, offset: usize) -> T {
    // SAFETY: the caller's.
    unsafe { p.add(offset).cast::<T>().read_unaligned() }
}

/// `LARP_PLANT_MODELS`; 1 is the title's own.
fn parse(value: Option<&str>, unset: f32) -> f32 {
    match value.map(str::trim) {
        None | Some("" | "on" | "true") => unset,
        Some("0" | "off" | "false" | "no" | "title") => 1.0,
        Some("full") => FULL,
        Some(v) => v.parse::<f32>().ok().filter(|v| v.is_finite()).map_or(unset, |v| v.clamp(1.0, FULL)),
    }
}

/// `LARP_PLANT_MODELS_FADE`: metres.
fn parse_fade(value: Option<&str>) -> f32 {
    match value.map(str::trim) {
        Some("off" | "false" | "title") => OWN,
        v => v.and_then(|v| v.parse::<f32>().ok()).filter(|v| v.is_finite()).map_or(WIDE, |v| v.clamp(OWN, 60.0)),
    }
}

/// Whether the ends of the meshes make sense: `last` + 1 of them, growing.
fn sound(d: &[f32; 4], last: usize) -> bool {
    (1..=3).contains(&last) && d[0] > 0.0 && d[..=last].iter().all(|v| v.is_finite()) && d[..=last].windows(2).all(|w| w[0] < w[1])
}

/// By how much more than the title has it a plant's last mesh reaches now.
fn reach() -> f32 {
    f32::from_bits(super::plants::REACH_NOW.load(Relaxed)).max(1.0)
}

/// The ends of a plant's meshes, `last` + 1 of them: all but the last one grow
/// by `ask`, as far as the last one leaves room, in their order. Under 1 they
/// shrink, where the title gives them grown with the last one's.
fn stretched(d: &[f32; 4], last: usize, ask: f32) -> [f32; 4] {
    let mut out = *d;
    if ask == 1.0 || !sound(d, last) {
        return out;
    }
    let end = d[last] * ROOM;
    for i in 0..last {
        // Those that reach the end stay a little apart, in their order.
        let most = end * (1.0 - 0.02 * (last - 1 - i) as f32);
        out[i] = if ask < 1.0 { d[i] * ask } else { (d[i] * ask).min(most).max(d[i]) };
    }
    if sound(&out, last) { out } else { *d }
}

/// The mesh for something at `x` with the meshes' ends `e`, and how much of it
/// is there (0 to 254; -1: all of it) where it gives way to the next.
fn choose(e: &[f32; 4], last: usize, x: f32, wide: f32) -> (u32, i32) {
    let Some(i) = (0..last).find(|&i| e[i] > x) else {
        return (last as u32, -1);
    };
    let gap = e[i] - if i == 0 { 0.0 } else { e[i - 1] };
    let width = wide.min(gap * 0.5);
    let left = e[i] - x;
    (i as u32, if width > left { (left * 255.0 / width) as i32 } else { -1 })
}

/// Only with the trace: these run some hundred thousand times a second, on every thread.
fn count(what: &AtomicU32) {
    if TRACE.get().is_some() {
        what.fetch_add(1, Relaxed);
    }
}

fn no<T>(check: usize) -> Option<T> {
    count(&NO[check]);
    None
}

/// What the title makes of a choice where the pass takes any mesh: not finer than the one `forced` (the finest there
/// is just now), that one alone with `lock`, and none behind the last.
fn loaded(i: u32, fade: i32, last: u32, forced: u32, lock: bool) -> (u32, i32) {
    let there = if lock || i < forced { forced } else { i };
    let fade = if lock { -1 } else { fade };
    let there = there.min(last);
    (there, if there == i { fade } else { -1 })
}

/// The name of the plant kind the object `obj` with this `mesh` is of, and by how much more than
/// the title has it its last mesh reaches ([`reach`], as much of it as a plant of its size gets).
///
/// # Safety
/// `obj` and `mesh` are the title's, as at the calls replaced.
unsafe fn plant(base: usize, obj: Ptr, mesh: Ptr, last: u32) -> Option<(u64, f32)> {
    if last == 0 || last > 3 || mesh.is_null() || obj.is_null() {
        return no(0);
    }
    // SAFETY: the caller's; the title's globals in its mapped image. Every step
    // is checked before what it names is read.
    unsafe {
        if field::<Ptr>(obj, 8) != mesh || u32::from(field::<u8>(obj, 0x127) & 3) != last {
            return no(1);
        }
        let row = row(base, obj)?;
        // The meshes there are must be the first `last` + 1.
        (0..4).all(|i| (field::<usize>(mesh, 0x50 + i * 8) != 0) == (i <= last as usize)).then(|| (field::<u64>(row, 0x10), (reach() * super::plants::share(row)).max(1.0))).or_else(|| no(6))
    }
}

/// The title's row of the kind of plant the drawn object `obj` is one of; none
/// for what is no plant.
///
/// # Safety
/// `obj` is one of the title's drawn objects.
pub(super) unsafe fn row(base: usize, obj: Ptr) -> Option<Ptr> {
    // SAFETY: the caller's; the title's globals in its mapped image. Every step
    // is checked before what it names is read.
    unsafe {
        let handle = field::<u32>(obj, 0x100);
        if handle & 0x3F_FFFF == 0x3F_FFFF {
            no::<()>(2);
            return None;
        }
        let count = ((base + at::COUNT) as *const u32).read_volatile();
        let rows = ((base + at::ROWS) as *const Ptr).read_volatile();
        let groups = ((base + at::GROUPS) as *const u32).read_volatile();
        if rows.is_null()
            || count == 0
            || count > 65535
            || !groups.is_power_of_two()
            || ((base + at::MAP) as *const Ptr).read_volatile().is_null()
        {
            no::<()>(3);
            return None;
        }
        let lookup: Lookup = std::mem::transmute(base + at::LOOKUP);
        let id = lookup(handle);
        if id >= count {
            no::<()>(4);
            return None;
        }
        let row = rows.add(id as usize * at::ROW);
        if field::<u32>(row, 0) != handle || field::<u16>(row, 0x2A) != id as u16 {
            no::<()>(5);
            return None;
        }
        Some(row)
    }
}

/// The factor on all objects' distances that [`at::SCALAR`] takes on this
/// thread: which of the title's sets counts stands in the thread's own data.
///
/// # Safety
/// On a thread of the title's, as at the calls replaced.
unsafe fn common(base: usize) -> f32 {
    let slots: *const Ptr;
    // SAFETY: the thread's own table of static data, as the title reads it.
    unsafe {
        std::arch::asm!("mov {}, gs:[0x58]", out(reg) slots, options(nostack, preserves_flags, readonly));
        let state = field::<u32>(*slots, 0x12D8);
        let offset = if state & 6 != 0 { 0x128 } else { 0xA8 + ((state as usize & 0x20) >> 5 << 7) };
        ((base + at::FACTORS + offset) as *const f32).read_volatile()
    }
}

// The three calls of [`at::SCALAR`] pass a constant 1 as the last argument and
// hold the object in a register: it goes in the argument's place.
#[unsafe(naked)]
unsafe extern "win64" fn ordinary() {
    core::arch::naked_asm!("mov [rsp + 0x50], rbx", "jmp {}", sym scalar::<0>)
}

#[unsafe(naked)]
unsafe extern "win64" fn shared() {
    core::arch::naked_asm!("mov [rsp + 0x50], rdi", "jmp {}", sym scalar::<1>)
}

#[unsafe(naked)]
unsafe extern "win64" fn reselect() {
    core::arch::naked_asm!("mov [rsp + 0x50], r14", "jmp {}", sym scalar::<2>)
}

/// In place of [`at::SCALAR`] at its three calls.
///
/// # Safety
/// As the function's own; `obj` is what the caller chooses a mesh for.
#[allow(clippy::too_many_arguments)]
unsafe extern "win64" fn scalar<const SITE: usize>(
    index: *mut u32,
    fade: *mut i32,
    mesh: Ptr,
    flags: u32,
    shift: u32,
    last: u32,
    distance: f32,
    forced: u32,
    lock: u8,
    obj: Ptr,
) {
    let base = BASE.load(Relaxed);
    // SAFETY: the title's own function and arguments, the last one as it was.
    unsafe {
        let original: Scalar = std::mem::transmute(base + at::SCALAR);
        original(index, fade, mesh, flags, shift, last, distance, forced, lock, 1.0);
        // Only where it went by the distance: not a mesh the pass asks for (4 to 6).
        let least = (flags >> (shift & 31)) & 7;
        let any = least == ANY;
        count(&CAME[SITE]);
        if last == 0 || (least & 4 != 0 && !any) || mesh.is_null() || field::<usize>(mesh, 0x58) == 0 {
            count(&STEP[if last == 0 { 0 } else if least & 4 != 0 && !any { 1 } else { 2 }]);
            return;
        }
        let Some((name, reach)) = plant(base, obj, mesh, last) else {
            count(&STEP[3]);
            return;
        };
        count(&STEP[4]);
        let pass = (shift / 3).min(10) as usize;
        let ask = f32::from_bits(match PASS_ASK[pass].load(Relaxed) {
            0 => ASK.load(Relaxed),
            given => given,
        });
        let own = field::<[f32; 4]>(mesh, 0x70);
        let common = common(base);
        if (ask > 1.0 || ask > 0.0 && PASS_ASK[pass].load(Relaxed) != 0) && sound(&own, last as usize) && common.is_finite() && common > 0.0 {
            let mut ends = own.map(|v| v * common);
            // The one factor here is all objects': the last mesh reaches farther.
            ends[last as usize] *= reach;
            let ends = stretched(&ends, last as usize, ask);
            let (i, f) = choose(&ends, last as usize, distance, f32::from_bits(FADE.load(Relaxed)));
            let (i, f) = if any { loaded(i, f, last, forced, lock != 0) } else if i < least { (least, -1) } else { (i, f) };
            index.write_unaligned(i);
            fade.write_unaligned(f);
        }
        if TRACE.get().is_some() {
            PASS[pass][index.read_unaligned().min(3) as usize].fetch_add(1, Relaxed);
        }
        if let Some(trace) = TRACE.get() {
            let (i, f) = (index.read_unaligned(), fade.read_unaligned());
            if let Ok(mut trace) = trace.lock() {
                trace.saw(SITE, obj as usize, name, own, last, common, distance, i, f);
            }
        }
    }
}

/// In place of [`at::BOUNDS`]: the meshes an object may be drawn with.
///
/// # Safety
/// As the function's own.
unsafe extern "win64" fn bounds(obj: Ptr, entity: Ptr, pass: Ptr, scale: f32, mask: *mut u16) {
    let base = BASE.load(Relaxed);
    let ask = f32::from_bits(ASK.load(Relaxed));
    // SAFETY: the title's own function and arguments.
    unsafe {
        let original: Bounds = std::mem::transmute(base + at::BOUNDS);
        let last = u32::from(field::<u8>(obj, 0x127) & 3);
        count(&CAME[3]);
        if (ask > 1.0 || reach() > 1.0) && last != 0 && scale.is_finite() && scale > 0.0 {
            let mesh = field::<Ptr>(obj, 8);
            if let Some((_, reach)) = plant(base, obj, mesh, last) {
                let d = field::<[f32; 4]>(mesh, 0x70);
                // What the first mesh's end really grew by: the function knows
                // one factor for all, with the farther reach in it or not. Every
                // answer counts, so none is missing.
                let k = if sound(&d, last as usize) { stretched(&d, last as usize, ask)[0] / d[0] } else { 1.0 };
                let before = mask.read_unaligned();
                let mut also = 0;
                for k in [k, 1.0 / reach] {
                    if k != 1.0 && (scale * k).is_finite() {
                        original(obj, entity, pass, scale * k, mask);
                        also |= mask.read_unaligned() & 31;
                        mask.write_unaligned(before);
                    }
                }
                original(obj, entity, pass, scale, mask);
                mask.write_unaligned(mask.read_unaligned() | also);
                return;
            }
        }
        original(obj, entity, pass, scale, mask);
    }
}

/// In place of a drawable's function that gives its meshes' ends and how wide
/// each change is.
///
/// # Safety
/// As the function's own.
unsafe extern "win64" fn distances<const RVA: usize>(obj: Ptr, out: *mut f32, fades: *mut f32) -> u32 {
    let base = BASE.load(Relaxed);
    // SAFETY: the title's own function and arguments; it has written four
    // floats to each.
    unsafe {
        let original: Draw = std::mem::transmute(base + RVA);
        let last = original(obj, out, fades);
        count(&CAME[4]);
        let asked = f32::from_bits(ASK.load(Relaxed));
        if (asked != 1.0 || reach() != 1.0)
            && (1..=3).contains(&last)
            && let Some((_, reach)) = plant(base, obj, field(obj, 8), last)
            // The title's answer has the farther reach of the last mesh in all of them.
            && let ask = asked / reach
            && ask != 1.0
        {
            let last = last as usize;
            let own = out.cast::<[f32; 4]>().read_unaligned();
            let ends = stretched(&own, last, ask);
            if ends != own {
                let wide = f32::from_bits(FADE.load(Relaxed));
                for i in 0..last {
                    out.add(i).write_unaligned(ends[i]);
                    let gap = ends[i] - if i == 0 { 0.0 } else { ends[i - 1] };
                    fades.add(i).write_unaligned(wide.min(gap * 0.5));
                }
                if let Some(trace) = TRACE.get()
                    && let Ok(mut trace) = trace.lock()
                {
                    trace.given += 1;
                }
            }
        }
        last as u32
    }
}

/// What `LARP_PLANT_TRACE` counts: a change of the mesh of one plant at one
/// call, by the distance it came at.
#[derive(Default)]
struct Trace {
    start: Option<Instant>,
    said: u64,
    asked: [u64; 3],
    given: u64,
    /// (call, object): the mesh, the distance and when, ms.
    seen: HashMap<(usize, usize), (u32, f32, u64)>,
    /// By [`Trace::STEPS`]: changes to a finer mesh coming closer, and to a
    /// coarser one going away.
    finer: [[u32; 7]; 3],
    coarser: [[u32; 7]; 3],
    /// Finer meshes where the change was not faded: a jump.
    jumps: u32,
    kinds: HashMap<u64, ([f32; 4], u32, f32)>,
    told: usize,
}

impl Trace {
    const STEPS: [f32; 6] = [10.0, 20.0, 30.0, 50.0, 80.0, 120.0];

    #[allow(clippy::too_many_arguments)]
    fn saw(&mut self, site: usize, obj: usize, name: u64, own: [f32; 4], last: u32, common: f32, x: f32, mesh: u32, fade: i32) {
        let now = self.start.get_or_insert_with(Instant::now).elapsed().as_millis() as u64;
        self.asked[site] += 1;
        self.kinds.entry(name).or_insert((own, last, common));
        let was = self.seen.insert((site, obj), (mesh, x, now));
        // Seen a moment ago and not far from there: the same plant.
        if let Some((m, d, t)) = was
            && now - t < 500
            && (d - x).abs() < 10.0
            && m != mesh
        {
            let step = Self::STEPS.iter().position(|&s| x < s).unwrap_or(Self::STEPS.len());
            if mesh < m {
                self.finer[site][step] += 1;
                self.jumps += u32::from(fade == -1);
            } else {
                self.coarser[site][step] += 1;
            }
        }
        if now - self.said >= 15_000 {
            self.said = now;
            tracing::info!(
                asked = ?self.asked,
                given = self.given,
                finer = ?self.finer,
                coarser = ?self.coarser,
                jumps = self.jumps,
                kinds = self.kinds.len(),
                "plant models: changes in 15 s by call and distance (under 10, 20, 30, 50, 80, 120 m, more)"
            );
            if self.kinds.len() > self.told {
                self.told = self.kinds.len();
                let mut kinds: Vec<_> = self.kinds.iter().collect();
                kinds.sort_by_key(|(name, _)| **name);
                for part in kinds.chunks(40) {
                    let text: Vec<String> = part.iter().map(|(n, (d, last, c))| format!("{n:016x}:{:?}*{c:.2}", &d[..=*last as usize])).collect();
                    tracing::info!("plant models: kinds {}", text.join(" "));
                }
            }
            self.seen.retain(|_, v| now - v.2 < 2_000);
            (self.asked, self.given, self.finer, self.coarser, self.jumps) = Default::default();
        }
    }
}

/// The factor a test asks for while the game runs ([`larp_core::live`]).
pub(super) fn live() {
    if let Some(ask) = larp_core::live::value("LARP_PLANT_MODELS") {
        ASK.store(ask.max(1.0).to_bits(), Relaxed);
        for (i, to) in PASS_ASK.iter().enumerate() {
            let name = ["PASS_0", "PASS_1", "PASS_2", "PASS_3", "PASS_4", "PASS_5", "PASS_6", "PASS_7", "PASS_8", "PASS_9", "PASS_10"][i];
            to.store(larp_core::live::value(name).unwrap_or(0.0).to_bits(), Relaxed);
        }
    }
}

/// Puts it in place in the image at `base`, if it is the build it is known in.
/// Call before the title runs.
pub(crate) fn install(hash: &str, base: usize) {
    let var = |name: &str| std::env::var(name).ok();
    let ask = parse(var("LARP_PLANT_MODELS").as_deref(), super::plants::MODELS);
    let fade = parse_fade(var("LARP_PLANT_MODELS_FADE").as_deref());
    let trace = var("LARP_PLANT_TRACE").is_some_and(|v| v.trim() == "1");
    // With the farther reach the meshes would change farther away too, but not
    // for every pass alike.
    let reaches = super::plants::REACHES.load(Relaxed);
    if ask <= 1.0 && !reaches && !trace {
        tracing::info!("plant models: meshes change where the game has it (LARP_PLANT_MODELS)");
        return;
    }
    if hash != super::RETAIL_BUILD {
        tracing::warn!("plant models: not known in this build, left alone");
        return;
    }
    // SAFETY (all below): inside the exact image, mapped at `base`, no title
    // thread yet; every place is compared before it is changed.
    let is = |rva: usize, code: &[u8]| unsafe { std::slice::from_raw_parts((base + rva) as Ptr, code.len()) } == code;
    let slot = |rva: usize| unsafe { ((base + rva) as *const usize).read_unaligned() } - base;
    if let Some((rva, _)) = at::GUARDS.iter().find(|(rva, code)| !is(*rva, code)) {
        tracing::warn!("plant models: unexpected code at {rva:#x}, left alone");
        return;
    }
    if let Some((rva, _)) = at::SLOTS.iter().find(|&&(rva, function)| slot(rva) != function) {
        tracing::warn!("plant models: unexpected function in the table at {rva:#x}, left alone");
        return;
    }
    let calls = [
        (at::ORDINARY, ordinary as *const () as usize),
        (at::SHARED, shared as *const () as usize),
        (at::RESELECT, reselect as *const () as usize),
        (at::BOUNDS_CALLS[0], bounds as *const () as usize),
        (at::BOUNDS_CALLS[1], bounds as *const () as usize),
    ];
    if let Some(((rva, _), _)) = calls.iter().find(|((rva, code), _)| !is(*rva, code)) {
        tracing::warn!("plant models: unexpected call at {rva:#x}, left alone");
        return;
    }
    if trace {
        std::thread::spawn(|| loop {
            std::thread::sleep(std::time::Duration::from_secs(10));
            tracing::info!(came = ?CAME.each_ref().map(|c| c.swap(0, Relaxed)), no = ?NO.each_ref().map(|c| c.swap(0, Relaxed)), step = ?STEP.each_ref().map(|c| c.swap(0, Relaxed)), pass = ?PASS.each_ref().map(|p| p.each_ref().map(|c| c.swap(0, Relaxed))), "plant models: calls in 10 s and where they were not a plant's");
        });
    }
    BASE.store(base, Relaxed);
    ASK.store(ask.to_bits(), Relaxed);
    // For a look at what a change is worth: the factors in turn, 6 s each, with the camera held still.
    if trace && let Some(turns) = var("LARP_PLANT_TURNS") {
        std::thread::spawn(move || {
            for turn in turns.split(',').cycle() {
                for part in turn.split(';') {
                    match part.split_once('=') {
                        Some(("far", v)) => super::plants::TEST.store(parse(Some(v), 1.0).to_bits(), Relaxed),
                        Some((key, v)) if v.parse().is_ok_and(|v| larp_hle::settings::choose_now(key, v)) => {}
                        Some(_) => tracing::warn!("plant models: no such choice: {part}"),
                        None => ASK.store(parse(Some(part), 1.0).to_bits(), Relaxed),
                    }
                }
                tracing::info!("plant models: turn {turn}");
                std::thread::sleep(std::time::Duration::from_secs(6));
            }
        });
    }
    FADE.store(fade.to_bits(), Relaxed);
    if trace {
        let _ = TRACE.set(Mutex::default());
    }
    for ((rva, code), hook) in calls {
        if let Err(e) = unsafe { larp_loader::call_site(base + rva, &code, hook) } {
            // The hooks already in agree with the title at a factor of 1.
            ASK.store(1f32.to_bits(), Relaxed);
            tracing::warn!("plant models: left alone, the call at {rva:#x} could not be changed: {e}");
            return;
        }
    }
    for (rva, function) in at::SLOTS {
        let hook = if function == at::DRAW { distances::<{ at::DRAW }> as *const () as usize } else { distances::<{ at::DRAW_ALT }> as *const () as usize };
        if let Err(e) = unsafe { larp_loader::patch(base + rva, &(base + function).to_le_bytes(), &hook.to_le_bytes()) } {
            ASK.store(1f32.to_bits(), Relaxed);
            tracing::warn!("plant models: left alone, the table at {rva:#x} could not be changed: {e}");
            return;
        }
    }
    tracing::info!(
        "plant models: trees and plants keep their finer models up to {ask} times as far, up to the flat picture (LARP_PLANT_MODELS=0: the game's own), \
         and change over up to {fade} m (LARP_PLANT_MODELS_FADE)"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mesh_that_is_not_loaded_is_not_chosen() {
        assert_eq!(loaded(0, 100, 3, 0, false), (0, 100));
        assert_eq!(loaded(0, 100, 3, 1, false), (1, -1));
        assert_eq!(loaded(2, 100, 3, 1, false), (2, 100));
        assert_eq!(loaded(2, 100, 3, 0, true), (0, -1));
        assert_eq!(loaded(2, 100, 3, 2, true), (2, -1));
        assert_eq!(loaded(1, 100, 2, 7, false), (2, -1));
    }

    const PALM: [f32; 4] = [18.0, 30.0, 45.0, 9998.0];

    #[test]
    fn meshes_reach_further_in_their_order_and_never_past_the_last() {
        assert_eq!(stretched(&PALM, 3, 1.0), PALM);
        assert_eq!(stretched(&PALM, 3, 2.0), [36.0, 60.0, 90.0, 9998.0]);
        let e = stretched(&[18.0, 30.0, 45.0, 60.0], 3, FULL);
        assert!(sound(&e, 3), "{e:?}");
        assert!(e[0] > 50.0 && e[2] < 60.0 && e[3] == 60.0, "{e:?}");
        // One that already ends near the last is left there.
        assert_eq!(stretched(&[10.0, 10.1, 0.0, 0.0], 1, 4.0)[1], 10.1);
        // Where the title's are grown with the last one's: back to what is asked.
        assert_eq!(stretched(&[36.0, 60.0, 90.0, 9998.0], 3, 0.5), PALM);
        assert_eq!(stretched(&[36.0, 60.0, 90.0, 120.0], 3, 0.75), [27.0, 45.0, 67.5, 120.0]);
        for bad in [[0.0, 1.0, 2.0, 3.0], [f32::NAN, 1.0, 2.0, 3.0], [5.0, 4.0, 6.0, 7.0]] {
            assert_eq!(stretched(&bad, 3, 2.0).map(f32::to_bits), bad.map(f32::to_bits));
        }
        assert_eq!(stretched(&PALM, 0, 2.0), PALM);
    }

    #[test]
    fn at_the_titles_own_values_the_choice_is_the_titles() {
        // As +0xB0760 has it: the first end past the distance, faded over its last 5 m.
        assert_eq!(choose(&PALM, 3, 5.0, OWN), (0, -1));
        assert_eq!(choose(&PALM, 3, 15.5, OWN), (0, 127));
        assert_eq!(choose(&PALM, 3, 18.0, OWN), (1, -1));
        assert_eq!(choose(&PALM, 3, 27.5, OWN), (1, 127));
        assert_eq!(choose(&PALM, 3, 60.0, OWN), (3, -1));
        // Never wider than half of what the mesh has.
        assert_eq!(choose(&PALM, 3, 9.5, 25.0), (0, 240));
        assert_eq!(choose(&PALM, 3, 8.0, 25.0), (0, -1));
    }

    #[test]
    fn the_setting() {
        assert_eq!(parse(None, 3.0), 3.0);
        assert_eq!(parse(Some("title"), 3.0), 1.0);
        assert_eq!(parse(Some("0"), 3.0), 1.0);
        assert_eq!(parse(Some("full"), 3.0), FULL);
        assert_eq!(parse(Some(" 2.5 "), 3.0), 2.5);
        assert_eq!(parse(Some("99"), 3.0), FULL);
        assert_eq!(parse(Some("x"), 3.0), 3.0);
        assert_eq!(parse_fade(None), WIDE);
        assert_eq!(parse_fade(Some("title")), OWN);
        assert_eq!(parse_fade(Some("1")), OWN);
    }

    #[test]
    fn a_change_is_counted_by_its_distance_and_a_jump_apart() {
        let mut t = Trace::default();
        t.saw(0, 1, 7, PALM, 3, 1.0, 19.0, 1, -1);
        t.saw(0, 1, 7, PALM, 3, 1.0, 17.9, 0, 5);
        t.saw(0, 1, 7, PALM, 3, 1.0, 18.1, 1, -1);
        t.saw(0, 1, 7, PALM, 3, 1.0, 12.0, 0, -1);
        // Another plant where one was.
        t.saw(0, 1, 7, PALM, 3, 1.0, 44.0, 2, -1);
        assert_eq!((t.finer[0][1], t.coarser[0][1], t.jumps), (2, 1, 1));
        assert_eq!(t.finer[0].iter().chain(&t.coarser[0]).sum::<u32>(), 3);
    }
}
