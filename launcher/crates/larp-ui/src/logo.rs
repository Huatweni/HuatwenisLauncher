//! The launcher's logo and the slanted button shapes, drawn with the glyph path.
//!
//! The UI shaders have no picture primitive, only coverage masks from the glyph atlas. Any
//! colour is a mix of the corners of the RGB cube, so the logo is baked into one mask per
//! corner colour; stacked with normal blending they give back the exact picture.
//!
//! This file is the same in `crates/larp-ui` and `launcher/crates/larp-ui`, except for the
//! asset path.
use crate::theme::Rgba;

pub const LOGO_W: u32 = 256;
static LOGO: &[u8] = include_bytes!("../../../assets/logo-256.rgba");

/// Width over height of the logo.
pub fn logo_aspect() -> f32 {
    LOGO_W as f32 / logo_h() as f32
}
fn logo_h() -> u32 {
    (LOGO.len() / 4) as u32 / LOGO_W
}

/// Layer colours, bottom to top. 254 and 1 keep them apart from the theme tokens, which are
/// recoloured after layout.
pub const LAYERS: [Rgba; 8] = [
    Rgba::hex(0x000001),
    Rgba::hex(0xfe0000),
    Rgba::hex(0x00fe00),
    Rgba::hex(0x0000fe),
    Rgba::hex(0xfefe00),
    Rgba::hex(0xfe00fe),
    Rgba::hex(0x00fefe),
    Rgba::hex(0xfefefe),
];

/// A cached mask: what it is and its size in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mask {
    /// One layer of the logo.
    Logo { layer: u8, w: u32, h: u32 },
    /// A solid "/" parallelogram whose top edge starts `k` to the right.
    Slant { w: u32, h: u32, k: u32 },
    /// The outline of a parallelogram, `t` quarter pixels thick.
    Frame { w: u32, h: u32, k: u32, t: u32 },
    /// A soft glow reaching `pad` pixels out of a `w` x `h` parallelogram.
    Glow { w: u32, h: u32, k: u32, pad: u32 },
}

impl Mask {
    pub fn size(self) -> (u32, u32) {
        match self {
            Mask::Logo { w, h, .. } | Mask::Slant { w, h, .. } | Mask::Frame { w, h, .. } => (w, h),
            Mask::Glow { w, h, pad, .. } => (w + 2 * pad, h + 2 * pad),
        }
    }
    /// Coverage bytes, already bent so the shader's text gamma cancels out.
    pub fn bake(self) -> Vec<u8> {
        let (w, h) = self.size();
        if let Mask::Logo { layer, .. } = self {
            return logo_layer(layer as usize, w, h);
        }
        let mut out = Vec::with_capacity((w * h) as usize);
        for j in 0..h {
            for i in 0..w {
                let (x, y) = (i as f32 + 0.5, j as f32 + 0.5);
                out.push(encode(match self {
                    Mask::Slant { w, h, k } => {
                        let left = k as f32 * (1. - y / h as f32);
                        let right = left + (w - k) as f32;
                        (x - left + 0.5).clamp(0., 1.) * (right - x + 0.5).clamp(0., 1.)
                    }
                    Mask::Frame { w, h, k, t } => {
                        let d = distance(x, y, w as f32, h as f32, k as f32);
                        (0.5 - d).clamp(0., 1.) * (d + t as f32 / 4. + 0.5).clamp(0., 1.)
                    }
                    Mask::Glow { w, h, k, pad } => {
                        let p = pad as f32;
                        let d = distance(x - p, y - p, w as f32, h as f32, k as f32);
                        let g = (1. - d.max(0.) / p).clamp(0., 1.);
                        g * g * g
                    }
                    Mask::Logo { .. } => 0.,
                }));
            }
        }
        out
    }
}

fn encode(coverage: f32) -> u8 {
    let gamma = crate::shade::UiParams::default().text_gamma;
    (coverage.clamp(0., 1.).powf(1. / gamma) * 255.).round() as u8
}

/// Signed distance to a `w` x `h` parallelogram whose top edge starts `k` to the right.
fn distance(x: f32, y: f32, w: f32, h: f32, k: f32) -> f32 {
    let v = [[k, 0.], [w, 0.], [w - k, h], [0., h]];
    let mut best = f32::MAX;
    let mut inside = true;
    for i in 0..4 {
        let (a, b) = (v[i], v[(i + 1) % 4]);
        let e = [b[0] - a[0], b[1] - a[1]];
        let q = [x - a[0], y - a[1]];
        inside &= e[0] * q[1] - e[1] * q[0] >= 0.;
        let t = ((q[0] * e[0] + q[1] * e[1]) / (e[0] * e[0] + e[1] * e[1]).max(1e-6)).clamp(0., 1.);
        best = best.min((q[0] - e[0] * t).hypot(q[1] - e[1] * t));
    }
    if inside { -best } else { best }
}

