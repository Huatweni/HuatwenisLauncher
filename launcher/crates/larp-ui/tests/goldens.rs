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
        "11a346d671d6e57eb3799332fb590b9b9914e1241af3ffdf9b7458baf1ffc737",
    ),
    (
        Scene::LauncherGraphics,
        "80f53a74f8d35056a2bb57657568c6cc90b3d947e0e5426c68afa2511f354e71",
    ),
    (
        Scene::IngameQuicksheetHud,
        "6243938c17cd60908523af749642b8a77670c5df877031cc84bad3703dc4f99c",
    ),
    (
        Scene::IngameCompactHud,
        "5851e1e30538cbebe7153ad471b1ba7cb991ca52fae6dde6421b7b2c1dd9d72d",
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
