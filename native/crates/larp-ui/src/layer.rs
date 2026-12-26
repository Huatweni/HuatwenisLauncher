//! The overlay as see-through texels, for a host that lays pictures over the game's own and has no
//! picture of the game to paint on: the native way to run the game.
//!
//! The same shapes and colours as [`crate::raster`], without what lies behind. Glass is its tint,
//! and as much of the game as the tint lets through; it is not blurred. A slot is painted in
//! strips, and only those on which something changed are painted again.
use std::sync::Arc;

use crate::primitives::{FramePacket, Kind, QuadInstance, SLOT_BITS, Shape};
use crate::shade::{
    ShadeInputs, UiParams, clamp_luminance, premultiplied_linear, primary_distance, shade, srgb_to_linear, unpack_rgba,
};

/// How many rows of texels a strip has.
pub const STRIP: i32 = 128;

/// Texels at a place of the picture: blue in the lowest byte, green, red, and how much they cover, by which the colours are multiplied.
#[derive(Debug, PartialEq, Eq)]
pub struct Strip {
    pub at: [u32; 2],
    pub size: [u32; 2],
    pub texels: Vec<u32>,
}

/// One quad with the clip it is under: all that its texels depend on, but for the atlas.
#[derive(Clone, Copy, PartialEq)]
struct Drawn {
    quad: QuadInstance,
    clip: [f32; 4],
    /// Its texels: left, top, right, bottom.
    bounds: [i32; 4],
}

#[derive(Default)]
struct Slot {
    drawn: Vec<Drawn>,
    bounds: [i32; 4],
    strips: Vec<Arc<Strip>>,
}

/// What was painted last, to be painted on.
#[derive(Default)]
pub struct Layers {
    slots: [Slot; 3],
    size: [u32; 2],
    atlas: u64,
    painted: usize,
}

fn meet(a: [i32; 4], b: [i32; 4]) -> [i32; 4] {
    [a[0].max(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].min(b[3])]
}

fn empty(r: [i32; 4]) -> bool {
    r[0] >= r[2] || r[1] >= r[3]
}

fn join(a: [i32; 4], b: [i32; 4]) -> [i32; 4] {
    if empty(a) {
        b
    } else if empty(b) {
        a
    } else {
        [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
    }
}

impl Layers {
    /// Nothing is painted, and nothing is kept.
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// How many strips the last call painted.
    pub fn painted(&self) -> usize {
        self.painted
    }

    /// The strips of what `packet` draws, the lowest first. A strip nothing changed on is the very one of the call before.
    /// `atlas_kind`: another one than before: the letters lie elsewhere. `threads`: so many paint at the most.
    pub fn paint(&mut self, packet: &FramePacket, atlas: &[u8], atlas_size: u32, atlas_kind: u64, threads: usize) -> Vec<Arc<Strip>> {
        let size = [packet.width(), packet.height()];
        if self.size != size || self.atlas != atlas_kind {
            self.clear();
            (self.size, self.atlas) = (size, atlas_kind);
        }
        let all = [0, 0, size[0] as i32, size[1] as i32];
        let mut jobs = Vec::new();
        for (n, (range, bit)) in packet.ranges().iter().zip(SLOT_BITS).enumerate() {
            let slot = &mut self.slots[n];
            let quads = &packet.quads()[range.start as usize..(range.start + range.len) as usize];
            let shown = packet.slot_mask() & bit != 0;
            let drawn: Vec<Drawn> = quads
                .iter()
                .filter(|q| shown && q.opacity > 0)
                .filter_map(|q| {
                    let clip = packet.clips()[q.clip as usize];
                    let room = [clip[0].floor() as i32, clip[1].floor() as i32, clip[2].ceil() as i32, clip[3].ceil() as i32];
                    let bounds = meet(meet(q.raster_bounds(), room), all);
                    // (The number of the clip says nothing: what it is does.)
                    let quad = QuadInstance { clip: 0, ..*q };
                    (!empty(bounds)).then_some(Drawn { quad, clip, bounds })
                })
                .collect();
            let bounds = drawn.iter().fold([0; 4], |a, d| join(a, d.bounds));
            let same_room = bounds == slot.bounds;
            if same_room && drawn == slot.drawn {
                continue;
            }
            let (changed, from, to) = changes(&slot.drawn, &drawn);
            let old: Vec<_> = std::mem::take(&mut slot.strips);
            let mut top = bounds[1];
            while top < bounds[3] && !empty(bounds) {
                let room = [bounds[0], top, bounds[2], (top + STRIP).min(bounds[3])];
                let kept = same_room && !changed.iter().chain(&from).chain(&to).any(|&c| !empty(meet(c, room)));
                let i = slot.strips.len();
                if kept && let Some(strip) = old.get(i) {
                    slot.strips.push(strip.clone());
                } else {
                    let strip = Strip {
                        at: [room[0] as u32, room[1] as u32],
                        size: [(room[2] - room[0]) as u32, (room[3] - room[1]) as u32],
                        texels: Vec::new(),
                    };
                    slot.strips.push(Arc::new(strip));
                    jobs.push((n, i, room));
                }
                top += STRIP;
            }
            (slot.drawn, slot.bounds) = (drawn, bounds);
        }
        self.painted = jobs.len();
        if !jobs.is_empty() {
            let encode = encode_table();
            let slots = &self.slots;
            let next = std::sync::atomic::AtomicUsize::new(0);
            let work = || {
                let mut done = Vec::new();
                let mut linear = Vec::new();
                while let Some(&(n, i, room)) = jobs.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                    done.push((n, i, strip(&slots[n].drawn, room, size, atlas, atlas_size, encode, &mut linear)));
                }
                done
            };
            let more = threads.clamp(1, jobs.len()) - 1;
            let done: Vec<_> = std::thread::scope(|s| {
                let others: Vec<_> = (0..more).filter_map(|_| std::thread::Builder::new().name("ui-paint".into()).spawn_scoped(s, work).ok()).collect();
                let mut done = work();
                others.into_iter().for_each(|o| done.extend(o.join().unwrap_or_default()));
                done
            });
            for (n, i, strip) in done {
                self.slots[n].strips[i] = Arc::new(strip);
            }
        }
        self.slots.iter().flat_map(|s| s.strips.iter().filter(|s| !s.texels.is_empty()).cloned()).collect()
    }
}

