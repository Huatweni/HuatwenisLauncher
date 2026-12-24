//! A title can present a 4K interface plane over a 1080p scene. Older builds
//! could halve its storage before drawing, cropping unscaled writes to the
//! top-left quarter. Keep the title dimensions even with LARP_UI_HALF set.
//! The plane compositor already samples the whole surface at output size.

type Size = (u32, u32);

/// Report the first separate interface plane after the window is available.
pub(crate) fn report(target: Size, output: Size) {
    static FIRST: std::sync::Once = std::sync::Once::new();
    FIRST.call_once(|| {
        let window = crate::host::shown_dpi();
        tracing::info!(
            target = ?target,
            output = ?output,
            scale_x = output.0 as f32 / target.0.max(1) as f32,
            scale_y = output.1 as f32 / target.1.max(1) as f32,
            dpi = ?window.map(|(dpi, _)| dpi),
            client_height = ?window.map(|(_, h)| h),
            shared_pool = ?crate::cardmem::alias_share_snapshot(),
            legacy_override = std::env::var_os("LARP_UI_HALF").is_some(),
            "interface targets: original size, scaled at presentation (LARP_UI_HALF ignored)"
        );
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHILD: &str = "LARP_TEST_UI_HALF_CHILD";

    fn made(flags: u32) -> Size {
        let words: [u32; 14] = [3, 0, 0, 0, 3840, 0, 2160, 1 | 1 << 16, 28, 1, 0, 0, flags, 0];
        let texture = crate::resource::title_texture_for_test(&words).expect("a 4K interface target");
        // SAFETY: the live texture owns its description.
        let desc = unsafe { texture.GetDesc() };
        (desc.Width as u32, desc.Height)
    }

    #[test]
    #[ignore = "requires D3D12"]
    fn d3d12_ui_half_keeps_4k_targets_on_a_shared_pool_at_1080p() {
        // Isolate the per-process output and pool policy from other tests.
        if std::env::var_os(CHILD).is_none() {
            let status = std::process::Command::new(std::env::current_exe().expect("test executable"))
                .args([
                    "--exact",
                    "ui_half::tests::d3d12_ui_half_keeps_4k_targets_on_a_shared_pool_at_1080p",
                    "--ignored",
                    "--test-threads=1",
                ])
                .env(CHILD, "1")
                .env("LARP_ALIAS_SHARE", "1")
                .env("LARP_UI_HALF", "1")
                .env_remove("LARP_EXPERIMENTAL_VIRTUAL_HUD")
                .status()
                .expect("child test run");
            assert!(status.success());
            return;
        }
        let hd = (1920, 1080);
        crate::output_mode::set_present_size(hd.0, hd.1);
        crate::host::host().expect("a D3D12 device");
        assert!(crate::cardmem::share_pool());
        let target = made(5); // render target + unordered access
        assert_eq!(target, (3840, 2160));
        assert_eq!(made(1), target, "attachments keep the same extent");
        assert_eq!(crate::output_mode::for_planes(hd, std::iter::once(target)), hd);
    }
}
