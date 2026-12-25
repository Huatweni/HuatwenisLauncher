//! Install, update in place and uninstall. No UI here: progress goes through
//! a callback so the same code runs behind the window and from tests.

use std::collections::BTreeSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Component, Path, PathBuf};

#[path = "../../menu_update.rs"]
mod menu_update;
use menu_update::{ON, OFF, HOOK};

use crate::fg::{self, FgPath};
use crate::payload::Payload;
use crate::shell::{self, RegVal};

pub const LAUNCHER_EXE: &str = "huatweni-launcher.exe";
pub const UNINSTALL_EXE: &str = "uninstall.exe";
pub const RECORD: &str = "setup-installed.json";
pub const APP_NAME: &str = "Huatweni's Launcher";

/// Files the game or the launcher may have open; checked before writing.
const BUSY_CHECK: &[&str] = &[
    LAUNCHER_EXE, "bin/larp.exe", "bin/larp-alderlake.exe", "bin/larp-beer-rr.exe",
];

/// Top-level folders/files that belong to the user and are never replaced or removed.
fn is_user_path(rel: &str) -> bool {
    let rel = rel.replace('\\', "/");
    let first = rel.split('/').next().unwrap_or("").to_ascii_lowercase();
    matches!(first.as_str(), "sfx" | "data" | "lmb.toml" | "settings-backup" | "logs" | "cache" | "keybinds" | "screenshots" | "game-dir.txt")
}

/// Shipped files that hold user choices: written only when missing.
fn keep_if_present(rel: &str) -> bool {
    let low = rel.replace('\\', "/").to_ascii_lowercase();
    menu_update::keep_settings(&low)
}

fn ini_client_id(b: &[u8]) -> Option<String> {
    String::from_utf8_lossy(b).lines().find_map(|l| {
        let l = l.trim();
        let (k, v) = l.split_once('=')?;
        k.trim().eq_ignore_ascii_case("client_id").then(|| v.trim().to_owned())
    })
}

/// The presence ini is kept, except when the kept copy has an empty
/// `client_id` and the shipped one has an ID (Discord works out of the box).
fn presence_needs_id(rel: &str, current: &[u8], shipped: &[u8]) -> bool {
    rel.eq_ignore_ascii_case("mods/HuatweniPresence.ini")
        && ini_client_id(current).is_none_or(|v| v.is_empty())
        && ini_client_id(shipped).is_some_and(|v| !v.is_empty())
}

#[derive(Clone, Debug)]
pub struct Options {
    pub dir: PathBuf,
    pub game_dir: Option<PathBuf>,
    pub desktop_shortcut: bool,
    pub fg_download: bool,
    pub fg_path: FgPath,
}

#[derive(Clone, Debug)]
pub enum Step {
    Verify(f32),
    Files { done: usize, total: usize, name: String },
    Fg(String),
    Finish(String),
}

#[derive(Clone, Debug, Default)]
pub struct Summary {
    pub upgraded_from: Option<String>,
    pub files: usize,
    pub kept: Vec<String>,
    pub fg: String,
    pub fg_ok: bool,
    pub warnings: Vec<String>,
}

pub fn default_dir() -> PathBuf {
    if let Some(p) = shell::reg_read(shell::APP_KEY, "InstallDir").map(PathBuf::from)
        && p.join(LAUNCHER_EXE).is_file()
    {
        return p;
    }
    shell::local_appdata()
        .map(|p| p.join("Programs").join("Huatweni Launcher"))
        .unwrap_or_else(|| PathBuf::from("C:\\Huatweni Launcher"))
}

/// Version of an existing install in `dir`, if any.
pub fn existing_version(dir: &Path) -> Option<String> {
    if !dir.join(LAUNCHER_EXE).is_file() {
        return None;
    }
    let from_record = fs::read(dir.join(RECORD))
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .and_then(|v| v["version"].as_str().map(str::to_owned));
    Some(from_record.unwrap_or_else(|| "an earlier version".into()))
}

fn has_game(dir: &Path) -> bool {
    dir.join("MicrosoftGame.config").is_file()
}

