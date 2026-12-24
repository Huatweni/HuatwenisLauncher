//! VIrage CLI adapter. Extract the pinned release afresh, outside the game's tree.
use crate::{atomic, clean, discover, launch, nonce, read, session_log, updater::HttpClient};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{fs, io::Cursor, path::Path, process::Command};
const URL: &str =
    "https://github.com/VIrage-bench/VIrage/releases/download/v0.7.3/virage-v0.7.3-win-x64.zip";
const SHA: &str = "157326c0b9a89ea5d6f0e2a7c1322a75779559e3c521ba218e2f1e714ef6be3d";
const LIMIT: usize = 10 * 1024 * 1024;
pub const TRACKS: [&str; 3] = ["virage-reference", "atlantic", "atlantic-day-night"];
#[derive(Serialize, Deserialize, Debug)]
pub struct Run {
    pub track: String,
    pub build: String,
    pub engine: String,
    pub settings: String,
    #[serde(default)]
    pub graphics: String,
    pub status: String,
    pub fps: Option<f64>,
    pub date: String,
}
fn verified(bytes: &[u8]) -> bool {
    format!("{:x}", Sha256::digest(bytes)) == SHA
}
fn extract(bytes: Vec<u8>, dir: &Path) -> Result<std::path::PathBuf> {
    ensure!(verified(&bytes), "VIrage download failed its SHA-256 check");
    zip::ZipArchive::new(Cursor::new(bytes))?.extract(dir)?;
    let exe = dir.join("virage-v0.7.3-win-x64/virage.exe");
    ensure!(exe.is_file(), "Missing VIrage runner");
    Ok(exe)
}
fn result(dir: &Path) -> Result<(String, Option<f64>)> {
    let path = fs::read_dir(dir)?
        .flatten()
        .map(|e| e.path().join("run.json"))
        .find(|p| p.is_file())
        .context("VIrage produced no run.json. See runner.log in Benchmark files.")?;
    let v: serde_json::Value = serde_json::from_slice(&read(&path, 32 * 1024 * 1024)?)?;
    let summary = &v["summary"];
    let fps = summary["fps_mean_of_passes"]
        .as_f64()
        .or_else(|| summary["fps_mean"].as_f64());
    Ok((v["status"].as_str().unwrap_or("unknown").into(), fps))
}
pub fn run(root: &Path, http: &dyn HttpClient, index: usize) -> Result<String> {
    let track = *TRACKS.get(index).context("Unknown track")?;
    let out = root.join("logs/benchmarks");
    clean(&out)?;
    fs::create_dir_all(&out)?;
    let cache = out.join("virage-v0.7.3.zip");
    let bytes = match read(&cache, LIMIT as u64) {
        Ok(b) if verified(&b) => b,
        _ => {
            let b = http.get_bytes(URL, LIMIT)?;
            ensure!(verified(&b), "VIrage checksum mismatch");
            atomic(&cache, &b)?;
            b
        }
    };
    let tmp = tempfile::tempdir()?;
    let exe = extract(bytes, tmp.path())?;
    let plan = launch::preflight(root, &discover::hardware())?;
    let (engine, argv, vars, overrides) = plan.benchmark_parts();
    ensure!(
        argv.len() >= 3 && argv[0] == "run" && argv[2] == "--execute",
        "Unsupported launch command"
    );
    let now = time::OffsetDateTime::now_utc();
    let dir = out.join(format!("{}-{}", now.unix_timestamp(), nonce()));
    fs::create_dir(&dir)?;
    let log = fs::File::create_new(dir.join("runner.log"))?;
    let mut cmd = Command::new(exe);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    for (k, _) in std::env::vars_os() {
        if k.to_string_lossy()
            .to_ascii_uppercase()
            .starts_with("LARP_")
        {
            cmd.env_remove(k);
        }
    }
    cmd.envs(vars);
    for (k, v) in overrides {
        if v.is_empty() {
            cmd.env_remove(k);
        } else {
            cmd.env(k, v);
        }
    }
    cmd.current_dir(root)
        .args(["--track", track, "--executable"])
        .arg(engine)
        .arg("--game")
        .arg(&argv[1])
        .arg("--runs")
        .arg(&dir);
    for arg in &argv[3..] {
        cmd.arg(format!("--arg={arg}"));
    }
    let settings = session_log::hash(root);
    let graphics = session_log::graphics(root);
    let engine = discover::sha(engine)?;
    let status = cmd.stderr(log.try_clone()?).stdout(log).status()?;
    let (state, fps) =
        result(&dir).with_context(|| format!("VIrage exited with {status}. Check runner.log"))?;
    let row = Run {
        track: track.into(),
        date: format!("{} {:02}:{:02}", now.date(), now.hour(), now.minute()),
        settings,
        graphics,
        engine,
        build: env!("CARGO_PKG_VERSION").into(),
        status: state,
        fps,
    };
    atomic(
        &dir.join("comparison.json"),
        &serde_json::to_vec_pretty(&row)?,
    )?;
    Ok(format!("VIrage · {}", row.status))
}
pub fn history(root: &Path) -> Vec<Run> {
    let mut paths: Vec<_> = fs::read_dir(root.join("logs/benchmarks"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path().join("comparison.json"))
        .filter(|p| p.is_file())
        .collect();
    paths.sort_unstable();
    paths
        .into_iter()
        .rev()
        .take(200)
        .filter_map(|p| serde_json::from_slice(&read(&p, 16384).ok()?).ok())
        .collect()
}
#[test]
fn rejects_bad_archive_and_reads_pass_mean() -> Result<()> {
    let t = tempfile::tempdir()?;
    assert!(extract(vec![0], t.path()).is_err());
    let d = t.path().join("capture");
    fs::create_dir(&d)?;
    fs::write(
        d.join("run.json"),
        br#"{"status":"complete","summary":{"fps_mean":30,"fps_mean_of_passes":35}}"#,
    )?;
    assert_eq!(result(t.path())?, ("complete".to_owned(), Some(35.)));
    Ok(())
}
#[test]
#[ignore = "downloads the official VIrage release"]
fn runner_help() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let exe = extract(
        crate::updater::WinHttpClient.get_bytes(URL, LIMIT)?,
        dir.path(),
    )?;
    let output = Command::new(exe).arg("--help").output()?;
    ensure!(output.status.success() && String::from_utf8_lossy(&output.stdout).contains("--track"));
    Ok(())
}
