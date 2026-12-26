//! The two cats that walk on a progress bar, as rounded boxes, and those boxes as texels for windows without the painter of the overlay.
//! Free of dependencies: `apps/larp/src/native/window.rs` takes this file as it is.
#![allow(dead_code)]

/// What a box is filled with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ink {
    Rgb(u32),
    /// The collar of the black cat, or of the white one: the two colours of the theme.
    Collar { black: bool },
}

/// Left, top, width, height; how round; and with what.
pub type Draw<'a> = dyn FnMut([f32; 4], f32, Ink) + 'a;

/// So high above the floor they and their heart come.
pub const HIGH: f32 = 52.0;
/// They stay so far inside the bar's ends.
const INSIDE: f32 = 48.0;

// Coordinates relative to the paws. Mirror the leading cat as it turns.
pub fn cat(draw_box: &mut Draw, x: f32, floor: f32, facing: f32, phase: f32, sit: f32, black: bool) {
    let coat = Ink::Rgb(if black { 0x141421 } else { 0xfffcf8 });
    let far = Ink::Rgb(if black { 0x474658 } else { 0xb9c2d6 });
    let eye = Ink::Rgb(if black { 0xffdb79 } else { 0x202136 });
    let mut draw = |dx: f32, dy: f32, w: f32, h: f32, ink| {
        let w = w * facing.abs();
        draw_box([x + dx * facing - w * 0.5, floor + dy, w, h], 0.5 * w.min(h), ink);
    };
    let walk = 1.0 - sit;
    let back = -14.0 - 1.7 * phase.sin().abs() * walk;
    for i in 0..15 {
        let k = i as f32 / 14.0;
        let y = back + 2.0 - 13.0 * k * walk + 9.0 * k * sit;
        draw(-9.0 - 13.0 * k + (phase * 0.5 - k * 3.0).sin() * k * 3.0, y, 4.0, 4.0, coat);
    }
    for (side, ink) in [(-1.0, far), (1.0, coat)] {
        for leg in [-1.0, 1.0] {
            let stride = side * leg * walk;
            let lift = (stride * phase.cos()).max(0.0) * 4.0;
            for i in 0..6 {
                let t = i as f32 / 5.0;
                let dx = leg * 7.0 + side + stride * t * phase.sin() * 6.0;
                draw(dx, (back + 4.0) * (1.0 - t) - (4.0 + lift) * t, 4.5, 4.0, ink);
            }
        }
    }
    draw(-1.0 - 3.0 * sit, back, 23.0 - sit * 7.0, 12.0 + sit * 6.0, coat);
    draw(5.0, back - sit * 4.0, 12.0, 12.0 + sit * 4.0, coat);
    let head = back - 6.0 - sit * 4.0;
    draw(11.0, head, 17.0, 14.0, coat);
    for ear in [5.0, 16.0] {
        for i in 0..4 {
            draw(ear, head - 4.0 + i as f32, 2.0 + 1.4 * i as f32, 4.0, coat);
        }
        draw(ear, head - 2.0, 2.2, 3.0, Ink::Rgb(0xf19aa7));
    }
    draw(14.5, head + 4.0, 2.6 + sit * 1.6, 3.6 - sit * 2.0, eye);
    draw(19.0, head + 7.0, 3.0, 2.6, Ink::Rgb(0xff889a));
    draw(8.0, head + 12.0, 10.0, 2.0, Ink::Collar { black });
}

/// Both of them on a bar from `left` on and `width` wide whose upper edge is `floor`. `fill`: how full it is; `phase`: of their steps;
/// `over`: how far they are with sitting down once it is full (from nought to one).
pub fn pair(draw: &mut Draw, left: f32, width: f32, floor: f32, fill: f32, phase: f32, over: f32) {
    let sit = (over / 0.45).min(1.0);
    let center = left + INSIDE + (width - 2.0 * INSIDE) * fill;
    let gap = 24.0 - 3.5 * sit;
    cat(draw, center - gap, floor, 1.0, phase, sit, true);
    cat(draw, center + gap, floor, (sit * std::f32::consts::PI).cos(), phase + 1.6, sit, false);
    if sit == 1.0 {
        let red = Ink::Rgb(0xff334f);
        let y = floor - 46.0 + 4.0 * (1.0 - (over - 0.45) / 0.25).max(0.0);
        for side in [-1.0, 1.0] {
            draw([center + 3.0 * side - 4.0, y, 8.0, 8.0], 4.0, red);
        }
        for i in 0..7 {
            let half = 7.0 - i as f32;
            draw([center - half, y + 4.0 + i as f32, half * 2.0, 2.0], 1.0, red);
        }
    }
}