type Rects = Vec<[i32; 4]>;

/// Where the picture of one list differs from that of the other: quads that are at the same place in both and are another, and those only one has.
fn changes(old: &[Drawn], new: &[Drawn]) -> (Rects, Rects, Rects) {
    let same_from = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let (old, new) = (&old[same_from..], &new[same_from..]);
    let same_to = old.iter().rev().zip(new.iter().rev()).take_while(|(a, b)| a == b).count();
    let (old, new) = (&old[..old.len() - same_to], &new[..new.len() - same_to]);
    if old.len() == new.len() {
        let pairs = old.iter().zip(new).filter(|(a, b)| a != b);
        return (pairs.flat_map(|(a, b)| [a.bounds, b.bounds]).collect(), Vec::new(), Vec::new());
    }
    (Vec::new(), old.iter().map(|d| d.bounds).collect(), new.iter().map(|d| d.bounds).collect())
}

/// Light, a 4095th apart, as sRGB's 0 to 255.
fn encode_table() -> &'static [f32; 4097] {
    static TABLE: std::sync::OnceLock<Box<[f32; 4097]>> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        // (By the square root of the light, so that the dark has as many steps as the bright.)
        let mut table = Box::new([0.0; 4097]);
        for (i, v) in table.iter_mut().enumerate() {
            let root = i as f32 / 4096.0;
            *v = 255.0 * crate::shade::linear_to_srgb(root * root);
        }
        table
    })
}

/// A quad whose texels are one colour but at its edges, or one colour a row.
enum Inner {
    Colour([f32; 4]),
    Glass,
    None,
}

#[allow(clippy::too_many_arguments)]
fn strip(drawn: &[Drawn], room: [i32; 4], viewport: [u32; 2], atlas: &[u8], atlas_size: u32, encode: &[f32; 4097], linear: &mut Vec<[f32; 4]>) -> Strip {
    let (w, h) = ((room[2] - room[0]) as usize, (room[3] - room[1]) as usize);
    linear.clear();
    linear.resize(w * h, [0.0; 4]);
    let params = UiParams::default();
    for d in drawn {
        let b = meet(d.bounds, room);
        if empty(b) {
            continue;
        }
        let q = &d.quad;
        let clips = [d.clip];
        let inputs = ShadeInputs {
            params,
            viewport: [viewport[0] as f32, viewport[1] as f32],
            blur_offset: 0.0,
            clips: &clips,
            atlas,
            atlas_size,
            glass_blur: None,
        };
        let opacity = f32::from(q.opacity) / 255.0;
        let inner = match q.kind() {
            Kind::Solid => Inner::Colour(premultiplied_linear(unpack_rgba(q.color[0])).map(|v| v * opacity)),
            Kind::Border => Inner::Colour([0.0; 4]),
            Kind::Glass => Inner::Glass,
            _ => Inner::None,
        };
        // Of a rounded box, what no edge comes near to: rows between the corners, and of the others what lies between them.
        let plain = q.shape == Shape::RoundRect as u8 && !matches!(inner, Inner::None);
        let round = (0..4).map(|i| q.radius_px(i)).fold(0.0, f32::max);
        let edge = if matches!(q.kind(), Kind::Border | Kind::Glass) { q.stroke.max(0.0) + 1.5 } else { 1.5 };
        for y in b[1]..b[3] {
            let row = &mut linear[(y - room[1]) as usize * w..][..w];
            let py = y as f32 + 0.5;
            let (mut from, mut to) = (b[2], b[2]);
            if plain && py > q.rect[1] + edge && py < q.rect[3] - edge && py >= d.clip[1] && py < d.clip[3] {
                let corner = py < q.rect[1] + round + 1.0 || py > q.rect[3] - round - 1.0;
                let aside = edge + if corner { round } else { 0.0 };
                from = ((q.rect[0] + aside).max(d.clip[0]).ceil() as i32).clamp(b[0], b[2]);
                to = ((q.rect[2] - aside).min(d.clip[2]).floor() as i32).clamp(from, b[2]);
            }
            for (left, right) in [(b[0], from), (to, b[2])] {
                for x in left..right {
                    let p = [x as f32 + 0.5, py];
                    let o = texel(d, &inputs, p, opacity);
                    if o[3] > 0.0 || o[0] > 0.0 {
                        over(&mut row[(x - room[0]) as usize], o);
                    }
                }
            }
            if from < to {
                let colour = match inner {
                    Inner::Colour(c) => c,
                    _ => glass(q, py, &params, None).map(|v| v * opacity),
                };
                if colour[3] > 0.0 {
                    let inv = 1.0 - colour[3];
                    for t in &mut row[(from - room[0]) as usize..(to - room[0]) as usize] {
                        *t = std::array::from_fn(|c| colour[c] + t[c] * inv);
                    }
                }
            }
        }
    }
    let texels = linear.iter().map(|t| pack(*t, encode)).collect();
    Strip { at: [room[0] as u32, room[1] as u32], size: [w as u32, h as u32], texels }
}

