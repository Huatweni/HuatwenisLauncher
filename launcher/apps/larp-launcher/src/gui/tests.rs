#[path = "combinatorial_tests.rs"]
mod combinatorial_tests;

use super::*;
use smoke::{click, fixture, frame};
use std::sync::{Mutex, atomic::AtomicBool};

#[test]
fn driving_switches_roundtrip_independently() {
    for (name, env) in [("driving_detail", "LARP_DRIVING_DETAIL"), ("mip_fade", "LARP_MIP_FADE")] {
        let row = &ROWS[key(name)];
        let mut cfg = LmbConfig::default();
        cfg.graphics.view_distance = "0.80".into();
        assert_eq!((row.get)(&cfg), "on");
        (row.set)(&mut cfg, "off");
        cfg = LmbConfig::parse(&cfg.serialize()).unwrap();
        assert_eq!((row.get)(&cfg), "off");
        assert_eq!(cfg.overrides[env], "0");
        assert_eq!(cfg.graphics.view_distance, "0.80");
        (row.set)(&mut cfg, "on");
        assert!(!cfg.overrides.contains_key(env));
    }
}

#[test]
fn first_person_fov_roundtrip() {
    let row = &ROWS[key("first_person_fov")];
    let mut cfg = LmbConfig::default();
    for (tick, degrees) in [("60", 60), ("120", 120), ("59", 0)] {
        (row.set)(&mut cfg, tick);
        cfg = LmbConfig::parse(&cfg.serialize()).unwrap();
        assert_eq!(cfg.controls.first_person_fov, degrees);
        assert_eq!((row.get)(&cfg), tick);
    }
    assert_eq!(row.label("59"), "Default");
}

fn app(dir: &Path) -> Result<AppState> {
    let mut a = fixture(dir, None, dir.join("art"))?;
    a.save_now("Setup complete", |c| {
        c.meta.setup_done = true;
        Ok(())
    })?;
    a.goto(Page::Home);
    a.until = 0.;
    frame(&mut a)?;
    Ok(a)
}

fn key(name: &str) -> usize {
    rows::index(name)
}

fn row_id(name: &str) -> u32 {
    ROW + key(name) as u32
}

fn show(a: &mut AppState, name: &str) -> Result<()> {
    a.focus = row_id(name);
    a.reveal = true;
    frame(a)?;
    frame(a)
}

fn parts(a: &AppState, id: u32) -> Vec<Part> {
    a.hits.iter().filter(|h| h.node == id).map(|h| h.part).collect()
}

fn saved(a: &AppState) -> Result<LmbConfig> {
    store::load_lmb(&a.root)
}

fn pixel(a: &AppState, x: f32, y: f32) -> [u8; 4] {
    let img = a.software();
    let i = ((y as u32 * img.width + x as u32) * 4) as usize;
    [img.rgba[i], img.rgba[i + 1], img.rgba[i + 2], img.rgba[i + 3]]
}

/// Open a SETTINGS sub tab the way a user does: SETTINGS first, then the sub tab.
fn settings_tab(a: &mut AppState, sub: u32) -> Result<Action> {
    if a.page.tab() != Some(1) {
        click(a, NAV + 1)?;
        frame(a)?;
    }
    click(a, SUB_NAV + sub)
}

/// A main tab is active when its slanted highlight (the theme's text colour) fills it.
fn tab_active(a: &AppState, i: usize) -> bool {
    let Some(r) = a.hits.iter().find(|h| h.node == NAV + i as u32).map(|h| h.rect) else {
        return false;
    };
    let [red, green, blue, _] = pixel(a, r.x + r.w * 0.12, r.y + r.h * 0.12);
    let fill = Rgba::hex(larp_settings::theme::palette(&a.cfg.ui.ui_theme).text);
    red.abs_diff(fill.r) <= 6 && green.abs_diff(fill.g) <= 6 && blue.abs_diff(fill.b) <= 6
}

struct Fake {
    code: Arc<Mutex<Option<i32>>>,
    killed: Arc<AtomicBool>,
}

impl GameProcess for Fake {
    fn try_wait(&mut self) -> Result<Option<i32>> {
        Ok(*self.code.lock().unwrap())
    }
    fn kill(&mut self) -> Result<()> {
        self.killed.store(true, Ordering::SeqCst);
        *self.code.lock().unwrap() = Some(1);
        Ok(())
    }
}

fn launch(a: &mut AppState) -> (Arc<Mutex<Option<i32>>>, Arc<AtomicBool>) {
    let code = Arc::new(Mutex::new(None));
    let killed = Arc::new(AtomicBool::new(false));
    a.begin_launch(Box::new(Fake {
        code: code.clone(),
        killed: killed.clone(),
    }));
    (code, killed)
}

fn poll_now(a: &mut AppState) -> Result<Action> {
    if let Some(l) = &mut a.launch {
        l.next_read = Instant::now();
    }
    a.poll()
}

fn finish_task(a: &mut AppState) -> Result<()> {
    let deadline = Instant::now() + Duration::from_secs(30);
    while a.busy() {
        ensure!(Instant::now() < deadline, "Task did not finish");
        poll_now(a)?;
        std::thread::sleep(Duration::from_millis(5));
    }
    Ok(())
}

fn files_under(dir: &Path) -> Result<Vec<(PathBuf, Vec<u8>)>> {
    let mut found = Vec::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(current) = pending.pop() {
        for entry in fs::read_dir(&current)? {
            let path = entry?.path();
            if path.is_dir() {
                pending.push(path);
            } else {
                found.push((path.strip_prefix(dir)?.to_path_buf(), fs::read(&path)?));
            }
        }
    }
    found.sort();
    Ok(found)
}

#[test]
fn save_import_before_a_game_folder_infers_the_title_or_asks_for_the_game() -> Result<()> {
    let d = tempfile::tempdir()?;
    let root = d.path().join("install");
    fs::create_dir_all(&root)?;
    let mut a = app(&root)?;
    fs::remove_dir_all(root.join("data"))?;
    assert_eq!(a.title_id(), "00000000");

    let loose = d.path().join("loose");
    fs::create_dir_all(&loose)?;
    fs::write(loose.join("slot1.sav"), b"loose")?;
    let refused = a.import_saves_from(loose).unwrap_err();
    assert_eq!(
        format!("{refused:#}"),
        "Select your game folder first, then import saves"
    );
    assert!(!a.busy());
    assert!(!root.join("data").exists());

    let old = d.path().join("LarpMoreBetter-v0.6.3");
    let slot = old.join("data/1234abcd/saves/0009000000000001");
    fs::create_dir_all(&slot)?;
    fs::write(slot.join("slot1.sav"), b"old-install")?;
    a.import_saves_from(old)?;
    finish_task(&mut a)?;
    assert_eq!(
        files_under(&root.join("data"))?,
        [(
            PathBuf::from("1234ABCD/saves/0009000000000001/slot1.sav"),
            b"old-install".to_vec()
        )]
    );
    assert_eq!(a.title_id(), "1234ABCD");
    Ok(())
}

fn write_logs(root: &Path, name: &str, body: &str) -> Result<()> {
    fs::create_dir_all(root.join("logs"))?;
    fs::write(root.join("logs").join(name), body)?;
    Ok(())
}

#[test]
fn five_main_tabs_with_settings_highlight_on_every_sub_view() -> Result<()> {
    let d = tempfile::tempdir()?;
    let mut a = app(d.path())?;
    assert_eq!(MAIN_TABS, ["HOME", "SETTINGS", "MODS", "SAVES", "SYSTEM"]);
    for i in 0..5 {
        assert!(!parts(&a, NAV + i).is_empty(), "tab {i} missing");
    }
    assert!(parts(&a, NAV + 5).is_empty());
    // The main tabs stack down the left side, the sub tabs run along the top.
    let place = |a: &AppState, id| a.hits.iter().find(|h| h.node == id).map(|h| h.rect).unwrap();
    for i in 1..5 {
        assert_eq!(place(&a, NAV + i).x, place(&a, NAV).x);
        assert!(place(&a, NAV + i).y >= place(&a, NAV + i - 1).bottom());
    }
    // PLAY and its menu button touch but never overlap.
    let (play, caret) = (place(&a, PLAY), place(&a, PLAY_CARET));
    assert!((caret.x - play.right()).abs() <= 1. && caret.y == play.y && caret.h == play.h);
    assert!(tab_active(&a, 0) && !tab_active(&a, 1));
    click(&mut a, NAV + 1)?;
    frame(&mut a)?;
    for (i, page) in SETTINGS_PAGES.iter().enumerate() {
        click(&mut a, SUB_NAV + i as u32)?;
        assert_eq!(a.page, *page);
        frame(&mut a)?;
        assert!(tab_active(&a, 1), "SETTINGS tab dark on {page:?}");
    }
    for (id, page) in [
        (SUB_NAV + 7, Page::Tools),
        (SHADERS, Page::Shader),
        (BACK, Page::Tools),
        (HISTORY, Page::Snapshots),
        (BACK, Page::Tools),
        (SUB_NAV + 4, Page::Overlay),
    ] {
        click(&mut a, id)?;
        assert_eq!(a.page, page);
        frame(&mut a)?;
        assert!(tab_active(&a, 1), "SETTINGS tab dark on {page:?}");
        assert!(!tab_active(&a, 0) && !tab_active(&a, 2));
    }
    for (i, page) in PAGES.iter().enumerate() {
        click(&mut a, NAV + i as u32)?;
        assert_eq!(a.page, *page);
        frame(&mut a)?;
        assert!(tab_active(&a, i));
    }
    Ok(())
}

#[test]
fn every_row_is_a_real_lmb_setting() -> Result<()> {
    let base = LmbConfig::default();
    let mut keys = std::collections::HashSet::new();
    for row in ROWS {
        assert!(keys.insert(row.key), "duplicate row {}", row.key);
        assert!(!row.help.is_empty() && !row.title.is_empty());
        let current = (row.get)(&base);
        let next = match row.kind {
            Kind::Toggle => if current == "on" { "off" } else { "on" }.to_string(),
            Kind::Slider { min, max, .. } => {
                if current == min.to_string() { max } else { min }.to_string()
            }
            Kind::Text => "ABCD1234".into(),
            Kind::FrameRate => if current == "144" { "90" } else { "144" }.into(),
            Kind::Monitor => "1".into(),
            Kind::Choice(choices) => choices
                .iter()
                .map(|(v, _)| v.to_string())
                .find(|v| !v.eq_ignore_ascii_case(&current))
                .expect("choice row needs two values"),
        };
        let dir = tempfile::tempdir()?;
        let mut cfg = base.clone();
        (row.set)(&mut cfg, &next);
        assert_ne!(cfg, base, "{} does not change the config", row.key);
        store::save_lmb(dir.path(), &cfg, "test")?;
        let back = store::load_lmb(dir.path())?;
        assert!(
            (row.get)(&back).eq_ignore_ascii_case(&next),
            "{} lost on reload: {} != {next}",
            row.key,
            (row.get)(&back)
        );
        assert_eq!(back, cfg, "{} round trip", row.key);
    }
    Ok(())
}

