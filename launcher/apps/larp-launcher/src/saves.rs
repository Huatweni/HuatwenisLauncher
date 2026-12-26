//! Safe save discovery, NTFS junction/symlink deduplication, automatic timestamped backups,
//! and folder / `.zip` save import without clobbering `lmb.toml`.

use super::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::ffi::{OsStr, OsString};

pub mod home;
pub(crate) mod transaction;

const PICK_GAME_FIRST: &str = "Select your game folder first, then import saves";

/// Where other ports keep their saves: (port, place). Shown in setup and under SAVES. Only
/// places seen on a real install; picking the port's main folder works as well.
pub const SAVE_HINTS: [(&str, &str); 6] = [
    ("Larp More Better", r"data\<title id>\saves, in the folder with larp-launcher.exe"),
    ("VODKA", r"%APPDATA%\app.skuza.vodka\data\<title id>\saves"),
    ("funk-larp", r"%APPDATA%\funk-larp\data\<title id>\saves"),
    ("Tequila", r"%APPDATA%\app.tequila.launcher\data\<title id>\saves"),
    ("An older Huatweni's Launcher", r"data\<title id>\saves, in the launcher's folder"),
    ("Other ports", "Look for a data folder beside the port's launcher, or in %APPDATA%"),
];
/// Ports that keep their saves under `%APPDATA%`: (folder, name shown).
const ROAMING_PORTS: [(&str, &str); 3] =
    [("app.skuza.vodka", "VODKA"), ("app.tequila.launcher", "Tequila"), ("funk-larp", "funk-larp")];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveSource {
    pub path: PathBuf,
    pub label: String,
    pub slot_count: usize,
    pub total_bytes: u64,
    pub modified_unix: u64,
    pub is_zip: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportResult {
    pub backup_dir: Option<PathBuf>,
    pub copied_files: usize,
    pub skipped_existing: usize,
    pub total_bytes: u64,
}

fn timestamp_slug() -> String {
    let now = time::OffsetDateTime::now_utc();
    let fmt =
        time::format_description::parse_borrowed::<2>("[year][month][day]-[hour][minute][second]")
            .unwrap();
    now.format(&fmt)
        .unwrap_or_else(|_| now.unix_timestamp().to_string())
}

/// Compute a canonical filesystem identity string to deduplicate NTFS junctions,
/// symlinks, and duplicate paths pointing to the same real directory (GTAHub PR #12).
pub fn canonical_identity(path: &Path) -> Result<String> {
    let canon = path.canonicalize()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let md = fs::metadata(&canon)?;
        Ok(format!("unix:{}:{}", md.dev(), md.ino()))
    }
    #[cfg(windows)]
    {
        use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
        use windows::Win32::{Foundation::HANDLE, Storage::FileSystem::*};
        const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
        let mut opts = fs::OpenOptions::new();
        opts.read(true).custom_flags(FILE_FLAG_BACKUP_SEMANTICS);
        if let Ok(f) = opts.open(&canon) {
            let mut info = BY_HANDLE_FILE_INFORMATION::default();
            if unsafe { GetFileInformationByHandle(HANDLE(f.as_raw_handle()), &mut info).is_ok() } {
                return Ok(format!(
                    "win:{}:{}:{}",
                    info.dwVolumeSerialNumber, info.nFileIndexHigh, info.nFileIndexLow
                ));
            }
        }
        Ok(canon.to_string_lossy().to_ascii_lowercase())
    }
}

fn summarize_dir(dir: &Path) -> (usize, u64, u64) {
    let mut count = 0usize;
    let mut bytes = 0u64;
    let mut newest = 0u64;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(cur) = stack.pop() {
        let Ok(entries) = fs::read_dir(&cur) else {
            continue;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            let Ok(ft) = entry.file_type() else { continue };
            if ft.is_symlink() {
                continue;
            }
            if ft.is_dir() {
                stack.push(p);
            } else if ft.is_file()
                && let Ok(md) = entry.metadata()
            {
                count += 1;
                bytes = bytes.saturating_add(md.len());
                if let Ok(mtime) = md.modified()
                    && let Ok(d) = mtime.duration_since(std::time::UNIX_EPOCH)
                {
                    newest = newest.max(d.as_secs());
                }
            }
        }
    }
    (count, bytes, newest)
}

fn summarize_zip(path: &Path) -> Option<(usize, u64, u64)> {
    let f = fs::File::open(path).ok()?;
    let md = f.metadata().ok()?;
    let modified = md
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());
    let mut archive = zip::ZipArchive::new(f).ok()?;
    let mut count = 0usize;
    let mut bytes = 0u64;
    for i in 0..archive.len() {
        let Ok(entry) = archive.by_index(i) else {
            continue;
        };
        if entry.is_file() {
            count += 1;
            bytes = bytes.saturating_add(entry.size());
        }
    }
    (count > 0).then_some((count, bytes, modified))
}

fn push_candidate(
    path: PathBuf,
    label: String,
    seen: &mut BTreeSet<String>,
    out: &mut Vec<SaveSource>,
) {
    let Ok(ident) = canonical_identity(&path) else {
        return;
    };
    if !seen.insert(ident) {
        return;
    }
    if path.is_file()
        && path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
    {
        if let Some((slot_count, total_bytes, modified_unix)) = summarize_zip(&path) {
            out.push(SaveSource {
                path,
                label,
                slot_count,
                total_bytes,
                modified_unix,
                is_zip: true,
            });
        }
    } else if path.is_dir() {
        let (slot_count, total_bytes, modified_unix) = summarize_dir(&path);
        if slot_count > 0 {
            out.push(SaveSource {
                path,
                label,
                slot_count,
                total_bytes,
                modified_unix,
                is_zip: false,
            });
        }
    }
}

/// Discover save sources across sibling LMB/runner installs (`../larp-*`, etc.),
/// `%LOCALAPPDATA%`, and caller-supplied extra folders or `.zip` archives.
/// Strictly deduplicates NTFS junctions and symlinks and excludes `root`'s own active saves.
pub fn discover_save_sources(
    root: &Path,
    title_id: &str,
    extra_roots: &[PathBuf],
) -> Result<Vec<SaveSource>> {
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    let roaming = std::env::var_os("APPDATA").map(PathBuf::from);
    discover_save_sources_with(root, title_id, extra_roots, local.as_deref(), roaming.as_deref())
}

