//! Where the player's saves live: `%APPDATA%\HuatwenisLauncher\data\<title id>`, outside the
//! launcher's folder, so deleting or replacing that folder loses nothing. Saves from the
//! launcher's folder are copied there once and checked; the old ones are never touched.
//!
//! A copy with [`PORTABLE`] beside the launcher keeps its saves in its own `data` folder, and
//! [`OVERRIDE`] names any other folder (test copies).

use super::*;

/// The folder under `%APPDATA%`.
pub const FOLDER: &str = "HuatwenisLauncher";
/// A file with this name beside the launcher keeps the saves in the launcher's own folder.
pub const PORTABLE: &str = "portable.txt";
/// Names the folder that holds `data`, in place of the one under `%APPDATA%`.
pub const OVERRIDE: &str = "HUATWENI_SAVES_DIR";
/// The engine's variable for the `data` folder with the saves and achievements.
pub const ENGINE: &str = "LARP_SAVES_DIR";
const RECEIPTS: &str = "data/copied-from.json";
const ACHIEVEMENTS: [&str; 3] = ["achievements.json", "achievements.txt", "achievement-sound.wav"];

static ROAMING: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();

/// Turns the folder outside the launcher's on for this process. Only the program itself calls
/// this, first thing: tests never do, so they stay inside their own folders.
pub fn enable() {
    let _ = ROAMING.set(chosen(|k| std::env::var_os(k)));
}

fn chosen(env: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let whole = |k: &str| env(k).map(PathBuf::from).filter(|p| p.is_absolute());
    whole(OVERRIDE).or_else(|| whole("APPDATA").map(|p| p.join(FOLDER)))
}

/// The folder whose `data` holds the saves: `root` itself for a portable copy.
pub fn home(root: &Path) -> PathBuf {
    let named = std::env::var_os(OVERRIDE).is_some_and(|v| !v.is_empty());
    match ROAMING.get().cloned().flatten() {
        Some(dir) if named || !root.join(PORTABLE).is_file() => dir,
        _ => root.to_path_buf(),
    }
}

/// [`home`], made if it is not there yet.
pub fn ready(root: &Path) -> Result<PathBuf> {
    let home = home(root);
    fs::create_dir_all(&home).with_context(|| format!("Cannot use the save folder {}", home.display()))?;
    Ok(home)
}

/// What [`settle`] did with one title's saves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Settled {
    /// The first copy out of the launcher's folder.
    Copied(usize),
    /// Both places had saves and the launcher folder's were newer: they are the ones in use
    /// now, and the others are a backup.
    TookNewer,
    /// Both places had saves and the ones in use were newer: the launcher folder's are a backup.
    KeptNewer,
}

impl Settled {
    pub fn note(self) -> String {
        match self {
            Self::Copied(n) => format!("Your saves are now kept in your Roaming folder too · {n} files copied and checked"),
            Self::TookNewer => "Newer saves found in the launcher's folder: they are in use now, the others are under Backups".into(),
            Self::KeptNewer => "Older saves found in the launcher's folder: your newer ones stay, the others are under Backups".into(),
        }
    }
}