#[test]
fn motion_blur_sits_with_visuals_and_heat_haze_label_is_searchable() -> Result<()> {
    let heat = ROWS[key("heatwave")];
    assert_eq!(heat.title, "Heat haze / heatwave");
    let effects = rows::LAYOUT.iter().find(|p| p.1 == Section::Effects).expect("effects");
    assert_eq!((effects.0, &effects.2[..2]), (Page::Graphics, &["motion_blur", "motion_blur_limit"][..]));
    assert!(effects.2.contains(&"heatwave") && effects.2.contains(&"depth_of_field"));
    let blur = ROWS[key("motion_blur")];
    let mut cfg = LmbConfig::default();
    assert!(!cfg.graphics.game.contains_key("motion_blur"));
    assert_eq!((blur.get)(&cfg), "1");
    (blur.set)(&mut cfg, "off");
    assert_eq!(cfg.graphics.game["motion_blur"], "off");
    let d = tempfile::tempdir()?;
    store::save_lmb(d.path(), &cfg, "blur")?;
    assert_eq!((blur.get)(&store::load_lmb(d.path())?), "off");
    Ok(())
}

#[test]
fn motion_blur_strength_has_seven_steps_that_round_trip_through_lmb_toml() -> Result<()> {
    let blur = ROWS[key("motion_blur")];
    let steps = [
        ("off", "Off"),
        ("0.25", "25%"),
        ("0.5", "50%"),
        ("0.75", "75%"),
        ("1", "100%"),
        ("1.5", "150%"),
        ("2", "200%"),
    ];
    assert_eq!(blur.choices(), steps);
    let d = tempfile::tempdir()?;
    let mut cfg = LmbConfig::default();
    assert_eq!(blur.label(&(blur.get)(&cfg)), "100%");
    cfg.graphics.game.insert("motion_blur".into(), "on".into());
    assert_eq!(blur.label(&(blur.get)(&cfg)), "100%");
    for (value, text) in &steps[1..] {
        (blur.set)(&mut cfg, value);
        store::save_lmb(d.path(), &cfg, "blur")?;
        let back = store::load_lmb(d.path())?;
        assert_eq!(back, cfg);
        assert_eq!(back.graphics.game["motion_blur"], "on");
        assert_eq!(back.graphics.game["motion_blur_scale"], *value);
        assert_eq!(blur.label(&(blur.get)(&back)), *text);
    }
    (blur.set)(&mut cfg, "1.5");
    (blur.set)(&mut cfg, "off");
    store::save_lmb(d.path(), &cfg, "blur")?;
    let back = store::load_lmb(d.path())?;
    assert_eq!(back.graphics.game["motion_blur"], "off");
    assert_eq!(back.graphics.game["motion_blur_scale"], "1.5");
    assert_eq!(blur.label(&(blur.get)(&back)), "Off");
    let mut fresh = LmbConfig::default();
    (blur.set)(&mut fresh, "off");
    assert!(!fresh.graphics.game.contains_key("motion_blur_scale"));
    for (written, shown) in [("1.0", "100%"), ("0.50", "50%"), ("2.0", "200%"), ("0.6", "0.6")] {
        let mut hand = LmbConfig::default();
        hand.graphics
            .game
            .insert("motion_blur_scale".into(), written.into());
        assert_eq!(blur.label(&(blur.get)(&hand)), shown);
        assert_eq!(hand.graphics.game["motion_blur_scale"], written);
    }
    Ok(())
}

#[test]
fn motion_blur_strength_steps_from_the_graphics_page() -> Result<()> {
    let d = tempfile::tempdir()?;
    let mut a = app(d.path())?;
    settings_tab(&mut a, 1)?;
    show(&mut a, "motion_blur")?;
    let i = key("motion_blur");
    assert_eq!(a.value_label(i), "100%");
    a.activate(row_id("motion_blur"), 1, None)?;
    a.flush()?;
    let game = saved(&a)?.graphics.game;
    assert_eq!((game["motion_blur"].as_str(), game["motion_blur_scale"].as_str()), ("on", "1.5"));
    assert_eq!(a.value_label(i), "150%");
    for _ in 0..5 {
        a.activate(row_id("motion_blur"), -1, None)?;
    }
    a.flush()?;
    let game = saved(&a)?.graphics.game;
    assert_eq!((game["motion_blur"].as_str(), game["motion_blur_scale"].as_str()), ("off", "0.25"));
    assert_eq!(a.value_label(i), "Off");
    Ok(())
}

fn section_keys(a: &AppState, section: Section) -> Vec<&'static str> {
    a.items()
        .into_iter()
        .skip_while(|item| *item != Item::Head(section))
        .skip(1)
        .map_while(|item| match item {
            Item::Row(i) => Some(ROWS[i].key),
            _ => None,
        })
        .collect()
}

#[test]
fn game_volume_drag_and_navigation_stop_at_the_ends() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut a = app(dir.path())?;
    a.goto(Page::Audio);
    frame(&mut a)?;
    let id = row_id("game_volume");
    let r = a.hits.iter().find(|h| h.node == id && h.part == Part::SliderTrack).unwrap().rect;
    let y = r.y + r.h / 2.;
    a.input(Input::Down(r.x + 0.8 * r.w, y))?;
    assert_eq!(a.cfg.overrides["LARP_AUDIO_VOLUME"], "240");
    a.input(Input::Move(r.right() + 40., y))?;
    a.input(Input::Up(r.right() + 40., y))?;
    for (mode, input) in [(InputMode::Keyboard, Input::Key(39)), (InputMode::Gamepad, Input::Pad(8))] {
        a.mode = mode;
        a.focus = id;
        a.input(input)?;
        assert_eq!(a.cfg.overrides["LARP_AUDIO_VOLUME"], "300");
    }
    a.input(Input::Down(r.right() - 1., y))?;
    a.input(Input::Up(r.x - 20., y))?;
    assert_eq!(a.cfg.overrides["LARP_AUDIO_VOLUME"], "0");
    Ok(())
}

#[test]
fn native_controls_reflect_installation_and_keep_delete_separate() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let mut a = app(root)?;
    a.hw.vendor = Some(0x10de);
    a.hw.gpu = Some("NVIDIA GeForce RTX 3080".into());
    a.goto(Page::Expert);
    let Some(m) = updater::native::manifest() else { return Ok(()) };
    frame(&mut a)?;
    assert!(a.hits.iter().any(|h| h.node == INSTALL_NATIVE));
    fs::create_dir_all(root.join("bin"))?;
    fs::File::create(root.join("bin/huatweni-native.exe"))?.set_len(m.size as u64)?;
    assert!(!a.native_buttons().iter().any(|b| b.0 == PREP_NATIVE));
    fs::write(root.join("bin/huatweni-native.json"), serde_json::to_vec(&m)?)?;
    fs::create_dir_all(root.join("data/native"))?;
    fs::write(root.join("data/native/render.pack"), b"fixture")?;
    frame(&mut a)?;
    for id in INSTALL_NATIVE..=CLEAR_NATIVE {
        assert!(a.hits.iter().any(|h| h.node == id), "missing button {id}");
    }
    click(&mut a, REMOVE_NATIVE)?;
    assert_eq!(a.native_confirm, Some(REMOVE_NATIVE));
    click(&mut a, CLEAR_NATIVE)?;
    assert_eq!(a.native_confirm, Some(CLEAR_NATIVE));
    assert!(a.task.is_none());
    Ok(())
}

#[test]
fn native_renderer_requires_local_helper_and_rtx() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut a = app(dir.path())?;
    let i = key("native_renderer");
    a.hw.vendor = Some(0x10de);
    a.hw.gpu = Some("NVIDIA GeForce RTX 3080".into());
    assert_eq!(a.visible(i), updater::native::manifest().is_some());
    fs::create_dir_all(dir.path().join("bin"))?;
    fs::write(dir.path().join("bin/huatweni-native.exe"), b"fixture")?;
    assert!(a.visible(i));
    a.hw.vendor = Some(0x1002);
    a.hw.gpu = Some("AMD Radeon".into());
    assert!(!a.visible(i));
    a.cfg.ui.native_renderer = true;
    assert!(a.visible(i), "must be able to turn it off");
    Ok(())
}

#[test]
fn graphics_core_groups_upscalers_and_frame_generation() -> Result<()> {
    let d = tempfile::tempdir()?;
    let mut a = app(d.path())?;
    a.hw.vendor = Some(0x10de);
    a.hw.gpu = Some("NVIDIA GeForce RTX 5090".into());
    a.save_now("RR", |c| {
        c.graphics.upscaler = "dlss-rr".into();
        Ok(())
    })?;
    click(&mut a, NAV + 1)?;
    assert_eq!(a.page, Page::Upscaling);
    assert_eq!(
        a.items()[..5],
        [
            Item::Head(Section::Upscaling),
            Item::Row(key("upscaler")),
            Item::Row(key("upscaler_mode")),
            Item::Row(key("dlss_preset")),
            Item::Row(key("scaling_mode")),
        ]
    );
    let titles: Vec<_> = section_keys(&a, Section::FrameGeneration)
        .iter()
        .map(|k| ROWS[key(k)].title)
        .collect();
    assert_eq!(titles, ["Frame generation multiplier", "Frame generator", "NVIDIA DLSS backend", "Frame Gen camera", "XeSS frame generation", "MFG Unlocker", "Clean frames for generation"]);
    let multipliers: Vec<_> = a
        .choices(key("frame_generation"))
        .into_iter()
        .map(|(_, label)| label)
        .collect();
    assert_eq!(multipliers, ["Off", "2×", "3×", "4×", "5×", "6×"]);
    assert_eq!(section_keys(&a, Section::RayReconstruction), ["rr_mode", "rr_preset"]);
    assert_eq!(section_keys(&a, Section::InputDelay), ["reflex", "frame_warp"]);
    a.activate(row_id("frame_generator"), 1, None)?;
    a.activate(row_id("rr_mode"), 1, None)?;
    a.activate(row_id("reflex"), 1, None)?;
    a.flush()?;
    let g = saved(&a)?.graphics;
    assert_eq!(
        (g.frame_generator.as_str(), g.rr_mode.as_str(), g.reflex.as_str()),
        ("skodar", "perf", "boost")
    );
    a.save_now("DLSS", |c| {
        c.graphics.upscaler = "dlss".into();
        Ok(())
    })?;
    assert_eq!(section_keys(&a, Section::RayReconstruction), ["rr_preset"]);
    Ok(())
}

