use super::*;
use discover::Release;
use larp_settings::{
    Value, legacy,
    lmb_config::LmbConfig,
    resolve::{Layers, resolve},
    store::Ini,
};

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PrewarmProgress {
    #[serde(default)]
    pub phase: String,
    #[serde(default)]
    pub done: u32,
    #[serde(default)]
    pub total: u32,
    #[serde(default)]
    pub message: String,
    #[serde(default)]
    pub pid: u32,
}

/// Read the engine's atomic `--progress-file` (`logs/prewarm-progress.json`) for the Launching view.
pub fn read_prewarm_progress(root: &Path) -> Option<PrewarmProgress> {
    let path = inside(root, Path::new("logs/prewarm-progress.json")).ok()?;
    let bytes = read(&path, 65536).ok()?;
    serde_json::from_slice(&bytes).ok()
}

pub fn native_progress(root: &Path) -> Option<PrewarmProgress> {
    use std::io::{Read, Seek, SeekFrom};
    let mut log = fs::File::open(inside(root, Path::new("logs/native-start.log")).ok()?).ok()?;
    let len = log.metadata().ok()?.len();
    log.seek(SeekFrom::Start(len.saturating_sub(8192))).ok()?;
    let mut bytes = vec![];
    log.take(8192).read_to_end(&mut bytes).ok()?;
    String::from_utf8_lossy(&bytes).lines().rev().find_map(|line| {
        let (fraction, message) = line.strip_prefix("PROGRESS ")?.split_once(' ')?;
        let (done, total) = fraction.split_once('/')?;
        let total = total.parse::<u32>().ok()?;
        (total > 0).then_some(PrewarmProgress {
            phase: "Preparing native shaders".into(),
            done: done.parse::<u32>().ok()?.min(total),
            total, message: message.to_string(), pid: 0,
        })
    })
}

fn same_installation(root: &Path, image: Option<&Path>) -> Result<bool> {
    let Some(path) = image.and_then(|p| p.canonicalize().ok()) else {
        eprintln!("warning: running game image could not be identified");
        return Ok(false);
    };
    Ok(path.starts_with(root.canonicalize()?))
}
#[test]
fn positive_match_only() {
    let d = tempfile::tempdir().unwrap();
    let r = d.path();
    assert!(!same_installation(r, None).unwrap());
    assert!(!same_installation(r, Some(&r.join("unknown"))).unwrap());
    assert!(same_installation(r, Some(r)).unwrap())
}
pub fn ensure_idle(root: &Path) -> Result<()> {
    let mut sys = sysinfo::System::new();
    sys.refresh_processes_specifics(
        sysinfo::ProcessesToUpdate::All,
        true,
        sysinfo::ProcessRefreshKind::nothing().with_exe(sysinfo::UpdateKind::Always),
    );
    let candidates: Vec<_> = sys
        .processes()
        .values()
        .filter(|p| p.name().eq_ignore_ascii_case("larp.exe"))
        .map(|p| p.pid())
        .collect();
    if !candidates.is_empty() {
        sys.refresh_processes_specifics(
            sysinfo::ProcessesToUpdate::Some(&candidates),
            true,
            sysinfo::ProcessRefreshKind::nothing().with_cmd(sysinfo::UpdateKind::Always),
        );
    }
    for p in sys.processes().values() {
        let n = p.name().to_string_lossy().to_ascii_lowercase();
        if matches!(
            n.as_str(),
            "larp.exe" | "larp-znver5.exe" | "larp-alderlake.exe" | "larp-beer-rr.exe" | "larp" | "huatweni-native.exe" | "tequila-native.exe"
        ) {
            // The read-only profile/cpu-variant queries use the same executable as the game.
            if p.cmd()
                .get(1)
                .is_some_and(|arg| arg == "nv-profile" || arg == "cpu-variant")
            {
                continue;
            }
            ensure!(
                !same_installation(root, p.exe())?,
                "game already running at this installation since {}",
                p.start_time()
            )
        }
    }
    Ok(())
}

/// Build v0.7.0 engine CLI arguments with `--config <root>\lmb.toml` and
/// `--progress-file <root>\logs\prewarm-progress.json`.
pub fn args_v07(root: &Path, title: &Path, cfg: &LmbConfig) -> Result<Vec<String>> {
    let console = cfg.effective_console();
    ensure!(title.is_absolute() && matches!(console, "series-s" | "series-x"));
    let config_path = root.join("lmb.toml");
    let progress_path = root.join("logs").join("prewarm-progress.json");
    let mut args = vec![
        "run".into(),
        title.to_str().context("title")?.into(),
        "--execute".into(),
        "--console".into(),
        console.into(),
        "--config".into(),
        config_path.to_str().context("config path")?.into(),
        "--progress-file".into(),
        progress_path.to_str().context("progress path")?.into(),
    ];
    if cfg.graphics.stream_budget > 0 {
        args.extend([
            "--stream-budget".into(),
            cfg.graphics.stream_budget.to_string(),
        ]);
    }
    if cfg.graphics.card_budget > 0 {
        args.extend(["--card-budget".into(), cfg.graphics.card_budget.to_string()]);
    }
    args.push("--".into());
    Ok(args)
}

pub fn args(title: &Path, console: &str, opt: &Map<String>) -> Result<Vec<String>> {
    ensure!(title.is_absolute() && matches!(console, "series-s" | "series-x"));
    let mut args = vec![
        "run".into(),
        title.to_str().context("title")?.into(),
        "--execute".into(),
        "--console".into(),
        console.into(),
    ];
    for k in ["stream_budget", "card_budget"] {
        if let Some(v) = opt
            .get(k)
            .filter(|s| !matches!(s.as_str(), "default" | "title"))
        {
            let n = v.parse::<u32>()?;
            ensure!(n > 0);
            args.extend([format!("--{}", k.replace('_', "-")), n.to_string()])
        }
    }
    args.push("--".into());
    Ok(args)
}
fn options(root: &Path) -> Result<Map<String>> {
    let p = root.join("options.ini");
    clean(&p)?;
    if !p.try_exists()? {
        return Ok(Map::new());
    }
    Ok(frontier::launch_options(&Ini::decode(&read(&p, 4 << 20)?)?))
}
fn wire(k: &str, v: &str) -> String {
    match (k, v) {
        ("streamline", "on") => "streamline",
        ("streamline", "off") => "",
        ("vsync" | "no_tearing" | "mfg_unlocker", "on") => "1",
        ("vsync" | "no_tearing" | "mfg_unlocker", "off") => "0",
        _ => v,
    }
    .into()
}
pub fn signed_preview(
    root: &Path,
    release: &Release,
    opt: &Map<String>,
    game: &Map<String>,
    env: &Map<String>,
) -> Result<(larp_settings::conflicts::Preview, Map<String>)> {
    let mut out: Map<String> = release
        .paths
        .iter()
        .map(|(k, p)| (k.clone(), root.join(p).to_string_lossy().into_owned()))
        .collect();
    let mut layers = Layers::default();
    for s in &release.catalog.settings {
        let source = if s.owner == "game" { game } else { opt };
        if let Some(v) = source.get(&s.key) {
            let v = v.to_ascii_lowercase();
            if s.domain.accepts(&Value::String(v.clone())) {
                layers.owner.insert(s.key.clone(), v.clone().into());
            } else {
                ensure!(
                    s.key == "frame_rate" && frontier::custom_rate(&v),
                    "unsupported saved {}",
                    s.key
                )
            }
            if let Some(e) = &s.env
                && s.owner == "options"
                && v != "default"
            {
                out.insert(e.clone(), wire(&s.key, &v));
            }
        }
        if let Some(e) = &s.env
            && let Some(v) = env.get(e)
            && s.domain.accepts(&Value::String(v.clone()))
        {
            layers.env_ini.insert(s.key.clone(), v.clone().into());
        }
    }
    let facts = Map::new();
    let plan = resolve(&release.catalog, &layers, &facts)?;
    let preview = larp_settings::conflicts::solve_mode(
        &release.catalog,
        &release.rules,
        &plan.effective,
        &facts,
        &plan.pins,
        true,
    )?;
    Ok((preview, out))
}
fn signed_env(
    root: &Path,
    release: &Release,
    opt: &Map<String>,
    game: &Map<String>,
    env: &Map<String>,
) -> Result<(Map<String>, Vec<String>)> {
    let (preview, mut out) = signed_preview(root, release, opt, game, env)?;
    ensure!(
        preview.blockers.is_empty(),
        "conflicts {:?}",
        preview.blockers
    );
    for change in preview.changes {
        let s = release.catalog.get(&change.key)?;
        let key = s.env.clone().context("unsupported repair")?;
        if let Some(v) = change.after.as_ref().and_then(Value::as_str) {
            out.insert(key, wire(&change.key, v));
        } else {
            out.remove(&key);
        }
    }
    if out.get("LARP_FG_BACKEND").is_some_and(String::is_empty) {
        out.remove("LARP_FG_BACKEND");
    }
    if out.get("LARP_FRAME_WARP").is_some_and(|s| s == "on") {
        out.insert("LARP_FG_BACKEND".into(), "native".into());
    }
    let mut warnings = Vec::new();
    for key in [frontier::SHADER_REPLACE, "LARP_CORES"] {
        if let Ok(value) = std::env::var(key)
            && !value.is_empty()
        {
            out.insert(key.into(), value);
        }
    }
    frontier::core_placement(opt, env, &mut out, frontier::intel_hybrid());
    frontier::shader_overrides(root, opt, env, &mut out, &mut warnings)?;
    signed_overrides(
        &mut out,
        std::env::var("LARP_TEXTURE_BIAS").ok().as_deref(),
        env,
    );
    Ok((out, warnings))
}

