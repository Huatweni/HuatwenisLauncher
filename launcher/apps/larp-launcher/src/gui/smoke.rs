use super::*;
pub(super) const SPEC: OutputSpec = OutputSpec::new(1408, 814, 1);
pub(super) fn fixture(root: &Path, source: Option<&Path>, art: PathBuf) -> Result<AppState> {
    fs::create_dir_all(root.join("fake-steam/userdata/42/config"))?;
    fs::create_dir_all(root.join("bin"))?;
    fs::create_dir_all(root.join("data/1234ABCD"))?;
    fs::write(root.join("title.exe"), [])?;
    fs::write(
        root.join("options.ini"),
        b"; preserved\r\nunknown = intact\r\n",
    )?;
    fs::write(
        root.join("data/1234ABCD/settings.ini"),
        b"\xef\xbb\xbf[picture]\r\n; keep me\r\ncustom_flag = 99\r\n",
    )?;
    let l = legacy::load_for(legacy::V06)?;
    if let Some(source) = source {
        let rel = discover::verify(source)?;
        let mut files = vec!["bin/version.json"];
        if rel.is_v07 {
            files.push("bin/larp.exe");
            for variant in ["bin/larp-alderlake.exe", "bin/larp-znver5.exe", discover::BEER_RR] {
                if source.join(variant).is_file() {
                    files.push(variant);
                }
            }
        } else {
            ensure!(legacy::canonical(&rel.version) == legacy::V06);
            files.extend(l.index.files.keys().map(String::as_str).filter(|n| !n.starts_with("bin/streamline/")));
        }
        for name in files {
            let src = core::inside(source, Path::new(name))?;
            let dst = core::inside(root, Path::new(name))?;
            fs::create_dir_all(dst.parent().unwrap())?;
            fs::copy(src, dst)?;
        }
        fs::copy(
            std::env::current_exe()?,
            root.join("larp-launcher.exe"),
        )?;
    } else {
        fs::write(root.join("larp-launcher.exe"), b"fixture")?;
    }
    let mut app = AppState::open(root, art, true)?;
    if source.is_none() {
        app.version = legacy::V06.to_string();
        app.release = Some(discover::Release {
            exe: root.join("bin/larp.exe"),
            stamp: Default::default(),
            image: None,
            profile_image: None,
            hash: String::new(),
            version: app.version.clone(),
            catalog: l.catalog,
            rules: l.rules,
            paths: l.plan.paths,
            console: "series-x".into(),
            legacy: true,
            is_v07: false,
            cpu_variant: "x86-64-v3".into(),
            version_info: None,
        });
        app.banner = None;
        app.load_config();
    }
    ensure!(
        (legacy::canonical(&app.version) == legacy::V06 || app.release.as_ref().is_some_and(|r| r.is_v07))
            && app.writable() && app.game.is_some(),
        "Fixture verification failed"
    );
    Ok(app)
}
#[cfg(test)]
pub(super) fn frame(a: &mut AppState) -> Result<()> {
    a.paint(SPEC)?;
    a.soft_publish();
    Ok(())
}
pub(super) fn click(a: &mut AppState, id: u32) -> Result<Action> {
    let r = a
        .hits
        .iter()
        .find(|h| h.node == id && h.part != Part::Label)
        .with_context(|| format!("Missing hit {id} on {:?} (have {:?})", a.page, a.hits.iter().map(|h| h.node).filter(|n| *n < 100).collect::<Vec<_>>()))?
        .rect;
    let (x, y) = (r.x + r.w * 0.5, r.y + r.h * 0.5);
    ensure!(
        a.hits
            .test(x, y, a.displayed, a.mask)
            .is_some_and(|h| h.node == id),
        "Covered hit {id}"
    );
    a.input(Input::Move(x, y))?;
    a.input(Input::Down(x, y))?;
    a.input(Input::Up(x, y))
}
pub(super) fn wait(a: &mut AppState) -> Result<Action> {
    while a.task.as_ref().is_some_and(|t| !t.worker.is_finished()) {
        std::thread::sleep(std::time::Duration::from_millis(10))
    }
    a.poll()
}
fn smoke(source: &Path, out: &Path) -> Result<String> {
    let spec = if std::env::var("LARP_SMOKE_SIZE").as_deref() == Ok("1024x704") {
        OutputSpec::new(1024, 704, 1)
    } else {
        SPEC
    };
    let temp = tempfile::tempdir_in(out)?;
    let root = temp.path();
    let art = std::env::var_os("LARP_SMOKE_ART")
        .map(PathBuf::from)
        .unwrap_or(core::state_dir()?.join("art"));
    let dropin = source.join("bin/version.json").is_file();
    let mut a = fixture(root, dropin.then_some(source), art)?;
    #[cfg(windows)]
    let mut surface = crate::window::Surface::new(true)?;
    renderer_contracts()?;
    #[allow(unused_mut)]
    let mut draw = |a: &mut AppState, name: &str| -> Result<()> {
        a.paint(spec)?;
        #[cfg(windows)]
        let img = surface.draw(a, !name.is_empty())?;
        #[cfg(not(windows))]
        let img = {
            a.soft_publish();
            (!name.is_empty()).then(|| a.software())
        };
        ensure!(a.hits.stamp() == a.packet.stamp());
        if !name.is_empty() {
            let img = img.context("Missing frame")?;
            ensure!(
                img.rgba.as_chunks::<4>().0.iter().any(|p| p[1] > 200),
                "Blank output"
            );
            larp_ui::soft::write_png(&img, &out.join(format!("{name}.png")))?;
        }
        Ok(())
    };
    for (name, ms) in [
        ("00a_splash_typing", 520),
        ("00b_splash_glare", 2100),
        ("00c_splash_start", 4000),
        ("00d_splash_hover", 4000),
    ] {
        a.splash = Some(super::splash::Splash::started_ago(ms));
        a.hover = name.ends_with("hover").then_some(super::splash::START);
        draw(&mut a, name)?;
    }
    a.splash = None;
    a.hover = None;
    a.goto(Page::Setup(1));
    draw(&mut a, "01_firerun")?;
    ensure!(
        a.backdrop.rgba.chunks_exact(4).all(|p| p == [16, 14, 32, 255]),
        "Expected a solid launcher background"
    );
    a.input(Input::Pad(4096))?;
    ensure!(a.page == Page::Setup(2));
    draw(&mut a, "")?;
    // As full as it gets, without this PC's own folders in the picture.
    let crowd = |a: &mut AppState| {
        a.save_sources = ["VODKA", "Sibling install (LarpMoreBetter-0.8.1)", "funk-larp", "AppData (larp)"]
            .map(|label| larp_launcher::saves::SaveSource {
                path: Default::default(),
                label: label.into(),
                slot_count: 12,
                total_bytes: 9_400_000,
                modified_unix: 0,
                is_zip: false,
            })
            .into();
        a.backups = (1..5).map(|i| format!("20261225-12000{i}").into()).collect();
    };
    crowd(&mut a);
    a.save_note = "Copied 12 save files · 0 kept".into();
    draw(&mut a, "07_setup_saves")?;
    a.save_sources.clear();
    a.save_note.clear();
    draw(&mut a, "07b_setup_saves_none")?;
    click(&mut a, SETUP_SKIP)?;
    draw(&mut a, "07c_setup_preset")?;
    click(&mut a, PRESET + 3)?;
    draw(&mut a, "")?;
    click(&mut a, NEXT)?;
    a.first_steam = true;
    draw(&mut a, "08_setup_tools")?;
    a.first_steam = false;
    click(&mut a, DONE)?;
    ensure!(a.page == Page::Home && a.cfg.meta.setup_done);
    draw(&mut a, "02_home")?;
    ensure!(a.input(Input::Key(13))? == Action::Play);
    a.preset(1)?;
    ensure!(store::load_lmb(root)?.meta.profile == "series-s");
    draw(&mut a, "")?;
    a.preset(3)?;
    ensure!(store::load_lmb(root)?.meta.profile == "ps5-pro");
    draw(&mut a, "")?;
    click(&mut a, PLAY_CARET)?;
    draw(&mut a, "02b_play_menu")?;
    click(&mut a, VERSION_BTN)?;
    draw(&mut a, "02c_version_menu")?;
    click(&mut a, VERSION_BTN)?;
    draw(&mut a, "")?;
    click(&mut a, NAV + 1)?;
    draw(&mut a, "03_upscaling")?;
    a.edit("Frame generation · 2x", |c| c.graphics.frame_generation = "2x".into())?;
    draw(&mut a, "")?;
    a.reveal = true;
    a.focus = ROW + rows::index("frame_warp") as u32;
    draw(&mut a, "")?;
    click(&mut a, ROW + rows::index("frame_warp") as u32)?;
    ensure!(a.warp_conflict(), "Frame Warp conflict missing");
    a.scroll = 0.;
    draw(&mut a, "")?;
    a.reveal = true;
    a.focus = WARP_FG_OFF;
    draw(&mut a, "04_upscaling_warp")?;
    click(&mut a, WARP_FG_OFF)?;
    ensure!(
        !a.warp_conflict()
            && store::load_lmb(root)?.graphics.frame_generation == "off"
            && a.undo.is_some()
    );
    click(&mut a, SUB_NAV + 1)?;
    draw(&mut a, "05_graphics")?;
    click(&mut a, SUB_NAV + 6)?;
    draw(&mut a, "05b_expert")?;
    click(&mut a, SUB_NAV + 2)?;
    draw(&mut a, "06_display")?;
    let rate = rows::index("frame_rate");
    a.typing = Some((rate, "165".into()));
    a.focus = ROW + rate as u32;
    a.mode = InputMode::Keyboard;
    draw(&mut a, "09_custom_cap")?;
    a.input(Input::Key(13))?;
    a.flush()?;
    ensure!(store::load_lmb(root)?.display.frame_rate == 165);
    draw(&mut a, "")?;
    click(&mut a, SUB_NAV + 2)?;
    a.focus = ROW + rows::index("hdr_brightness") as u32;
    a.reveal = true;
    draw(&mut a, "06b_hdr")?;
    click(&mut a, SUB_NAV + 3)?;
    draw(&mut a, "06c_controls")?;
    a.goto(Page::Controls);
    draw(&mut a, "06d_controller")?;
    click(&mut a, SUB_NAV + 5)?;
    draw(&mut a, "06e_audio")?;
    click(&mut a, SUB_NAV + 4)?;
    a.until = 0.;
    draw(&mut a, "06f_ui_themes")?;
    a.search = Some("frame".into());
    a.menu = Some(SEARCH);
    draw(&mut a, "06g_search")?;
    a.search = None;
    a.menu = None;
    click(&mut a, NAV + 2)?;
    draw(&mut a, "11_mods")?;
    click(&mut a, NAV + 3)?;
    ensure!(a.page == Page::Saves);
    draw(&mut a, "")?;
    crowd(&mut a);
    draw(&mut a, "11b_saves")?;
    click(&mut a, NAV + 4)?;
    draw(&mut a, "12_system")?;
    for (i, name) in ["13_runtimes", "14_benchmark", "15_logs"].iter().enumerate() {
        click(&mut a, SUB_NAV + 1 + i as u32)?;
        draw(&mut a, "")?;
        draw(&mut a, name)?;
    }
    click(&mut a, NAV + 1)?;
    draw(&mut a, "")?;
    click(&mut a, SUB_NAV + 7)?;
    a.until = 0.;
    draw(&mut a, "07_tools")?;
    click(&mut a, STEAM)?;
    wait(&mut a)?;
    ensure!(a.installed, "VDF verification");
    let config_dir = root.join("fake-steam/userdata/42/config");
    let bytes = fs::read(config_dir.join("shortcuts.vdf"))?;
    ensure!(
        steam::VdfDoc::parse(&bytes)?.encode() == bytes && bytes.windows(6).any(|b| b == b"--play")
    );
    let grid = config_dir.join("grid");
    ensure!(fs::read_dir(&grid)?.count() == 5);
    for file in fs::read_dir(&grid)? {
        let file = file?.path();
        let dim = image::image_dimensions(&file)?;
        let (slot, _, _, _) = core::art::SLOTS
            .iter()
            .find(|(_, _, w, h)| (*w, *h) == dim)
            .context("Wrong Steam slot")?;
        if a.art.join(format!("{slot}.png")).is_file() {
            ensure!(
                core::read(&file, 32 << 20)?
                    == core::art::render(&[a.art.clone()], slot, dim.0, dim.1)?
            );
        }
    }
    draw(&mut a, "")?;
    click(&mut a, REPORT)?;
    let Action::Reveal(zip) = wait(&mut a)? else {
        bail!("Missing ZIP")
    };
    let archive = zip::ZipArchive::new(fs::File::open(&zip)?)?;
    ensure!(!archive.is_empty() && a.last_report.as_ref() == Some(&zip));
    a.crash = Some(preflight::decode_crash(0x887A0005_u32 as i32, root));
    a.goto(Page::Crash);
    draw(&mut a, "10_crash")?;
    if dropin {
        discover::verify(root)?;
    }
    #[cfg(windows)]
    let renderer = surface.name();
    #[cfg(not(windows))]
    let renderer = "soft";
    let result = format!(
        "PASS renderer={renderer} release={} verified_dropin={dropin} background=solid frames={} presets=series-s,ps5-pro warp=fixed custom_cap=165 VDF={} slots=5 ZIP={} entries={} crash=0x887A0005 renderer_contracts=ok",
        a.version,
        a.seq,
        bytes.len(),
        zip.metadata()?.len(),
        archive.len()
    );
    drop(archive);
    drop(a);
    let location = root.to_owned();
    temp.close()?;
    ensure!(!location.exists());
    Ok(result)
}
pub fn run(source: &Path, out: &Path) -> Result<()> {
    core::clean(out)?;
    fs::create_dir_all(out)?;
    let result = smoke(source, out);
    let msg = match &result {
        Ok(s) => s.clone(),
        Err(e) => format!("FAIL {e:#}"),
    };
    core::atomic(&out.join("smoke.txt"), msg.as_bytes())?;
    println!("{msg}");
    result.map(|_| ())
}
#[cfg_attr(test, test)]
fn renderer_contracts() -> Result<()> {
    use larp_ui::{
        primitives::{PacketError, SLOT_ALL},
        views::{HUD_ALPHA, Scene, SceneState, build},
    };
    use larp_ui_d3d12::{
        constants::ResolveConstants,
        frame::FrameCore,
        ring::{TOTAL_BYTES, signal_after_execute},
    };
    let mut text = TextSystem::new();
    let spec = OutputSpec::new(1920, 1080, 1);
    let mut p = FramePacket::with_capacity();
    build(
        Scene::LauncherGraphics,
        &mut p,
        &mut text,
        spec,
        1,
        &SceneState::default(),
    )
    .map_err(|e| anyhow::anyhow!("{e:?}"))?;
    ensure!(
        p.hits()
            .test(1159., 792., p.stamp(), SLOT_ALL)
            .is_some_and(|h| h.part == Part::StepLeft)
    );
    let mut core = FrameCore::new(spec);
    let mut ring = vec![0; TOTAL_BYTES];
    ensure!(core.begin(&p, 0, u64::MAX, &mut []).is_ok());
    ensure!(
        core.uploaded(p.atlas_generation(), p.atlas_revision() - 1)
            .is_ok()
    );
    ensure!(core.begin(&p, SLOT_ALL, 0, &mut ring) == Ok(None));
    ensure!(
        core.uploaded(p.atlas_generation(), p.atlas_revision())
            .is_ok()
    );
    ensure!(matches!(
        core.begin(&p, SLOT_ALL, 0, &mut ring),
        Ok(Some(_))
    ));
    let mut attempts = 0;
    signal_after_execute(
        || {
            attempts += 1;
            attempts == 2
        },
        || {
            ensure!(core.has_pending());
            Ok::<_, anyhow::Error>(())
        },
        || anyhow::anyhow!("Device lost"),
    )?;
    ensure!(core.commit(1).is_ok() && core.displayed_hits().unwrap().0.stamp() == p.stamp());
    let mut broken = FramePacket::with_capacity();
    broken.reset(spec, 2);
    let mut painter = Painter::new(&mut broken, &mut text);
    painter.begin_slot(SLOT_MIDDLE);
    painter.glass(
        Rect::new(2., 2., 40., 40.),
        vd::GLASS_TINT_SHEET,
        [4.; 4],
        0.,
    );
    ensure!(
        broken
            .push_quad(
                *p.quads()
                    .iter()
                    .find(|q| q.kind() == larp_ui::primitives::Kind::Glass)
                    .context("glass")?
            )
            .is_ok()
    );
    broken.finish();
    ensure!(matches!(
        broken.validate(spec),
        Err(PacketError::GlassOutside { .. })
    ));
    let c = ResolveConstants {
        mode: 0,
        paper_white_nits: 200.,
        origin: [u32::MAX, 1],
        size: [4, 4],
        pad: [0; 2],
    };
    ensure!(!c.fits([[4, 4], [16, 16], [16, 16]]));
    ensure!(
        HUD_ALPHA == 255
            && (vd::TEXT_SECONDARY.relative_luminance() + 0.05)
                / (vd::SURFACE_VOID.relative_luminance() + 0.05)
                >= 4.5
    );
    Ok(())
}
#[test]
fn smoke_exercises_all_destinations() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let out = dir.path().join("frames");
    run(dir.path(), &out)?;
    ensure!(fs::read_dir(&out)?.count() == 33);
    // `LARP_SMOKE_FRAMES`: a folder that gets the pictures, to look at them.
    if let Some(to) = std::env::var_os("LARP_SMOKE_FRAMES") {
        fs::create_dir_all(&to)?;
        for file in fs::read_dir(&out)? {
            let file = file?;
            fs::copy(file.path(), Path::new(&to).join(file.file_name()))?;
        }
    }
    Ok(())
}
#[test]
fn idle_title_fixture() {
    if std::env::var_os("LARP_IDLE_FIXTURE").is_some() {
        std::io::stdin().read_line(&mut String::new()).unwrap();
    }
}
