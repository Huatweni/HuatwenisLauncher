//! Small, shareable receipts. Never export raw configuration, paths or environment.
use crate::{atomic, clean, discover, nonce, perf, read, report};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use time::OffsetDateTime;
#[derive(Serialize, Deserialize, Default, Debug)]
pub struct Entry {
    pub start: i64,
    pub end: Option<i64>,
    pub build: String,
    pub engine: String,
    pub settings: String,
    #[serde(default)]
    pub graphics: String,
    pub code: Option<i32>,
    pub crash: Option<bool>,
    pub fps: Option<f32>,
    pub low: Option<f32>,
    pub hitches: usize,
    pub diagnosis: String,
}
impl Entry {
    pub fn date(&self) -> String {
        OffsetDateTime::from_unix_timestamp(self.start)
            .map(|d| format!("{} {:02}:{:02} UTC", d.date(), d.hour(), d.minute()))
            .unwrap_or_default()
    }
}
pub fn hash(root: &Path) -> String {
    discover::sha(&root.join("lmb.toml")).unwrap_or_default()
}
/// Keep only display and graphics choices, never overrides, saves or paths.
pub fn graphics(root: &Path) -> String {
    let Ok(data) = read(&root.join("lmb.toml"), 1024 * 1024) else {
        return String::new();
    };
    let Ok(config) = larp_settings::lmb_config::LmbConfig::parse(&String::from_utf8_lossy(&data))
    else {
        return String::new();
    };
    let g = &config.graphics;
    let d = &config.display;
    let safe = |s: &str| -> String {
        if s.len() <= 32
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_. ".contains(c))
        {
            s.to_owned()
        } else {
            "?".into()
        }
    };
    format!(
        "{} {} {} FG {} cap {}",
        safe(&d.resolution),
        safe(&g.upscaler),
        safe(&g.upscaler_mode),
        safe(&g.frame_generation),
        d.frame_rate
    )
}
pub struct Session {
    root: PathBuf,
    path: PathBuf,
    data: Entry,
}
impl Session {
    pub fn start(root: &Path) -> Self {
        let data = Entry {
            start: OffsetDateTime::now_utc().unix_timestamp(),
            build: env!("CARGO_PKG_VERSION").into(),
            settings: hash(root),
            graphics: graphics(root),
            ..Entry::default()
        };
        let path = root.join(format!("logs/sessions/{}-{}.json", data.start, nonce()));
        let this = Self {
            root: root.into(),
            path,
            data,
        };
        if let Err(err) = this.save() {
            eprintln!("Session history: {err}")
        }
        this
    }
    fn save(&self) -> Result<()> {
        clean(&self.path)?;
        std::fs::create_dir_all(self.path.parent().unwrap())?;
        atomic(&self.path, &serde_json::to_vec_pretty(&self.data)?)
    }
    pub fn finish(mut self, code: Option<i32>) {
        self.data.end = Some(OffsetDateTime::now_utc().unix_timestamp());
        self.data.code = code;
        self.data.crash = code.map(|c| c != 0);
        self.data.diagnosis = code
            .filter(|c| *c != 0)
            .map(|c| report::decode(c as u32).to_owned())
            .unwrap_or_default();
        let logs = self.root.join("logs");
        if let Some(v) = read(&logs.join("session.json"), 65536)
            .ok()
            .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        {
            self.data.engine = v["sha256"].as_str().unwrap_or_default().into();
        }
        if let Ok(bytes) = read(&logs.join("play.log.err"), 64 * 1024 * 1024) {
            let s = perf::parse(&String::from_utf8_lossy(&bytes));
            if s.windows.iter().any(|w| w.gameplay()) {
                let summary = s.summary("", "");
                self.data.fps = Some(summary.real_fps);
                self.data.low = Some(summary.low_fps);
                self.data.hitches = summary.hitches;
            }
        }
        if let Err(err) = self.save() {
            eprintln!("Session history: {err}")
        }
    }
}
pub fn history(root: &Path) -> Vec<Entry> {
    let dir = root.join("logs/sessions");
    let mut paths: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
        .collect();
    paths.sort_unstable();
    paths
        .into_iter()
        .rev()
        .take(200)
        .filter_map(|p| serde_json::from_slice(&read(&p, 16384).ok()?).ok())
        .collect()
}
pub fn export(root: &Path, entries: &[Entry]) -> Result<PathBuf> {
    let path = root.join(format!("logs/diagnostics-{}.txt", nonce()));
    atomic(&path, &serde_json::to_vec_pretty(entries)?)?;
    Ok(path)
}
#[test]
fn history_round_trip() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    std::fs::write(root.join("lmb.toml"), "private_setting")?;
    let s = Session::start(root);
    assert!(history(root)[0].end.is_none());
    std::fs::write(
        root.join("logs/play.log.err"),
        "2026-12-19T20:09:05.000100Z  INFO larp_gpu::host: 30.0 fps, 33.3 ms/frame (0.1 ms preparing), 4000 draws/frame; the card about 80% busy\n",
    )?;
    s.finish(Some(-1));
    let rows = history(root);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].fps, Some(30.));
    assert_eq!(rows[0].crash, Some(true));
    assert!(!std::fs::read_to_string(export(root, &rows)?)?.contains("private_setting"));
    Ok(())
}