fn signed_overrides(out: &mut Map<String>, bias: Option<&str>, env: &Map<String>) {
    let key = "LARP_TEXTURE_BIAS";
    if let Some(value) = bias.filter(|s| !s.is_empty()) {
        out.insert(key.into(), value.into());
    } else {
        out.entry(key.into()).or_insert_with(|| "auto".into());
    }
    for (k, v) in env {
        if v.is_empty() {
            out.remove(k);
        } else {
            out.insert(k.clone(), v.clone());
        }
    }
}
#[test]
fn signed_texture_bias_precedence() {
    let key = "LARP_TEXTURE_BIAS";
    let layer = |value: Option<&str>| {
        value
            .map(|s| Map::from([(key.into(), s.to_owned())]))
            .unwrap_or_default()
    };
    for (option, shell, ini, expected) in [
        (None, None, None, Some("auto")),
        (Some("1"), Some(""), None, Some("1")),
        (Some("1"), Some("0.75"), None, Some("0.75")),
        (Some("1"), Some("0.75"), Some("0.5"), Some("0.5")),
        (Some("1"), Some("0.75"), Some(""), None),
    ] {
        let mut out = layer(option);
        signed_overrides(&mut out, shell, &layer(ini));
        assert_eq!(out.get(key).map(String::as_str), expected);
    }
}

fn logs(root: &Path) -> Result<(fs::File, fs::File)> {
    let log = root.join("logs");
    clean(&log)?;
    fs::create_dir_all(&log)?;
    let open = |name: &str| -> Result<fs::File> {
        let p = log.join(name);
        clean(&p)?;
        if p.try_exists()? {
            let prev = log.join(format!("{name}.prev"));
            clean(&prev)?;
            fs::rename(&p, prev)?
        }
        Ok(fs::File::create_new(p)?)
    };
    Ok((open("play.log")?, open("play.log.err")?))
}
pub fn vrr_rate(hz: u32, game: &Map<String>) -> Option<u32> {
    use larp_settings::pacing::*;
    let fg = game
        .get("frame_generation")
        .and_then(|s| s.strip_suffix('x'))
        .and_then(|s| s.parse::<u8>().ok())
        .filter(|m| (2..=6).contains(m))
        .unwrap_or(1);
    resolve_cap(
        CapRequest::Auto,
        Some(Display {
            num: hz.into(),
            den: 1,
            vrr_confirmed_or_assumed: true,
        }),
        Some(fg),
        Policy::default(),
    )
    .map(|p| p.base_millihz / 1000)
}
pub struct LaunchPlan {
    title_id: String,
    base: PathBuf,
    r: Release,
    use_v07: bool,
    native_renderer: Option<Map<String>>,
    argv: Vec<String>,
    vars: Map<String>,
    env: Map<String>,
    game: Map<String>,
    screen: Option<String>,
    warnings: Vec<String>,
    memory: Option<String>,
    _lock: fs::File,
    #[cfg(windows)]
    _mutex: std::os::windows::io::OwnedHandle,
}

