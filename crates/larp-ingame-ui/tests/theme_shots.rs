use larp_ingame_ui::showcase::frames;
use larp_ui::primitives::OutputSpec;
use larp_ui::raster::{Image, render};
use larp_ui::shade::UiParams;
use larp_ui::text::{ATLAS_SIZE, TextSystem};

#[test]
fn hud_and_settings_render_over_gameplay() {
    let (width, height) = (1280, 720);
    let backdrop = Image {
        width,
        height,
        rgba: [61, 85, 99, 255].repeat((width * height) as usize),
    };
    let mut text = TextSystem::new();
    let states = frames(OutputSpec::new(width, height, 1), &mut text).unwrap();
    for (index, file) in [(1, "hud-preview.png"), (4, "menu-preview.png")] {
        let image = render(
            &states[index].1,
            &backdrop,
            text.atlas().pixels(),
            ATLAS_SIZE,
            UiParams::default(),
        );
        let changed = image
            .rgba
            .chunks_exact(4)
            .filter(|pixel| *pixel != [61, 85, 99, 255])
            .count();
        assert!(changed > 1000, "{file}: missing overlay");
        if let Some(dir) = std::env::var_os("LARP_UI_PREVIEW_DIR") {
            larp_ui::soft::write_png(&image, &std::path::PathBuf::from(dir).join(file)).unwrap();
        }
    }
}
