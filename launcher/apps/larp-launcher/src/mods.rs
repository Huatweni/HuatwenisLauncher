//! Curated offline catalog. Only a pinned release can supply install paths.
use crate::updater::HttpClient;
use anyhow::{Context, Result, ensure};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Cursor, Read, Write},
    path::{Path, PathBuf},
};

pub struct Item {
    pub name: &'static str,
    pub detail: &'static str,
    file: &'static str,
    url: &'static str,
    hash: &'static str,
}
pub const CATALOG: &[Item] = &[
    Item {
        name: "VISE",
        detail: "0.9.5   /   letilav0     Script loader, menu and Luau support",
        file: "xinput1_4.dll",
        url: "https://github.com/letilav0/VISE/releases/download/v0.9.5/VISE-Runner-Bundle-0.9.5-windows-x64.zip",
        hash: "d4295e512904354bd1932d01a71ea2cd91a9fd6718635e68794f2c75e584622e",
    },
    Item {
        name: "No Filter",
        detail: "1.2.0   /   keiranross     Remove the vignette and color tint",
        file: "scripts/nofilter.luau",
        url: "https://github.com/keiranross/nofilter/releases/download/v1.2.0/nofilter.luau",
        hash: "6e7ef3c4aba4f4e163f59cda0ee1a5ab49bef0a8e571a582aec1d8a4f8ce3494",
    },
    Item {
        name: "Sorry Officer",
        detail: "1.3.1   /   keiranross     Traffic stops for speeding and red lights",
        file: "scripts/sorryofficer.luau",
        url: "https://github.com/keiranross/SorryOfficer/releases/download/v1.3.1/sorryofficer.luau",
        hash: "5334f9b63d0ef4ef11836b89ca18b7af01ec395c2a5c3ca2df00a394530708a6",
    },
];
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    Available,
    Enabled,
    Disabled,
    External,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Install,
    Enable,
    Disable,
    Remove,
}
fn cache(root: &Path, item: &Item) -> PathBuf {
    root.join("mods/.managed").join(item.hash)
}
fn entry(root: &Path, item: &Item) -> PathBuf {
    root.join("bin").join(item.file)
}
fn off(path: &Path) -> PathBuf {
    path.with_file_name(format!(
        "{}.disabled",
        path.file_name().unwrap().to_string_lossy()
    ))
}
pub fn state(root: &Path, item: &Item) -> State {
    let path = entry(root, item);
    if cache(root, item).is_file() {
        if path.exists() {
            State::Enabled
        } else {
            State::Disabled
        }
    } else if path.exists() || off(&path).exists() {
        State::External
    } else {
        State::Available
    }
}

pub fn local(root: &Path) -> Vec<String> {
    let mut files = vec![];
    let managed_vise = cache(root, &CATALOG[0]).is_file();
    for folder in ["mods", "bin/mods", "bin/plugins", "bin/scripts"] {
        for e in fs::read_dir(root.join(folder))
            .into_iter()
            .flatten()
            .flatten()
        {
            let path = e.path();
            let name = e.file_name().to_string_lossy().to_lowercase();
            if managed_vise
                && folder == "bin/plugins"
                && matches!(
                    name.as_str(),
                    "vise-menu.asi"
                        | "vise-luau.asi"
                        | "vise-textures.asi"
                        | "vise-mnk.asi"
                        | "vise-vfs.asi"
                )
            {
                continue;
            }
            if path.is_file()
                && [".dll", ".asi", ".luau"].iter().any(|s| name.ends_with(s))
                && !CATALOG.iter().any(|i| entry(root, i) == path)
            {
                files.push(format!("{folder}/{}", e.file_name().to_string_lossy()));
            }
        }
    }
    files.sort();
    files
}