#[test]
fn advanced_badge_ignores_preset_owned_values() -> Result<()> {
    let d = tempfile::tempdir()?;
    let mut a = app(d.path())?;
    a.hw.vendor = Some(0x10de);
    a.hw.gpu = Some("NVIDIA GeForce RTX 5090".into());
    for preset in 0..PRESETS.len() {
        a.preset(preset)?;
        for place in rows::layout() {
            assert_eq!(a.changes(place.1), 0, "{} {:?}", PRESETS[preset].0, place.1);
        }
    }
    a.save_now("Reflex off", |c| {
        c.graphics.reflex = "off".into();
        Ok(())
    })?;
    assert_eq!(a.changes(Section::InputDelay), 1);
    Ok(())
}

const HASH_A: &str = "370024dc8f908449370c7dc41b9eb4fa7d3202002e6cbc29071bcbb5be347ecc";
const HASH_B: &str = "b1946ac92492d2347c6235b4d2611184b1946ac92492d2347c6235b4d2611184";

fn ship(a: &mut AppState, version: &str, epoch: Option<&str>, hash: Option<&str>) {
    let r = a.release.as_mut().unwrap();
    r.is_v07 = true;
    r.version = version.into();
    r.version_info = Some(discover::VersionManifest {
        version: version.into(),
        cache_epoch: epoch.map(Into::into),
        shader_hash: hash.map(Into::into),
        ..Default::default()
    });
    a.load_config();
    a.until = 0.;
}

fn notices(a: &AppState) -> Vec<String> {
    a.banners()
        .into_iter()
        .filter(|b| b.buttons.iter().any(|(id, _)| *id == UPDATE_DISMISS))
        .map(|b| b.text)
        .collect()
}

fn pack(dir: &Path) -> Result<()> {
    fs::create_dir_all(dir)?;
    Ok(fs::write(dir.join("pack.data"), b"cached")?)
}

#[test]
fn same_cache_epoch_or_shader_hash_keeps_the_cache_and_says_so_once() -> Result<()> {
    let d = tempfile::tempdir()?;
    let mut a = app(d.path())?;
    let cache = a
        .local_app_data
        .as_ref()
        .unwrap()
        .join("larp-more-better/cache-v07");
    ship(&mut a, "v0.7.0", Some("v070-a"), Some(HASH_A));
    assert!(notices(&a).is_empty() && a.writable() && !a.external);
    let meta = saved(&a)?.meta;
    assert_eq!(
        (meta.cache_epoch.as_str(), meta.shader_hash.as_str(), meta.last_version.as_str()),
        ("v070-a", HASH_A, "v0.7.0")
    );
    assert_eq!((meta.cache_slot.as_str(), meta.old_cache_dir.as_str()), ("", ""));
    assert_eq!(a.cache_dir(), cache);
    pack(&cache)?;

    ship(&mut a, "v0.7.0", Some("v070-a"), Some(HASH_A));
    assert!(notices(&a).is_empty());

    ship(&mut a, "v0.7.1", Some("v070-a"), Some(HASH_B));
    let kept = "Updated to v0.7.1 — saves, settings, and shader cache kept (no recompile needed).";
    assert_eq!(notices(&a), [kept]);
    assert!(a.writable() && a.cache_dir() == cache);
    assert_eq!(saved(&a)?.meta.last_version, "v0.7.0");
    a.load_config();
    a.until = 0.;
    assert_eq!(notices(&a), [kept]);
    frame(&mut a)?;
    click(&mut a, UPDATE_DISMISS)?;
    assert!(notices(&a).is_empty() && !a.external);
    let meta = saved(&a)?.meta;
    assert_eq!(
        (meta.cache_epoch.as_str(), meta.shader_hash.as_str(), meta.last_version.as_str()),
        ("v070-a", HASH_B, "v0.7.1")
    );
    a.load_config();
    assert!(notices(&a).is_empty());

    ship(&mut a, "v0.7.2", Some("v070-b"), Some(HASH_B));
    assert_eq!(
        notices(&a),
        ["Updated to v0.7.2 — saves, settings, and shader cache kept (no recompile needed)."]
    );
    assert_eq!(a.cache_dir(), cache);
    frame(&mut a)?;
    click(&mut a, UPDATE_DISMISS)?;
    let meta = saved(&a)?.meta;
    assert_eq!((meta.cache_epoch.as_str(), meta.cache_slot.as_str()), ("v070-b", ""));
    assert!(cache.join("pack.data").is_file() && a.old_cache().is_none());
    Ok(())
}

#[test]
fn memory_and_prewarm_rows_persist_all_engine_choices() -> Result<()> {
    let d = tempfile::tempdir()?;
    let mut app = app(d.path())?;
    for memory in ["on", "auto", "off"] {
        for tier in ["full", "fast", "off"] {
            app.save_now("Memory and shader prewarm", |cfg| {
                (ROWS[key("low_memory")].set)(cfg, memory);
                (ROWS[key("prewarm_tier")].set)(cfg, tier);
                Ok(())
            })?;
            let cfg = saved(&app)?;
            assert_eq!(cfg.graphics.low_memory, memory);
            assert_eq!(cfg.graphics.prewarm_tier, tier);
        }
    }
    Ok(())
}

#[test]
fn new_cache_epoch_rotates_the_default_cache_and_offers_one_click_cleanup() -> Result<()> {
    let d = tempfile::tempdir()?;
    let mut a = app(d.path())?;
    let managed = a.local_app_data.as_ref().unwrap().join("larp-more-better");
    let old = managed.join("cache-v07");
    let fresh = managed.join("cache-v070-b");
    ship(&mut a, "v0.7.0", Some("v070-a"), Some(HASH_A));
    pack(&old)?;
    assert_eq!(a.cache_dir(), old);

    ship(&mut a, "v0.7.1", Some("v070-b"), Some(HASH_B));
    let rotated = "New shader version (v070-b) — started a fresh shader cache; old cache can be cleaned up in Tools.";
    assert_eq!(notices(&a), [rotated]);
    assert!(a.writable() && !a.external);
    assert_eq!(a.cache_dir(), fresh);
    assert_eq!(a.old_cache(), Some(old.clone()));
    let meta = saved(&a)?.meta;
    assert_eq!(
        (
            meta.cache_slot.as_str(),
            Path::new(&meta.old_cache_dir),
            meta.cache_epoch.as_str()
        ),
        ("v070-b", old.as_path(), "v070-a")
    );
    assert_eq!(
        frontier::resolved_cache_dir(&a.root, &saved(&a)?, a.local_app_data.as_deref()),
        fresh
    );
    a.load_config();
    a.until = 0.;
    assert_eq!(notices(&a), [rotated]);
    assert_eq!(a.cache_dir(), fresh);
    pack(&fresh)?;
    frame(&mut a)?;
    click(&mut a, UPDATE_DISMISS)?;
    assert!(notices(&a).is_empty());
    let meta = saved(&a)?.meta;
    assert_eq!(
        (meta.cache_epoch.as_str(), meta.last_version.as_str(), meta.cache_slot.as_str()),
        ("v070-b", "v0.7.1", "v070-b")
    );
    a.load_config();
    a.until = 0.;
    assert!(notices(&a).is_empty() && a.cache_dir() == fresh);

    frame(&mut a)?;
    settings_tab(&mut a, 7)?;
    frame(&mut a)?;
    click(&mut a, SHADERS)?;
    frame(&mut a)?;
    click(&mut a, OLD_CACHE)?;
    smoke::wait(&mut a)?;
    assert!(!old.exists(), "old cache left behind");
    assert!(fresh.join("pack.data").is_file(), "active cache touched");
    assert!(saved(&a)?.meta.old_cache_dir.is_empty() && a.old_cache().is_none() && !a.external);
    frame(&mut a)?;
    assert!(parts(&a, OLD_CACHE).is_empty());
    Ok(())
}

#[test]
fn new_cache_epoch_never_moves_a_custom_cache_folder() -> Result<()> {
    let d = tempfile::tempdir()?;
    let mut a = app(d.path())?;
    let custom = a.root.join("my shaders");
    fs::create_dir_all(&custom)?;
    ship(&mut a, "v0.7.0", Some("v070-a"), Some(HASH_A));
    a.choose_cache_dir(custom.clone())?;
    a.until = 0.;
    ship(&mut a, "v0.7.1", Some("v070-b"), Some(HASH_B));
    assert_eq!(
        notices(&a),
        ["New shader version (v070-b) — custom shader cache folder kept; shaders recompile on next launch."]
    );
    assert_eq!(a.cache_dir(), custom);
    assert_eq!(saved(&a)?.meta.cache_dir, custom.to_str().unwrap());
    assert!(a.old_cache().is_none());
    frame(&mut a)?;
    click(&mut a, UPDATE_DISMISS)?;
    assert_eq!(saved(&a)?.meta.cache_dir, custom.to_str().unwrap());
    a.save_now("Default cache", |c| {
        c.meta.cache_dir.clear();
        Ok(())
    })?;
    assert_eq!(
        a.cache_dir(),
        a.local_app_data
            .as_ref()
            .unwrap()
            .join("larp-more-better/cache-v070-b")
    );
    Ok(())
}

#[test]
fn old_cache_cleanup_refuses_paths_the_launcher_does_not_own() -> Result<()> {
    let d = tempfile::tempdir()?;
    let mut a = app(d.path())?;
    ship(&mut a, "v0.7.0", Some("v070-a"), Some(HASH_A));
    let active = a.cache_dir();
    pack(&active)?;
    let outside = tempfile::tempdir()?;
    pack(&outside.path().join("cache-v07"))?;
    pack(&a.root.join("cache-v06"))?;
    pack(&a.root.join("saves"))?;
    pack(&a.root.join("nested/cache-v07"))?;
    for target in [
        active.clone(),
        outside.path().join("cache-v07"),
        a.root.join("cache-v06"),
        a.root.join("saves"),
        a.root.join("nested/cache-v07"),
        a.root.clone(),
    ] {
        let raw = target.to_str().unwrap().to_owned();
        a.save_now("Hand edit", |c| {
            c.meta.old_cache_dir = raw;
            Ok(())
        })?;
        assert!(a.old_cache().is_none(), "{} offered for deletion", target.display());
        assert!(a.activate(OLD_CACHE, 0, None).is_err());
        assert!(target.join("pack.data").is_file() || target == a.root);
    }
    Ok(())
}

