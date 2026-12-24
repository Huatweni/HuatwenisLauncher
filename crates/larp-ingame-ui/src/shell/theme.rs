//! Recolor the finished overlay once, including glass, text and gradient stops.
//! The launcher is a separate Cargo workspace. Share only its data module.
#[path = "../../../../launcher/crates/larp-settings/src/theme.rs"]
#[allow(dead_code)]
mod shared;

use crate::prewarm;
use larp_ui::theme::{Rgba, vd};
use shared::Palette;
use std::sync::LazyLock;

pub(super) fn current() -> &'static Palette {
    static ACTIVE: LazyLock<Palette> = LazyLock::new(|| {
        let id = std::env::var("LARP_UI_THEME").unwrap_or_default();
        let base = shared::palette(&id);
        std::env::var("LARP_UI_PALETTE").ok()
            .and_then(|text| shared::parse_theme_file(&text, base).ok())
            .filter(|p| p.id.eq_ignore_ascii_case(&id))
            .unwrap_or(*base)
    });
    &ACTIVE
}

pub(super) fn map(color: Rgba, p: &Palette, boot: bool) -> Rgba {
    use vd::*;
    let light = p.id == "light";
    let rgb = match color.with_alpha(255) {
        SURFACE_VOID => p.bg,
        SURFACE_BASE => p.surface,
        SURFACE_RAISED | SURFACE_OVERLAY | SURFACE_HOVER => p.raised,
        TEXT_PRIMARY => p.text,
        TEXT_SECONDARY | TEXT_TERTIARY => p.muted,
        TEXT_DISABLED | BORDER_HAIRLINE | BORDER_STRONG => p.border,
        BORDER_CONTROL | BORDER_CONTROL_GLASS => p.muted,
        FOCUS_RING | ACCENT_CYAN | ACCENT_SUNSET | prewarm::FILL => p.accent,
        ACCENT_MAGENTA | ACCENT_CORAL | prewarm::FILL_END => p.secondary,
        prewarm::FILL_MID => {
            // Average each channel independently.
            (p.accent & p.secondary) + (((p.accent ^ p.secondary) & 0xfefefe) >> 1)
        }
        ON_ACCENT => p.on_accent,
        STATUS_WARNING if light => 0x844700,
        STATUS_DANGER | STATUS_DANGER_TEXT if light => 0xb11b35,
        STATUS_SUCCESS if light => 0x006746,
        STATUS_INFO if light => 0x125ba8,
        STATUS_EXPERIMENTAL if light => 0x703098,
        // The boot heading floats directly over game footage without a plate.
        c if c == Rgba::hex(0xffffff) && !boot => p.text,
        c if c == prewarm::PILL_PLATE.with_alpha(255)
            || c == crate::paint::HUD_GLASS.with_alpha(255) =>
        {
            p.bg
        }
        c if c == Rgba::hex(0xbff7f1) || c == Rgba::hex(0x7ff5e8) => p.accent,
        _ => return color,
    };
    Rgba::hex(rgb).with_alpha(color.a)
}

#[cfg(test)]
mod tests {
    use super::*;
    use larp_ui::theme::contrast_ratio;

    fn verify(id: &str) {
        let p = shared::palette(id);
        assert_eq!(p.id, id);
        let themed = |c| map(c, p, false);
        assert_eq!(
            themed(crate::paint::HUD_GLASS),
            Rgba::hex(p.bg).with_alpha(252)
        );
        assert_eq!(themed(vd::FOCUS_FILL), Rgba::hex(p.accent).with_alpha(26));
        assert_eq!(map(prewarm::FILL, p, true), Rgba::hex(p.accent));
        assert_eq!(map(prewarm::HEADING_INK, p, true), prewarm::HEADING_INK);
        for bg in [vd::SURFACE_VOID, vd::SURFACE_BASE, vd::SURFACE_RAISED] {
            for fg in [vd::TEXT_PRIMARY, vd::TEXT_SECONDARY] {
                assert!(contrast_ratio(themed(fg), themed(bg)) >= 4.5);
            }
        }
        assert!(contrast_ratio(themed(vd::ON_ACCENT), themed(vd::ACCENT_CYAN)) >= 4.5);
    }
    macro_rules! cases {
        ($($id:ident),*) => { $(#[test] fn $id() {verify(stringify!($id));})* }
    }
    cases!(graphite, light, mono, neon, sunset, ocean, candy);
    #[test]
    fn unknown_uses_graphite() {
        assert_eq!(shared::palette("unknown").id, "graphite");
    }
}