fn discover_save_sources_with(
    root: &Path,
    title_id: &str,
    extra_roots: &[PathBuf],
    local: Option<&Path>,
    roaming: Option<&Path>,
) -> Result<Vec<SaveSource>> {
    let mut extra = extra_roots.to_vec();
    if let Some(roaming) = roaming {
        extra.extend(
            ROAMING_PORTS
                .iter()
                .map(|(folder, _)| roaming.join(folder).join(format!("data/{title_id}/saves")))
                .filter(|dir| dir.is_dir()),
        );
    }
    // The saves this launcher's folder held before they moved out of it.
    let home = home::home(root);
    let old = root.join(format!("data/{title_id}/saves"));
    if home != root && old.is_dir() {
        extra.push(old.clone());
    }
    let mut found = discover_save_sources_in(root, &home, title_id, &extra, local)?;
    for source in found.iter_mut().filter(|s| s.path == old) {
        source.label = "This launcher's folder (old place)".into();
    }
    for source in &mut found {
        if let Some((_, name)) = ROAMING_PORTS
            .iter()
            .find(|(folder, _)| source.path.components().any(|c| c.as_os_str().eq_ignore_ascii_case(folder)))
        {
            source.label = (*name).into();
        }
    }
    Ok(found)
}

fn discover_save_sources_in(
    root: &Path,
    home: &Path,
    title_id: &str,
    extra_roots: &[PathBuf],
    local: Option<&Path>,
) -> Result<Vec<SaveSource>> {
    let mut seen = BTreeSet::new();
    // Exclude active save folder (and its canonical target) from discovery results
    let active_saves = home.join(format!("data/{title_id}/saves"));
    if active_saves.exists()
        && let Ok(id) = canonical_identity(&active_saves)
    {
        seen.insert(id);
    }
    let active_slot = home.join(discover::saves_rel(title_id));
    if active_slot.exists()
        && let Ok(id) = canonical_identity(&active_slot)
    {
        seen.insert(id);
    }

    let mut out = Vec::new();

    // 1. Sibling installs under root.parent()
    if let Some(parent) = root.parent()
        && let Ok(entries) = fs::read_dir(parent)
    {
        for entry in entries.flatten() {
            let p = entry.path();
            if p == root || !p.is_dir() {
                continue;
            }
            let folder_name = entry.file_name().to_string_lossy().into_owned();
            let candidate = p.join(format!("data/{title_id}/saves"));
            if candidate.is_dir() {
                push_candidate(
                    candidate,
                    format!("Sibling install ({folder_name})"),
                    &mut seen,
                    &mut out,
                );
            }
        }
    }

    // 2. %LOCALAPPDATA% known runner locations
    if let Some(local) = local {
        for sub in [
            "larp",
            "larp-more-better",
            "LarpMoreBetter",
            "larp-epoch3-frontier",
        ] {
            let candidate = local.join(sub).join(format!("data/{title_id}/saves"));
            if candidate.is_dir() {
                push_candidate(
                    candidate,
                    format!("AppData ({sub})"),
                    &mut seen,
                    &mut out,
                );
            }
        }
    }

    // 3. Explicit user-chosen folders or .zip archives
    for extra in extra_roots {
        let label = extra
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| extra.display().to_string());
        if extra.is_dir() {
            let nested = extra.join(format!("data/{title_id}/saves"));
            if nested.is_dir() {
                push_candidate(nested, label, &mut seen, &mut out);
                continue;
            }
        }
        push_candidate(extra.clone(), label, &mut seen, &mut out);
    }

    out.sort_by(|a, b| b.modified_unix.cmp(&a.modified_unix).then_with(|| a.path.cmp(&b.path)));
    Ok(out)
}

/// `v<N>` (no leading zero): a committed version of an XGameSave container.
fn save_version(name: &OsStr) -> Option<u64> {
    let digits = name.to_str()?.strip_prefix('v')?;
    if digits.is_empty() || digits.starts_with('0') || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// The newest committed version in a container folder (a `v<N>` folder holding a manifest).
fn newest_version(dir: &Path) -> Option<(u64, PathBuf)> {
    fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| Some((save_version(&e.file_name())?, e.path())))
        .filter(|(_, p)| p.join("manifest").is_file())
        .max_by_key(|(n, _)| *n)
}

/// The highest `v<N>` number in a folder, complete or not.
fn highest_version(dir: &Path) -> u64 {
    fs::read_dir(dir)
        .map(|d| d.flatten().filter_map(|e| save_version(&e.file_name())).max().unwrap_or(0))
        .unwrap_or(0)
}

/// The game's own settings (`SettingsProfileSettings~...`): left as they are on import, so
/// another port's game menu choices don't replace this one's.
fn settings_container(name: &OsStr) -> bool {
    name.to_string_lossy().to_ascii_lowercase().starts_with("settingsprofilesettings")
}

/// Copies an XGameSave container's newest version into `dst` as a version above every one
/// already there. The engine loads a container's highest version and prunes the rest, so a
/// save from another port (VODKA, LMB: their own version counts) copied under its old number
/// would lose to the local one and be deleted.
fn copy_container(
    src: &Path,
    dst: &Path,
    copied: &mut usize,
    skipped: &mut usize,
    bytes: &mut u64,
) -> Result<()> {
    let Some((number, from)) = newest_version(src) else {
        return Ok(());
    };
    fs::create_dir_all(dst)?;
    let above = highest_version(dst);
    let number = if number > above { number } else { above + 1 };
    let staged = dst.join(format!("v{number}.import"));
    if staged.exists() {
        fs::remove_dir_all(&staged)?;
    }
    copy_tree_no_links(&from, &staged, PLAIN, copied, skipped, bytes)?;
    fs::rename(&staged, dst.join(format!("v{number}")))?;
    Ok(())
}

/// How [`copy_tree_no_links`] treats what is already there.
#[derive(Clone, Copy)]
struct Merge {
    /// Plain files already there are kept (an import) rather than overwritten (a restore).
    keep_files: bool,
    /// Save containers go in as a version above the local one (`copy_container`).
    containers: bool,
    /// The game's settings container already there is left alone.
    keep_settings: bool,
}
const PLAIN: Merge = Merge { keep_files: false, containers: false, keep_settings: false };