fn over(under: &mut [f32; 4], o: [f32; 4]) {
    let inv = 1.0 - o[3];
    *under = std::array::from_fn(|c| o[c] + under[c] * inv);
}

fn texel(d: &Drawn, inputs: &ShadeInputs, p: [f32; 2], opacity: f32) -> [f32; 4] {
    let q = &d.quad;
    if q.kind() == Kind::Glyph {
        return shade(q, inputs, p, 0.0, 1.0);
    }
    let far = primary_distance(q, p);
    // How fast the distance grows from one texel to the next, as the card has it: about one, more where the edge is slanted.
    let ddx = primary_distance(q, [p[0] + 1.0, p[1]]) - far;
    let ddy = primary_distance(q, [p[0], p[1] + 1.0]) - far;
    let width = ddx.abs() + ddy.abs();
    if q.kind() != Kind::Glass {
        return shade(q, inputs, p, far, width);
    }
    let c = d.clip;
    if !(p[0] >= c[0] && p[1] >= c[1] && p[0] < c[2] && p[1] < c[3]) {
        return [0.0; 4];
    }
    glass(q, p[1], &inputs.params, Some((far, width))).map(|v| v * opacity)
}

/// Glass at a height; `edge`: how far from its edge, and how wide that is in distances.
fn glass(q: &QuadInstance, y: f32, params: &UiParams, edge: Option<(f32, f32)>) -> [f32; 4] {
    let part = |v: f32| v.clamp(0.0, 1.0);
    let height = (q.rect[3] - q.rect[1]).max(1.0);
    let down = (y - q.rect[1]) / height;
    let sheen = f32::from(q.sheen) / 255.0;
    let wash = part(1.0 - down / params.sheen_band);
    let tint = unpack_rgba(q.color[0]);
    // What is let through is as dark as the glass makes it, and not painted here: it is what does not cover.
    let through = (1.0 - tint[3]) * q.param.clamp(0.0, 1.0);
    let white = sheen * 0.5 * wash * wash;
    let mut colour: [f32; 3] = std::array::from_fn(|i| srgb_to_linear(tint[i]) * tint[3] * (1.0 - white) + white);
    colour = clamp_luminance(colour, params.lum_max);
    let mut covers = 1.0 - through * (1.0 - white);
    let Some((far, width)) = edge else { return [colour[0], colour[1], colour[2], covers] };
    let width = width.max(1e-3);
    let there = part(0.5 - far / width);
    let rim = part(there - part(0.5 - (far + q.stroke) / width));
    let light = unpack_rgba(q.color[1]);
    let much = rim * crate::shade::rim_alpha(light[3], sheen, part(1.0 - down / params.rim_band), params);
    colour = std::array::from_fn(|i| colour[i] * (1.0 - much) + srgb_to_linear(light[i]) * much);
    covers = covers * (1.0 - much) + much;
    [colour[0] * there, colour[1] * there, colour[2] * there, covers * there]
}

/// Light, multiplied by how much it covers, as a texel.
fn pack(t: [f32; 4], encode: &[f32; 4097]) -> u32 {
    let a = t[3].min(1.0);
    if a <= 0.001 {
        return 0;
    }
    let part = |v: f32| {
        let root = (v / a).clamp(0.0, 1.0).sqrt() * 4096.0;
        (encode[(root + 0.5) as usize] * a + 0.5) as u32
    };
    ((a * 255.0 + 0.5) as u32) << 24 | part(t[0]) << 16 | part(t[1]) << 8 | part(t[2])
}