#[test]
fn dlc_dualsense_vodka_and_hdr_dimming() -> Result<()> {
    let d = tempfile::tempdir()?;
    let mut a = app(d.path())?;
    settings_tab(&mut a, 1)?;
    for name in ["ultimate_edition", "vice_city_pack"] {
        show(&mut a, name)?;
        click(&mut a, row_id(name))?;
    }
    a.flush()?;
    let s = saved(&a)?;
    assert!(s.addons.ultimate_edition && s.addons.vice_city_pack);
    // Controls opens the keyboard; the controller settings are behind its button.
    settings_tab(&mut a, 3)?;
    frame(&mut a)?;
    click(&mut a, super::hotkeys::HK_MORE)?;
    frame(&mut a)?;
    show(&mut a, "preset")?;
    click(&mut a, row_id("preset"))?;
    // The controller speaker is on the Audio tab.
    settings_tab(&mut a, 5)?;
    frame(&mut a)?;
    show(&mut a, "ds_speaker")?;
    let speaker = a.cfg.controls.ds_speaker;
    click(&mut a, row_id("ds_speaker"))?;
    a.flush()?;
    let s = saved(&a)?;
    assert_eq!(s.controls.preset, "vodka");
    assert_eq!(s.controls.bindings.get("Y").map(String::as_str), Some("F"));
    assert_eq!(s.controls.ds_speaker, !speaker);
    settings_tab(&mut a, 2)?;
    a.save_now("HDR off", |c| {
        c.display.hdr = false;
        Ok(())
    })?;
    show(&mut a, "hdr_peak_nits")?;
    assert_eq!(parts(&a, row_id("hdr_peak_nits")), vec![Part::Label]);
    assert!(a.activate(row_id("hdr_peak_nits"), 1, None).is_err());
    show(&mut a, "hdr_brightness")?;
    assert_eq!(parts(&a, row_id("hdr_brightness")), vec![Part::Label]);
    assert_eq!(a.value_label(key("hdr_brightness")), "1.00×");
    show(&mut a, "hdr")?;
    click(&mut a, row_id("hdr"))?;
    for name in ["hdr_peak_nits", "hdr_brightness"] {
        show(&mut a, name)?;
        assert!(parts(&a, row_id(name)).contains(&Part::SliderTrack));
    }
    a.activate(row_id("hdr_brightness"), 1, None)?;
    assert_eq!(a.value_label(key("hdr_brightness")), "1.05×");
    Ok(())
}

#[test]
fn rc1_graphics_rows_use_native_labels_and_choices() {
    for (name, title) in [
        ("rr_mode", "Ray Reconstruction quality"),
        ("rt_ultra", "Ray tracing quality"),
        ("rt_gi_ultra", "Ultra ray-traced GI"),
        ("streamline", "NVIDIA DLSS backend"),
        ("dlss_preset", "DLSS model preset"),
        ("sharpen_mode", "Sharpening mode"),
    ] {
        assert_eq!(ROWS[key(name)].title, title);
    }
    assert_eq!(
        ROWS[key("streamline")].choices(),
        [("off", "NVIDIA NGX"), ("on", "NVIDIA Streamline")]
    );
    assert_eq!(
        ROWS[key("dlss_preset")].choices(),
        [("default", "Auto"), ("k", "K"), ("m", "M"), ("l", "L"), ("j", "J")]
    );
    assert_eq!(ROWS[key("dlss_preset")].label("j"), "J");
    assert_eq!(key("sharpening") + 1, key("sharpen_mode"));
    assert_eq!(
        ROWS[key("sharpen_mode")].choices(),
        [("nis", "NIS"), ("cas", "CAS"), ("rcas", "RCAS (VODKA)")]
    );
}

#[test]
fn controller_polish_rows_edit_and_save() -> Result<()> {
    let button_hints = ROWS[key("prompts")];
    let labels: Vec<_> = button_hints.choices().iter().map(|(_, l)| *l).collect();
    assert_eq!(labels, ["Auto", "Xbox", "PlayStation", "Steam", "Keyboard"]);
    assert_eq!(button_hints.label("steam"), "Steam");
    let bind = ROWS[key("pad_first_person")];
    assert_eq!(
        bind.choices(),
        [
            ("off", "Off"),
            ("stick_clicks", "L3 + R3"),
            ("steam_grip", "Steam Right Grip")
        ]
    );
    for (name, title, section) in [
        ("first_person", "First-person mode", Section::Driving),
        ("pad_first_person", "First-Person shortcut", Section::Controller),
        ("ds_touchpad_map", "DualSense touchpad map", Section::DualSense),
        ("pad_chord", "Start + Select opens the menu", Section::Controller),
    ] {
        let row = ROWS[key(name)];
        assert_eq!((row.title, rows::place(key(name)).1), (title, section));
    }
    assert!(ROWS[key("pad_chord")].help.contains("lag-free"));

    let d = tempfile::tempdir()?;
    let mut a = app(d.path())?;
    assert!(saved(&a)?.ui.pad_chord);
    // Controls opens the keyboard; the controller settings are behind its button.
    settings_tab(&mut a, 3)?;
    frame(&mut a)?;
    click(&mut a, super::hotkeys::HK_MORE)?;
    frame(&mut a)?;
    // Off by default since v0.7.0-hotfix1 (L3 + R3 is also Focus / Special Ability).
    assert_eq!(a.value_label(key("pad_first_person")), "Off");
    for name in [
        "prompts",
        "prompts",
        "prompts",
        "first_person",
        "pad_first_person",
        "pad_first_person",
        "ds_touchpad_map",
    ] {
        show(&mut a, name)?;
        click(&mut a, row_id(name))?;
    }
    show(&mut a, "pad_chord")?;
    click(&mut a, row_id("pad_chord"))?;
    a.flush()?;
    let s = saved(&a)?;
    assert_eq!(s.controls.prompts, "steam");
    assert!(s.controls.first_person && !s.controls.ds_touchpad_map && !s.ui.pad_chord);
    assert_eq!(s.controls.pad_first_person, "steam_grip");
    let text = fs::read_to_string(d.path().join("lmb.toml"))?;
    for line in [
        "prompts = \"steam\"",
        "first_person = true",
        "pad_first_person = \"steam_grip\"",
        "ds_touchpad_map = false",
        "pad_chord = false",
    ] {
        assert_eq!(text.lines().filter(|l| *l == line).count(), 1, "{line}");
    }
    Ok(())
}

struct CountingHttp(Arc<AtomicUsize>);

impl updater::HttpClient for CountingHttp {
    fn get_bytes(&self, _url: &str, _max_bytes: usize) -> Result<Vec<u8>> {
        self.0.fetch_add(1, Ordering::SeqCst);
        bail!("offline")
    }
}

#[test]
fn recomplauncher_suppresses_the_startup_update_check() -> Result<()> {
    use std::ffi::OsStr;
    let d = tempfile::tempdir()?;
    let mut a = app(d.path())?;
    let calls = Arc::new(AtomicUsize::new(0));
    a.http = Arc::new(CountingHttp(calls.clone()));
    a.smoke = false;
    assert!(a.cfg.ui.check_updates && a.release.is_some() && a.update_job.is_none());
    a.passive_update_check(Some(OsStr::new("1")));
    assert!(a.update_job.is_none());
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    assert_eq!(a.cfg.ui.update_feed, "github:Huatweni/HuatwenisLauncher");
    a.cfg.ui.update_feed.clear();
    for allowed in [Some(OsStr::new("0")), None] {
        a.passive_update_check(allowed);
        assert!(a.update_job.is_none());
    }
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    Ok(())
}

#[test]
fn wheel_scrolls_without_leaving_pointer_mode() -> Result<()> {
    let d = tempfile::tempdir()?;
    let mut a = app(d.path())?;
    click(&mut a, NAV + 1)?;
    frame(&mut a)?;
    assert!(a.scroll_max > 132.);
    a.input(Input::Move(600., 300.))?;
    let focus = a.focus;
    a.input(Input::Wheel(-1.))?;
    assert_eq!(a.mode, InputMode::Pointer);
    assert_eq!(a.scroll, 132.);
    assert_eq!(a.focus, focus);
    a.input(Input::Wheel(3.))?;
    assert_eq!(a.scroll, 0.);
    assert_eq!(a.mode, InputMode::Pointer);
    Ok(())
}

#[test]
fn focus_reloads_external_edits_or_asks() -> Result<()> {
    let d = tempfile::tempdir()?;
    let mut a = app(d.path())?;
    let outside = |heatwave: bool| -> Result<()> {
        let mut c = store::load_lmb(d.path())?;
        c.graphics.heatwave = heatwave;
        c.ui.hud_specs = !c.ui.hud_specs;
        store::save_lmb(d.path(), &c, "outside")?;
        Ok(())
    };
    let before = a.cfg.graphics.heatwave;
    outside(!before)?;
    a.check_external();
    assert_eq!(a.cfg.graphics.heatwave, !before);
    assert!(!a.external);
    a.edit("Vignette", |c| c.graphics.vignette = !c.graphics.vignette)?;
    let mine = a.cfg.graphics.vignette;
    outside(before)?;
    a.check_external();
    assert!(a.external && a.banners().iter().any(|b| b.buttons.iter().any(|(id, _)| *id == EXT_RELOAD)));
    assert!(a.flush().is_err());
    a.activate(EXT_KEEP, 1, None)?;
    assert!(!a.external);
    assert_eq!(saved(&a)?.graphics.vignette, mine);
    a.edit("Vignette", |c| c.graphics.vignette = !c.graphics.vignette)?;
    outside(!before)?;
    a.check_external();
    assert!(a.external);
    frame(&mut a)?;
    click(&mut a, EXT_RELOAD)?;
    assert!(!a.external && a.pending.is_none());
    assert_eq!(a.cfg.graphics.vignette, mine);
    assert_eq!(a.cfg.graphics.heatwave, !before);
    Ok(())
}