fn copy_tree_no_links(
    src: &Path,
    dst: &Path,
    merge: Merge,
    copied: &mut usize,
    skipped: &mut usize,
    bytes: &mut u64,
) -> Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        // Never copy or clobber lmb.toml or cache folders!
        if name_str.eq_ignore_ascii_case("lmb.toml") || name_str.eq_ignore_ascii_case("cache") {
            continue;
        }
        let sp = entry.path();
        let ft = entry.file_type()?;
        if ft.is_symlink() {
            continue;
        }
        let dp = dst.join(&name);
        if ft.is_dir() && merge.containers && newest_version(&sp).is_some() {
            if merge.keep_settings && settings_container(&name) && dp.exists() {
                *skipped += 1;
                continue;
            }
            copy_container(&sp, &dp, copied, skipped, bytes)?;
        } else if ft.is_dir() {
            copy_tree_no_links(&sp, &dp, merge, copied, skipped, bytes)?;
        } else if ft.is_file() {
            if merge.keep_files && dp.exists() {
                *skipped += 1;
                continue;
            }
            *bytes = bytes.saturating_add(fs::copy(&sp, &dp)?);
            *copied += 1;
        }
    }
    Ok(())
}

/// Create an automatic timestamped backup under `data/<title_id>/save-backups/<YYYYMMDD-HHMMSS>/`
/// before any save import or merge.
pub fn backup_saves(root: &Path, title_id: &str) -> Result<Option<PathBuf>> {
    ensure!(discover::valid_title_id(title_id), "Invalid title ID");
    let saves_dir = inside(root, Path::new(&format!("data/{title_id}/saves")))?;
    if !saves_dir.try_exists()? || !saves_dir.is_dir() {
        return Ok(None);
    }
    let (count, _, _) = summarize_dir(&saves_dir);
    if count == 0 {
        return Ok(None);
    }
    let backups_root = inside(root, Path::new(&format!("data/{title_id}/save-backups")))?;
    fs::create_dir_all(&backups_root)?;
    let slug = timestamp_slug();
    let mut dst = backups_root.join(&slug);
    let mut n = 1u32;
    while dst.exists() {
        dst = backups_root.join(format!("{slug}-{n}"));
        n += 1;
    }
    let (mut copied, mut skipped, mut bytes) = (0, 0, 0);
    copy_tree_no_links(&saves_dir, &dst, PLAIN, &mut copied, &mut skipped, &mut bytes)?;
    Ok(Some(dst))
}

/// Safely import saves from either a directory or a `.zip` archive into `data/<title_id>/saves/`.
/// Always creates an automatic timestamped backup first and NEVER touches `lmb.toml`.
pub fn import_saves(
    root: &Path,
    title_id: &str,
    source: &Path,
    merge: bool,
) -> Result<ImportResult> {
    let saves_rel = import_destination(title_id)?;
    let _guard = transaction::guard(root, title_id)?;
    let dst_saves = inside(root, &saves_rel)?;
    if !is_zip(source) {
        ensure!(
            source.is_dir(),
            "Save source must be a directory or .zip archive"
        );
        let picked = source.canonicalize()?;
        let layout = dir_layout(&picked, title_id)?;
        let from = layout.from.canonicalize()?;
        ensure!(
            from.starts_with(&picked),
            "Saves in this folder link outside it. Select the real saves folder"
        );
        let target = match &layout.keep {
            Some(name) => inside(root, &saves_rel.join(name))?,
            None => dst_saves,
        };
        return import_dir(root, title_id, &from, &target, merge);
    }
    // A zip is unpacked beside the saves first, then copied in like a folder.
    let staging = inside(root, Path::new(&format!("data/{title_id}/import-{}", timestamp_slug())))?;
    if staging.exists() {
        fs::remove_dir_all(&staging)?;
    }
    fs::create_dir_all(&staging)?;
    let unpacked = unpack_zip(source, title_id, &staging);
    let result = unpacked.and_then(|()| import_dir(root, title_id, &staging, &dst_saves, merge));
    let _ = fs::remove_dir_all(&staging);
    result
}

fn unpack_zip(source: &Path, title_id: &str, dst_saves: &Path) -> Result<()> {
    let file = fs::File::open(source)?;
    let mut archive = zip::ZipArchive::new(file)?;
    for i in 0..archive.len() {
        let entry = archive.by_index(i)?;
        if !entry.is_file() {
            continue;
        }
        let Some(rel) = entry.enclosed_name() else {
            bail!("Refusing unsafe zip entry path");
        };
        // Never allow lmb.toml or cache components in save archive
        if rel.components().any(|c| {
            let s = c.as_os_str().to_string_lossy();
            s.eq_ignore_ascii_case("lmb.toml") || s.eq_ignore_ascii_case("cache")
        }) {
            continue;
        }
        // If zip entries have leading data/<id>/saves/ or saves/, strip it cleanly
        let stripped = strip_save_prefix(&rel, title_id);
        let target = inside(dst_saves, &stripped)?;
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut buf = Vec::new();
        entry.take(64 << 20).read_to_end(&mut buf)?;
        atomic(&target, &buf)?;
    }
    Ok(())
}

fn import_destination(title_id: &str) -> Result<PathBuf> {
    ensure!(discover::valid_title_id(title_id), "Invalid title ID");
    ensure!(title_id != discover::UNSET_TITLE_ID, PICK_GAME_FIRST);
    Ok(PathBuf::from(format!("data/{title_id}/saves")))
}

fn import_dir(
    root: &Path,
    title_id: &str,
    from: &Path,
    target: &Path,
    merge: bool,
) -> Result<ImportResult> {
    ensure_apart(from, target)?;
    let live = inside(root, &import_destination(title_id)?)?;
    let staging = transaction::stage(&live)?;
    let mut result = ImportResult::default();
    copy_tree_no_links(
        from,
        &staging.path().join(target.strip_prefix(&live)?),
        // An import keeps this install's files and game settings; a restore brings back
        // everything. Either way a save goes in above the local version, or the game drops it.
        Merge { keep_files: merge, containers: true, keep_settings: merge },
        &mut result.copied_files,
        &mut result.skipped_existing,
        &mut result.total_bytes,
    )?;
    result.backup_dir = transaction::publish(&live, staging)?;
    Ok(result)
}

