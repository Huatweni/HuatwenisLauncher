//! The two songs that come with the download. They are shipped in `bin/music`, because updates
//! never touch `sfx`: that folder belongs to the player. A song is copied there only when the
//! player has no file with that name.
use std::fs;
use std::io;
use std::path::Path;

const SONGS: [&str; 2] = ["bootup.mp3", "loadingscreen.mp3"];

/// Puts missing songs into `sfx`. A failed copy leaves the built-in sound, never an error.
pub(super) fn supply(root: &Path) {
    for name in SONGS {
        let _ = supply_one(root, name);
    }
}

fn supply_one(root: &Path, name: &str) -> io::Result<()> {
    let from = root.join("bin").join("music").join(name);
    let dir = root.join("sfx");
    let to = dir.join(name);
    if fs::symlink_metadata(&to).is_ok() || !from.is_file() {
        return Ok(());
    }
    fs::create_dir_all(&dir)?;
    let mut staged = tempfile::NamedTempFile::new_in(&dir)?;
    io::copy(&mut fs::File::open(from)?, staged.as_file_mut())?;
    // Another file of that name may have appeared meanwhile: that one stays.
    staged.persist_noclobber(to)?;
    Ok(())
}

#[cfg(test)]
fn ship(root: &Path) {
    fs::create_dir_all(root.join("bin/music")).unwrap();
    for name in SONGS {
        fs::write(root.join("bin/music").join(name), format!("shipped {name}")).unwrap();
    }
}

#[test]
fn missing_songs_are_added() {
    let dir = tempfile::tempdir().unwrap();
    ship(dir.path());
    supply(dir.path());
    for name in SONGS {
        assert_eq!(fs::read_to_string(dir.path().join("sfx").join(name)).unwrap(), format!("shipped {name}"));
    }
    assert_eq!(fs::read_dir(dir.path().join("sfx")).unwrap().count(), 2, "no temporary files left");
}

#[test]
fn the_players_own_songs_are_never_replaced() {
    let dir = tempfile::tempdir().unwrap();
    ship(dir.path());
    let sfx = dir.path().join("sfx");
    fs::create_dir_all(&sfx).unwrap();
    // Even an empty file is the player's.
    fs::write(sfx.join("bootup.mp3"), b"").unwrap();
    supply(dir.path());
    assert_eq!(fs::read(sfx.join("bootup.mp3")).unwrap(), b"");
    assert_eq!(fs::read_to_string(sfx.join("loadingscreen.mp3")).unwrap(), "shipped loadingscreen.mp3");
    fs::write(sfx.join("loadingscreen.mp3"), b"mine").unwrap();
    supply(dir.path());
    assert_eq!(fs::read(sfx.join("loadingscreen.mp3")).unwrap(), b"mine");
}

#[test]
fn without_shipped_songs_nothing_happens() {
    let dir = tempfile::tempdir().unwrap();
    supply(dir.path());
    assert!(!dir.path().join("sfx").exists());
    // A folder that can't be made is no error either.
    ship(dir.path());
    fs::write(dir.path().join("sfx"), b"a file").unwrap();
    supply(dir.path());
    assert_eq!(fs::read(dir.path().join("sfx")).unwrap(), b"a file");
}
