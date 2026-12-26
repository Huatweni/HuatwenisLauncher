//! Pictures of the F10 window's tabs (`LARP_UI_PREVIEW_DIR`), drawn with rows of the host's own.
use larp_ingame_ui::input::{InputKind, Key};
use larp_ingame_ui::settings::{Control, value};
use larp_ingame_ui::showcase::{RecordingHost, display_4k};
use larp_ingame_ui::{ExtraRow, Extras, InputEvent, OverlayShell, SettingId, Settings, Tab, When};
use larp_ui::primitives::{FramePacket, OutputSpec};
use larp_ui::raster::{Image, render};
use larp_ui::shade::UiParams;
use larp_ui::text::{ATLAS_SIZE, TextSystem};

fn extra(key: &'static str, label: &str, options: &[&str], value: u16, control: Control, group: &'static str) -> ExtraRow {
    ExtraRow {
        key,
        label: label.into(),
        help: "How far trees and plants keep their finest model. A longer distance keeps them from changing as you come closer and costs the graphics card more.".into(),
        options: options.iter().map(|&o| o.into()).collect(),
        value,
        default: 0,
        control,
        when: When::Start,
        pending: false,
        locked: None,
        group,
    }
}

#[test]
fn every_tab_of_the_window_draws_inside_the_screen() {
    let extras = Extras::new([
        extra("LARP_LOD_SCALE_DEFAULT", "View distance", &["100%", "125%", "150%", "200%"], 1, Control::Choice, ""),
        extra("LARP_PLANT_MODELS", "Tree and plant detail distance", &["Game", "2×", "4×", "8×", "Full"], 3, Control::Choice, ""),
        extra("panel_scale", "Counter size", &["50%", "75%", "100%", "125%", "150%"], 2, Control::Slider, ""),
        extra("tree_quality", "Tree quality", &["Default", "low", "medium", "high", "ultra"], 0, Control::Choice, "Quality"),
        extra("rt_local_shadows", "Ray-traced local shadows", &["Default", "low", "medium", "high"], 2, Control::Choice, "Shadows"),
    ]);
    for (width, height) in [(1920u32, 1080u32), (1280, 720)] {
        let boot = Settings::defaults()
            .with(SettingId::BootHint, value::OFF)
            .with(SettingId::RayReconstruction, value::ON)
            .with(SettingId::Upscaler, 1);
        let mut shell = OverlayShell::new(boot, display_4k(), 0.0);
        let mut host = RecordingHost { extras: extras.clone(), ..RecordingHost::default() };
        let key = |shell: &mut OverlayShell, host: &mut RecordingHost, key, t| {
            for down in [true, false] {
                shell.handle(InputEvent { t, kind: InputKind::Key { key, down } }, host);
            }
        };
        let mut t = 0.1;
        key(&mut shell, &mut host, Key::F10, t);
        let mut text = TextSystem::new();
        let mut packet = FramePacket::with_capacity();
        let backdrop = Image { width, height, rgba: [61, 85, 99, 255].repeat((width * height) as usize) };
        for i in 0..Tab::ALL.len() as u64 - 1 {
            t += 1.0;
            key(&mut shell, &mut host, Key::Down, t);
            t += 1.0;
            shell.tick(t, &mut host);
            shell.build(&mut packet, &mut text, OutputSpec::new(width, height, 1), i + 1).expect("packet");
            if let Some(dir) = std::env::var_os("LARP_UI_PREVIEW_DIR") {
                let image = render(&packet, &backdrop, text.atlas().pixels(), ATLAS_SIZE, UiParams::default());
                let file = format!("f10-{height}-{i}-{}.png", shell.tab().label().to_lowercase());
                larp_ui::soft::write_png(&image, &std::path::PathBuf::from(dir).join(file)).unwrap();
            }
            t += 1.0;
            key(&mut shell, &mut host, Key::Tab, t);
        }
        assert_eq!(shell.tab(), Tab::Quick);
    }
}
