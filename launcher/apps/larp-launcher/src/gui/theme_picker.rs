use super::paint::*;
use super::*;
use larp_settings::theme::{Palette, palette};

// Translate the launcher's original paint tokens after layout, preserving opacity.
fn tint(color: Rgba, theme: &Palette) -> Rgba {
    let rgb = match color.with_alpha(255) {
        WHITE => theme.text,
        SUB => theme.muted,
        CYAN => theme.accent,
        PINK => theme.secondary,
        DARK => theme.on_accent,
        PANEL => theme.surface,
        LINE => theme.border,
        BASE => theme.bg,
        ALERT => {
            return Rgba::hex(theme.surface)
                .mix_srgb(Rgba::hex(theme.secondary), 0.12)
                .with_alpha(color.a);
        }
        c if GRAD.contains(&c) => {
            let [a, b] = [theme.accent, theme.secondary].map(Rgba::hex);
            return (if c == GRAD[0] {
                a
            } else if c == GRAD[1] {
                a.mix_srgb(b, 0.5)
            } else {
                b
            })
            .with_alpha(color.a);
        }
        c if [
            0x36314c, 0x14353e, 0x193846, 0x173040, 0x2a2542, 0x232c4a, 0x15303c,
        ]
        .map(Rgba::hex)
        .contains(&c) =>
        {
            theme.raised
        }
        c if c == Rgba::hex(0x5be49b) && theme.id == "light" => 0x13794d,
        _ => return color,
    };
    Rgba::hex(rgb).with_alpha(color.a)
}

pub(super) fn apply(packet: &mut FramePacket, id: &str) {
    let theme = palette(id);
    packet.map_colors(|c| tint(c, theme));
}

#[test]
fn palette_preserves_alpha_and_picker_values() {
    for &(id, _) in larp_settings::theme::CHOICES {
        let t = palette(id);
        assert_eq!(t.id, id);
        assert_eq!(
            tint(CYAN.with_alpha(73), t),
            Rgba::hex(t.accent).with_alpha(73)
        );
        assert_eq!(tint(WHITE, t), Rgba::hex(t.text));
    }
}