#[test]
fn typed_values_commit_on_blur_tab_switch_and_play() -> Result<()> {
    let d = tempfile::tempdir()?;
    let mut a = app(d.path())?;
    settings_tab(&mut a, 2)?;
    frame(&mut a)?;
    let rate = key("frame_rate");
    a.typing = Some((rate, "144".into()));
    // Controls opens the keyboard; the controller settings are behind its button.
    settings_tab(&mut a, 3)?;
    frame(&mut a)?;
    click(&mut a, super::hotkeys::HK_MORE)?;
    a.flush()?;
    assert_eq!(saved(&a)?.display.frame_rate, 144);
    a.typing = Some((rate, "0".into()));
    a.goto(Page::Home);
    assert_eq!(a.cfg.display.frame_rate, 144);
    frame(&mut a)?;
    click(&mut a, NAV + 1)?;
    a.typing = Some((key("extra_ids"), "ABCD1234,WXYZ9876".into()));
    frame(&mut a)?;
    click(&mut a, NAV + 0)?;
    frame(&mut a)?;
    a.typing = Some((rate, "200".into()));
    assert_eq!(click(&mut a, PLAY)?, Action::Play);
    let s = saved(&a)?;
    assert_eq!(s.display.frame_rate, 200);
    assert_eq!(s.addons.extra_ids, vec!["ABCD1234", "WXYZ9876"]);
    Ok(())
}

#[test]
fn close_flush_logs_and_never_traps() -> Result<()> {
    let d = tempfile::tempdir()?;
    let mut a = app(d.path())?;
    a.edit("Vignette", |c| c.graphics.vignette = !c.graphics.vignette)?;
    let mut c = store::load_lmb(d.path())?;
    c.ui.hud_specs = !c.ui.hud_specs;
    store::save_lmb(d.path(), &c, "outside")?;
    a.prepare_close();
    assert!(a.save_error.is_some());
    assert!(fs::read_to_string(d.path().join("logs/launcher.log")).is_ok_and(|l| l.contains("Close: unsaved changes dropped")));
    Ok(())
}

#[test]
fn presets_match_their_cards() -> Result<()> {
    let d = tempfile::tempdir()?;
    let mut a = app(d.path())?;
    a.preset(0)?;
    assert_eq!(saved(&a)?.display.frame_rate, 30);
    assert_eq!(a.selected(), Some(0));
    assert!(!a.customized());
    a.preset(3)?;
    assert_eq!(saved(&a)?.meta.profile, "ps5-pro");
    assert_eq!(a.selected(), Some(3));
    assert!(!a.customized());
    a.edit("Frame generation", |c| c.graphics.frame_generation = "off".into())?;
    assert!(a.customized() && a.subtitle().contains("custom changes"));
    a.hw.dedicated_mib = Some(6 * 1024);
    let low = a.recommended();
    a.hw.dedicated_mib = Some(32 * 1024);
    assert!(a.recommended() > low);
    Ok(())
}

#[test]
fn vendor_rules_hide_nvidia_only_rows() -> Result<()> {
    let d = tempfile::tempdir()?;
    let mut a = app(d.path())?;
    a.hw.vendor = Some(0x1002);
    a.hw.gpu = Some("AMD Radeon RX 7900 XTX".into());
    a.goto(Page::Upscaling);
    let items = a.items();
    for name in ["reflex", "dlss_preset", "frame_warp", "streamline", "mfg_unlocker"] {
        assert!(!items.contains(&Item::Row(key(name))), "{name} visible on AMD");
    }
    assert!(!a.choices(key("upscaler")).iter().any(|(v, _)| v.starts_with("dlss")));
    assert!(!a.choices(key("frame_generator")).iter().any(|(v, _)| v == "dlss"));
    a.hw.vendor = Some(0x10de);
    a.hw.gpu = Some("NVIDIA GeForce RTX 5090".into());
    a.save_now("DLSS", |c| {
        c.graphics.upscaler = "dlss".into();
        Ok(())
    })?;
    assert!(!a.items().contains(&Item::Row(key("rr_mode"))));
    a.save_now("RR", |c| {
        c.graphics.upscaler = "dlss-rr".into();
        Ok(())
    })?;
    let items = a.items();
    assert!(items.contains(&Item::Row(key("rr_mode"))) && items.contains(&Item::Row(key("reflex"))));
    Ok(())
}

#[test]
fn frame_warp_conflict_offers_both_fixes() -> Result<()> {
    let d = tempfile::tempdir()?;
    let mut a = app(d.path())?;
    a.save_now("Conflict", |c| {
        c.graphics.frame_warp = "on".into();
        c.graphics.frame_generation = "2x".into();
        c.graphics.frame_warp_with_fg = false;
        Ok(())
    })?;
    click(&mut a, NAV + 1)?;
    frame(&mut a)?;
    let hit = |id| a.hits.iter().find(|hit| hit.node == id).unwrap().rect;
    let (disable, bypass) = (hit(GUARD), hit(GUARD + 1));
    assert_eq!((disable.x, disable.w), (bypass.x, bypass.w));
    assert!(disable.bottom() < bypass.y);
    for (button, fg, bypass) in [(GUARD, "off", false), (GUARD + 1, "2x", true)] {
        click(&mut a, button)?;
        let fixed = saved(&a)?;
        assert_eq!(fixed.graphics.frame_generation, fg);
        assert_eq!(fixed.graphics.frame_warp_with_fg, bypass);
        assert!(!a.warp_conflict());
        frame(&mut a)?;
        click(&mut a, UNDO)?;
        frame(&mut a)?;
        assert!(a.warp_conflict());
    }
    assert_eq!(a.page, Page::Upscaling);
    a.focus = WARP_FG_OFF;
    a.reveal = true;
    frame(&mut a)?;
    frame(&mut a)?;
    assert!(a.items().contains(&Item::Warp));
    click(&mut a, WARP_BYPASS)?;
    assert!(saved(&a)?.graphics.frame_warp_with_fg && !a.warp_conflict());
    Ok(())
}