/// Both of them as a picture `width` texels wide and [`HIGH`] times `scale` high, their floor at its lower edge: blue in the lowest byte, green, red,
/// and how much it covers, by which the colours are multiplied. `collars`: of the black one, of the white one; `edge`: of a thin line around them,
/// so that each is seen on a ground of its own colour.
pub fn picture(width: usize, scale: f32, collars: [u32; 2], edge: u32, fill: f32, phase: f32, over: f32) -> (usize, Vec<u32>) {
    let height = (HIGH * scale).ceil() as usize;
    let mut texels = vec![[0.0f32; 4]; width * height];
    let mut draw = |[x, y, w, h]: [f32; 4], round: f32, ink: Ink| {
        let [x, y, w, h, round] = [x, y, w, h, round].map(|n| n * scale);
        let rgb = match ink {
            Ink::Rgb(rgb) => rgb,
            Ink::Collar { black } => collars[usize::from(!black)],
        };
        let rgb = [0, 8, 16].map(|shift| (rgb >> shift & 255) as f32);
        let round = round.min(w / 2.0).min(h / 2.0);
        let span = |from: f32, long: f32, most: usize| ((from - 1.0).floor().max(0.0) as usize).min(most)..((from + long + 1.0).ceil().max(0.0) as usize).min(most);
        for row in span(y, h, height) {
            for column in span(x, w, width) {
                let away = |at: usize, from: f32, long: f32| (at as f32 + 0.5 - from - long / 2.0).abs() - (long / 2.0 - round);
                let [dx, dy] = [away(column, x, w), away(row, y, h)];
                let outside = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - round;
                let there = (0.5 - outside).clamp(0.0, 1.0);
                let texel = &mut texels[row * width + column];
                for (i, c) in rgb.into_iter().chain([255.0]).enumerate() {
                    texel[i] = texel[i] * (1.0 - there) + c * there;
                }
            }
        }
    };
    let (wide, floor) = (width as f32 / scale, height as f32 / scale);
    const LINE: f32 = 0.9;
    let mut around = |[x, y, w, h]: [f32; 4], round: f32, _: Ink| draw([x - LINE, y - LINE, w + 2.0 * LINE, h + 2.0 * LINE], round + LINE, Ink::Rgb(edge));
    pair(&mut around, 0.0, wide, floor, fill, phase, over);
    pair(&mut draw, 0.0, wide, floor, fill, phase, over);
    let packed = |t: [f32; 4]| (0..4).fold(0, |all, i| all | (t[i].round() as u32) << (8 * i));
    (height, texels.into_iter().map(packed).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn they_walk_along_and_sit_down_with_a_heart() {
        let of = |fill, over| picture(400, 1.0, [0x00ff00, 0x0000ff], 0x808080, fill, 0.7, over);
        let middle = |(_, texels): &(usize, Vec<u32>)| {
            let there: Vec<_> = texels.iter().enumerate().filter(|(_, t)| **t >> 24 > 128).map(|(i, _)| i % 400).collect();
            assert!(there.len() > 800 && texels.len() == 400 * 52);
            there.iter().sum::<usize>() / there.len()
        };
        let [from, to] = [middle(&of(0.0, 0.0)), middle(&of(1.0, 0.0))];
        assert!((30..70).contains(&from) && (330..370).contains(&to), "{from} {to}");
        let red = |(_, texels): (usize, Vec<u32>)| texels.iter().filter(|t| **t == 0xffff_334f).count();
        assert!(red(of(1.0, 1.0)) > 60 && red(of(1.0, 0.0)) == 0);
    }
}