fn ensure_apart(from: &Path, target: &Path) -> Result<()> {
    let existing = target
        .ancestors()
        .find(|p| p.exists())
        .context("Save destination is unavailable")?;
    let anchor = existing.canonicalize()?;
    let target_exists = existing == target;
    ensure!(
        !(target_exists && canonical_identity(&anchor)? == canonical_identity(from)?),
        "Source and destination save folders are the same directory"
    );
    ensure!(
        !anchor.starts_with(from),
        "This folder contains the launcher's own saves. Select the folder that holds the saves to import"
    );
    ensure!(
        !(target_exists && from.starts_with(&anchor)),
        "These saves are already in the launcher's save folder"
    );
    Ok(())
}

struct DirLayout {
    from: PathBuf,
    keep: Option<OsString>,
    title: Option<String>,
}

fn is_zip(path: &Path) -> bool {
    path.is_file()
        && path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
}

fn named(path: &Path, name: &str) -> bool {
    path.file_name()
        .is_some_and(|n| n.eq_ignore_ascii_case(name))
}

fn hex_name(path: &Path, len: usize) -> Option<String> {
    let name = path.file_name()?.to_str()?;
    (name.len() == len && name.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| name.to_ascii_uppercase())
}

fn child_dirs(dir: &Path) -> Vec<PathBuf> {
    let mut dirs: Vec<_> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    dirs.sort();
    dirs
}

fn child_dir(dir: &Path, name: &str) -> Option<PathBuf> {
    child_dirs(dir).into_iter().find(|path| named(path, name))
}

fn titled_saves(dir: &Path) -> Vec<(String, PathBuf)> {
    child_dirs(dir)
        .into_iter()
        .filter_map(|path| Some((hex_name(&path, 8)?, child_dir(&path, "saves")?)))
        .collect()
}

fn pick_title(
    mut found: Vec<(String, PathBuf)>,
    wanted: &str,
) -> Result<Option<(String, PathBuf)>> {
    if let Some(i) = found
        .iter()
        .position(|(id, _)| id.eq_ignore_ascii_case(wanted))
    {
        return Ok(Some(found.swap_remove(i)));
    }
    ensure!(
        found.len() <= 1,
        "This folder has saves for more than one game. Select one data\\<TitleId> folder"
    );
    Ok(found.pop())
}

fn title_above(saves: &Path) -> Option<String> {
    hex_name(saves.parent()?, 8)
}

fn dir_layout(picked: &Path, wanted: &str) -> Result<DirLayout> {
    let data = child_dir(picked, "data");
    let titled = titled_saves(data.as_deref().unwrap_or(picked));
    if let Some((id, from)) = pick_title(titled, wanted)? {
        return Ok(DirLayout {
            from,
            keep: None,
            title: Some(id),
        });
    }
    ensure!(data.is_none(), "No saves found under data in this folder");
    if let Some(from) = child_dir(picked, "saves") {
        return Ok(DirLayout {
            from,
            keep: None,
            title: hex_name(picked, 8),
        });
    }
    // Unwrap a single outer archive/backup wrapper folder (e.g., `backup/LMB-v0.6.3/data/<ID>/saves/...`)
    // so picking an extracted archive root never double-nests `data/<ID>/saves/...`.
    let dirs = child_dirs(picked);
    if dirs.len() == 1
        && !named(picked, "saves")
        && hex_name(picked, 16).is_none()
        && fs::read_dir(picked)
            .into_iter()
            .flatten()
            .flatten()
            .all(|e| e.file_type().is_ok_and(|ft| ft.is_dir()))
    {
        let only = &dirs[0];
        if child_dir(only, "data").is_some()
            || child_dir(only, "saves").is_some()
            || !titled_saves(only).is_empty()
        {
            return dir_layout(only, wanted);
        }
    }
    let saves_above = picked.parent().filter(|parent| named(parent, "saves"));
    let holds_slots = child_dirs(picked)
        .iter()
        .any(|path| hex_name(path, 16).is_some());
    if hex_name(picked, 16).is_some() || (saves_above.is_some() && !holds_slots) {
        return Ok(DirLayout {
            from: picked.to_path_buf(),
            keep: picked.file_name().map(OsStr::to_os_string),
            title: saves_above.and_then(title_above),
        });
    }
    Ok(DirLayout {
        from: picked.to_path_buf(),
        keep: None,
        title: if named(picked, "saves") {
            title_above(picked)
        } else {
            None
        },
    })
}

fn zip_title_ids(path: &Path) -> Option<BTreeSet<String>> {
    let mut archive = zip::ZipArchive::new(fs::File::open(path).ok()?).ok()?;
    let mut ids = BTreeSet::new();
    for i in 0..archive.len() {
        let entry = archive.by_index(i).ok()?;
        let Some(rel) = entry.enclosed_name() else {
            continue;
        };
        let parts = normal_parts(&rel);
        for pair in parts.windows(2) {
            if pair[1].eq_ignore_ascii_case("saves")
                && let Some(id) = hex_name(Path::new(pair[0]), 8)
            {
                ids.insert(id);
                break;
            }
        }
    }
    Some(ids)
}

pub fn infer_title_id(source: &Path) -> Option<String> {
    let title = if is_zip(source) {
        let mut ids = zip_title_ids(source)?;
        (ids.len() == 1).then(|| ids.pop_first()).flatten()
    } else {
        let picked = source.canonicalize().ok()?;
        dir_layout(&picked, discover::UNSET_TITLE_ID).ok()?.title
    };
    title.filter(|id| id != discover::UNSET_TITLE_ID)
}

pub fn import_title_id(current: &str, source: &Path) -> Result<String> {
    if current != discover::UNSET_TITLE_ID {
        return Ok(current.to_owned());
    }
    infer_title_id(source).context(PICK_GAME_FIRST)
}

fn normal_parts(rel: &Path) -> Vec<&OsStr> {
    rel.components()
        .filter_map(|c| match c {
            std::path::Component::Normal(os) => Some(os),
            _ => None,
        })
        .collect()
}

fn strip_save_prefix(rel: &Path, title_id: &str) -> PathBuf {
    let parts = normal_parts(rel);
    for (i, part) in parts.iter().enumerate() {
        if part.eq_ignore_ascii_case("saves") && i + 1 < parts.len()
            && (i == 0 || parts[i - 1].eq_ignore_ascii_case(title_id)
                || (i == 1 && hex_name(Path::new(parts[0]), 8).is_none()))
        {
            return parts[i + 1..].iter().collect();
        }
    }
    parts.iter().collect()
}