// Reject symlinks and NTFS junctions including parent directories.
fn check(root: &Path, path: &Path) -> Result<()> {
    let mut p = root.to_owned();
    for part in path.strip_prefix(root)?.components() {
        ensure!(matches!(part, std::path::Component::Normal(_)));
        p.push(part);
        match p.symlink_metadata() {
            Ok(m) => {
                #[cfg(windows)]
                {
                    use std::os::windows::fs::MetadataExt;
                    ensure!(m.file_attributes() & 0x400 == 0, "Linked mod path");
                }
                ensure!(!m.is_symlink(), "Linked mod path");
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => break,
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}

fn payload(item: &Item, bytes: Vec<u8>) -> Result<Vec<(PathBuf, Vec<u8>)>> {
    ensure!(
        format!("{:x}", Sha256::digest(&bytes)) == item.hash,
        "SHA-256 mismatch"
    );
    if !item.url.ends_with(".zip") {
        return Ok(vec![(item.file.into(), bytes)]);
    }
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes))?;
    let mut files = vec![];
    for i in 0..zip.len() {
        let mut f = zip.by_index(i)?;
        if f.is_dir() {
            continue;
        }
        let path = f.enclosed_name().context("Unsafe archive path")?;
        let rel = path.strip_prefix("VISE-Runner-Bundle-0.9.5-windows-x64")?;
        if !(matches!(
            rel.to_str(),
            Some(
                "xinput1_4.dll"
                    | "vise_core.dll"
                    | "ViceHook.dll"
                    | "vise.ini"
                    | "vise-bundle.json"
            )
        ) || rel.starts_with("profiles")
            || rel.starts_with("plugins") && !rel.starts_with("plugins/.disabled"))
        {
            continue;
        }
        let mut data = vec![];
        f.read_to_end(&mut data)?;
        files.push((rel.to_owned(), data));
    }
    ensure!(files.iter().any(|(p, _)| p == Path::new(item.file)));
    files.sort_by_key(|(p, _)| p == Path::new(item.file));
    Ok(files)
}

pub fn change(
    root: &Path,
    index: usize,
    op: Change,
    http: &dyn HttpClient,
    progress: impl Fn(u8),
) -> Result<()> {
    use Change::*;
    let item = CATALOG.get(index).context("Unknown mod")?;
    let cached = cache(root, item);
    check(root, &cached)?;
    let main = entry(root, item);
    check(root, &main)?;
    let disabled = off(&main);
    check(root, &disabled)?;
    if index != 0 && matches!(op, Install | Enable) {
        ensure!(
            state(root, &CATALOG[0]) == State::Enabled,
            "Install and enable VISE first"
        );
    }
    let install = op == Install;
    let dir = cached.parent().unwrap();
    fs::create_dir_all(dir)?;
    let quarantine = tempfile::Builder::new()
        .prefix("quarantine-")
        .tempdir_in(dir)?;
    let staged = quarantine.path().join("download");
    progress(10);
    let source = if install {
        ensure!(state(root, item) == State::Available, "Already installed");
        ensure!(item.url.starts_with("https://"));
        fs::write(&staged, http.get_bytes(item.url, 64 * 1024 * 1024)?)?;
        &staged
    } else {
        &cached
    };
    progress(55);
    let files = payload(item, fs::read(source)?)?;
    progress(75);
    if install {
        let mut pending = Vec::new();
        // Keep a user-edited VISE configuration left by an earlier removal.
        let original_ini = root.join("bin/vise.ini");
        for (rel, data) in files {
            let dest = root.join("bin").join(&rel);
            check(root, &dest)?;
            if dest == original_ini && dest.is_file() && fs::read(&dest)? != data {
                continue;
            }
            ensure!(!dest.try_exists()?, "Existing file: {}", rel.display());
            fs::create_dir_all(dest.parent().unwrap())?;
            let mut file = tempfile::NamedTempFile::new_in(quarantine.path())?;
            file.write_all(&data)?;
            pending.push((file, dest));
        }
        let mut installed = vec![];
        let result = (|| -> Result<()> {
            fs::hard_link(&staged, &cached)?;
            installed.push(cached);
            for (file, dest) in pending {
                file.persist_noclobber(&dest)?;
                installed.push(dest);
            }
            Ok(())
        })();
        if result.is_err() {
            for path in installed.iter().rev() {
                let _ = fs::remove_file(path);
            }
        }
        result?;
    } else if op == Remove {
        let mut remove = vec![];
        for (rel, data) in files.into_iter().rev() {
            let mut path = root.join("bin").join(rel);
            if path == main && !main.exists() {
                path = disabled.clone()
            }
            check(root, &path)?;
            if !path.try_exists()? {
                continue;
            }
            if fs::read(&path)? == data {
                remove.push(path)
            } else {
                ensure!(
                    path != main && path != disabled,
                    "Entry file changed. Remove it manually"
                );
            }
        }
        for path in remove {
            fs::remove_file(path)?;
        }
        fs::remove_file(cached)?;
    } else {
        let (src, dest) = if op == Enable {
            (&disabled, &main)
        } else {
            (&main, &disabled)
        };
        ensure!(
            fs::read(src)? == files.last().unwrap().1,
            "Entry file changed"
        );
        fs::hard_link(src, dest)?;
        if let Err(e) = fs::remove_file(src) {
            let _ = fs::remove_file(dest);
            return Err(e.into());
        }
    }
    progress(100);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Bad;
    impl HttpClient for Bad {
        fn get_bytes(&self, _: &str, _: usize) -> Result<Vec<u8>> {
            Ok(vec![1])
        }
    }
    #[test]
    fn wrong_digest_never_installs() -> Result<()> {
        let d = tempfile::tempdir()?;
        assert!(change(d.path(), 0, Change::Install, &Bad, |_| {}).is_err());
        assert!(!d.path().join("bin").exists());
        assert_eq!(fs::read_dir(d.path().join("mods/.managed"))?.count(), 0);
        Ok(())
    }
    #[test]
    #[ignore = "downloads pinned releases into an isolated temporary directory"]
    fn live_catalog() -> Result<()> {
        let d = tempfile::tempdir_in(std::env::current_dir()?)?;
        let root = d.path();
        for (i, item) in CATALOG.iter().enumerate() {
            for (op, expected) in [
                (Change::Install, State::Enabled),
                (Change::Disable, State::Disabled),
                (Change::Enable, State::Enabled),
            ] {
                change(root, i, op, &crate::updater::WinHttpClient, |_| {})?;
                assert_eq!(state(root, item), expected);
            }
        }
        assert!(local(root).is_empty());
        let ini = root.join("bin/vise.ini");
        fs::write(&ini, b"custom")?;
        for i in (0..CATALOG.len()).rev() {
            change(root, i, Change::Remove, &Bad, |_| {})?;
            assert_eq!(state(root, &CATALOG[i]), State::Available);
        }
        assert_eq!(fs::read(ini)?, b"custom");
        Ok(())
    }
}