#[test]
fn play_uses_verified_engine_capabilities_and_migrates_under_its_launch_lock() -> Result<()> {
    for version in ["v0.7.0-ux-preview", "v0.6.3"] {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        fs::create_dir_all(root.join("bin"))?;
        fs::create_dir_all(root.join("data/1234ABCD"))?;
        fs::write(
            root.join("bin/version.json"),
            format!(r#"{{"version":"{version}"}}"#),
        )?;
        fs::write(root.join("bin/larp.exe"), b"engine")?;
        fs::write(root.join("title.exe"), b"title")?;
        fs::write(root.join("options.ini"), "ds_speaker = off\n")?;
        let settings = root.join("data/1234ABCD/settings.ini");
        fs::write(&settings, "[picture]\nhdr_vignette = 0.50\n")?;
        let v07 = version.contains("0.7");
        if !v07 {
            fs::write(root.join("lmb.toml"), "[meta]\nsetup_done = true\n")?;
        }
        let plan = prepare(root, (!v07).then_some("PS5 Pro"), true, || {
            Ok(discover::Hardware {
                vendor: Some(0x1002),
                ..Default::default()
            })
        })?;
        for flag in ["--config", "--progress-file"] {
            assert_eq!(plan.argv.iter().any(|arg| arg == flag), v07);
        }
        drop(plan);
        assert_eq!(settings.exists(), !v07);
        assert_eq!(root.join("options.ini").exists(), !v07);
        if v07 {
            let mut cfg = store::load_lmb(root)?;
            assert!(!cfg.controls.ds_speaker && cfg.graphics.vignette);
            cfg.ui.reduce_motion = true;
            store::save_lmb(root, &cfg, "Reduce motion")?;
            assert_eq!(store::load_lmb(root)?.graphics.game["hdr_vignette"], "0.50");
        }
    }
    Ok(())
}

#[test]
fn beer_rr_engine_starts_only_when_wanted_possible_and_installed() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    fs::create_dir_all(root.join("bin"))?;
    fs::write(root.join("bin/version.json"), r#"{"version":"v0.7.0"}"#)?;
    fs::write(root.join("bin/larp.exe"), b"engine")?;
    let hardware = |vendor, gpu: &str| discover::Hardware {
        vendor: Some(vendor),
        gpu: Some(gpu.into()),
        ..Default::default()
    };
    let rtx = hardware(0x10de, "NVIDIA GeForce RTX 3080");
    let started = |cfg: &LmbConfig, hw: &discover::Hardware| -> Result<bool> {
        let mut r = discover::verify_for_launch_with_options(root, false)?;
        let host = frontier::Host { gpu: hw.clone(), ..Default::default() };
        let (mut vars, _) = frontier::v07_env(root, cfg, &host)?;
        let normal = vars.clone();
        choose_beer_rr(root, cfg, hw, &mut r, &mut vars)?;
        let beer = r.exe.ends_with("larp-beer-rr.exe");
        assert!(r.image.is_some());
        if beer {
            assert_eq!(r.hash, digest(b"beer"));
            assert_eq!((&*vars["LARP_RR_RAW"], &*vars["LARP_RR_RAW_TITLE"]), ("1", "beer"));
            assert_eq!(vars["LARP_FRAME_GENERATION"], "off");
            assert_eq!(
                Path::new(&vars["LARP_CACHE_DIR"]),
                Path::new(&normal["LARP_CACHE_DIR"]).join("beer-rr")
            );
        } else {
            assert_eq!(r.hash, digest(b"engine"));
            assert_eq!(vars, normal);
            assert!(!vars.contains_key("LARP_RR_RAW"));
        }
        Ok(beer)
    };
    let stock = LmbConfig::default();
    let mut cfg = stock.clone();
    cfg.graphics.set_beer_rr(true);
    assert!(!started(&cfg, &rtx)?, "engine is not installed");
    fs::write(root.join(discover::BEER_RR), b"beer")?;
    assert!(started(&cfg, &rtx)?);
    assert!(!started(&stock, &rtx)?);
    assert!(!started(&cfg, &hardware(0x10de, "NVIDIA GeForce GTX 1660"))?);
    assert!(!started(&cfg, &hardware(0x1002, "AMD Radeon RX 7900 XTX"))?);
    cfg.graphics.rt_ultra = "off".into();
    assert!(!started(&cfg, &rtx)?);
    Ok(())
}

impl LaunchPlan {
    /// Engine exe, argv, engine variables and process environment (for the VIrage benchmark).
    pub(crate) fn benchmark_parts(&self) -> (&Path, &[String], &Map<String>, &Map<String>) {
        (&self.r.exe, &self.argv, &self.vars, &self.env)
    }
}

pub fn preflight(root: &Path, hw: &discover::Hardware) -> Result<LaunchPlan> {
    prepare(root, None, false, || Ok(hw.clone()))
}

/// Swap in the Beer RR engine and its variables when it is wanted and can run here.
/// On an error the normal engine stays in place.
fn choose_beer_rr(
    root: &Path,
    cfg: &LmbConfig,
    hw: &discover::Hardware,
    r: &mut Release,
    vars: &mut Map<String>,
) -> Result<()> {
    if frontier::beer_rr(root, cfg, hw) {
        discover::use_beer_rr(root, r)?;
        frontier::beer_rr_env(vars);
    }
    Ok(())
}

fn prepare(
    root: &Path,
    profile: Option<&str>,
    force_v3: bool,
    hardware: impl FnOnce() -> Result<discover::Hardware>,
) -> Result<LaunchPlan> {
    let base = resolved_root(root)?;
    let root = base.as_path();
    inside(root, Path::new("logs"))?;
    #[cfg(windows)]
    let _mutex = win::mutex()?;
    let mut r = discover::verify_for_launch_with_options(root, force_v3)?;
    let _lock =
        lock(root, ".launcher-start.lock").context("Another launch or save is in progress")?;
    updater::native::stop_background(root)?;
    ensure_idle(root)?;
    if root.join("settings-backup/pending.json").try_exists()? {
        store::recover_for_play(root)?;
        r = discover::verify_for_launch_with_options(root, force_v3)?;
    }

    let title = discover::game(root, &discover::steam_roots(), &discover::xbox_roots())
        .context("Select target executable")?;
    let title_id = discover::title_id(root, Some(&title));

    if r.is_v07 {
        // Ensure lmb.toml exists (migrating from legacy v0.6 once if needed)
        let (mut cfg, mut mig) = migrate::migrate_if_needed_locked(root, &_lock)?;
        if let Some(notice) = migrate::check_and_quarantine_shader_replace(root, &r.version)? {
            mig.warnings.push(format!(
                "Quarantined stale shader-replace to {}: {}",
                notice.quarantined_to.display(),
                notice.reason
            ));
        }
        if frontier::reconcile_cache_epoch(
            root,
            &mut cfg,
            frontier::ReleaseShaders::of(&r),
            std::env::var_os("LOCALAPPDATA")
                .map(PathBuf::from)
                .as_deref(),
        )
        .changed
            && let Some(edit) = store::preview_lmb(root, &cfg)?
        {
            store::save_locked(root, &[edit])?;
        }
        if let Some(p) = profile {
            cfg.apply_profile(p)?;
            // Save updated lmb.toml without re-acquiring .launcher-start.lock (we already hold it)
            if let Some(edit) = store::preview_lmb(root, &cfg)? {
                store::save_locked(root, &[edit])?;
            }
        } else if !root.join("lmb.toml").is_file() {
            if let Some(edit) = store::preview_lmb(root, &cfg)? {
                store::save_locked(root, &[edit])?;
            }
        }

        let hw = hardware()?;
        let runtime_exes = preflight::runtime_exe_paths(root);
        // Tests launch from temporary folders; keep those out of the user's Windows settings.
        if !cfg!(test) {
            let _ = preflight::ensure_gpu_preference(&runtime_exes);
            let _ = preflight::ensure_game_bar_registration(&runtime_exes);
        }
        let _ = preflight::run_health_checks(root, &cfg, &hw, None);

        let host = frontier::Host::probe(root, cfg.effective_console() == "series-s", hw.clone());
        let (mut vars, mut warnings) = frontier::v07_env(root, &cfg, &host)?;
        warnings.extend(mig.warnings);
        // After an illegal instruction only the universal engine is safe to try.
        if !force_v3 && let Err(err) = choose_beer_rr(root, &cfg, &hw, &mut r, &mut vars) {
            warnings.push(format!("Beer RR engine not used: {err:#}"));
        }
        crate::nvidia::check_v07(root, &cfg, &hw)?;

        let argv = args_v07(root, &title, &cfg)?;
        let screen = hw.selected_resolution(&cfg.display.monitor);
        return Ok(LaunchPlan {
            title_id,
            native_renderer: cfg.ui.native_renderer.then(|| native_options(root, &cfg, screen.as_deref())),
            base,
            r,
            use_v07: true,
            argv,
            vars,
            env: cfg.overrides.clone(),
            game: cfg.graphics.game.clone(),
            screen,
            warnings,
            memory: None,
            _lock,
            #[cfg(windows)]
            _mutex,
        });
    }

    // Legacy v0.6.x compatibility path
    let opt = options(root).context("Cannot read options.ini")?;
    let console = if opt.get("_console").is_some_and(|v| v == "s")
        || opt.get("console").is_some_and(|s| s == "series-s")
    {
        "series-s"
    } else {
        &r.console
    };
    let argv = if r.legacy {
        args(
            &title,
            console,
            &frontier::validated(&legacy::load_for(&r.version)?, &opt)?,
        )?
    } else {
        args(&title, console, &opt)?
    };
    let env = frontier::env_file(root).context("Cannot read env.ini")?;
    let settings = inside(root, Path::new(&discover::settings_rel(&title_id)))?;
    let game = if settings.try_exists()? {
        Ini::decode(&read(&settings, 4 << 20)?)
            .context("Cannot read settings.ini")?
            .all_values()
    } else {
        Map::new()
    };
    let hw = if r.legacy {
        hardware()?
    } else {
        Default::default()
    };
    let monitor_sel = opt.get("monitor").map(String::as_str).unwrap_or("primary");
    let (mut vars, mut warnings, memory) = if r.legacy {
        let l = legacy::load_for(&r.version)?;
        let (preview, _) = frontier::preview(root, &l, &opt, &game, &env, &hw)?;
        ensure!(
            preview.blockers.is_empty(),
            "conflicts {:?}",
            preview.blockers
        );
        let host = frontier::Host::probe(root, console == "series-s", hw.clone());
        let (vars, warnings) = frontier::scoped_env(root, &l, &opt, &game, &env, &host)?;
        crate::nvidia::check(root, &game, &vars, &hw)?;
        let low_ram = frontier::validated(&l, &opt)?
            .get("low_memory")
            .is_some_and(|v| v == "on");
        let memory = Some(frontier::memory_summary(low_ram, &vars));
        (vars, warnings, memory)
    } else {
        let (vars, warnings) = signed_env(root, &r, &opt, &game, &env)?;
        (vars, warnings, None)
    };
    if profile.is_some() {
        warnings.push("Profiles require v0.7. Using the installed v0.6 INI settings.".into());
    }
    if r.legacy {
        if !env.contains_key("LARP_MONITOR")
            && let Some(m) = opt
                .get("monitor")
                .map(|m| m.trim())
                .filter(|m| {
                    !m.is_empty()
                        && !m.eq_ignore_ascii_case("primary")
                        && !m.eq_ignore_ascii_case("default")
                })
        {
            vars.insert("LARP_MONITOR".into(), m.to_string());
        }
        if !env.contains_key("LARP_FRAME_RATE") {
            if opt.get("launcher_pacing").is_some_and(|v| v == "auto") {
                let hz = hw
                    .selected_refresh(monitor_sel)
                    .context("Refresh unavailable. Pick a fixed cap.")?;
                let cap = vrr_rate(hz, &game).context("Invalid display rate")?;
                vars.insert("LARP_FRAME_RATE".into(), cap.to_string());
                // Never export competing LARP_FRAME_PACING + LARP_FRAME_RATE together
                vars.remove("LARP_FRAME_PACING");
                vars.remove("LARP_FRAME_PACING_FPS");
            } else if opt.contains_key("launcher_pacing")
                && let Some(rate) = game.get("frame_rate").filter(|s| {
                    frontier::custom_rate(s)
                        && !matches!(s.as_str(), "30" | "40" | "60" | "120" | "240")
                })
            {
                vars.insert("LARP_FRAME_RATE".into(), rate.clone());
                vars.remove("LARP_FRAME_PACING");
                vars.remove("LARP_FRAME_PACING_FPS");
            }
        }
    }
    let screen = hw.selected_resolution(monitor_sel);
    Ok(LaunchPlan {
        title_id,
        base,
        r,
        use_v07: false,
        native_renderer: None,
        argv,
        vars,
        env,
        game,
        screen,
        warnings,
        memory,
        _lock,
        #[cfg(windows)]
        _mutex,
    })
}

pub fn launcher_log(root: &Path, message: &str) {
    use std::io::Write;
    let write = || -> Result<()> {
        let p = inside(root, Path::new("logs/launcher.log"))?;
        fs::create_dir_all(p.parent().unwrap())?;
        if p.metadata().is_ok_and(|md| md.len() > 256 * 1024) {
            let prev = inside(root, Path::new("logs/launcher.log.prev"))?;
            fs::rename(&p, prev)?;
        }
        writeln!(
            fs::OpenOptions::new().create(true).append(true).open(p)?,
            "{} {}",
            time::OffsetDateTime::now_utc().unix_timestamp(),
            message.chars().take(1536).collect::<String>()
        )?;
        Ok(())
    };
    let _ = write();
}

#[cfg(any(windows, test))]
fn isolated_hardware(
    root: &Path,
    cmd: &mut std::process::Command,
    limit: std::time::Duration,
) -> Result<discover::Hardware> {
    let mut probe = || -> Result<_> {
        let mut child = cmd.stdout(std::process::Stdio::piped()).spawn()?;
        let status = crate::nv_heap::bounded(&mut child, limit)?;
        ensure!(status.success(), "Hardware probe exited with {status}");
        Ok(serde_json::from_reader(
            child.stdout.take().context("Hardware probe output")?,
        )?)
    };
    probe()
        .context("Hardware probe failed")
        .inspect_err(|e| launcher_log(root, &format!("{e:#}")))
}
fn play_hardware(
    facts: Option<&str>,
    cold: impl FnOnce() -> Result<discover::Hardware>,
) -> Result<discover::Hardware> {
    let hw: discover::Hardware = match facts {
        Some(json) => serde_json::from_str(json)?,
        None => cold()?,
    };
    // The game's HUD names the card from this: inside the game the frame-gen
    // unlock reports another model. The game inherits the launcher's environment.
    if let Some(gpu) = hw.gpu.as_deref().map(str::trim).filter(|g| !g.is_empty()) {
        // SAFETY: Windows keeps the environment behind a lock; nothing here reads it concurrently.
        unsafe { std::env::set_var("HUATWENI_GPU_NAME", gpu) };
    }
    Ok(hw)
}
#[test]
fn hardware_pass_through() -> Result<()> {
    let hw = discover::Hardware {
        refresh: Some(144),
        ram_mib: 32563,
        gpu: Some("Test GPU".into()),
        ..Default::default()
    };
    let data = serde_json::to_string(&hw)?;
    let got = play_hardware(Some(&data), || panic!("unexpected probe"))?;
    assert_eq!(serde_json::to_string(&got)?, data);
    assert_eq!(
        frontier::Host::probe(tempfile::tempdir()?.path(), false, got).ram,
        32563
    );
    assert!(play_hardware(Some("invalid"), || panic!()).is_err());
    Ok(())
}
#[test]
fn hardware_timeout() -> Result<()> {
    if std::env::var_os("LARP_PROBE_SLEEP").is_some() {
        std::thread::sleep(std::time::Duration::from_secs(5));
        return Ok(());
    }
    let dir = tempfile::tempdir()?;
    let mut cmd = std::process::Command::new(std::env::current_exe()?);
    cmd.args(["--exact", "launch::hardware_timeout"])
        .env("LARP_PROBE_SLEEP", "1");
    let now = std::time::Instant::now();
    let err = play_hardware(None, || {
        isolated_hardware(dir.path(), &mut cmd, std::time::Duration::from_millis(100))
    })
    .unwrap_err();
    assert_eq!(
        err.downcast_ref::<std::io::Error>().unwrap().kind(),
        std::io::ErrorKind::TimedOut
    );
    assert!(now.elapsed().as_secs() < 3);
    assert!(
        fs::read_to_string(dir.path().join("logs/launcher.log"))?.contains("Hardware probe failed")
    );
    Ok(())
}
fn seed_settings(
    root: &Path,
    title_id: &str,
    tag: &str,
    game: &Map<String>,
    vars: &Map<String>,
    screen: Option<&str>,
) -> Result<()> {
    let legacy = legacy::load_for(tag)?;
    let options = frontier::validated(&legacy, &options(root)?)?;
    let rate = match options["frame_rate"].as_str() {
        "menu" => legacy.preset.set["frame_rate"]
            .as_str()
            .context("missing frame rate")?,
        rate => rate,
    };
    let seeds = frontier::game_seeds(&options["resolution"], screen, game, vars);
    if seeds.is_empty()
        && game
            .get("frame_rate")
            .is_some_and(|v| !v.eq_ignore_ascii_case("default"))
    {
        return Ok(());
    }
    let path = discover::settings_rel(title_id);
    let settings = inside(root, Path::new(&path))?;
    let parent = settings.parent().context("Missing settings directory")?;
    fs::create_dir_all(parent)?;
    let _settings_lock = lock(parent, "settings.ini.lock").context("Game settings are in use")?;
    let edit = store::preview(root, &path, |ini| {
        ensure!(ini.all_values() == *game, "Settings changed before launch");
        for (key, value) in &seeds {
            ini.set_game(key, value)?;
        }
        if let Some(current) = game.get("frame_rate")
            && (!current.eq_ignore_ascii_case("default")
                || options["frame_rate"] != "menu"
                || game.iter().any(|(key, value)| {
                    !matches!(key.as_str(), "borderless" | "language" | "vehicle_camera")
                        && !value.is_empty()
                        && !value.eq_ignore_ascii_case("default")
                })
                || ini.text().lines().any(|line| {
                    line.trim_start()
                        .strip_prefix(';')
                        .is_some_and(|s| s.trim_start().starts_with("frontier-profile:"))
                })
                || root
                    .join(discover::profile_applied_rel(title_id))
                    .try_exists()?
                || [
                    "resolution",
                    "stream_budget",
                    "kept_textures",
                    "ui_half",
                    "rt_experimental",
                    "rr_rt_blend",
                    "stream_pool_12g",
                ]
                .iter()
                .any(|key| options[*key] != legacy.plan.options[*key][0]))
        {
            return Ok(());
        }
        ini.set_game("frame_rate", rate)
    })?;
    if let Some(edit) = edit {
        store::save_locked(root, &[edit])?;
    }
    Ok(())
}

#[test]
fn v06_plain_launch_rate_preserves_customizations() -> Result<()> {
    for (before, option, expected) in [
        ("", "menu", "unlimited"),
        ("frame_rate = default\nborderless = on", "menu", "unlimited"),
        (
            "frame_rate = default\nupscaler_mode = native",
            "menu",
            "default",
        ),
        ("frame_rate = 60 # keep", "menu", "60"),
        ("", "120", "120"),
        ("", "unlimited", "unlimited"),
    ] {
        let d = tempfile::tempdir()?;
        let root = d.path();
        let path = root.join("data/1234ABCD/settings.ini");
        fs::write(root.join("options.ini"), format!("frame_rate = {option}"))?;
        if !before.is_empty() {
            fs::create_dir_all(path.parent().unwrap())?;
            fs::write(&path, before)?;
        }
        seed_settings(
            root,
            "1234ABCD",
            legacy::V06,
            &Ini::decode(before.as_bytes())?.all_values(),
            &Map::new(),
            None,
        )?;
        assert_eq!(
            Ini::decode(&fs::read(&path)?)?.all_values()["frame_rate"],
            expected
        );
    }
    Ok(())
}

pub fn play(root: &Path, facts: Option<&str>) -> Result<i32> {
    play_with_options(root, facts, None, false)
}

pub fn play_with_options(
    root: &Path,
    facts: Option<&str>,
    profile: Option<&str>,
    force_v3: bool,
) -> Result<i32> {
    play_inner(root, facts, profile, force_v3, false)
}

/// Build the shader pipelines without playing (`LARP_PRELOAD=1`): the engine makes every
/// pipeline earlier runs listed, saves them and exits, so the next start's menu hold is short.
/// Blocks until the engine exits; the exit code is the engine's.
pub fn preload_shaders(root: &Path, facts: Option<&str>) -> Result<i32> {
    play_inner(root, facts, None, false, true)
}

// Native doesn't read lmb.toml. Translate only choices both renderers understand.
// These values are never sent to the classic process, even on fallback.
fn native_options(root: &Path, cfg: &LmbConfig, screen: Option<&str>) -> Map<String> {
    let g = &cfg.graphics;
    let mut out = Map::new();
    if let Some(size) = frontier::display_resolution(&cfg.display.resolution, screen, false) {
        out.insert("LARP_RESOLUTION".into(), size);
    }
    let up: &str = match g.upscaler.as_str() {
        "dlss-rr" => "dlss",
        "dlss" | "xess" | "fsr" => &g.upscaler,
        _ => "off",
    };
    let scale = match g.upscaler_mode.as_str() {
        "perf" => "0.5",
        "ultra-perf" => "0.33333333",
        "ultra-quality" => "0.77",
        "balanced" => "0.58",
        "native" => "1",
        _ => "0.66666667",
    };
    let d = &cfg.display;
    for (name, value) in [
        ("LARP_HDR", if d.hdr { "on" } else { "off" }.to_owned()),
        ("LARP_HDR_PAPER_WHITE", d.hdr_paper_white.clamp(80, 500).to_string()),
        ("LARP_HDR_BRIGHTNESS", d.hdr_brightness.clamp(0.25, 4.).to_string()),
        ("LARP_HDR_PEAK_NITS", d.hdr_peak_nits.min(10000).to_string()),
        ("LARP_VSYNC", u8::from(d.vsync).to_string()),
        ("HUATWENI_SETTINGS_SEED", "1".into()),
        ("LARP_MNK", u8::from(cfg.controls.kbm_enabled).to_string()),
        ("LARP_DS_HAPTICS", u8::from(cfg.controls.ds_haptics).to_string()),
        ("LARP_DS_TRIGGERS", u8::from(cfg.controls.ds_triggers).to_string()),
        ("LARP_PERF_OVERLAY", cfg.ui.perf_overlay.clone()),
        ("LARP_PANEL_COLOR", cfg.ui.panel_color.clone()),
        ("LARP_MENU_KEY", "F10".into()),
        ("LARP_PANEL_KEY", "F9".into()),
        ("LARP_SHOT_KEY", "F11".into()),
        ("LARP_DS_SPEAKER", u8::from(cfg.controls.ds_speaker).to_string()),
        ("LARP_REFLEX", match g.reflex.as_str() { "on" => "on", "boost" => "boost", _ => "off" }.to_owned()),
        ("HUATWENI_ROOT", root.to_string_lossy().into_owned()),
        ("HUATWENI_VERSION", env!("CARGO_PKG_VERSION").to_owned()),
        ("LARP_MODS_DIR", root.join("mods").to_string_lossy().into_owned()),
    ] {
        out.insert(name.into(), value);
    }
    if d.frame_rate > 0 {
        out.insert("LARP_FRAME_RATE".into(), d.frame_rate.min(1000).to_string());
    }
    for (name, text, min) in [
        ("LARP_DRAW_SCALE", &g.view_distance, 0.2),
        ("LARP_CROWD_DENSITY", &g.crowd_density, 0.),
        ("LARP_TRAFFIC_DENSITY", &g.traffic_density, 0.),
    ] {
        let n = text.trim_end_matches('%').parse::<f32>().unwrap_or(1.);
        let part = if text.ends_with('%') { n / 100. } else { n };
        if part.is_finite() { out.insert(name.into(), part.clamp(min, 1.5).to_string()); }
    }
    if let Some(lang) = g.game.get("language").filter(|v| !matches!(v.as_str(), "" | "default")) {
        out.insert("LARP_LANGUAGE".into(), lang.clone());
    }
    for (name, on) in [("LARP_DEPTH_OF_FIELD", g.depth_of_field), ("LARP_VIGNETTE", g.vignette), ("LARP_HEAT_HAZE", g.heatwave)] {
        out.insert(name.into(), if on { "on" } else { "off" }.into());
    }
    if let Some(blur) = g.game.get("motion_blur").filter(|v| matches!(v.as_str(), "on" | "off")) {
        out.insert("HUATWENI_MOTION_BLUR".into(), blur.clone());
    }
    if matches!(g.sharpen_mode.as_str(), "rcas" | "cas") {
        out.insert("LARP_SHARPENER".into(), g.sharpen_mode.clone());
    }
    if let Some(n) = g.game.get("upscaler_sharpening").and_then(|v| v.parse::<f32>().ok()).filter(|n| (0. ..=1.).contains(n)) {
        out.insert("LARP_SHARPENING".into(), n.to_string());
    }
    out.insert("LARP_UPSCALER".into(), up.into());
    out.insert("LARP_UPSCALER_SCALE".into(), scale.into());
    out.insert("LARP_RR".into(), if g.upscaler == "dlss-rr" { "on" } else { "off" }.into());
    let fg: &str = match g.frame_generation.as_str() {
        "2x" | "3x" | "4x" if matches!(g.frame_generator.as_str(), "fsr" | "dlss" | "xess") => &g.frame_generation,
        _ => "off",
    };
    out.insert("LARP_FRAME_GENERATION".into(), fg.into());
    if fg != "off" {
        out.insert("LARP_FRAME_GENERATOR".into(), g.frame_generator.clone());
        let dll = root.join("bin/mfg/MFGUnlocker.dll");
        if g.frame_generator == "dlss" && g.mfg_unlocker != "off" && dll.is_file() {
            out.insert("LARP_MFG_UNLOCKER".into(), dll.to_string_lossy().into_owned());
        }
    }
    out
}

#[test]
fn native_settings_follow_tequila_071_parser_domains() {
    let mut cfg = LmbConfig::default();
    for mode in ["ultra-perf", "perf", "balanced", "quality", "ultra-quality", "native"] {
        cfg.graphics.upscaler_mode = mode.into();
        let vars = native_options(Path::new("."), &cfg, None);
        let ratio = vars["LARP_UPSCALER_SCALE"].parse::<f64>().unwrap();
        assert!((0.33..=1.).contains(&ratio));
        if mode == "balanced" { assert_eq!(ratio, 0.58); }
    }
    for value in ["0%", "10%", "25%", "40%", "50%", "65%", "75%", "85%", "100%", "125%", "150%"] {
        cfg.graphics.crowd_density = value.into();
        cfg.graphics.traffic_density = value.into();
        let vars = native_options(Path::new("."), &cfg, None);
        for key in ["LARP_CROWD_DENSITY", "LARP_TRAFFIC_DENSITY"] {
            let ratio = vars[key].parse::<f32>().unwrap();
            assert!((0.0..=1.5).contains(&ratio));
            assert_eq!(ratio, value.trim_end_matches('%').parse::<f32>().unwrap() / 100.);
        }
    }
    for v in ["0.75","0.80","1.00","1.25","1.50","2.00","3.00","4.00"] {
        cfg.graphics.view_distance = v.into();
        let vars = native_options(Path::new("."), &cfg, None);
        assert!((0.2..=1.5).contains(&vars["LARP_DRAW_SCALE"].parse::<f32>().unwrap()));
    }
    for v in ["off", "dlss", "dlss-rr", "fsr", "xess"] {
        cfg.graphics.upscaler = v.into();
        for generator in ["dlss", "fsr", "xess"] {
            cfg.graphics.frame_generator = generator.into();
            for generation in ["off", "2x", "3x", "4x", "5x", "6x"] {
                cfg.graphics.frame_generation = generation.into();
                let vars = native_options(Path::new("."), &cfg, None);
                assert!(matches!(vars["LARP_FRAME_GENERATION"].as_str(), "off" | "2x" | "3x" | "4x"));
                assert!(matches!(vars["LARP_UPSCALER"].as_str(), "off" | "dlss" | "fsr" | "xess"));
                assert!(matches!(vars["LARP_HDR"].as_str(), "off" | "on"));
                assert!(matches!(vars["LARP_REFLEX"].as_str(), "off" | "on" | "boost"));
            }
        }
    }
}

#[test]
fn native_progress_ignores_partial_lines() -> Result<()> {
    let dir = tempfile::tempdir()?;
    fs::create_dir(dir.path().join("logs"))?;
    fs::write(dir.path().join("logs/native-start.log"), "text\nPROGRESS 9/20 Shader conversion\nPROGRESS 0/0 reset\nPROGRESS 10/")?;
    let p = native_progress(dir.path()).unwrap();
    assert_eq!((p.done, p.total, p.message.as_str()), (9, 20, "Shader conversion"));
    Ok(())
}

#[test]
fn native_takes_the_picture_effects_along() {
    let mut cfg = LmbConfig::default();
    (cfg.graphics.depth_of_field, cfg.graphics.vignette, cfg.graphics.heatwave) = (false, true, false);
    cfg.graphics.sharpen_mode = "rcas".into();
    cfg.graphics.game.insert("motion_blur".into(), "off".into());
    cfg.graphics.game.insert("upscaler_sharpening".into(), "0.2".into());
    let vars = native_options(Path::new("."), &cfg, None);
    let got = ["LARP_DEPTH_OF_FIELD", "LARP_VIGNETTE", "LARP_HEAT_HAZE", "LARP_SHARPENER", "LARP_SHARPENING", "HUATWENI_MOTION_BLUR"].map(|k| vars[k].as_str());
    assert_eq!(got, ["off", "on", "off", "rcas", "0.2", "off"]);
    cfg.graphics.game.insert("motion_blur".into(), "default".into());
    assert!(!native_options(Path::new("."), &cfg, None).contains_key("HUATWENI_MOTION_BLUR"));
}

#[test]
fn native_maps_supported_generation_only() {
    let mut cfg = LmbConfig::default();
    cfg.graphics.upscaler = "dlss-rr".into();
    cfg.graphics.frame_generation = "2x".into();
    cfg.graphics.frame_generator = "dlss".into();
    let vars = native_options(Path::new("."), &cfg, Some("2560x1440"));
    assert_eq!(vars["LARP_RESOLUTION"], "2560x1440");
    assert_eq!(vars["LARP_UPSCALER"], "dlss");
    assert_eq!(vars["LARP_RR"], "on");
    assert_eq!(vars["LARP_FRAME_GENERATION"], "2x");
    assert_eq!(vars["LARP_FRAME_GENERATOR"], "dlss");
    cfg.graphics.frame_generation = "6x".into();
    assert_eq!(native_options(Path::new("."), &cfg, Some("2560x1440"))["LARP_FRAME_GENERATION"], "off");
}

/// The native renderer always takes the larger console's settings. With the smaller one's it leaves out the light that
/// walls and ground throw back: shadows and skin go nearly black. Classic shows that light with either choice.
fn native_args(args: &[String]) -> Vec<String> {
    let mut out: Vec<String> = args.iter().take(5).cloned().collect();
    if let Some(at) = out.iter().position(|a| a == "--console").filter(|at| at + 1 < out.len()) {
        out[at + 1] = "series-x".into();
    }
    out
}

#[test]
fn native_keeps_the_light_of_the_larger_console() {
    let mut cfg = LmbConfig::default();
    cfg.meta.console = "series-s".into();
    cfg.display.resolution = "2560x1600".into();
    let title = if cfg!(windows) { "C:\\game" } else { "/game" };
    let classic = args_v07(Path::new("."), Path::new(title), &cfg).unwrap();
    assert_eq!(classic[3..5], ["--console", "series-s"]);
    assert_eq!(native_args(&classic), ["run", title, "--execute", "--console", "series-x"]);
    assert_eq!(native_options(Path::new("."), &cfg, None)["LARP_RESOLUTION"], "2560x1600");
}

// Only the helper's explicit fallback exit may restart a completed process.
fn try_native(root: &Path, args: &[String], vars: &Map<String>, overrides: &Map<String>) -> Result<i32> {
    let helper = root.join("bin/huatweni-native.exe");
    ensure!(helper.is_file(), "Native helper is missing. Install the native components first.");
    let _verified = updater::native::verify(root)?;
    let dir = root.join("data/native");
    fs::create_dir_all(&dir)?;
    let needed = updater::native::space(root);
    ensure!(fs2::available_space(&dir)? >= needed << 30, "Native needs {needed} GiB free on the launcher drive.");
    let mut values = vars.clone();
    if let Some(cache) = vars.get("LARP_CACHE_DIR") {
        let pipelines = Path::new(cache).join("pipelines/created-pipelines.bin");
        if pipelines.is_file() {
            values.insert("HUATWENI_CLASSIC_PIPELINES".into(), pipelines.canonicalize()?.to_string_lossy().into_owned());
        }
    }
    if values.get("LARP_CORES").is_some_and(|s| !matches!(s.as_str(), "auto" | "ccd" | "split" | "fast" | "no-lpe" | "primary" | "title" | "free")) {
        values.insert("LARP_CORES".into(), "fast".into());
    }
    let data = vars.get(crate::saves::home::ENGINE).or_else(|| vars.get("LARP_DATA_DIR"))
        .cloned().unwrap_or_else(|| root.join("data").to_string_lossy().into_owned());
    values.insert("LARP_DATA_DIR".into(), data);
    values.insert("LARP_ENGINE".into(), "native".into());
    values.insert("HUATWENI_NATIVE_DIR".into(), dir.to_string_lossy().into_owned());
    values.insert("LARP_CACHE_DIR".into(), dir.join("cache").to_string_lossy().into_owned());
    values.insert("LARP_LOG_FILE".into(), root.join("logs/native.log").to_string_lossy().into_owned());
    if values.contains_key("LARP_MFG_UNLOCKER") {
        // Fresh native folder only. Preserve every user change on later launches.
        let ini = dir.join("RTX40MFG-UI.ini");
        match fs::File::create_new(ini) {
            Ok(mut file) => {
                use std::io::Write;
                file.write_all(b"[Overlay]\r\nFirstLaunchMenuShown=1\r\n[Compatibility]\r\nRtx30FlipMetering=0\r\n")?;
            }
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(err) => return Err(err.into()),
        }
    }
    let log = root.join("logs/native-start.log");
    let err = root.join("logs/native-start.err");
    clean(&log)?;
    clean(&err)?;
    let files = (fs::File::create(&log)?, fs::File::create(err)?);
    let mut child = spawn(root, &helper, &native_args(args), &values, overrides, files)?;
    let code = match child.wait() {
        Ok(code) => code,
        Err(err) => {
            launcher_log(root, &format!("Lost contact with native renderer. Classic will not start while saves may be open. {err:#}"));
            return Ok(1);
        }
    };
    if code == 221 {
        let text = fs::read_to_string(log).unwrap_or_default();
        let reason = text.lines().find_map(|line| line.split_once("native: not used: ").map(|(_, why)| why))
            .unwrap_or("Classic was selected during native setup.");
        anyhow::bail!("{reason}");
    }
    Ok(code)
}

pub fn prepare_native(root: &Path, hw: &discover::Hardware) -> Result<()> {
    ensure!(updater::native::manifest().is_some(), "Preparation needs the matching native download");
    let plan = preflight(root, hw)?;
    ensure!(plan.use_v07, "Native preparation needs the current engine");
    let cfg = store::load_lmb(root)?;
    let mut vars = native_options(&plan.base, &cfg, plan.screen.as_deref());
    vars.extend(plan.vars.clone());
    vars.insert("HUATWENI_PREPARE_ONLY".into(), "1".into());
    fs::create_dir_all(root.join("logs"))?;
    let code = try_native(&plan.base, &plan.argv, &vars, &plan.env)?;
    ensure!(code == 0, "Shader preparation stopped. See logs/native-start.log");
    Ok(())
}

fn play_inner(
    root: &Path,
    facts: Option<&str>,
    profile: Option<&str>,
    force_v3: bool,
    preload: bool,
) -> Result<i32> {
    // `--play` is its own process: without this a custom theme falls back to the default.
    for error in larp_settings::theme::load_dir(&root.join("themes")) {
        launcher_log(root, &error);
    }
    let plan = prepare(root, profile, force_v3, || {
        play_hardware(facts, || {
            #[cfg(windows)]
            return isolated_hardware(
                root,
                std::process::Command::new(std::env::current_exe()?).arg("--hardware-json"),
                std::time::Duration::from_secs(5),
            );
            #[cfg(not(windows))]
            Ok(discover::hardware())
        })
    })?;
    let LaunchPlan {
        title_id,
        base,
        r,
        use_v07,
        native_renderer,
        argv,
        vars,
        env,
        game,
        screen,
        warnings,
        memory,
        _lock,
        #[cfg(windows)]
        _mutex,
    } = plan;
    let mut vars = vars;
    if preload {
        vars.insert("LARP_PRELOAD".into(), "1".into());
    }
    let root = base.as_path();
    if !use_v07 && r.legacy {
        seed_settings(root, &title_id, &r.version, &game, &vars, screen.as_deref())?;
    }
    let files = logs(root)?;
    // Remove stale progress JSON before launch so Launching UI starts clean
    let progress_file = root.join("logs/prewarm-progress.json");
    if progress_file.is_file() {
        let _ = fs::remove_file(&progress_file);
    }
    let rate = env
        .get("LARP_FRAME_RATE")
        .or_else(|| game.get("frame_rate"));
    let custom = rate.filter(|v| {
        frontier::custom_rate(v)
            && r.catalog
                .get("frame_rate")
                .is_ok_and(|s| !s.domain.accepts(&Value::String((*v).clone())))
    });
    let mut session = serde_json::json!({
        "warnings": warnings,
        "custom_frame_rate": custom,
        "cpu_variant": r.cpu_variant,
        "launch_id": nonce(),
        "image": r.exe.file_name().unwrap().to_string_lossy(),
        "build": r.version,
        "sha256": r.hash,
        "start": time::OffsetDateTime::now_utc().unix_timestamp(),
        "pending": true
    });
    atomic(&root.join("logs/session.json"), &canonical(&session)?)?;
    if let Some(memory) = &memory {
        launcher_log(root, memory);
    }
    let id = vars.get("LARP_UI_THEME").map(String::as_str).unwrap_or_default();
    if let Err(err) = crate::mods::prepare_menu(root, id) {
        launcher_log(root, &format!("Menu preparation: {err:#}"));
    }
    if !preload && let Some(dir) = argv.get(1).and_then(|title| Path::new(title).parent()) {
        let on = env.get(crate::truekeys::OVERRIDE).is_none_or(|v| v.trim() != "0");
        match crate::truekeys::apply(dir, on, env.get(crate::truekeys::PICKUP).is_some_and(|v| v.trim() == "1"), crate::truekeys::chosen_walk(&env)) {
            Ok(true) => launcher_log(root, &format!("truekeys: keys brought in line (hit and pick up on separate keys: {on})")),
            Ok(false) => {}
            Err(err) => launcher_log(root, &format!("truekeys: {err:#}")),
        }
    }
    let palette = larp_settings::theme::palette(id);
    if !larp_settings::theme::is_builtin(palette.id) {
        vars.insert("LARP_UI_PALETTE".into(), larp_settings::theme::to_theme_file(palette));
    }
    // A restore may have lost power between moving out the old saves and publishing the new set.
    let saves_home = crate::saves::home::home(root);
    let _saves_guard = if !preload && discover::valid_title_id(&title_id) && saves_home.is_dir() {
        Some(crate::saves::transaction::guard(&saves_home, &title_id)?)
    } else { None };
    // Last, with the start lock held and no game of this folder running.
    if !env.contains_key("LARP_DATA_DIR") && !env.contains_key(crate::saves::home::ENGINE) {
        match crate::saves::home::settle(root).and_then(|done| Ok((done, crate::saves::home::ready(root)?))) {
            Ok((done, home)) => {
                for settled in done {
                    launcher_log(root, &settled.note());
                }
                if home != root {
                    vars.insert(crate::saves::home::ENGINE.into(), home.join("data").to_string_lossy().into_owned());
                }
            }
            Err(err) => launcher_log(root, &format!("Saves stay in the launcher's folder this time: {err:#}")),
        }
    }
    let play_log = crate::session_log::Session::start(root);
    if let Some(mut native) = native_renderer.filter(|_| !preload) {
        native.extend(vars.clone());
        match try_native(root, &argv, &native, &env) {
            Ok(code) => {
                play_log.finish(Some(code));
                session["image"] = "huatweni-native.exe".into();
                session["sha256"] = discover::sha(&root.join("bin/huatweni-native.exe"))?.into();
                session["pending"] = false.into();
                session["exit_code"] = code.into();
                atomic(&root.join("logs/session.json"), &canonical(&session)?)?;
                return Ok(code);
            }
            Err(why) => {
                let message = format!("Starting Classic.\n\n{why:#}");
                launcher_log(root, &message);
                #[cfg(windows)]
                {
                    use windows::{Win32::UI::WindowsAndMessaging::*, core::{HSTRING, w}};
                    // SAFETY: both strings live through this synchronous call.
                    unsafe {
                        let _ = MessageBoxW(None, &HSTRING::from(message), w!("Native PC renderer"), MB_OK | MB_ICONINFORMATION);
                    }
                }
            }
        }
    }
    updater::native::stop_background(root)?;
    let mut child = match spawn(root, &r.exe, &argv, &vars, &env, files) {
        Ok(child) => child,
        Err(e) => {
            session["pending"] = false.into();
            session["spawn_failed"] = true.into();
            let _ = atomic(&root.join("logs/session.json"), &canonical(&session)?);
            play_log.finish(None);
            return Err(e);
        }
    };
    drop(vars);
    drop(r);
    drop(argv);
    drop(env);
    drop(game);
    let code = match child.wait() {
        Ok(code) => code,
        Err(e) => {
            play_log.finish(None);
            return Err(e);
        }
    };
    play_log.finish(Some(code));
    session["pending"] = false.into();
    session["exit_code"] = code.into();
    if let Err(e) = atomic(&root.join("logs/session.json"), &canonical(&session)?) {
        eprintln!("session receipt: {e}")
    }
    Ok(code)
}
#[cfg(not(windows))]
struct Child(std::process::Child);
#[cfg(not(windows))]
impl Child {
    fn wait(&mut self) -> Result<i32> {
        use std::os::unix::process::ExitStatusExt;
        let status = self.0.wait()?;
        Ok(status
            .code()
            .unwrap_or_else(|| 128 + status.signal().unwrap_or(0)))
    }
}
#[cfg(not(windows))]
fn spawn(
    root: &Path,
    exe: &Path,
    args: &[String],
    env: &Map<String>,
    overrides: &Map<String>,
    files: (fs::File, fs::File),
) -> Result<Child> {
    use std::process::{Command, Stdio};
    let mut cmd = Command::new(exe);
    for (k, _) in std::env::vars_os() {
        if k.to_string_lossy()
            .to_ascii_uppercase()
            .starts_with("LARP_")
        {
            cmd.env_remove(k);
        }
    }
    for (k, v) in overrides {
        if v.is_empty() {
            cmd.env_remove(k);
        }
    }
    Ok(Child(
        cmd.args(args)
            .current_dir(root)
            .envs(env)
            .stdin(Stdio::null())
            .stdout(files.0)
            .stderr(files.1)
            .spawn()?,
    ))
}
#[cfg(windows)]
use win::spawn;
#[cfg(windows)]
mod win {
    use super::*;
    use std::os::windows::{
        ffi::OsStrExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    };
    use windows::{
        Win32::{Foundation::*, System::Threading::*},
        core::{HSTRING, PWSTR, w},
    };
    pub fn mutex() -> Result<OwnedHandle> {
        unsafe {
            let m = CreateMutexW(None, false, w!("Local\\larp-start"))?;
            let last = GetLastError();
            let guard = OwnedHandle::from_raw_handle(m.0);
            ensure!(last != ERROR_ALREADY_EXISTS, "another launch in progress");
            Ok(guard)
        }
    }
    struct List(LPPROC_THREAD_ATTRIBUTE_LIST);
    impl Drop for List {
        fn drop(&mut self) {
            unsafe { DeleteProcThreadAttributeList(self.0) }
        }
    }
    pub struct Child {
        process: OwnedHandle,
        _job: OwnedHandle,
    }
    impl Child {
        pub fn wait(&mut self) -> Result<i32> {
            unsafe {
                let process = HANDLE(self.process.as_raw_handle());
                // Discard cold setup pages once before the kernel wait.
                use windows::Win32::System::Memory::*;
                let me = GetCurrentProcess();
                let (mut min, mut max, mut flags) = (0, 0, 0);
                let bounded = GetProcessWorkingSetSizeEx(me, &mut min, &mut max, &mut flags)
                    .as_bool()
                    && SetProcessWorkingSetSizeEx(
                        me,
                        64 << 10,
                        2 << 20,
                        QUOTA_LIMITS_HARDWS_MAX_ENABLE,
                    )
                    .is_ok();
                let _ = SetProcessWorkingSetSize(me, usize::MAX, usize::MAX);
                let wait = WaitForSingleObject(process, INFINITE);
                if bounded {
                    let restore = if flags & QUOTA_LIMITS_HARDWS_MAX_ENABLE.0 != 0 {
                        QUOTA_LIMITS_HARDWS_MAX_ENABLE
                    } else {
                        QUOTA_LIMITS_HARDWS_MAX_DISABLE
                    };
                    let _ = SetProcessWorkingSetSizeEx(me, min, max, restore);
                }
                ensure!(wait == WAIT_OBJECT_0, "wait for game");
                let mut code = 0;
                GetExitCodeProcess(process, &mut code)?;
                Ok(code as i32)
            }
        }
    }
    pub fn spawn(
        root: &Path,
        exe: &Path,
        args: &[String],
        vars: &Map<String>,
        overrides: &Map<String>,
        files: (fs::File, fs::File),
    ) -> Result<Child> {
        let mut env = std::collections::BTreeMap::new();
        for (k, v) in std::env::vars_os() {
            let k = k.to_string_lossy().to_ascii_uppercase();
            if !k.starts_with("LARP_") {
                env.insert(k, v);
            }
        }
        for (k, v) in overrides {
            if v.is_empty() {
                env.remove(k);
            }
        }
        for (k, v) in vars {
            env.insert(k.clone(), v.into());
        }
        let mut block = vec![];
        for (k, v) in env {
            block.extend(k.encode_utf16());
            block.push(61);
            block.extend(v.encode_wide());
            block.push(0)
        }
        block.push(0);
        let mut line = vec![];
        for arg in
            std::iter::once(exe.to_str().context("exe")?).chain(args.iter().map(String::as_str))
        {
            ensure!(!arg.contains(['"', '\0']) && !arg.ends_with('\\'));
            if !line.is_empty() {
                line.push(32)
            }
            line.push(34);
            line.extend(arg.encode_utf16());
            line.push(34)
        }
        line.push(0);
        let input = fs::File::open("NUL")?;
        let handles = [&input, &files.0, &files.1].map(|f| HANDLE(f.as_raw_handle()));
        unsafe {
            for h in handles {
                SetHandleInformation(h, HANDLE_FLAG_INHERIT.0, HANDLE_FLAG_INHERIT)?
            }
            let mut bytes = 0;
            let _ = InitializeProcThreadAttributeList(None, 1, None, &mut bytes);
            ensure!(bytes > 0);
            let mut storage = vec![0usize; bytes.div_ceil(size_of::<usize>())];
            let ptr = LPPROC_THREAD_ATTRIBUTE_LIST(storage.as_mut_ptr().cast());
            InitializeProcThreadAttributeList(Some(ptr), 1, None, &mut bytes)?;
            let list = List(ptr);
            UpdateProcThreadAttribute(
                list.0,
                0,
                PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize,
                Some(handles.as_ptr().cast()),
                size_of_val(&handles),
                None,
                None,
            )?;
            let mut info = STARTUPINFOEXW::default();
            info.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
            info.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
            info.StartupInfo.hStdInput = handles[0];
            info.StartupInfo.hStdOutput = handles[1];
            info.StartupInfo.hStdError = handles[2];
            info.lpAttributeList = list.0;
            let mut pi = PROCESS_INFORMATION::default();
            use windows::Win32::System::JobObjects::*;
            let job = OwnedHandle::from_raw_handle(CreateJobObjectW(None, None)?.0);
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            if exe.ends_with("huatweni-native.exe") {
                limits.BasicLimitInformation.LimitFlags |= JOB_OBJECT_LIMIT_BREAKAWAY_OK;
            }
            SetInformationJobObject(
                HANDLE(job.as_raw_handle()),
                JobObjectExtendedLimitInformation,
                (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                size_of_val(&limits) as u32,
            )?;
            CreateProcessW(
                &HSTRING::from(exe),
                Some(PWSTR(line.as_mut_ptr())),
                None,
                None,
                true,
                CREATE_SUSPENDED
                    | CREATE_NO_WINDOW
                    | CREATE_UNICODE_ENVIRONMENT
                    | EXTENDED_STARTUPINFO_PRESENT,
                Some(block.as_ptr().cast()),
                &HSTRING::from(root),
                &info.StartupInfo,
                &mut pi,
            )?;
            let _thread = OwnedHandle::from_raw_handle(pi.hThread.0);
            let process = OwnedHandle::from_raw_handle(pi.hProcess.0);
            if let Err(e) = AssignProcessToJobObject(HANDLE(job.as_raw_handle()), pi.hProcess) {
                let _ = TerminateProcess(pi.hProcess, 1);
                return Err(e.into());
            }
            ensure!(ResumeThread(pi.hThread) != u32::MAX);
            Ok(Child { process, _job: job })
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn legacy_mapping() {
        let l = legacy::load().unwrap();
        for s in l.catalog.settings {
            if let larp_settings::Domain::Enum { values } = s.domain {
                for v in values {
                    let w = wire(&s.key, &v);
                    match (s.key.as_str(), v.as_str()) {
                        ("streamline", "on") => assert_eq!(w, "streamline"),
                        ("streamline", "off") => assert!(w.is_empty()),
                        (_, "on" | "off") if s.codec == "one_zero" => {
                            assert!(w == "1" || w == "0")
                        }
                        _ => assert_eq!(w, v),
                    }
                }
            }
        }
    }
    #[test]
    fn argv_and_v07_args() {
        let root = std::env::current_dir().unwrap();
        let a = args(
            &root.join("My Title.exe"),
            "series-s",
            &Map::from([("stream_budget".into(), "123".into())]),
        )
        .unwrap();
        assert_eq!(
            &a[2..],
            [
                "--execute",
                "--console",
                "series-s",
                "--stream-budget",
                "123",
                "--"
            ]
        );
        let mut cfg = LmbConfig::default();
        cfg.meta.console = "series-x".into();
        cfg.graphics.card_budget = 512;
        let v07 = args_v07(&root, &root.join("Title.exe"), &cfg).unwrap();
        assert_eq!(v07[0], "run");
        assert_eq!(v07[2], "--execute");
        assert_eq!(v07[5], "--config");
        assert!(v07[6].ends_with("lmb.toml"));
        assert_eq!(v07[7], "--progress-file");
        assert!(v07[8].ends_with("prewarm-progress.json"));
        assert_eq!(&v07[9..], ["--card-budget", "512", "--"]);
    }
    #[test]
    fn parked_child() {
        if std::env::var_os("LARP_TEST_CHILD").is_some() {
            assert_eq!(std::env::var("LARP_FRAME_RATE").unwrap(), "60");
            println!("child log");
            std::thread::sleep(std::time::Duration::from_millis(150));
            std::process::exit(37);
        }
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        let mut child = spawn(
            root,
            &std::env::current_exe().unwrap(),
            &[
                "--exact".into(),
                "launch::tests::parked_child".into(),
                "--nocapture".into(),
            ],
            &Map::from([
                ("LARP_TEST_CHILD".into(), "yes".into()),
                ("LARP_FRAME_RATE".into(), "60".into()),
            ]),
            &Map::new(),
            logs(root).unwrap(),
        )
        .unwrap();
        assert_eq!(child.wait().unwrap(), 37);
        assert!(
            fs::read_to_string(root.join("logs/play.log"))
                .unwrap()
                .contains("child log")
        )
    }
}

pub fn log_failure(root: &Path, message: &str) -> Result<()> {
    let p = inside(root, Path::new("logs/play.log.err"))?;
    fs::create_dir_all(p.parent().unwrap())?;
    writeln!(
        fs::OpenOptions::new().create(true).append(true).open(p)?,
        "{message}"
    )?;
    Ok(())
}
#[test]
fn append_failure() {
    let dir = tempfile::tempdir().unwrap();
    for m in ["one", "two"] {
        log_failure(dir.path(), m).unwrap()
    }
    assert_eq!(
        fs::read_to_string(dir.path().join("logs/play.log.err")).unwrap(),
        "one\ntwo\n"
    )
}

#[cfg(windows)]
#[test]
fn deny_write() {
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("image.exe");
    fs::write(&path, b"image").unwrap();
    let handle = pinned(&path, &digest(b"image")).unwrap();
    assert!(fs::write(&path, b"replacement").is_err());
    drop(handle);
    fs::write(path, b"replacement").unwrap()
}

#[test]
fn v06_rr_launch_seed_and_override_precedence() -> Result<()> {
    for (mode, expected) in [
        ("default", Some("default")),
        ("", None),
        ("quality", Some("quality")),
        ("performance", Some("performance")),
    ] {
        let d = tempfile::tempdir()?;
        let root = d.path();
        let path = root.join("data/1234ABCD/settings.ini");
        fs::create_dir_all(path.parent().unwrap())?;
        let mut game = Map::from([
            ("upscaler".into(), "dlss-rr".into()),
            ("frame_rate".into(), "60".into()),
        ]);
        if !mode.is_empty() {
            game.insert("rr_mode".into(), mode.to_string());
        }
        fs::write(
            &path,
            game.iter()
                .map(|(k, v)| format!("{k}={v}\n"))
                .collect::<String>(),
        )?;
        seed_settings(root, "1234ABCD", legacy::V06, &game, &Map::new(), None)?;
        let saved = Ini::decode(&fs::read(path)?)?.all_values();
        assert_eq!(saved.get("rr_mode").map(String::as_str), expected);
        assert_eq!(saved["frame_rate"], "60");
        let l = legacy::load()?;
        let key = "LARP_DLSS_RR_SCALE";
        for requested in [None, Some(""), Some("native")] {
            let overrides = requested
                .into_iter()
                .map(|v| (key.into(), v.into()))
                .collect::<Map<String>>();
            let (out, _) = frontier::scoped_env(
                root,
                &l,
                &l.plan.shipped,
                &game,
                &overrides,
                &Default::default(),
            )?;
            let want = match requested {
                Some("") => None,
                Some(v) => Some(v),
                None => None,
            };
            assert_eq!(out.get(key).map(String::as_str), want);
        }
    }
    Ok(())
}

#[test]
fn f10_seeds_under_settings_lock_and_preserves_explicit_modes() -> Result<()> {
    let tag = "v0.6.0";
    let d = tempfile::tempdir()?;
    let root = d.path();
    let dir = root.join("data/1234ABCD");
    fs::create_dir_all(&dir)?;
    let path = dir.join("settings.ini");
    fs::write(root.join("options.ini"), "resolution=monitor")?;
    fs::write(
        &path,
        "[picture]\nresolution=default\nupscaler=fsr\nrr_mode=default\nframe_rate=60\n",
    )?;
    let read_game = || -> Result<Map<String>> { Ok(Ini::decode(&fs::read(&path)?)?.all_values()) };
    let game = read_game()?;
    let vars = Map::from([("LARP_UPSCALER".into(), "dlss-rr".into())]);
    let held = lock(&dir, "settings.ini.lock")?;
    assert!(seed_settings(root, "1234ABCD", tag, &game, &vars, Some("1920x1080")).is_err());
    assert_eq!(read_game()?, game);
    #[cfg(unix)]
    held.unlock()?;
    drop(held);
    seed_settings(root, "1234ABCD", tag, &game, &vars, Some("1920x1080"))?;
    let saved = read_game()?;
    assert_eq!(saved["resolution"], "1920x1080");
    assert_eq!(saved["rr_mode"], "default");
    assert_eq!(saved["frame_rate"], "60");
    seed_settings(root, "1234ABCD", tag, &saved, &vars, Some("2560x1440"))?;
    assert_eq!(read_game()?, saved);
    Ok(())
}
