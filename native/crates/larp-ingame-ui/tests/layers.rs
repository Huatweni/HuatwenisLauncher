//! The strips a host without a picture of the game gets ([`larp_ui::layer`]) are what the plain painter makes.
use larp_ingame_ui::showcase::frames;
use larp_ui::layer::{Layers, Strip};
use larp_ui::primitives::OutputSpec;
use larp_ui::raster::{Image, render};
use larp_ui::shade::UiParams;
use larp_ui::text::{ATLAS_SIZE, TextSystem};
use std::sync::Arc;

const SIZE: [u32; 2] = [1280, 720];

fn flat(strips: &[Arc<Strip>]) -> Vec<u32> {
    let mut all = vec![0; (SIZE[0] * SIZE[1]) as usize];
    for s in strips {
        for (y, row) in s.texels.chunks_exact(s.size[0] as usize).enumerate() {
            let at = ((s.at[1] as usize + y) * SIZE[0] as usize) + s.at[0] as usize;
            for (to, &over) in all[at..at + row.len()].iter_mut().zip(row) {
                let left = 255 - (over >> 24);
                *to = (0..4).fold(0, |t, c| {
                    let part = |v: u32| v >> (8 * c) & 255;
                    t | (part(over) + (part(*to) * left + 127) / 255).min(255) << (8 * c)
                });
            }
        }
    }
    all
}

#[test]
fn what_covers_all_has_the_plain_painters_colours() {
    let mut text = TextSystem::new();
    let states = frames(OutputSpec::new(SIZE[0], SIZE[1], 1), &mut text).unwrap();
    for (name, packet) in &states {
        let black = Image { width: SIZE[0], height: SIZE[1], rgba: [0, 0, 0, 255].repeat((SIZE[0] * SIZE[1]) as usize) };
        let image = render(packet, &black, text.atlas().pixels(), ATLAS_SIZE, UiParams::default());
        let strips = Layers::default().paint(packet, text.atlas().pixels(), ATLAS_SIZE, 1, 4);
        let ours = flat(&strips);
        let (mut solid, mut worst, mut wrong) = (0u32, 0i32, 0u32);
        for (t, there) in ours.iter().zip(image.rgba.chunks_exact(4)) {
            if t >> 24 < 254 {
                continue;
            }
            solid += 1;
            let far = (0..3).map(|c| ((t >> (16 - 8 * c) & 255) as i32 - i32::from(there[c])).abs()).max().unwrap();
            worst = worst.max(far);
            wrong += u32::from(far > 3);
        }
        println!("{name}: {} strips, {solid} solid texels, at most {worst} apart, {wrong} more than 3", strips.len());
        assert!(wrong * 100 <= solid, "{name}: {wrong} of {solid}");
    }
}

#[test]
fn painting_on_is_painting_anew() {
    let mut text = TextSystem::new();
    let states = frames(OutputSpec::new(SIZE[0], SIZE[1], 1), &mut text).unwrap();
    let mut kept = Layers::default();
    for (name, packet) in states.iter().chain(&states) {
        let on = kept.paint(packet, text.atlas().pixels(), ATLAS_SIZE, 1, 3);
        let anew = Layers::default().paint(packet, text.atlas().pixels(), ATLAS_SIZE, 1, 1);
        assert!(flat(&on) == flat(&anew), "{name}");
        let again = kept.paint(packet, text.atlas().pixels(), ATLAS_SIZE, 1, 3);
        assert!(kept.painted() == 0 && on.iter().zip(&again).all(|(a, b)| Arc::ptr_eq(a, b)), "{name}");
    }
}