fn scan_for_game(base: &Path, out: &mut Vec<PathBuf>, depth: u32) {
    let Ok(rd) = fs::read_dir(base) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if !p.is_dir() {
            continue;
        }
        for cand in [p.clone(), p.join("Content")] {
            if has_game(&cand) && !out.contains(&cand) {
                out.push(cand);
            }
        }
        if depth > 0 {
            scan_for_game(&p, out, depth - 1);
        }
    }
}

/// Best guess for the game folder (folder holding `MicrosoftGame.config`).
pub fn detect_game(install_dir: &Path) -> Option<PathBuf> {
    // An existing setting wins.
    if let Ok(t) = fs::read_to_string(install_dir.join("game-dir.txt")) {
        let p = PathBuf::from(t.trim_start_matches('\u{feff}').lines().next().unwrap_or("").trim().trim_matches('"'));
        if has_game(&p) {
            return Some(p);
        }
    }
    let mut found = Vec::new();
    if let Some(parent) = install_dir.parent() {
        scan_for_game(parent, &mut found, 1);
    }
    for d in 'C'..='G' {
        let root = PathBuf::from(format!("{d}:\\"));
        scan_for_game(&root.join("XboxGames"), &mut found, 0);
        scan_for_game(&root.join("Games"), &mut found, 1);
    }
    found.into_iter().next()
}

fn in_use(p: &Path) -> bool {
    if !p.is_file() {
        return false;
    }
    match OpenOptions::new().read(true).write(true).share_mode(0).open(p) {
        Ok(_) => false,
        Err(e) => e.raw_os_error() == Some(32) || e.raw_os_error() == Some(33),
    }
}

pub fn busy_files(dir: &Path) -> Vec<String> {
    BUSY_CHECK.iter().filter(|r| in_use(&dir.join(r))).map(|r| r.to_string()).collect()
}

fn safe_rel(name: &str) -> Option<PathBuf> {
    let p = Path::new(name);
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::Normal(s) => out.push(s),
            Component::CurDir => {}
            _ => return None,
        }
    }
    (!out.as_os_str().is_empty()).then_some(out)
}