/// The logo at `w` x `h`: premultiplied linear colour, averaged over the covered texels.
fn resampled(w: u32, h: u32) -> Vec<[f32; 4]> {
    let lut = crate::shade::srgb_decode_lut();
    let (sw, sh) = (LOGO_W, logo_h());
    let span = |i: u32, n: u32, s: u32| {
        let (a, b) = (i as f32 * s as f32 / n as f32, (i + 1) as f32 * s as f32 / n as f32);
        // At least one texel wide, so an enlarged logo is smooth instead of blocky.
        let grow = (1. - (b - a)).max(0.) * 0.5;
        (a - grow, b + grow)
    };
    let mut out = Vec::with_capacity((w * h) as usize);
    for j in 0..h {
        let (y0, y1) = span(j, h, sh);
        for i in 0..w {
            let (x0, x1) = span(i, w, sw);
            let (mut sum, mut area) = ([0f32; 4], 0f32);
            for ty in y0.floor() as i32..y1.ceil() as i32 {
                let wy = (y1.min(ty as f32 + 1.) - y0.max(ty as f32)).max(0.);
                for tx in x0.floor() as i32..x1.ceil() as i32 {
                    let k = wy * (x1.min(tx as f32 + 1.) - x0.max(tx as f32)).max(0.);
                    area += k;
                    if tx < 0 || ty < 0 || tx >= sw as i32 || ty >= sh as i32 {
                        continue;
                    }
                    let at = (ty as usize * sw as usize + tx as usize) * 4;
                    let a = LOGO[at + 3] as f32 / 255. * k;
                    for c in 0..3 {
                        sum[c] += lut[LOGO[at + c] as usize] * a;
                    }
                    sum[3] += a;
                }
            }
            out.push(sum.map(|v| v / area.max(1e-6)));
        }
    }
    out
}

/// How much of each layer colour a premultiplied linear pixel needs (sums to its alpha).
fn weights(p: [f32; 4]) -> [f32; 8] {
    let a = p[3].min(1.);
    let c: [f32; 3] = std::array::from_fn(|i| p[i].clamp(0., a));
    let mut order = [0usize, 1, 2];
    order.sort_by(|&i, &j| c[j].total_cmp(&c[i]));
    let [hi, mid, lo] = order;
    // Index of a cube corner from its channels: see LAYERS.
    let corner = |bits: u8| [0usize, 1, 2, 4, 3, 5, 6, 7][bits as usize];
    let mut w = [0f32; 8];
    w[0] = a - c[hi];
    w[corner(1 << hi)] += c[hi] - c[mid];
    w[corner(1 << hi | 1 << mid)] += c[mid] - c[lo];
    w[7] += c[lo];
    w
}

fn logo_layer(layer: usize, w: u32, h: u32) -> Vec<u8> {
    resampled(w, h)
        .into_iter()
        .map(|p| {
            let w = weights(p);
            // The layers above cover this one, so make up for what they hide.
            let above: f32 = w[layer + 1..].iter().sum();
            encode(if above >= 0.999 { 0. } else { w[layer] / (1. - above) })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shade::{linear_to_srgb, srgb_to_linear};

    #[test]
    fn layers_give_back_the_picture() {
        let (w, h) = (64, 48);
        let want = resampled(w, h);
        let layers: Vec<Vec<u8>> = (0..8).map(|i| logo_layer(i, w, h)).collect();
        let mut worst = 0f32;
        for (i, p) in want.iter().enumerate() {
            // Over mid grey.
            let bg = 0.2;
            let mut got = [bg; 3];
            for (l, c) in LAYERS.iter().enumerate() {
                let a = (layers[l][i] as f32 / 255.).powf(1.2);
                let c = [c.r, c.g, c.b].map(|v| srgb_to_linear(v as f32 / 255.));
                got = std::array::from_fn(|k| c[k] * a + got[k] * (1. - a));
            }
            for k in 0..3 {
                let full = p[k] + bg * (1. - p[3]);
                worst = worst.max((linear_to_srgb(got[k]) - linear_to_srgb(full)).abs());
            }
        }
        assert!(worst < 0.04, "{worst}");
    }

    #[test]
    fn a_slant_cuts_two_corners_and_keeps_two() {
        let m = Mask::Slant { w: 60, h: 40, k: 10 }.bake();
        let at = |x: usize, y: usize| m[y * 60 + x];
        assert_eq!((at(0, 0), at(59, 39)), (0, 0));
        assert!(at(59, 0) > 200 && at(0, 39) > 200);
        assert_eq!((at(30, 0), at(30, 39)), (255, 255));
    }

    #[test]
    fn parallelogram_distance_signs() {
        assert!(distance(50., 20., 100., 40., 10.) < 0.);
        assert!(distance(1., 1., 100., 40., 10.) > 0.);
        assert!(distance(99., 39., 100., 40., 10.) > 0.);
    }
}