/// Every file under `dir` as (path inside it, size, time written).
fn listing(dir: &Path) -> Result<Vec<(String, u64, u64)>> {
    fn walk(dir: &Path, prefix: &str, out: &mut Vec<(String, u64, u64)>) -> Result<()> {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let ft = entry.file_type()?;
            let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
            if ft.is_dir() {
                walk(&entry.path(), &format!("{name}/"), out)?;
            } else if ft.is_file() {
                let md = entry.metadata()?;
                let at = md.modified()?.duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
                out.push((name, md.len(), at));
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    if dir.is_dir() {
        walk(dir, "", &mut out)?;
    }
    out.sort();
    Ok(out)
}

/// Changes whenever a save is written, added or removed.
fn stamp(files: &[(String, u64, u64)]) -> String {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    for (name, size, at) in files {
        hash.update(format!("{name}|{size}|{at}\n"));
    }
    format!("{:x}", hash.finalize())
}

/// The files' contents, whatever their times.
fn contents(dir: &Path) -> Result<Vec<(String, String)>> {
    listing(dir)?.into_iter().map(|(name, ..)| Ok((name.clone(), discover::sha(&dir.join(name))?))).collect()
}

/// Copies `from` to the new folder `to`, whole or not at all: the copy is compared by hash
/// before it gets its name.
fn copy_checked(from: &Path, to: &Path) -> Result<usize> {
    let parent = to.parent().context("Save folder has no parent")?;
    fs::create_dir_all(parent)?;
    let staged = parent.join(format!("copying-{}", nonce()));
    let result = (|| {
        let (mut copied, mut skipped, mut bytes) = (0, 0, 0);
        copy_tree_no_links(from, &staged, PLAIN, &mut copied, &mut skipped, &mut bytes)?;
        ensure!(contents(from)? == contents(&staged)?, "The copied saves differ from the originals");
        fs::rename(&staged, to)?;
        Ok(copied)
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(&staged);
    }
    result
}

fn free_name(dir: &Path, name: &str) -> PathBuf {
    let mut to = dir.join(name);
    let mut n = 1;
    while to.exists() {
        to = dir.join(format!("{name}-{n}"));
        n += 1;
    }
    to
}

/// Brings the saves in the launcher's folder over to [`home`]. Cheap once that is done: it
/// reads sizes and times only, unless something was saved there since (an older version run
/// from the same folder). Nothing in the launcher's folder is changed, and no save is lost:
/// where both places have one, the newer is used and the other becomes a backup.
pub fn settle(root: &Path) -> Result<Vec<Settled>> {
    settle_into(root, &home(root))
}

fn settle_into(root: &Path, home: &Path) -> Result<Vec<Settled>> {
    let mut done = Vec::new();
    let same = |a: &Path, b: &Path| matches!((canonical_identity(a), canonical_identity(b)), (Ok(a), Ok(b)) if a == b);
    if root == home || same(&root.join("data"), &home.join("data")) {
        return Ok(done);
    }
    let Ok(entries) = fs::read_dir(root.join("data")) else {
        return Ok(done);
    };
    let receipts_file = home.join(RECEIPTS);
    let mut receipts: Map<String> =
        fs::read(&receipts_file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let before = receipts.clone();
    for entry in entries.flatten() {
        let Some(id) = entry.file_name().to_str().map(str::to_ascii_uppercase) else { continue };
        if !discover::valid_title_id(&id) || id == discover::UNSET_TITLE_ID || !entry.path().is_dir() {
            continue;
        }
        let ours = home.join("data").join(&id);
        let old = entry.path().join("saves");
        let files = listing(&old)?;
        let key = format!("{}|{id}", root.to_string_lossy().to_lowercase());
        let now = stamp(&files);
        if files.is_empty() || receipts.get(&key) == Some(&now) {
            continue;
        }
        let backups = ours.join("save-backups");
        let saves = ours.join("saves");
        let theirs = listing(&saves)?;
        let newest = |files: &[(String, u64, u64)]| files.iter().map(|f| f.2).max().unwrap_or(0);
        if theirs.is_empty() {
            if saves.is_dir() {
                // Empty folders only.
                fs::rename(&saves, free_name(&ours, "saves-empty"))?;
            }
            done.push(Settled::Copied(copy_checked(&old, &saves)?));
            for backup in child_dirs(&entry.path().join("save-backups")) {
                if let Some(name) = backup.file_name()
                    && !backups.join(name).exists()
                {
                    copy_checked(&backup, &backups.join(name))?;
                }
            }
        } else if contents(&old)? != contents(&saves)? {
            if newest(&files) > newest(&theirs) {
                launch::ensure_idle(root)?;
                import_dir(home, &id, &old, &saves, false)?;
                done.push(Settled::TookNewer);
            } else {
                copy_checked(&old, &free_name(&backups, &format!("{}-launcher-folder", timestamp_slug())))?;
                done.push(Settled::KeptNewer);
            }
        }
        for name in ACHIEVEMENTS {
            let (from, to) = (entry.path().join(name), ours.join(name));
            if from.is_file() && !to.exists() {
                fs::copy(&from, &to)?;
            }
        }
        receipts.insert(key, now);
    }
    if receipts != before {
        atomic(&receipts_file, &serde_json::to_vec_pretty(&receipts)?)?;
    }
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "1234ABCD";

    fn save(base: &Path, container: &str, version: u32, body: &str, at: u64) -> Result<()> {
        let dir = base.join(format!("data/{ID}/saves/0009000000000001/scid/{container}/v{version}"));
        fs::create_dir_all(&dir)?;
        for (name, text) in [("manifest", "m"), ("0", body)] {
            let path = dir.join(name);
            fs::write(&path, text)?;
            let time = std::time::UNIX_EPOCH + std::time::Duration::from_secs(at);
            fs::OpenOptions::new().write(true).open(&path)?.set_modified(time)?;
        }
        Ok(())
    }
    fn saves(base: &Path) -> Result<Vec<(String, String)>> {
        contents(&base.join(format!("data/{ID}/saves")))
    }
    fn dirs() -> Result<(tempfile::TempDir, PathBuf, PathBuf)> {
        let d = tempfile::tempdir()?;
        let (root, home) = (d.path().join("port"), d.path().join("roaming").join(FOLDER));
        fs::create_dir_all(&root)?;
        Ok((d, root, home))
    }

    #[test]
    fn first_start_copies_once_and_leaves_the_old_saves() -> Result<()> {
        let (_d, root, home) = dirs()?;
        assert!(settle_into(&root, &home)?.is_empty());
        assert!(!home.exists(), "nothing to copy makes no folder");
        save(&root, "A~1", 4, "one", 100)?;
        save(&root, "B~2", 9, "two", 200)?;
        fs::write(root.join(format!("data/{ID}/achievements.json")), "{}")?;
        fs::create_dir_all(root.join(format!("data/{ID}/save-backups/20260101-000000")))?;
        fs::write(root.join(format!("data/{ID}/save-backups/20260101-000000/x")), "b")?;
        let old = saves(&root)?;
        assert_eq!(settle_into(&root, &home)?, [Settled::Copied(4)]);
        assert_eq!(saves(&root)?, old);
        assert_eq!(saves(&home)?, old);
        assert!(home.join(format!("data/{ID}/achievements.json")).is_file());
        assert!(home.join(format!("data/{ID}/save-backups/20260101-000000/x")).is_file());
        // Played on in the new place: the old folder never wins again.
        save(&home, "A~1", 5, "later", 300)?;
        let played = saves(&home)?;
        assert!(settle_into(&root, &home)?.is_empty());
        assert_eq!(saves(&home)?, played);
        assert_eq!(list_backups(&home, ID)?.len(), 1);
        Ok(())
    }

    #[test]
    fn a_second_folder_with_older_saves_becomes_a_backup() -> Result<()> {
        let (d, root, home) = dirs()?;
        save(&root, "A~1", 5, "newer", 500)?;
        settle_into(&root, &home)?;
        let other = d.path().join("other");
        save(&other, "A~1", 90, "older", 400)?;
        let used = saves(&home)?;
        assert_eq!(settle_into(&other, &home)?, [Settled::KeptNewer]);
        assert_eq!(saves(&home)?, used, "the newer save is untouched");
        let backups = list_backups(&home, ID)?;
        assert_eq!(backups.len(), 1);
        assert_eq!(contents(&backups[0])?, saves(&other)?);
        assert!(settle_into(&other, &home)?.is_empty(), "said once");
        Ok(())
    }

    #[test]
    fn newer_saves_in_the_launcher_folder_are_taken_and_the_others_backed_up() -> Result<()> {
        let (_d, root, home) = dirs()?;
        save(&root, "A~1", 5, "first", 500)?;
        settle_into(&root, &home)?;
        save(&home, "A~1", 6, "roaming", 600)?;
        let roaming = saves(&home)?;
        // An older version of the port, run from the same folder, saved after that.
        save(&root, "A~1", 6, "older port", 700)?;
        assert_eq!(settle_into(&root, &home)?, [Settled::TookNewer]);
        let top = newest_version(&home.join(format!("data/{ID}/saves/0009000000000001/scid/A~1"))).unwrap();
        assert_eq!((top.0, fs::read(top.1.join("0"))?), (7, b"older port".to_vec()), "above every version there");
        let backups = list_backups(&home, ID)?;
        assert_eq!(backups.len(), 1);
        assert_eq!(contents(&backups[0])?, roaming);
        Ok(())
    }

    #[test]
    fn same_saves_in_both_places_say_nothing() -> Result<()> {
        let (d, root, home) = dirs()?;
        save(&root, "A~1", 5, "same", 500)?;
        settle_into(&root, &home)?;
        let copy = d.path().join("copy");
        save(&copy, "A~1", 5, "same", 900)?;
        assert!(settle_into(&copy, &home)?.is_empty());
        assert!(list_backups(&home, ID)?.is_empty());
        Ok(())
    }

    #[test]
    fn the_folder_is_named_by_the_override_then_roaming() {
        let at = |vars: &[(&str, &str)]| chosen(|k| vars.iter().find(|(n, _)| *n == k).map(|(_, v)| (*v).into()));
        let (roaming, own) = if cfg!(windows) { (r"C:\R", r"D:\own") } else { ("/r", "/own") };
        assert_eq!(at(&[("APPDATA", roaming)]), Some(Path::new(roaming).join(FOLDER)));
        assert_eq!(at(&[("APPDATA", roaming), (OVERRIDE, own)]), Some(own.into()));
        assert_eq!(at(&[("APPDATA", roaming), (OVERRIDE, "")]), Some(Path::new(roaming).join(FOLDER)));
        assert_eq!(at(&[]), None);
        // Tests never turn the real folder on.
        assert_eq!(home(Path::new("somewhere")), Path::new("somewhere"));
    }
}
