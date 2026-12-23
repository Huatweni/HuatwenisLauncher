//! Thin cables that stay whole under an upscaler (`LARP_CABLE_AA`, on by default).
//!
//! The title widens a power line thinner than a pixel to one pixel and fades it by how much of
//! the pixel it covers, so it never breaks into dashes. It takes the pixel from its output size:
//! rendered smaller for an upscaler, a line comes out thinner than a rendered pixel and breaks up
//! and shimmers again. The main camera's cable programs multiply that pixel by the first word
//! here ([`larp_shader::emit::USER_CABLE_AA_SCALE`]). The second
//! ([`larp_shader::emit::USER_CABLE_AA_DITHER`]) halves the noise the deferred ones discard pixels
//! by, which an upscaler takes for detail.
//!
//! After Pina Colada v2.PINA.33 (GPL-3.0) and larp-more-better #682. Without an upscaler both are
//! 1.0 here: the title's own picture.

use std::sync::OnceLock;

fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = !std::env::var("LARP_CABLE_AA")
            .is_ok_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no"));
        tracing::info!(on, "cables: kept a rendered pixel wide under an upscaler (LARP_CABLE_AA)");
        on
    })
}

/// The factor on the pixel's size and the part of the dither kept, for an upscaler from `render`
/// to `output` lines (`None`: none runs).
fn factors(on: bool, lines: Option<(u32, u32)>) -> (f32, f32) {
    match lines {
        Some((render, output)) if on && render > 0 && output > 0 => {
            ((output as f32 / render as f32).clamp(1.0, 4.0), 0.5)
        }
        _ => (1.0, 1.0),
    }
}

/// The two user-data words, as `f32` bits: scale, dither.
pub(crate) fn words() -> (u32, u32) {
    let lines = if crate::dlss::on() { crate::dlss::live_sizes().map(|(r, o)| (r[1], o[1])) } else { None };
    let (scale, dither) = factors(on(), lines);
    (scale.to_bits(), dither.to_bits())
}

#[cfg(test)]
mod tests {
    use super::factors;

    #[test]
    fn cables_follow_the_upscaler_and_are_the_titles_own_without_one() {
        for lines in [None, Some((0, 1440)), Some((720, 0))] {
            assert_eq!(factors(true, lines), (1.0, 1.0));
        }
        assert_eq!(factors(false, Some((720, 1440))), (1.0, 1.0));
        assert_eq!(factors(true, Some((720, 1440))), (2.0, 0.5));
        assert_eq!(factors(true, Some((1440, 1440))), (1.0, 0.5));
        assert_eq!(factors(true, Some((1440, 1080))), (1.0, 0.5), "never thinner than the title's");
        assert_eq!(factors(true, Some((100, 2160))), (4.0, 0.5));
    }
}