fn rel_key(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

// MODS can rename the installed plugin after Setup records its name.
fn include_menu_aliases(files: &mut BTreeSet<String>) {
    if files.contains(ON) || files.contains(OFF) {
        files.insert(ON.into());
        files.insert(OFF.into());
    }
}

fn read_record(dir: &Path) -> BTreeSet<String> {
    fs::read(dir.join(RECORD))
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .and_then(|v| v["files"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect()))
        .unwrap_or_default()
}

fn copy_into(src: &Path, dst: &Path) -> io::Result<()> {
    if let Some(p) = dst.parent() {
        fs::create_dir_all(p)?;
    }
    fs::copy(src, dst).map(|_| ())
}

fn stamp() -> String {
    // yyyymmdd-hhmmss from the system clock (UTC is fine for a folder name).
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let days = secs / 86400;
    let (h, m, s) = ((secs / 3600) % 24, (secs / 60) % 60, secs % 60);
    // civil-from-days (Howard Hinnant)
    let z = days as i64 + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(mo <= 2);
    format!("{y:04}{mo:02}{d:02}-{h:02}{m:02}{s:02}")
}

fn dir_size_kb(dir: &Path) -> u64 {
    fn walk(p: &Path) -> u64 {
        let Ok(rd) = fs::read_dir(p) else { return 0 };
        rd.flatten()
            .map(|e| {
                let p = e.path();
                if p.is_dir() { walk(&p) } else { e.metadata().map(|m| m.len()).unwrap_or(0) }
            })
            .sum()
    }
    walk(dir) / 1024
}

pub fn install(payload: &Payload, opts: &Options, mut step: impl FnMut(Step)) -> Result<Summary, String> {
    let dir = &opts.dir;
    let meta = &payload.meta;
    let mut sum = Summary { upgraded_from: existing_version(dir), ..Default::default() };

    let busy = busy_files(dir);
    if !busy.is_empty() {
        return Err(format!(
            "{} is still running (in use: {}). Close the launcher and the game, then try again.",
            APP_NAME,
            busy.join(", ")
        ));
    }

    step(Step::Verify(0.0));
    match payload.verify(|f| step(Step::Verify(f))) {
        Ok(true) => {}
        Ok(false) => return Err("This setup file is damaged (checksum mismatch). Download it again.".into()),
        Err(e) => return Err(format!("Could not read this setup file: {e}")),
    }

    fs::create_dir_all(dir).map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
    // Write test.
    let probe = dir.join(".setup-write-test");
    File::create(&probe).and_then(|mut f| f.write_all(b"ok")).map_err(|e| format!("Cannot write to {}: {e}", dir.display()))?;
    let _ = fs::remove_file(&probe);

    let backup_dir = dir.join("settings-backup").join(format!("pre-{}-setup-{}", meta.version, stamp()));
    if sum.upgraded_from.is_some() {
        for rel in BUSY_CHECK.iter().copied().chain(["bin/version.json", "lmb.toml"]) {
            let src = dir.join(rel);
            if src.is_file() {
                copy_into(&src, &backup_dir.join(rel)).map_err(|e| format!("Backup of {rel} failed: {e}"))?;
            }
        }
        if let Ok(rd) = fs::read_dir(dir.join("mods")) {
            for e in rd.flatten() {
                let p = e.path();
                if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("ini")) {
                    let _ = copy_into(&p, &backup_dir.join("mods").join(e.file_name()));
                }
            }
        }
    }

    // Extract.
    let mut old_record = read_record(dir);
    include_menu_aliases(&mut old_record);
    let mut zip = zip::ZipArchive::new(payload.reader().map_err(|e| e.to_string())?)
        .map_err(|e| format!("The files inside this setup are unreadable: {e}"))?;
    let total = zip.len();
    let mut written = BTreeSet::new();
    let mut buf = vec![0u8; 1 << 20];
    for i in 0..total {
        let mut e = zip.by_index(i).map_err(|e| e.to_string())?;
        let name = e.name().to_owned();
        let Some(rel) = safe_rel(&name) else { continue };
        let key = rel_key(&rel);
        let key = menu_update::destination(dir, &key).map_err(|e| e.to_string())?.to_owned();
        step(Step::Files { done: i, total, name: key.clone() });
        let dst = dir.join(&key);
        if e.is_dir() {
            let _ = fs::create_dir_all(&dst);
            continue;
        }
        if is_user_path(&key) {
            continue;
        }
        if keep_if_present(&key) && dst.is_file() {
            let mut shipped = Vec::new();
            e.read_to_end(&mut shipped).map_err(|er| format!("Could not unpack {key}: {er}"))?;
            let current = fs::read(&dst).unwrap_or_default();
            if presence_needs_id(&key, &current, &shipped) {
                // Blank Discord ID from an older download: take the shipped default.
                fs::write(&dst, &shipped).map_err(|er| format!("Could not write {key}: {er}"))?;
                sum.files += 1;
            } else {
                sum.kept.push(key.clone());
            }
            written.insert(key);
            continue;
        }
        if let Some(p) = dst.parent() {
            fs::create_dir_all(p).map_err(|er| format!("Could not create {}: {er}", p.display()))?;
        }
        let part = dst.with_file_name(format!("{}.setup-new", dst.file_name().unwrap_or_default().to_string_lossy()));
        {
            let mut out = File::create(&part).map_err(|er| format!("Could not write {key}: {er}"))?;
            loop {
                let n = e.read(&mut buf).map_err(|er| format!("Could not unpack {key}: {er}"))?;
                if n == 0 {
                    break;
                }
                out.write_all(&buf[..n]).map_err(|er| format!("Could not write {key}: {er}"))?;
            }
        }
        if dst.is_file() && [ON, OFF, HOOK].iter().any(|name| key.eq_ignore_ascii_case(name)) {
            if key.eq_ignore_ascii_case(HOOK) && menu_update::keep_hook(&dst, &part) {
                fs::remove_file(&part).map_err(|er| er.to_string())?;
                old_record.remove(&key);
                sum.kept.push(key);
                continue;
            }
            if let Err(er) = copy_into(&dst, &backup_dir.join(&key)) {
                let _ = fs::remove_file(&part);
                return Err(format!("Backup of {key} failed: {er}"));
            }
        }
        if let Err(er) = fs::rename(&part, &dst) {
            let _ = fs::remove_file(&part);
            return Err(format!("Could not replace {key}: {er}. Close the launcher and the game, then try again."));
        }
        sum.files += 1;
        written.insert(key);
    }
    step(Step::Files { done: total, total, name: String::new() });

    // Files from the previous setup that this version no longer ships.
    for stale in old_record.difference(&written) {
        if is_user_path(stale) || keep_if_present(stale) || stale == UNINSTALL_EXE || stale == RECORD || fg_owned(stale) {
            continue;
        }
        if let Some(rel) = safe_rel(stale) {
            let p = dir.join(&rel);
            if p.is_file() {
                copy_into(&p, &backup_dir.join(&rel)).map_err(|er| format!("Backup of {stale} failed: {er}"))?;
                let _ = fs::remove_file(&p);
            }
        }
    }

    // Game folder hint for fresh installs (the launcher reads game-dir.txt).
    if let Some(g) = &opts.game_dir {
        let has_setting = dir.join("game-dir.txt").is_file()
            || fs::read_to_string(dir.join("lmb.toml")).is_ok_and(|t| t.lines().any(|l| l.trim_start().starts_with("game_dir") && l.contains(':')));
        if !has_setting {
            let _ = fs::write(dir.join("game-dir.txt"), g.to_string_lossy().as_bytes());
        }
    }

    // Frame generation.
    let d = fg::download_info();
    let adopted = fg::adopt_legacy(dir, &backup_dir, &d);
    match opts.fg_path {
        FgPath::Download => {
            if adopted || fg::installed(dir, &d) {
                sum.fg = format!("{} is installed in bin\\mfg.", d.label);
                sum.fg_ok = true;
            } else if opts.fg_download {
                step(Step::Fg(format!("Downloading {} from its author…", d.label)));
                match fg::download(dir, &d) {
                    fg::Outcome::Failed(why) => {
                        sum.fg = format!(
                            "Frame generation download did not work ({why}). You can add it by hand: get {} from {} and put {} in {}\\bin\\mfg\\.",
                            d.label,
                            d.release_page,
                            d.file,
                            dir.display()
                        );
                        sum.warnings.push(sum.fg.clone());
                    }
                    _ => {
                        sum.fg = format!("{} was downloaded, checked and installed.", d.label);
                        sum.fg_ok = true;
                    }
                }
            } else {
                sum.fg = format!(
                    "Frame generation for RTX 20/30 was skipped. To add it later, run this setup again or put {} from {} in {}\\bin\\mfg\\.",
                    d.file,
                    d.release_page,
                    dir.display()
                );
            }
        }
        FgPath::Builtin => {
            sum.fg = "Your RTX 40/50 card uses the built-in frame generation. Nothing extra was needed.".into();
            sum.fg_ok = true;
        }
        FgPath::Fsr => {
            sum.fg = "Frame generation uses AMD FSR, which is included.".into();
            sum.fg_ok = true;
        }
    }

    step(Step::Finish("Creating shortcuts…".into()));
    // Uninstaller = the setup stub without its payload.
    let me = fs::read(&payload.exe).map_err(|e| e.to_string())?;
    let stub = &me[..(payload.meta.stub_len as usize).min(me.len())];
    let un = dir.join(UNINSTALL_EXE);
    let un_part = dir.join("uninstall.exe.setup-new");
    if fs::write(&un_part, stub).and_then(|_| fs::rename(&un_part, &un)).is_err() {
        sum.warnings.push("The uninstaller could not be written.".into());
    }
    written.insert(UNINSTALL_EXE.into());

    let launcher = dir.join(LAUNCHER_EXE);
    if let Some(programs) = shell::programs_dir() {
        let folder = programs.join(APP_NAME);
        if shell::make_shortcut(&folder.join(format!("{APP_NAME}.lnk")), &launcher, "", APP_NAME).is_err() {
            sum.warnings.push("The Start menu shortcut could not be created.".into());
        }
        let _ = shell::make_shortcut(&folder.join(format!("Uninstall {APP_NAME}.lnk")), &un, "/UNINSTALL", "Remove Huatweni's Launcher");
    }
    if opts.desktop_shortcut
        && let Some(desk) = shell::desktop_dir()
    {
        let _ = shell::make_shortcut(&desk.join(format!("{APP_NAME}.lnk")), &launcher, "", APP_NAME);
    }

    // Record + registry.
    let record = serde_json::json!({
        "app": APP_NAME,
        "version": meta.version,
        "channel": meta.channel,
        "installed_by": "huatweni-setup",
        "files": written.iter().collect::<Vec<_>>(),
    });
    let _ = fs::write(dir.join(RECORD), serde_json::to_vec_pretty(&record).unwrap_or_default());

    let dir_s = dir.to_string_lossy().to_string();
    let un_cmd = format!("\"{}\" /UNINSTALL", un.display());
    let icon = launcher.to_string_lossy().to_string();
    let size = dir_size_kb(&dir.join("bin")) + dir_size_kb(&dir.join("mods")) + 9000;
    shell::reg_write(shell::APP_KEY, &[("InstallDir", RegVal::Str(&dir_s)), ("Version", RegVal::Str(&meta.version)), ("Channel", RegVal::Str(&meta.channel))]);
    shell::reg_write(
        shell::UNINSTALL_KEY,
        &[
            ("DisplayName", RegVal::Str(APP_NAME)),
            ("DisplayVersion", RegVal::Str(&meta.version)),
            ("Publisher", RegVal::Str("Huatweni")),
            ("InstallLocation", RegVal::Str(&dir_s)),
            ("DisplayIcon", RegVal::Str(&icon)),
            ("UninstallString", RegVal::Str(&un_cmd)),
            ("URLInfoAbout", RegVal::Str("https://github.com/Huatweni/HuatwenisLauncher")),
            ("NoModify", RegVal::Dword(1)),
            ("NoRepair", RegVal::Dword(1)),
            ("EstimatedSize", RegVal::Dword(size.min(u32::MAX as u64) as u32)),
        ],
    );
    shell::notify_shell();
    Ok(sum)
}

