use larp_ui::backdrop;
use larp_ui::primitives::{FramePacket, OutputSpec};
use larp_ui::raster::render;
use larp_ui::shade::UiParams;
use larp_ui::text::{ATLAS_SIZE, TextSystem};
use larp_ui::views::{Scene, SceneState, build};
use sha2::{Digest, Sha256};

const GOLDENS_1080P: [(Scene, &str); 4] = [
    (
        Scene::LauncherHome,
        "a1c5fd7813f41ccecaf14c4ba0b9aa90d2c70e3840a60e544b09778b8d732270",
    ),
    (
        Scene::LauncherGraphics,
        "9f6eca275d190e7b1fab673d78e6205da3d2b0d6ee70f34ad6d62a3ae224fd98",
    ),
    (
        Scene::IngameQuicksheetHud,
        "056330d5dab1f39ef36763d366cf0e715c9a94b4a9db020611570f529cf0e3d4",
    ),
    (
        Scene::IngameCompactHud,
        "1f7874437049b9862c7cc064253a07676f909a3d3671346d3cd2e39302de6a52",
    ),
];

fn rendered_hash(scene: Scene, width: u32, height: u32) -> String {
    let mut text = TextSystem::new();
    let mut packet = FramePacket::with_capacity();
    build(
        scene,
        &mut packet,
        &mut text,
        OutputSpec::new(width, height, 1),
        1,
        &SceneState::default(),
    )
    .unwrap();
    let bg = backdrop::for_scene(scene.is_launcher(), width, height, None);
    let image = render(
        &packet,
        &bg,
        text.atlas().pixels(),
        ATLAS_SIZE,
        UiParams::default(),
    );
    Sha256::digest(&image.rgba)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[test]
fn procedural_1080p_scenes_match_their_goldens() {
    let mismatches: Vec<String> = GOLDENS_1080P
        .iter()
        .filter_map(|(scene, golden)| {
            let actual = rendered_hash(*scene, 1920, 1080);
            (actual != *golden).then(|| format!("{}: {actual}", scene.file_name()))
        })
        .collect();
    assert!(
        mismatches.is_empty(),
        "golden mismatch:\n{}",
        mismatches.join("\n")
    );
}

#[test]
fn rendering_twice_is_bit_identical() {
    assert_eq!(
        rendered_hash(Scene::IngameQuicksheetHud, 640, 360),
        rendered_hash(Scene::IngameQuicksheetHud, 640, 360)
    );
}