pub fn list_backups(root: &Path, title_id: &str) -> Result<Vec<PathBuf>> {
    ensure!(discover::valid_title_id(title_id), "Invalid title ID");
    let backups_root = inside(root, Path::new(&format!("data/{title_id}/save-backups")))?;
    if !backups_root.try_exists()? {
        return Ok(Vec::new());
    }
    let mut dirs = Vec::new();
    for entry in fs::read_dir(&backups_root)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            dirs.push(entry.path());
        }
    }
    dirs.sort();
    dirs.reverse();
    Ok(dirs)
}

pub fn restore_backup(root: &Path, title_id: &str, backup_dir: &Path) -> Result<ImportResult> {
    ensure!(discover::valid_title_id(title_id), "Invalid title ID");
    let backups_root = inside(root, Path::new(&format!("data/{title_id}/save-backups")))?
        .canonicalize()?;
    let _guard = transaction::guard(root, title_id)?;
    let canon_b = backup_dir.canonicalize()?;
    ensure!(
        canon_b.parent() == Some(backups_root.as_path()),
        "Backup must reside under data/{title_id}/save-backups"
    );
    let dst_saves = inside(root, &import_destination(title_id)?)?;
    import_dir(root, title_id, &canon_b, &dst_saves, false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    const TID: &str = "1234ABCD";
    const XUID: &str = "0009000000000001";

    fn seed(saves: &Path) -> Result<()> {
        fs::create_dir_all(saves.join(XUID).join("default"))?;
        fs::write(saves.join(XUID).join("slot1.sav"), b"slot-one")?;
        fs::write(saves.join(XUID).join("default/blob.bin"), b"blob")?;
        Ok(())
    }

    fn files(dir: &Path) -> Result<BTreeMap<String, Vec<u8>>> {
        let mut found = BTreeMap::new();
        let mut pending = vec![dir.to_path_buf()];
        while let Some(current) = pending.pop() {
            for entry in fs::read_dir(&current)? {
                let path = entry?.path();
                if path.is_dir() {
                    pending.push(path);
                } else {
                    let rel = path.strip_prefix(dir)?.components();
                    let name: Vec<_> = rel
                        .map(|c| c.as_os_str().to_string_lossy().into_owned())
                        .collect();
                    found.insert(name.join("/"), fs::read(&path)?);
                }
            }
        }
        Ok(found)
    }

    fn seeded(title_id: &str) -> BTreeMap<String, Vec<u8>> {
        BTreeMap::from([
            (
                format!("{title_id}/saves/{XUID}/default/blob.bin"),
                b"blob".to_vec(),
            ),
            (
                format!("{title_id}/saves/{XUID}/slot1.sav"),
                b"slot-one".to_vec(),
            ),
        ])
    }

    fn old_install(dir: &Path, title_dir: &str) -> Result<PathBuf> {
        let old = dir.join("LarpMoreBetter-v0.6.3");
        seed(&old.join("data").join(title_dir).join("saves"))?;
        fs::create_dir_all(old.join("bin"))?;
        fs::write(old.join("bin/larp.exe"), b"runner")?;
        fs::write(old.join("lmb.toml"), "[meta]\n")?;
        fs::write(
            old.join("data").join(title_dir).join("settings.ini"),
            b"[picture]\n",
        )?;
        Ok(old)
    }

    fn fresh_root(dir: &Path, name: &str) -> Result<PathBuf> {
        let root = dir.join(name);
        fs::create_dir_all(&root)?;
        Ok(root)
    }

    fn container(saves: &Path, name: &str, version: u64, body: &[u8]) -> Result<PathBuf> {
        let v = saves.join(XUID).join("00000000-0000-0000-0000-00001234abcd").join(name).join(format!("v{version}"));
        fs::create_dir_all(&v)?;
        fs::write(v.join("manifest"), b"names")?;
        fs::write(v.join("0"), body)?;
        Ok(v.parent().unwrap().to_path_buf())
    }

    fn versions(dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = fs::read_dir(dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        v.sort();
        v
    }

    #[test]
    fn imported_saves_go_in_above_the_local_version_and_settings_stay() -> Result<()> {
        let d = tempfile::tempdir()?;
        // Another port (VODKA) at lower version numbers than this install.
        let other = d.path().join("vodka/data").join(TID).join("saves");
        container(&other, "SARC0015~aa", 730, b"vodka story")?;
        container(&other, "SettingsProfileSettings~bb", 6, b"vodka settings")?;
        container(&other, "Player~cc", 35, b"vodka player")?;
        let root = fresh_root(d.path(), "huatweni")?;
        let mine = root.join("data").join(TID).join("saves");
        let story = container(&mine, "SARC0015~aa", 795, b"local story")?;
        let settings = container(&mine, "SettingsProfileSettings~bb", 6, b"local settings")?;
        let res = import_saves(&root, TID, &d.path().join("vodka"), true)?;
        assert!(res.backup_dir.is_some());
        // The game loads the highest version: the import is v796, the local v795 stays behind it.
        assert_eq!(versions(&story), ["v795", "v796"]);
        assert_eq!(fs::read(story.join("v796/0"))?, b"vodka story");
        // A container new here keeps its own number.
        assert_eq!(fs::read(story.parent().unwrap().join("Player~cc/v35/0"))?, b"vodka player");
        // This install's game settings are left as they are.
        assert_eq!(versions(&settings), ["v6"]);
        assert_eq!(fs::read(settings.join("v6/0"))?, b"local settings");

        // The same from a zip of the other port's data folder.
        let zip_path = d.path().join("vodka-saves.zip");
        {
            let mut zip = zip::ZipWriter::new(fs::File::create(&zip_path)?);
            let opts = zip::write::SimpleFileOptions::default();
            for (name, body) in [("manifest", &b"names"[..]), ("0", &b"zipped story"[..])] {
                zip.start_file(format!("data/{TID}/saves/{XUID}/00000000-0000-0000-0000-00001234abcd/SARC0015~aa/v10/{name}"), opts)?;
                std::io::Write::write_all(&mut zip, body)?;
            }
            zip.finish()?;
        }
        import_saves(&root, TID, &zip_path, true)?;
        assert_eq!(versions(&story), ["v795", "v796", "v797"]);
        assert_eq!(fs::read(story.join("v797/0"))?, b"zipped story");
        assert!(!fs::read_dir(root.join("data").join(TID))?.flatten().any(|e| e.file_name().to_string_lossy().starts_with("import-")));

        // A restore brings the backup's story back above what the game wrote since.
        let backup = res.backup_dir.unwrap();
        let restored = restore_backup(&root, TID, &backup)?;
        assert!(restored.copied_files >= 2);
        assert_eq!(fs::read(story.join("v798/0"))?, b"local story");
        Ok(())
    }

    #[test]
    fn folder_import_unwraps_every_parent_shape_into_the_saves_folder() -> Result<()> {
        let d = tempfile::tempdir()?;
        let old = old_install(d.path(), "1234abcd")?;
        for (shape, picked) in [
            ("install root", old.clone()),
            ("data", old.join("data")),
            ("title", old.join("data/1234abcd")),
            ("saves", old.join("data/1234abcd/saves")),
            ("xuid", old.join("data/1234abcd/saves").join(XUID)),
        ] {
            let root = fresh_root(d.path(), &format!("new-{}", shape.replace(' ', "-")))?;
            let res = import_saves(&root, TID, &picked, true)?;
            assert_eq!(res.copied_files, 2, "{shape}");
            assert_eq!(files(&root.join("data"))?, seeded(TID), "{shape}");
        }
        Ok(())
    }

    #[test]
    fn folder_import_keeps_a_loose_folder_that_sits_under_saves() -> Result<()> {
        let d = tempfile::tempdir()?;
        let profile = d.path().join("backup/saves/my-profile");
        fs::create_dir_all(&profile)?;
        fs::write(profile.join("slot1.sav"), b"loose")?;
        let root = fresh_root(d.path(), "new")?;
        import_saves(&root, TID, &profile, true)?;
        assert_eq!(
            files(&root.join("data"))?,
            BTreeMap::from([(
                format!("{TID}/saves/my-profile/slot1.sav"),
                b"loose".to_vec()
            )])
        );
        Ok(())
    }

    #[test]
    fn folder_import_takes_a_single_other_title_and_refuses_several() -> Result<()> {
        let d = tempfile::tempdir()?;
        let other = old_install(&d.path().join("other"), "AAAA1111")?;
        let root = fresh_root(d.path(), "new-other")?;
        import_saves(&root, TID, &other, true)?;
        assert_eq!(files(&root.join("data"))?, seeded(TID));

        let placeholder = old_install(&d.path().join("placeholder"), "00000000")?;
        for picked in [placeholder.clone(), placeholder.join("data/00000000")] {
            let root = fresh_root(d.path(), "new-placeholder")?;
            import_saves(&root, TID, &picked, true)?;
            assert_eq!(files(&root.join("data"))?, seeded(TID));
            fs::remove_dir_all(&root)?;
        }

        let several = old_install(&d.path().join("several"), "AAAA1111")?;
        seed(&several.join("data/BBBB2222/saves"))?;
        for picked in [several.clone(), several.join("data")] {
            let root = fresh_root(d.path(), "new-several")?;
            let refused = import_saves(&root, TID, &picked, true).unwrap_err();
            assert!(format!("{refused:#}").contains("more than one game"));
            assert!(!root.join("data").exists());
        }

        let mine = several.join("data").join(TID).join("saves").join(XUID);
        fs::create_dir_all(&mine)?;
        fs::write(mine.join("mine.sav"), b"mine")?;
        let root = fresh_root(d.path(), "new-matching")?;
        import_saves(&root, TID, &several, true)?;
        assert_eq!(
            files(&root.join("data"))?,
            BTreeMap::from([(format!("{TID}/saves/{XUID}/mine.sav"), b"mine".to_vec())])
        );
        Ok(())
    }

    #[test]
    fn folder_import_refuses_self_copy_overlap_and_folders_without_saves() -> Result<()> {
        let d = tempfile::tempdir()?;
        let root = fresh_root(d.path(), "lmb-v070")?;
        let saves = root.join("data").join(TID).join("saves");
        seed(&saves)?;
        for picked in [
            root.clone(),
            root.join("data"),
            root.join("data").join(TID),
            saves.clone(),
            saves.join(XUID),
            saves.join(XUID).join("default"),
            d.path().to_path_buf(),
        ] {
            assert!(
                import_saves(&root, TID, &picked, true).is_err(),
                "{}",
                picked.display()
            );
        }
        assert_eq!(files(&root.join("data"))?, seeded(TID));
        assert!(list_backups(&root, TID)?.is_empty());

        let empty_root = fresh_root(d.path(), "lmb-empty")?;
        assert!(import_saves(&empty_root, TID, &empty_root, true).is_err());
        let no_saves = d.path().join("larp-no-saves");
        fs::create_dir_all(no_saves.join("data"))?;
        fs::create_dir_all(no_saves.join("bin"))?;
        fs::write(no_saves.join("bin/larp.exe"), b"runner")?;
        let refused = import_saves(&empty_root, TID, &no_saves, true).unwrap_err();
        assert!(format!("{refused:#}").contains("No saves found"));
        assert!(!empty_root.join("data").exists());
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn folder_import_refuses_saves_linked_from_outside_the_selected_folder() -> Result<()> {
        let d = tempfile::tempdir()?;
        let elsewhere = d.path().join("elsewhere");
        seed(&elsewhere.join("data").join(TID).join("saves"))?;
        let picked = d.path().join("picked");
        fs::create_dir_all(&picked)?;
        std::os::unix::fs::symlink(elsewhere.join("data"), picked.join("data"))?;
        let root = fresh_root(d.path(), "new")?;
        let refused = import_saves(&root, TID, &picked, true).unwrap_err();
        assert!(format!("{refused:#}").contains("link outside"));
        assert!(!root.join("data").exists());

        fs::remove_file(picked.join("data"))?;
        seed(&picked.join("data").join(TID).join("saves"))?;
        import_saves(&root, TID, &picked, true)?;
        assert_eq!(files(&root.join("data"))?, seeded(TID));
        Ok(())
    }

    #[test]
    fn restore_brings_a_backup_back_without_reshaping_it() -> Result<()> {
        let d = tempfile::tempdir()?;
        let root = fresh_root(d.path(), "lmb-v070")?;
        let saves = root.join("data").join(TID).join("saves");
        seed(&saves)?;
        fs::create_dir_all(saves.join("saves"))?;
        fs::write(saves.join("saves/nested.sav"), b"nested")?;
        let before = files(&saves)?;
        assert_eq!(before.len(), 3);
        let backup = backup_saves(&root, TID)?.context("backup")?;
        fs::remove_dir_all(&saves)?;
        let res = restore_backup(&root, TID, &backup)?;
        assert_eq!(res.copied_files, 3);
        assert_eq!(files(&saves)?, before);
        Ok(())
    }

    #[test]
    fn ports_with_saves_under_roaming_are_found_and_their_main_folder_imports() -> Result<()> {
        let d = tempfile::tempdir()?;
        let root = fresh_root(d.path(), "install")?;
        let roaming = d.path().join("AppData/Roaming");
        for (folder, name) in ROAMING_PORTS {
            seed(&roaming.join(folder).join("data").join(TID).join("saves"))?;
            // The hint shown to the user names the folder that is searched.
            let place = SAVE_HINTS.iter().find(|(port, _)| *port == name).unwrap().1;
            assert_eq!(place, format!(r"%APPDATA%\{folder}\data\<title id>\saves"));
        }
        let found = discover_save_sources_with(&root, TID, &[], None, Some(&roaming))?;
        let mut names: Vec<_> = found.iter().map(|s| s.label.as_str()).collect();
        names.sort();
        assert_eq!(names, ["Tequila", "VODKA", "funk-larp"]);
        // Picking the port's main folder works, with its own old backups beside the saves.
        seed(&roaming.join("app.skuza.vodka/data").join(TID).join("saves-backup-v1-1/saves"))?;
        import_saves(&root, TID, &roaming.join("app.skuza.vodka"), true)?;
        assert_eq!(files(&root.join("data"))?, seeded(TID));
        Ok(())
    }

    #[test]
    fn appdata_larp_saves_from_an_earlier_boot_are_discovered() -> Result<()> {
        let d = tempfile::tempdir()?;
        let root = fresh_root(d.path(), "lmb-v070")?;
        let local = d.path().join("AppData/Local");
        seed(&local.join("larp/data").join(TID).join("saves"))?;
        seed(&local.join("unrelated/data").join(TID).join("saves"))?;

        assert!(discover_save_sources_in(&root, &root, TID, &[], None)?.is_empty());
        let found = discover_save_sources_in(&root, &root, TID, &[], Some(&local))?;
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].label, "AppData (larp)");
        assert_eq!(found[0].slot_count, 2);
        assert_eq!(
            found[0].path,
            local.join("larp/data").join(TID).join("saves")
        );

        import_saves(&root, TID, &found[0].path, true)?;
        assert_eq!(files(&root.join("data"))?, seeded(TID));
        Ok(())
    }

    fn zip_with(path: &Path, names: &[&str]) -> Result<()> {
        let mut zw = zip::ZipWriter::new(fs::File::create(path)?);
        for name in names {
            zw.start_file(*name, zip::write::SimpleFileOptions::default())?;
            zw.write_all(b"zip-save-data")?;
        }
        zw.finish()?;
        Ok(())
    }

    #[test]
    fn unset_title_id_is_inferred_from_the_source_layout() -> Result<()> {
        let d = tempfile::tempdir()?;
        let old = old_install(d.path(), "1234abcd")?;
        for picked in [
            old.clone(),
            old.join("data"),
            old.join("data/1234abcd"),
            old.join("data/1234abcd/saves"),
            old.join("data/1234abcd/saves").join(XUID),
        ] {
            assert_eq!(
                infer_title_id(&picked).as_deref(),
                Some(TID),
                "{}",
                picked.display()
            );
        }

        let loose = d.path().join("loose");
        seed(&loose)?;
        let placeholder = old_install(&d.path().join("placeholder"), "00000000")?;
        let several = old_install(&d.path().join("several"), "AAAA1111")?;
        seed(&several.join("data/BBBB2222/saves"))?;
        for picked in [
            loose.clone(),
            loose.join(XUID),
            placeholder.clone(),
            placeholder.join("data/00000000/saves"),
            several.clone(),
            several.join("data"),
            d.path().join("missing"),
        ] {
            assert_eq!(infer_title_id(&picked), None, "{}", picked.display());
        }

        let slot = format!("saves/{XUID}/slot0.sav");
        for (name, entries, expected) in [
            (
                "titled.zip",
                vec![format!("data/1234abcd/{slot}")],
                Some(TID),
            ),
            ("bare.zip", vec![slot.clone()], None),
            (
                "placeholder.zip",
                vec![format!("data/00000000/{slot}")],
                None,
            ),
            (
                "several.zip",
                vec![
                    format!("data/AAAA1111/{slot}"),
                    format!("data/BBBB2222/{slot}"),
                ],
                None,
            ),
            (
                "mixed.zip",
                vec![
                    format!("data/00000000/{slot}"),
                    format!("data/AAAA1111/{slot}"),
                ],
                None,
            ),
        ] {
            let path = d.path().join(name);
            let entries: Vec<&str> = entries.iter().map(String::as_str).collect();
            zip_with(&path, &entries)?;
            assert_eq!(infer_title_id(&path).as_deref(), expected, "{name}");
        }
        Ok(())
    }

    #[test]
    fn import_never_writes_under_the_unset_title_id() -> Result<()> {
        let d = tempfile::tempdir()?;
        let old = old_install(d.path(), "1234abcd")?;
        let loose = d.path().join("loose");
        seed(&loose)?;
        let bare_zip = d.path().join("bare.zip");
        zip_with(&bare_zip, &[&format!("saves/{XUID}/slot0.sav")])?;
        let root = fresh_root(d.path(), "lmb-v070")?;
        let unset = discover::UNSET_TITLE_ID;

        for source in [&old, &loose, &bare_zip] {
            let refused = import_saves(&root, unset, source, true).unwrap_err();
            assert_eq!(format!("{refused:#}"), PICK_GAME_FIRST);
        }
        for source in [&loose, &bare_zip] {
            let refused = import_title_id(unset, source).unwrap_err();
            assert_eq!(format!("{refused:#}"), PICK_GAME_FIRST);
        }
        assert!(restore_backup(&root, unset, &loose).is_err());
        assert!(!root.join("data").exists());

        assert_eq!(import_title_id("DEADBEEF", &loose)?, "DEADBEEF");
        assert_eq!(import_title_id("DEADBEEF", &old)?, "DEADBEEF");
        let inferred = import_title_id(unset, &old)?;
        assert_eq!(inferred, TID);
        import_saves(&root, &inferred, &old, true)?;
        assert_eq!(files(&root.join("data"))?, seeded(TID));
        Ok(())
    }

    #[test]
    fn backup_import_merge_and_lmb_toml_preservation() -> Result<()> {
        let d = tempfile::tempdir()?;
        let root = d.path().join("lmb-v070");
        let sibling = d.path().join("larp-v063");
        let tid = "1234ABCD";
        fs::create_dir_all(root.join(format!("data/{tid}/saves/0009000000000001")))?;
        fs::write(root.join("lmb.toml"), "[meta]\nprofile = \"ps5-pro\"\n")?;
        fs::write(
            root.join(format!("data/{tid}/saves/0009000000000001/existing.sav")),
            b"old-save",
        )?;
        fs::create_dir_all(sibling.join(format!("data/{tid}/saves/0009000000000001")))?;
        fs::write(
            sibling.join(format!("data/{tid}/saves/0009000000000001/existing.sav")),
            b"sibling-override",
        )?;
        fs::write(
            sibling.join(format!("data/{tid}/saves/0009000000000001/slot2.sav")),
            b"new-slot",
        )?;

        let found = discover_save_sources(&root, tid, &[])?;
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].slot_count, 2);

        // Merge preserves existing.sav, imports slot2.sav, and creates timestamped backup first
        let res = import_saves(&root, tid, &found[0].path, true)?;
        assert!(res.backup_dir.as_ref().is_some_and(|p| p.is_dir()));
        assert_eq!(res.copied_files, 1);
        assert_eq!(res.skipped_existing, 1);
        assert_eq!(
            fs::read(root.join(format!("data/{tid}/saves/0009000000000001/existing.sav")))?,
            b"old-save"
        );
        assert_eq!(
            fs::read(root.join(format!("data/{tid}/saves/0009000000000001/slot2.sav")))?,
            b"new-slot"
        );
        // lmb.toml strictly untouched
        assert_eq!(
            fs::read_to_string(root.join("lmb.toml"))?,
            "[meta]\nprofile = \"ps5-pro\"\n"
        );
        assert_eq!(list_backups(&root, tid)?.len(), 1);
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn junction_symlink_dedup_prevents_duplicates() -> Result<()> {
        let d = tempfile::tempdir()?;
        let root = d.path().join("lmb-v070");
        let real_sib = d.path().join("larp-real");
        let link_sib = d.path().join("larp-link");
        let tid = "AABBCCDD";
        fs::create_dir_all(&root)?;
        fs::create_dir_all(real_sib.join(format!("data/{tid}/saves/0009000000000001")))?;
        fs::write(
            real_sib.join(format!("data/{tid}/saves/0009000000000001/slot1.sav")),
            b"data",
        )?;
        std::os::unix::fs::symlink(&real_sib, &link_sib)?;

        let found = discover_save_sources(&root, tid, &[])?;
        assert_eq!(found.len(), 1, "Symlinked sibling must be deduplicated");
        Ok(())
    }

    #[test]
    fn zip_save_import_strips_prefix_and_ignores_lmb_toml() -> Result<()> {
        let d = tempfile::tempdir()?;
        let root = d.path().join("lmb-v070");
        let tid = "DEADBEEF";
        fs::create_dir_all(&root)?;
        fs::write(root.join("lmb.toml"), "[meta]\nprofile = \"custom\"\n")?;

        let zip_path = d.path().join("my-saves.zip");
        {
            let f = fs::File::create(&zip_path)?;
            let mut zw = zip::ZipWriter::new(f);
            let opts = zip::write::SimpleFileOptions::default();
            zw.start_file("saves/0009000000000001/slot0.sav", opts)?;
            zw.write_all(b"zip-save-data")?;
            zw.start_file("lmb.toml", opts)?;
            zw.write_all(b"evil-overwrite")?;
            zw.finish()?;
        }

        let res = import_saves(&root, tid, &zip_path, false)?;
        assert_eq!(res.copied_files, 1);
        assert_eq!(
            fs::read(root.join(format!("data/{tid}/saves/0009000000000001/slot0.sav")))?,
            b"zip-save-data"
        );
        assert_eq!(
            fs::read_to_string(root.join("lmb.toml"))?,
            "[meta]\nprofile = \"custom\"\n"
        );
        Ok(())
    }
    #[test]
    fn nested_wrapper_folder_and_zip_never_double_nest_or_pick_zero_title_id() -> Result<()> {
        let d = tempfile::tempdir()?;
        let root = d.path().join("install");
        // Stale bogus data/00000000 must never poison title_id or save import
        fs::create_dir_all(root.join("data/00000000/saves"))?;
        fs::create_dir_all(root.join("data/1234ABCD"))?;
        assert_eq!(discover::title_id(&root, None), "1234ABCD");

        // Extracted backup folder with an extra outer wrapper: wrapper/LMB-0.6.3/data/1234ABCD/saves/...
        let wrapper = d.path().join("backup-wrapper");
        seed(&wrapper.join("LMB-0.6.3/data/1234ABCD/saves"))?;
        assert_eq!(infer_title_id(&wrapper).as_deref(), Some("1234ABCD"));
        let res = import_saves(&root, "1234ABCD", &wrapper, false)?;
        assert_eq!(res.copied_files, 2);
        assert!(
            root.join("data/1234ABCD/saves/0009000000000001/slot1.sav")
                .is_file()
        );
        assert!(!root.join("data/1234ABCD/saves/LMB-0.6.3").exists());
        assert!(!root.join("data/1234ABCD/saves/data").exists());

        // Zip with outer wrapper prefix: my-backup/data/1234ABCD/saves/0009000000000001/slot2.sav
        let zip_path = d.path().join("wrapped-saves.zip");
        {
            let f = fs::File::create(&zip_path)?;
            let mut zw = zip::ZipWriter::new(f);
            let opts = zip::write::SimpleFileOptions::default();
            zw.start_file(
                "my-backup/data/1234ABCD/saves/0009000000000001/slot2.sav",
                opts,
            )?;
            zw.write_all(b"wrapped-zip-save")?;
            zw.finish()?;
        }
        assert_eq!(infer_title_id(&zip_path).as_deref(), Some("1234ABCD"));
        let zres = import_saves(&root, "1234ABCD", &zip_path, false)?;
        assert_eq!(zres.copied_files, 1);
        assert_eq!(
            fs::read(root.join("data/1234ABCD/saves/0009000000000001/slot2.sav"))?,
            b"wrapped-zip-save"
        );
        assert!(!root.join("data/1234ABCD/saves/my-backup").exists());
        Ok(())
    }
}