fn fg_owned(rel: &str) -> bool {
    rel.to_ascii_lowercase().starts_with("bin/mfg/")
}

/// Removes what setup installed; user files (settings, saves, logs, backups) stay.
pub fn uninstall(dir: &Path) -> Result<Vec<String>, String> {
    let busy = busy_files(dir);
    if !busy.is_empty() {
        return Err(format!("{APP_NAME} is still running ({}). Close it and the game first.", busy.join(", ")));
    }
    let mut files = read_record(dir);
    include_menu_aliases(&mut files);
    if files.is_empty() {
        files.insert(LAUNCHER_EXE.into());
    }
    let d = fg::download_info();
    files.insert(d.install_to.clone());
    for extra in ["bin/mfg/MFGUnlocker-LICENSE", "bin/mfg/MFGUnlocker-LICENSE.txt", "bin/mfg/MFGUnlocker-LICENSE.md", "bin/mfg/MFGUnlocker-README.md", "bin/mfg/MFGUnlocker-README.txt"] {
        files.insert(extra.into());
    }
    let mut left = Vec::new();
    let mut dirs = BTreeSet::new();
    for f in &files {
        if is_user_path(f) || keep_if_present(f) || f == UNINSTALL_EXE {
            continue;
        }
        let Some(rel) = safe_rel(f) else { continue };
        let p = dir.join(&rel);
        if p.is_file() && fs::remove_file(&p).is_err() {
            left.push(f.clone());
        }
        let mut parent = rel.parent().map(Path::to_path_buf);
        while let Some(pp) = parent {
            if pp.as_os_str().is_empty() {
                break;
            }
            dirs.insert(pp.clone());
            parent = pp.parent().map(Path::to_path_buf);
        }
    }
    // Deepest first; only empty folders go.
    let mut dv: Vec<_> = dirs.into_iter().collect();
    dv.sort_by_key(|p| std::cmp::Reverse(p.components().count()));
    for d in dv {
        let _ = fs::remove_dir(dir.join(d));
    }
    let _ = fs::remove_file(dir.join(RECORD));
    let _ = fs::remove_file(dir.join(".launcher-start.lock"));
    if let Some(programs) = shell::programs_dir() {
        let _ = fs::remove_dir_all(programs.join(APP_NAME));
    }
    if let Some(desk) = shell::desktop_dir() {
        let _ = fs::remove_file(desk.join(format!("{APP_NAME}.lnk")));
    }
    shell::reg_delete(shell::UNINSTALL_KEY);
    shell::reg_delete(shell::APP_KEY);
    let un = dir.join(UNINSTALL_EXE);
    if fs::remove_file(&un).is_err() {
        shell::delete_on_reboot(&un);
    }
    let _ = fs::remove_dir(dir); // only if empty
    shell::notify_shell();
    Ok(left)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn beer_engine_is_checked_when_present_and_can_be_replaced() {
        let dir = std::env::temp_dir().join(format!("huatweni-busy-{}", std::process::id()));
        fs::create_dir_all(dir.join("bin")).unwrap();
        let name = "bin/larp-beer-rr.exe";
        let path = dir.join(name);
        assert!(busy_files(&dir).is_empty());
        let file = OpenOptions::new().create_new(true).write(true).share_mode(0).open(&path).unwrap();
        let busy = busy_files(&dir);
        drop(file);
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir.join("bin")).unwrap();
        fs::remove_dir(dir).unwrap();
        assert_eq!(busy, [name]);
        assert!(!is_user_path(name) && !keep_if_present(name));
    }

    #[test]
    fn menu_record_follows_toggle() {
        let dir = std::env::temp_dir().join(format!("huatweni-menu-{}", std::process::id()));
        fs::create_dir_all(dir.join("mods")).unwrap();
        assert_eq!(menu_update::destination(&dir, ON).unwrap(), ON);
        fs::write(dir.join(OFF), b"off").unwrap();
        let key = menu_update::destination(&dir, ON).unwrap();
        assert_eq!(key, OFF);
        let mut files = BTreeSet::from([key.to_owned()]);
        include_menu_aliases(&mut files);
        assert!(files.contains(ON) && files.contains(OFF));
        assert!(keep_if_present("mods/HuatweniMenu/themes/huatweni.ini.original"));
        fs::remove_file(dir.join(OFF)).unwrap();
        fs::remove_dir(dir.join("mods")).unwrap();
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn user_paths() {
        assert!(is_user_path("lmb.toml"));
        assert!(is_user_path("SFX/bootup.mp3"));
        assert!(is_user_path("data/saves/x"));
        assert!(is_user_path("settings-backup\\a"));
        assert!(!is_user_path("bin/larp.exe"));
        assert!(keep_if_present("mods/HuatweniPresence.ini"));
        assert!(!keep_if_present("mods/HuatweniPresence.asi"));
    }

    #[test]
    fn presence_id() {
        let blank = b"[presence]\nclient_id=\nmode=full\n";
        let set = b"[presence]\nclient_id=123\n";
        let mine = b"[presence]\nclient_id=999\n";
        assert!(presence_needs_id("mods/HuatweniPresence.ini", blank, set));
        assert!(!presence_needs_id("mods/HuatweniPresence.ini", mine, set));
        assert!(!presence_needs_id("mods/HuatweniPresence.ini", blank, blank));
        assert!(!presence_needs_id("mods/Other.ini", blank, set));
    }

    #[test]
    fn rel_safety() {
        assert!(safe_rel("../x").is_none());
        assert!(safe_rel("C:/x").is_none());
        assert_eq!(rel_key(&safe_rel("bin/./larp.exe").unwrap()), "bin/larp.exe");
    }

    #[test]
    fn stamp_shape() {
        assert_eq!(stamp().len(), 15);
    }
}
