//! Larp-More-Better 0.9.0 restore recovery, adapted to versioned save containers.
//! Publish the entire tree together. The original becomes the safety backup.
use super::*;

const JOURNAL: &str = ".huatweni-restore";

pub(crate) fn guard(root: &Path, id: &str) -> Result<fs::File> {
    let live = inside(root, &import_destination(id)?)?;
    let guard = lock(root, ".huatweni-saves.lock").context("Saves are in use")?;
    recover(&live)?;
    Ok(guard)
}

fn recover(live: &Path) -> Result<()> {
    let parent = live.parent().context("No title folder")?;
    let marker = parent.join(JOURNAL);
    if !marker.try_exists()? { return Ok(()); }
    let slug = String::from_utf8(read(&marker, 128)?)?;
    ensure!(!slug.is_empty() && slug.bytes().all(|b| b.is_ascii_digit() || b == b'-'), "Invalid restore marker");
    if !live.try_exists()? {
        let old = inside(parent, &Path::new("save-backups").join(slug))?;
        ensure!(old.is_dir(), "Previous saves missing. Check save-backups.");
        fs::rename(old, live).context("Cannot put back the previous saves")?;
    }
    fs::remove_file(marker)?;
    Ok(())
}

pub(super) fn stage(live: &Path) -> Result<tempfile::TempDir> {
    let parent = live.parent().context("No title folder")?;
    fs::create_dir_all(parent)?;
    let temp = tempfile::Builder::new().prefix(".restore-").tempdir_in(parent)?;
    // Preserve all unrelated files as well as previous versions. Never traverse junctions.
    fn copy(src: &Path, dst: &Path) -> Result<()> {
        for entry in fs::read_dir(src)? {
            let item = entry?;
            let path = item.path();
            no_link(&path)?;
            let target = dst.join(item.file_name());
            if item.file_type()?.is_dir() {
                fs::create_dir(&target)?;
                copy(&path, &target)?;
            } else {
                ensure!(item.file_type()?.is_file(), "Unexpected save entry");
                fs::copy(path, target)?;
            }
        }
        Ok(())
    }
    if live.try_exists()? { copy(live, temp.path())?; }
    Ok(temp)
}

pub(super) fn publish(live: &Path, staging: tempfile::TempDir) -> Result<Option<PathBuf>> {
    let parent = live.parent().context("No title folder")?;
    let marker = parent.join(JOURNAL);
    let mut backup = None;
    if live.try_exists()? {
        let backups = inside(parent, Path::new("save-backups"))?;
        fs::create_dir_all(&backups)?;
        let stamp = timestamp_slug();
        let mut slug = stamp.clone();
        let mut i = 0;
        while backups.join(&slug).try_exists()? {
            i += 1;
            slug = format!("{stamp}-{i}");
        }
        atomic(&marker, slug.as_bytes())?;
        let path = backups.join(&slug);
        fs::rename(live, &path)?;
        backup = Some(path);
    }
    if let Err(e) = fs::rename(staging.path(), live) {
        recover(live)?;
        return Err(e.into());
    }
    let _ = staging.keep();
    if backup.is_some() { fs::remove_file(marker)?; }
    Ok(backup)
}

#[test]
fn interrupted_restore_recovers_before_next_launch_and_keeps_completed_restore() -> Result<()> {
    let root = tempfile::tempdir()?;
    let title = root.path().join("data/1234ABCD");
    let live = title.join("saves");
    let old = title.join("save-backups/1234-1");
    fs::create_dir_all(&old)?;
    fs::write(old.join("slot"), b"original")?;
    fs::write(title.join(JOURNAL), "1234-1")?;
    let guard1 = guard(root.path(), "1234ABCD")?;
    assert_eq!(fs::read(live.join("slot"))?, b"original");
    assert!(guard(root.path(), "1234ABCD").is_err());
    drop(guard1);
    fs::rename(&live, &old)?;
    fs::create_dir(&live)?;
    fs::write(live.join("slot"), b"restored")?;
    fs::write(title.join(JOURNAL), "1234-1")?;
    drop(guard(root.path(), "1234ABCD")?);
    assert_eq!(fs::read(live.join("slot"))?, b"restored");
    assert_eq!(fs::read(old.join("slot"))?, b"original");
    Ok(())
}