#[test]
fn launching_hides_on_window_ready_and_restores_on_exit() -> Result<()> {
    let d = tempfile::tempdir()?;
    let mut a = app(d.path())?;
    let (code, _) = launch(&mut a);
    assert_eq!(a.page, Page::Launching);
    frame(&mut a)?;
    assert!(parts(&a, NAV).is_empty() && !parts(&a, CANCEL).is_empty());
    assert!(a.edit("Blocked", |c| c.graphics.vignette = false).is_err());
    write_logs(d.path(), "prewarm-progress.json", r#"{"phase":"compiling_shaders","done":5,"total":10,"message":"Pipelines"}"#)?;
    assert_eq!(poll_now(&mut a)?, Action::None);
    let l = a.launch.as_ref().unwrap();
    assert_eq!(l.fraction(), Some(0.5));
    assert_eq!(l.phase(), "Compiling shaders");
    frame(&mut a)?;
    write_logs(d.path(), "prewarm-progress.json", r#"{"phase":"window_ready","done":10,"total":10}"#)?;
    assert_eq!(poll_now(&mut a)?, Action::Hide);
    assert_eq!(poll_now(&mut a)?, Action::None);
    let mut c = store::load_lmb(d.path())?;
    c.graphics.heatwave = !a.cfg.graphics.heatwave;
    store::save_lmb(d.path(), &c, "in game")?;
    *code.lock().unwrap() = Some(0);
    assert_eq!(poll_now(&mut a)?, Action::Restore);
    assert_eq!(a.page, Page::Home);
    assert!(a.launch.is_none());
    assert_eq!(a.cfg.graphics.heatwave, c.graphics.heatwave);
    assert!(!a.external);
    Ok(())
}

#[test]
fn cancel_stops_the_supervisor() -> Result<()> {
    let d = tempfile::tempdir()?;
    let mut a = app(d.path())?;
    let (_, killed) = launch(&mut a);
    frame(&mut a)?;
    click(&mut a, CANCEL)?;
    assert!(killed.load(Ordering::SeqCst));
    assert_eq!(poll_now(&mut a)?, Action::Restore);
    assert_eq!(a.page, Page::Home);
    assert!(a.crash.is_none() && a.launch_error.is_none());
    Ok(())
}

#[test]
fn crash_page_decodes_device_removed_with_hashes() -> Result<()> {
    let d = tempfile::tempdir()?;
    let mut a = app(d.path())?;
    let (code, _) = launch(&mut a);
    let exit = 0x887A0005_u32 as i32;
    write_logs(d.path(), "session.json", &format!(r#"{{"start":{},"exit_code":{exit},"pending":false}}"#, unix_now()))?;
    write_logs(d.path(), "pipelines-in-flight.txt", "0123456789abcdef\nfedcba9876543210\n")?;
    *code.lock().unwrap() = Some(exit);
    assert_eq!(poll_now(&mut a)?, Action::Restore);
    assert_eq!(a.page, Page::Crash);
    let diag = a.crash.clone().unwrap();
    assert_eq!(diag.code_hex, "0x887A0005");
    assert_eq!(diag.faulting_pipelines.len(), 2);
    let fixes = a.crash_fixes();
    assert_eq!(
        fixes.iter().map(Fix::label).collect::<Vec<_>>(),
        [
            "Fix NVIDIA Shader Heap",
            "Skip Faulting Shader(s)",
            "Switch to x86-64-v3",
            "Clear Shader Cache",
            "Restore Last Working Settings",
            "Create Bug Report Zip",
            "Dismiss"
        ]
    );
    assert!(fixes[0].recommended(&diag) && fixes[1].recommended(&diag));
    assert!(!fixes[2].recommended(&diag));
    frame(&mut a)?;
    for i in 0..fixes.len() as u32 {
        assert!(!parts(&a, CRASH + i).is_empty());
    }
    click(&mut a, CRASH + 1)?;
    assert!(a.message.contains("2 shader pipeline"), "{}", a.message);
    frame(&mut a)?;
    click(&mut a, CRASH + 6)?;
    assert_eq!(a.page, Page::Home);
    Ok(())
}

#[test]
fn crash_page_offers_v3_for_illegal_instruction() -> Result<()> {
    let d = tempfile::tempdir()?;
    let mut a = app(d.path())?;
    let (code, _) = launch(&mut a);
    let exit = 0xC000001D_u32 as i32;
    write_logs(d.path(), "session.json", &format!(r#"{{"start":{},"exit_code":{exit},"pending":false}}"#, unix_now()))?;
    *code.lock().unwrap() = Some(exit);
    poll_now(&mut a)?;
    assert_eq!(a.page, Page::Crash);
    let diag = a.crash.clone().unwrap();
    let fixes = a.crash_fixes();
    assert!(!fixes.iter().any(|f| matches!(f, Fix::Skip(_))));
    let v3 = fixes.iter().position(|f| *f == Fix::V3).unwrap();
    assert!(fixes[v3].recommended(&diag) && !fixes[0].recommended(&diag));
    frame(&mut a)?;
    click(&mut a, CRASH + v3 as u32)?;
    assert!(a.message.contains("x86-64-v3"));
    a.input(Input::Key(27))?;
    assert_eq!(a.page, Page::Home);
    Ok(())
}

#[test]
fn launcher_failure_without_receipt_shows_banner() -> Result<()> {
    let d = tempfile::tempdir()?;
    let mut a = app(d.path())?;
    write_logs(d.path(), "session.json", r#"{"start":1,"exit_code":1,"pending":false}"#)?;
    write_logs(d.path(), "play.log.err", "old\nCould not start the game: Select target executable\n\n")?;
    let (code, _) = launch(&mut a);
    *code.lock().unwrap() = Some(1);
    poll_now(&mut a)?;
    assert_eq!(a.page, Page::Home);
    assert!(a.crash.is_none());
    let reason = a.launch_error.clone().unwrap();
    assert_eq!(reason, "Could not start the game: Select target executable");
    frame(&mut a)?;
    click(&mut a, LAUNCH_DISMISS)?;
    assert!(a.launch_error.is_none());
    Ok(())
}

#[test]
fn migration_tree_and_quarantine_banners() -> Result<()> {
    let d = tempfile::tempdir()?;
    let mut a = app(d.path())?;
    a.save_now("Tree", |c| {
        c.graphics.tree_tessellation_enabled = true;
        Ok(())
    })?;
    a.migration = Some(migrate::MigrationReport {
        migrated: true,
        tree_tess_carryover: true,
        ..Default::default()
    });
    frame(&mut a)?;
    let texts: Vec<_> = a.banners().iter().flat_map(|b| b.buttons.iter().map(|(_, t)| *t)).collect();
    assert!(texts.contains(&"Reset tree_tessellation_enabled to Off"));
    click(&mut a, TREE_FIX)?;
    assert!(!saved(&a)?.graphics.tree_tessellation_enabled);
    frame(&mut a)?;
    click(&mut a, MIG_DISMISS)?;
    assert!(a.banners().is_empty());
    let sr = d.path().join("bin/shader-replace");
    fs::create_dir_all(&sr)?;
    fs::write(sr.join("b1.dxil"), b"old")?;
    let release = a.release.as_mut().unwrap();
    release.is_v07 = true;
    release.version = "v0.7.0-ux-preview".into();
    fs::write(
        sr.join("MANIFEST.json"),
        r#"{"release":"v0.7.0-ux-preview","version":"v0.7.0-ux-preview","compat_version":"v0.7.0","files":{"b1.dxil":"fixture"}}"#,
    )?;
    a.load_config();
    assert!(a.quarantine.is_none() && sr.join("b1.dxil").is_file());
    fs::write(
        sr.join("MANIFEST.json"),
        r#"{"release":"v0.6.3","files":{"b1.dxil":"fixture"}}"#,
    )?;
    a.load_config();
    assert_eq!(a.page, Page::Home);
    let notice = a.quarantine.clone().context("quarantine banner")?;
    assert!(!sr.join("b1.dxil").exists());
    let banner = &a.banners()[0];
    assert!(banner.text.contains(&notice.quarantined_to.display().to_string()));
    a.until = 0.;
    frame(&mut a)?;
    click(&mut a, QUAR_RESTORE)?;
    assert!(sr.join("b1.dxil").is_file() && a.quarantine.is_none());
    Ok(())
}

#[test]
fn upstream_update_banner_is_never_shown() -> Result<()> {
    let d = tempfile::tempdir()?;
    let mut a = app(d.path())?;
    a.cfg.ui.update_feed.clear();
    a.update = Some(updater::ReleaseInfo {
        tag: "v0.7.1".into(),
        version: "0.7.1".into(),
        notes: String::new(),
        asset_name: None,
        asset_url: None,
        asset_sha256: None,
    });
    frame(&mut a)?;
    assert!(a.banners().iter().all(|b| !b.text.contains("available")));
    a.update.as_mut().unwrap().asset_url = Some("https://example.invalid/lmb.zip".into());
    frame(&mut a)?;
    assert!(a.banners().iter().all(|b| {
        b.buttons.iter().all(|(id, _)| *id != UPDATE_APPLY && *id != UPDATE_OPEN)
    }));
    Ok(())
}

#[test]
fn setup_lists_titles_and_recommends_for_vram() -> Result<()> {
    let d = tempfile::tempdir()?;
    let mut a = fixture(d.path(), None, d.path().join("art"))?;
    a.goto(Page::Setup(1));
    a.hw.dedicated_mib = Some(8 * 1024);
    frame(&mut a)?;
    assert!(!parts(&a, BROWSE).is_empty());
    click(&mut a, NEXT)?;
    assert_eq!(a.page, Page::Setup(2));
    frame(&mut a)?;
    click(&mut a, NEXT)?;
    assert_eq!(a.page, Page::Setup(3));
    assert_eq!(a.focus, PRESET + a.recommended() as u32);
    frame(&mut a)?;
    click(&mut a, NEXT)?;
    assert_eq!(a.page, Page::Setup(4));
    assert!(a.selected().is_some(), "setup leaves a preset chosen");
    frame(&mut a)?;
    click(&mut a, DONE)?;
    assert!(saved(&a)?.meta.setup_done && a.page == Page::Home);
    Ok(())
}

#[test]
fn tools_open_files_and_folders() -> Result<()> {
    let d = tempfile::tempdir()?;
    let mut a = app(d.path())?;
    settings_tab(&mut a, 7)?;
    frame(&mut a)?;
    let Action::Open(path) = click(&mut a, LMB_FILE)? else {
        bail!("lmb.toml not opened")
    };
    assert!(path.ends_with("lmb.toml") && path.is_file());
    assert!(matches!(click(&mut a, LOGS)?, Action::Open(p) if p.ends_with("logs")));
    click(&mut a, SHADERS)?;
    frame(&mut a)?;
    let Action::Open(cache) = click(&mut a, CACHE_OPEN)? else {
        bail!("cache folder not opened")
    };
    assert_eq!(cache, a.cache_dir());
    Ok(())
}

#[test]
fn snapshots_show_time_and_summary_not_ids() -> Result<()> {
    let d = tempfile::tempdir()?;
    let mut a = app(d.path())?;
    a.preset(0)?;
    a.preset(3)?;
    settings_tab(&mut a, 7)?;
    frame(&mut a)?;
    click(&mut a, HISTORY)?;
    assert!(!a.snapshots.is_empty());
    frame(&mut a)?;
    let snap = a.snapshots[0].clone();
    assert!(!snap.display_time.is_empty() && !snap.display_time.contains(&snap.id));
    click(&mut a, RESTORE)?;
    assert!(a.message.contains("restored"));
    Ok(())
}

fn on_graphics(dir: &Path) -> Result<AppState> {
    let mut a = app(dir)?;
    click(&mut a, NAV + 1)?;
    frame(&mut a)?;
    Ok(a)
}

fn first_row_rect(a: &AppState) -> Result<(u32, Rect)> {
    let id = a.first_row();
    let r = a
        .hits
        .iter()
        .find(|h| h.node == id && h.part != Part::Label)
        .context("first row hit")?
        .rect;
    Ok((id, r))
}

#[test]
fn disabled_row_click_only_focuses_and_stale_frame_is_rejected() -> Result<()> {
    let d = tempfile::tempdir()?;
    let mut a = app(d.path())?;
    a.save_now("HDR off", |c| {
        c.display.hdr = false;
        Ok(())
    })?;
    settings_tab(&mut a, 2)?;
    let name = "hdr_paper_white";
    show(&mut a, name)?;
    let id = row_id(name);
    let r = a
        .hits
        .iter()
        .find(|h| h.node == id && h.part == Part::Label)
        .context("dimmed row label")?
        .rect;
    let (x, y) = (r.x + r.w / 2., r.y + r.h / 2.);
    let bytes = fs::read(d.path().join("lmb.toml"))?;
    let snapshots = store::snapshots(d.path())?;
    let value = (ROWS[key(name)].get)(&a.cfg);
    a.input(Input::Down(x, y))?;
    a.input(Input::Up(x, y))?;
    assert_eq!(a.focus, id);
    assert_eq!((ROWS[key(name)].get)(&a.cfg), value);
    assert!(a.pending.is_none());
    assert_eq!(fs::read(d.path().join("lmb.toml"))?, bytes);
    assert_eq!(store::snapshots(d.path())?, snapshots);
    a.focus = NAV;
    a.hits.restamp(Default::default());
    a.input(Input::Move(x + 1., y))?;
    assert_eq!(a.focus, NAV);
    Ok(())
}

#[test]
fn stationary_mouse_does_not_steal_focus() -> Result<()> {
    let d = tempfile::tempdir()?;
    let mut a = on_graphics(d.path())?;
    let (_, r) = first_row_rect(&a)?;
    let still = Input::Move(r.x + 3., r.y + 3.);
    a.input(still)?;
    for input in [Input::Key(40), Input::Pad(2)] {
        a.input(input)?;
        let previous = (a.mode, a.focus, a.hover);
        assert_ne!(a.mode, InputMode::Pointer);
        a.input(still)?;
        assert_eq!(previous, (a.mode, a.focus, a.hover));
    }
    Ok(())
}

#[test]
fn first_move_after_leave_preserves_keyboard_and_pad() -> Result<()> {
    let d = tempfile::tempdir()?;
    let mut a = on_graphics(d.path())?;
    let (id, r) = first_row_rect(&a)?;
    let (x, y) = (r.x + 5., r.y + 5.);
    for input in [Input::Pad(2), Input::Key(40)] {
        a.clear_pointer(true);
        a.input(input)?;
        let before = (a.mode, a.focus, a.hover);
        a.input(Input::Move(x, y))?;
        assert_eq!(a.pointer, Some((x, y)));
        assert_eq!((a.mode, a.focus, a.hover), before);
        a.input(Input::Move(x + 1., y))?;
        assert_eq!((a.mode, a.focus), (InputMode::Pointer, id));
        a.clear_pointer(true);
        a.input(input)?;
        a.input(Input::Down(x, y))?;
        assert_eq!(a.mode, InputMode::Pointer);
        a.input(Input::Up(x, y))?;
        frame(&mut a)?;
    }
    Ok(())
}

#[test]
fn fork_without_release_is_read_only() -> Result<()> {
    let d = tempfile::tempdir()?;
    let mut a = AppState::open(d.path(), d.path().join("art"), true)?;
    frame(&mut a)?;
    assert!(!a.writable());
    assert!(!a.hits.iter().any(|h| (PRESET..NAV).contains(&h.node)));
    assert!(a.preset(3).is_err());
    assert!(!d.path().join("lmb.toml").exists());
    Ok(())
}

#[test]
fn coalesced_edits_write_one_snapshot_and_undo_restores_it() -> Result<()> {
    let d = tempfile::tempdir()?;
    let mut a = on_graphics(d.path())?;
    let before = fs::read(d.path().join("lmb.toml"))?;
    let count = store::snapshots(d.path())?.len();
    let (id, _) = first_row_rect(&a)?;
    for _ in 0..3 {
        click(&mut a, id)?;
        frame(&mut a)?;
    }
    assert_eq!(store::snapshots(d.path())?.len(), count);
    a.pending = Some(Instant::now());
    a.poll()?;
    assert_eq!(store::snapshots(d.path())?.len(), count + 1);
    assert_ne!(fs::read(d.path().join("lmb.toml"))?, before);
    a.activate(UNDO, 1, None)?;
    assert_eq!(saved(&a)?, LmbConfig::parse(std::str::from_utf8(&before)?)?);
    Ok(())
}

#[test]
fn probe_failure_and_steam_consent_never_block_play() -> Result<()> {
    let d = tempfile::tempdir()?;
    let mut a = fixture(d.path(), None, d.path().join("art"))?;
    a.probe = Some(std::thread::spawn(|| bail!("Driver unavailable")));
    assert!(!a.busy());
    a.first_steam = false;
    a.goto(Page::Setup(4));
    assert_eq!(a.activate(PLAY, 1, None)?, Action::Play);
    while !a.probe.as_ref().unwrap().is_finished() {
        std::thread::yield_now()
    }
    a.poll()?;
    assert!(a.heap_status.contains("Driver unavailable"));
    assert!(!a.close_steam);
    a.activate(CONSENT, 1, None)?;
    assert!(a.close_steam);
    a.steam.clear();
    a.first_steam = true;
    a.goto(Page::Setup(4));
    a.activate(PLAY, 1, None)?;
    assert!(a.message.contains("Tools") && !a.first_steam && !a.close_steam);
    Ok(())
}

#[test]
fn setup_saves_resolvable_folder_or_exact_exe() -> Result<()> {
    let d = tempfile::tempdir()?;
    let root = d.path();
    let mut a = fixture(root, None, root.join("art"))?;
    let dir = root.join("title");
    fs::create_dir(&dir)?;
    let exe = dir.join("selected.exe");
    fs::write(&exe, [])?;
    for mode in ["single", "ambiguous", "manifest"] {
        if mode == "ambiguous" {
            fs::write(dir.join("helper.exe"), [])?;
        }
        if mode == "manifest" {
            fs::write(
                dir.join("MicrosoftGame.config"),
                r#"<Game><Executable Name="selected.exe"/></Game>"#,
            )?;
        }
        let expected = if mode == "ambiguous" { &exe } else { &dir };
        a.goto(Page::Setup(1));
        a.choose(exe.clone())?;
        assert_eq!(PathBuf::from(saved(&a)?.meta.game_dir), *expected, "{mode}");
        assert_eq!(a.game.as_ref(), Some(&exe), "{mode}");
        a.activate(NEXT, 1, None)?;
        assert_eq!(a.page, Page::Setup(2));
    }
    Ok(())
}

#[cfg(unix)]
#[test]
fn open_lmb_rejects_links() -> Result<()> {
    let d = tempfile::tempdir()?;
    let mut a = app(d.path())?;
    let real = d.path().join("elsewhere.toml");
    fs::rename(d.path().join("lmb.toml"), &real)?;
    std::os::unix::fs::symlink(&real, d.path().join("lmb.toml"))?;
    a.goto(Page::Tools);
    assert!(a.activate(LMB_FILE, 1, None).is_err());
    Ok(())
}

#[test]
fn developer_mode_probe_is_read_only() {
    let mode = developer_mode();
    assert_eq!(mode, developer_mode());
    #[cfg(not(windows))]
    assert_eq!(mode, None);
}

#[test]
#[ignore = "requires verified runtime in LARP_V06_ROOT"]
fn verified_runtime_edits_and_preflight() -> Result<()> {
    let d = tempfile::tempdir()?;
    let root = d.path();
    let source = PathBuf::from(std::env::var_os("LARP_V06_ROOT").context("v0.6.0 root")?);
    drop(fixture(root, Some(&source), root.join("art"))?);
    let mut a = AppState::open(root, root.join("art"), false)?;
    assert!(a.writable() && !a.smoke);
    a.goto(Page::Display);
    frame(&mut a)?;
    let slider = key("hdr_paper_white");
    a.save_now("HDR on", |c| {
        c.display.hdr = true;
        Ok(())
    })?;
    for _ in 0..10 {
        a.activate(ROW + slider as u32, 1, None)?;
    }
    a.flush()?;
    a.preflight()?;
    let lock = core::lock(root, ".launcher-start.lock")?;
    assert!(a.preflight().is_err());
    drop(lock);
    fs::remove_file(root.join("title.exe"))?;
    assert!(a.preflight().is_err() && a.page == Page::Setup(1));
    Ok(())
}

#[test]
fn hotkeys_and_changelog_pages_open_and_draw() -> Result<()> {
    let d = tempfile::tempdir()?;
    let mut a = app(d.path())?;
    settings_tab(&mut a, 3)?;
    assert_eq!(a.page, Page::Hotkeys);
    frame(&mut a)?;
    assert!(tab_active(&a, 1));
    click(&mut a, super::hotkeys::HK_MORE)?;
    assert_eq!(a.page, Page::Controls);
    frame(&mut a)?;
    assert!(tab_active(&a, 1));
    settings_tab(&mut a, 5)?;
    assert_eq!(a.page, Page::Audio);
    frame(&mut a)?;
    assert!(tab_active(&a, 1));
    click(&mut a, VERSION_BTN)?;
    frame(&mut a)?;
    click(&mut a, VMENU + 1)?;
    assert_eq!(a.page, Page::Changelog);
    frame(&mut a)?;
    assert_eq!(super::changelog::VERSION, env!("CARGO_PKG_VERSION"));
    Ok(())
}

#[test]
fn the_controls_strip_buttons_never_overlap() -> Result<()> {
    use super::hotkeys::{HK_INVERT, HK_LAYOUT, HK_MOUSE};
    let d = tempfile::tempdir()?;
    let mut a = app(d.path())?;
    let game = d.path().join("game");
    fs::create_dir_all(&game)?;
    fs::write(game.join("truekeys.ini"), "[native]\nSpace = JUMP\nV = VEH_HORN\n\n[mouse]\nsensitivity = 1.00\n")?;
    a.game = Some(game.join("game.exe"));
    settings_tab(&mut a, 3)?;
    a.hk_load();
    for layout in [None, Some(0), Some(1), Some(2)] {
        a.hk.layout = layout;
        frame(&mut a)?;
        let mut rects: Vec<(u32, Rect)> = a
            .hits
            .iter()
            .filter(|h| (HK_MOUSE..=HK_INVERT).contains(&h.node) || h.node == HK_LAYOUT)
            .map(|h| (h.node, h.rect))
            .collect();
        rects.dedup_by_key(|(n, _)| *n);
        assert!(rects.iter().any(|(n, _)| *n == HK_LAYOUT), "the layout button is drawn");
        rects.sort_by(|x, y| x.1.x.total_cmp(&y.1.x));
        for w in rects.windows(2) {
            assert!(w[0].1.right() <= w[1].1.x, "{layout:?}: {} overlaps {}", w[0].0, w[1].0);
        }
        let layout_rect = rects.iter().find(|(n, _)| *n == HK_LAYOUT).unwrap().1;
        assert!(layout_rect.w >= 200., "layout button only {} wide", layout_rect.w);
    }
    Ok(())
}

#[test]
fn the_performance_page_reads_the_last_session_and_saves_a_report() -> Result<()> {
    use super::performance::{PERF_PAGE, PERF_SAVE};
    let d = tempfile::tempdir()?;
    let mut a = app(d.path())?;
    let logs = a.root.join("logs");
    fs::create_dir_all(&logs)?;
    // Two sessions: the older one goes in the history first, the newer is the last session.
    let installed = Path::new(r"C:\Games\Grand Theft Auto VI\Ports\Huatweni Launcher\logs");
    let older = fs::read_to_string(installed.join("play.log.err.prev")).unwrap_or_else(|_| {
        "2026-12-19T19:00:00.000000Z  INFO larp_gpu::host: 28.0 fps, 35 ms/frame, 7000 draws/frame; the card about 90% busy\n".into()
    });
    let newer = fs::read_to_string(installed.join("play.log.err")).unwrap_or_else(|_| {
        "2026-12-19T20:00:00.000000Z  INFO larp_gpu::host: 30.0 fps, 33 ms/frame, 6000 draws/frame; the card about 80% busy\n".into()
    });
    let old = larp_launcher::perf::parse(&older);
    larp_launcher::perf::remember(&logs, &old.summary("older", "Xbox Series S · DLSS quality · FG 2x · draw 80%"))?;
    fs::write(logs.join("play.log.err"), newer)?;
    fs::write(logs.join("play.log"), "settings       lmb.toml: LARP_UPSCALER=dlss\nsettings       lmb.toml: LARP_UPSCALER_SCALE=quality\nsettings       lmb.toml: LARP_FRAME_GENERATION=2x\nsettings       lmb.toml: LARP_LOD_SCALE_DEFAULT=0.80\nconsole        Xbox Series S\n")?;
    settings_tab(&mut a, 7)?;
    frame(&mut a)?;
    click(&mut a, PERF_PAGE)?;
    assert_eq!(a.page, Page::Performance);
    assert!(a.perf.problem.is_none());
    assert_eq!(a.perf.previous.as_ref().map(|p| p.id.as_str()), Some("older"));
    for _ in 0..30 {
        frame(&mut a)?;
        std::thread::sleep(std::time::Duration::from_millis(16));
    }
    if let Some(dir) = std::env::var_os("LARP_PERF_SHOT") {
        larp_ui::soft::write_png(&a.software(), &Path::new(&dir).join("performance.png"))?;
    }
    let Action::Open(path) = click(&mut a, PERF_SAVE)? else {
        panic!("Save report opens the report");
    };
    let text = fs::read_to_string(&path)?;
    assert!(text.contains("Huatweni performance report") && text.contains("Previous session"), "{text}");
    // Opening the page again doesn't add the same session twice.
    a.perf_load();
    assert_eq!(larp_launcher::perf::history(&logs).len(), 2);
    Ok(())
}

/// Four found folders and four backups: the most that is listed.
fn crowd_saves(a: &mut AppState, dir: &Path) -> Result<()> {
    a.save_sources.clear();
    a.backups.clear();
    for i in 0..4 {
        let path = dir.join(format!("port-{i}/data/7952987A/saves"));
        fs::create_dir_all(path.join("0009000000000001"))?;
        fs::write(path.join(format!("0009000000000001/slot{i}.sav")), b"save")?;
        a.save_sources.push(saves::SaveSource {
            path,
            label: format!("port-{i}"),
            slot_count: 1,
            total_bytes: 4,
            modified_unix: 0,
            is_zip: false,
        });
        a.backups.push(dir.join(format!("backup-{i}")));
    }
    Ok(())
}

#[test]
fn setup_imports_saves_on_its_own_step_and_can_skip_it() -> Result<()> {
    let d = tempfile::tempdir()?;
    let mut a = fixture(d.path(), None, d.path().join("art"))?;
    a.goto(Page::Setup(1));
    frame(&mut a)?;
    click(&mut a, SETUP_TAB + 1)?;
    assert_eq!(a.page, Page::Setup(2));
    let outside = tempfile::tempdir()?;
    crowd_saves(&mut a, outside.path())?;
    frame(&mut a)?;
    for id in [SAVE_PICK, SETUP_SKIP, NEXT, BACK, SAVE_SOURCE, SAVE_SOURCE + 3] {
        assert!(!parts(&a, id).is_empty(), "{id} missing on the saves step");
    }
    assert_eq!(click(&mut a, SAVE_PICK)?, Action::PickSave);
    click(&mut a, SAVE_SOURCE + 2)?;
    finish_task(&mut a)?;
    assert_eq!(a.page, Page::Setup(2), "an import stays on the step");
    assert!(a.save_note.starts_with("Copied 1 save files"), "{}", a.save_note);
    let saves = d.path().join("data").join(a.title_id()).join("saves/0009000000000001");
    assert!(saves.join("slot2.sav").is_file());
    frame(&mut a)?;
    click(&mut a, SETUP_SKIP)?;
    assert_eq!(a.page, Page::Setup(3));
    // The last step always leaves a preset chosen, also when it is opened from the top.
    frame(&mut a)?;
    click(&mut a, SETUP_TAB + 3)?;
    assert!(a.page == Page::Setup(4) && a.selected().is_some());
    for n in [3, 2, 1] {
        frame(&mut a)?;
        click(&mut a, BACK)?;
        assert_eq!(a.page, Page::Setup(n));
    }
    // Without a game only the first step opens.
    a.game = None;
    frame(&mut a)?;
    assert!(parts(&a, SETUP_TAB + 1).is_empty());
    let refused = a.activate(NEXT, 1, None).unwrap_err();
    assert_eq!(format!("{refused:#}"), "Choose your game folder first");
    assert_eq!(a.page, Page::Setup(1));
    Ok(())
}

#[test]
fn saves_tab_lists_backs_up_and_restores() -> Result<()> {
    let d = tempfile::tempdir()?;
    let mut a = app(d.path())?;
    click(&mut a, NAV + 3)?;
    assert_eq!(a.page, Page::Saves);
    a.backups = vec![d.path().join("backup-one"), d.path().join("backup-two")];
    frame(&mut a)?;
    for id in [SAVE_PICK, SAVE_BACKUP, BACKUP, BACKUP + 1] {
        assert!(!parts(&a, id).is_empty(), "{id} missing on SAVES");
    }
    assert_eq!(click(&mut a, SAVE_PICK)?, Action::PickSave);
    crowd_saves(&mut a, d.path())?;
    frame(&mut a)?;
    for id in [SAVE_SOURCE, SAVE_SOURCE + 3, BACKUP, BACKUP + 3] {
        assert!(!parts(&a, id).is_empty(), "{id} missing on a full SAVES page");
    }
    // No Back button: it is a main tab of its own now.
    assert!(parts(&a, BACK).is_empty());
    a.input(Input::Key(27))?;
    assert_eq!(a.page, Page::Home);
    Ok(())
}

#[test]
fn test_releases_are_hidden_until_test_builds_is_on() -> Result<()> {
    let d = tempfile::tempdir()?;
    let mut a = app(d.path())?;
    let entry = |version: &str| update_feed::FeedEntry {
        version: version.into(),
        url: String::new(),
        sha256: String::new(),
        notes: String::new(),
    };
    a.releases = Some(vec![(entry("9.9.9-TEST1"), true), (entry("1.6.3"), false), (entry("2.0.0"), false)]);
    let mut heights = Vec::new();
    for (test_builds, rows) in [(false, 2), (true, 3), (false, 2)] {
        a.save_now("Test builds", |c| {
            c.ui.test_builds = test_builds;
            Ok(())
        })?;
        a.goto(Page::Home);
        a.menu = Some(DOWNGRADE);
        frame(&mut a)?;
        for i in 0..3 {
            assert_eq!(!parts(&a, DOWNGRADE + i).is_empty(), i < rows, "row {i}, test builds {test_builds}");
        }
        a.menu = None;
        a.goto(Page::Changelog);
        frame(&mut a)?;
        heights.push(a.scroll_max);
    }
    assert!(heights[1] > heights[0] && heights[0] == heights[2]);
    Ok(())
}

/// A real start puts the shipped songs in place before the opening titles, and keeps the player's.
#[test]
fn starting_the_launcher_supplies_the_songs() -> Result<()> {
    let d = tempfile::tempdir()?;
    fs::create_dir_all(d.path().join("bin/music"))?;
    fs::create_dir_all(d.path().join("sfx"))?;
    fs::write(d.path().join("bin/music/bootup.mp3"), "shipped")?;
    fs::write(d.path().join("bin/music/loadingscreen.mp3"), "shipped")?;
    fs::write(d.path().join("sfx/loadingscreen.mp3"), "mine")?;
    let _app = AppState::open(d.path(), d.path().join("art"), false)?;
    assert_eq!(fs::read_to_string(d.path().join("sfx/bootup.mp3"))?, "shipped");
    assert_eq!(fs::read_to_string(d.path().join("sfx/loadingscreen.mp3"))?, "mine");
    Ok(())
}

/// The Audio page offers Music, SFX and Off for the bootup sound, and a switch for the loading music.
#[test]
fn bootup_sound_and_loading_music_are_separate_choices() -> Result<()> {
    let row = |key: &str| ROWS.iter().find(|r| r.key == key).unwrap();
    let (boot, load) = (row("intro_sound"), row("loading_song"));
    assert_eq!((boot.title, load.title), ("Bootup sound", "Loading screen music"));
    let Kind::Choice(items) = boot.kind else { panic!("not a choice") };
    assert_eq!(items.iter().map(|i| i.1).collect::<Vec<_>>(), ["Music", "SFX", "Off"]);
    let mut c = LmbConfig::default();
    assert_eq!(((boot.get)(&c), (load.get)(&c)), ("music".into(), "on".into()));
    for (value, _) in items {
        (boot.set)(&mut c, value);
        assert_eq!(((boot.get)(&c), (load.get)(&c)), (value.to_string(), "on".into()));
    }
    (load.set)(&mut c, "off");
    assert_eq!(((boot.get)(&c), (load.get)(&c)), ("off".into(), "off".into()));
    assert_eq!(c.overrides["LARP_LOADING_SONG"], "0");
    (load.set)(&mut c, "on");
    assert_eq!((load.get)(&c), "on");
    Ok(())
}

/// Every version can be scrolled to and drawn, however long the list gets.
#[test]
fn the_whole_changelog_can_be_drawn() -> Result<()> {
    let d = tempfile::tempdir()?;
    let mut a = app(d.path())?;
    a.save_now("Test builds", |c| {
        c.ui.test_builds = true;
        Ok(())
    })?;
    a.goto(Page::Changelog);
    frame(&mut a)?;
    let max = a.scroll_max;
    assert!(max > 0.);
    let mut at = 0.;
    while at < max {
        a.scroll = at;
        frame(&mut a)?;
        assert!(a.packet.quads().len() > 100, "nothing drawn at {at}");
        at += 600.;
    }
    a.scroll = max;
    frame(&mut a)
}

#[test]
fn sound_pickers_copy_separate_tracks_and_preserve_existing_on_error() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut a = app(dir.path())?;
    a.goto(Page::Audio);
    frame(&mut a)?;
    let src = dir.path().join("song.MP3");
    for (id, startup, name) in [(MUSIC_START, true, "bootup.mp3"), (MUSIC_LOAD, false, "loadingscreen.mp3")] {
        assert_eq!(click(&mut a, id)?, Action::PickMusic(startup));
        fs::write(&src, name)?;
        a.cfg.ui.intro_sound = "sfx".into();
        a.cfg.overrides.insert("LARP_LOADING_SONG".into(), "0".into());
        a.import_music(&src, startup)?;
        assert_eq!(a.cfg.ui.intro_sound == "music", startup);
        assert_eq!(!a.cfg.overrides.contains_key("LARP_LOADING_SONG"), !startup);
        fs::write(&src, [])?;
        assert!(a.import_music(&src, startup).is_err());
        assert_eq!(fs::read_to_string(dir.path().join("sfx").join(name))?, name);
    }
    Ok(())
}

/// Rows that were kept as engine variables: an old file keeps its values, now where the engine
/// and the F10 menu read them.
#[test]
fn rows_kept_as_overrides_move_to_their_own_keys() -> Result<()> {
    let old = "[controls]\nsensitivity = 1.00\ninvert_y = false\n\n[overrides]\nLARP_MOUSE_SENS = \"1.5\"\n\
        LARP_MOUSE_INVERT_Y = \"1\"\nLARP_VEHICLE_AUTO_CENTER = \"auto\"\nLARP_HUD_SCALE = \"75%\"\n\
        LARP_EXPOSURE = \"0.5\"\nLARP_LANGUAGE = \"de\"\nLARP_TEXTURE_DETAIL = \"own\"\nLARP_CARD_CLOCK = \"1\"\n";
    assert!(LmbConfig::has_row_overrides(old));
    let cfg = LmbConfig::parse(old)?;
    let get = |cfg: &LmbConfig, k: &str| (ROWS[key(k)].get)(cfg);
    for (k, v) in [
        ("mouse_sens", "1.5"),
        ("mouse_invert_y", "on"),
        ("vehicle_auto_center", "auto"),
        ("hud_scale", "75%"),
        ("exposure", "+0.5"),
        ("language", "de"),
        ("texture_detail", "full"),
    ] {
        assert_eq!(get(&cfg, k), v, "{k}");
    }
    assert_eq!(cfg.overrides.keys().map(String::as_str).collect::<Vec<_>>(), ["LARP_CARD_CLOCK", "LARP_TEXTURE_DETAIL"]);
    let text = cfg.serialize();
    assert!(text.contains("sensitivity = 1.50") && text.contains("invert_y = true"));
    assert_eq!(LmbConfig::parse(&text)?, cfg);
    Ok(())
}
