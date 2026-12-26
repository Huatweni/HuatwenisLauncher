//! Optional renderer, pinned to this launcher release. No game data is downloaded.
use crate::{atomic, inside, launch, lock, pinned};
use anyhow::{Context, Result, ensure};
use std::{fs, path::Path};

const EXE: &str = "bin/huatweni-native.exe";
const PART: &str = "bin/huatweni-native.exe.part";
const RECEIPT: &str = "bin/huatweni-native.json";

#[derive(serde::Deserialize,serde::Serialize,PartialEq,Debug)]
pub struct Manifest {
    pub version: String,
    sha256: String,
    pub size: usize,
    file: String,
}

pub fn manifest() -> Option<Manifest> {
    let m: Manifest = serde_json::from_str(option_env!("HUATWENI_NATIVE_MANIFEST")?).ok()?;
    (m.version == env!("CARGO_PKG_VERSION") && m.file == "huatweni-native.exe"
        && (1..=1024*1024*1024).contains(&m.size)
        && m.sha256.len() == 64 && m.sha256.bytes().all(|v| v.is_ascii_hexdigit())).then_some(m)
}

pub fn installed(root: &Path) -> bool { root.join(EXE).is_file() }

pub fn current(root: &Path, m: &Manifest) -> bool {
    root.join(EXE).metadata().is_ok_and(|f| f.len() == m.size as u64)
        && crate::read(&root.join(RECEIPT), 4096).ok().and_then(|b| serde_json::from_slice::<Manifest>(&b).ok()).as_ref() == Some(m)
}

pub fn verify(root: &Path) -> Result<Option<fs::File>> {
    let Some(m) = manifest() else {
        ensure!(option_env!("HUATWENI_NATIVE_MANIFEST").is_none(), "Native manifest mismatch. Update needed.");
        return Ok(None); // local source builds support a manually built helper
    };
    ensure!(current(root, &m), "Native renderer update needed. Open Settings > Expert.");
    Ok(Some(pinned(&inside(root, Path::new(EXE))?, &m.sha256.to_ascii_lowercase())
        .context("Native renderer changed. Reinstall in Settings > Expert.")?))
}

pub fn space(root: &Path) -> u64 {
    if root.join("data/native/render.pack").is_file() { 5 } else { 11 }
}

pub fn install(root: &Path) -> Result<()> {
    let m = manifest().context("No native download for this build")?;
    download(root, &m, &super::WinHttpClient)
}

fn download(root: &Path, m: &Manifest, http: &dyn super::HttpClient) -> Result<()> {
    let _lock = lock(root, ".launcher-start.lock")?;
    stop_background(root)?;
    launch::ensure_idle(root)?;
    let dest = inside(root, Path::new(EXE))?;
    let stage = inside(root, Path::new(PART))?;
    let receipt = inside(root, Path::new(RECEIPT))?;
    let hash = m.sha256.to_ascii_lowercase();
    // Larp-More-Better 0.9.0: recover interrupted publication and report both disk figures.
    if dest.metadata().is_ok_and(|f| f.len() == m.size as u64) && pinned(&dest, &hash).is_ok() {
        return atomic(&receipt, &serde_json::to_vec(m)?);
    }
    let needed = (space(root)<<30) + m.size as u64;
    let free = fs2::available_space(root)?;
    ensure!(free >= needed, "Native needs {} MiB free, only {} MiB available.", needed.div_ceil(1<<20), free >> 20);
    if pinned(&stage, &hash).is_err() {
        let url = format!("https://github.com/Huatweni/HuatwenisLauncher/releases/download/v{}/{}", m.version, m.file);
        let bytes = super::fetch_pinned(root, &url, &hash, m.size, http)?;
        ensure!(bytes.len() == m.size, "Incomplete native download. Try again.");
        atomic(&stage, &bytes)?;
    }
    ensure!(stage.metadata()?.len() == m.size as u64, "Wrong native component size");
    drop(pinned(&stage, &hash).context("Native download failed verification. Left in quarantine.")?);
    stop_background(root)?;
    launch::ensure_idle(root)?;
    fs::rename(stage, dest)?;
    atomic(&receipt, &serde_json::to_vec(m)?)
}

pub fn remove(root: &Path, converted: bool) -> Result<()> {
    let _lock = lock(root, ".launcher-start.lock")?;
    stop_background(root)?;
    launch::ensure_idle(root)?;
    // Only the generated outputs, never settings, mods or save directories.
    let files: &[&str] = if converted {
        &["data/native/render.pack","data/native/render.pipelines","data/native/tequila-native.exe","data/native/tequila_native.dll"]
    } else { &[EXE, PART, RECEIPT] };
    for name in files {
        let path = inside(root, Path::new(name))?;
        if path.try_exists()? { fs::remove_file(path)?; }
    }
    Ok(())
}

#[cfg(windows)]
pub fn stop_background(root: &Path) -> Result<()> {
    use std::{os::windows::fs::OpenOptionsExt, time::{Duration, Instant}};
    let path = inside(root, Path::new("data/native/preparing.lock"))?;
    let free = || fs::OpenOptions::new().read(true).share_mode(0).open(&path).is_ok();
    if !path.try_exists()? || free() { return Ok(()); }
    let stop = inside(root, Path::new("data/native/preparing.stop"))?;
    atomic(&stop, b"")?;
    let start = Instant::now();
    while path.try_exists()? && !free() {
        ensure!(start.elapsed() < Duration::from_secs(15), "Background shader preparation is still stopping. Please retry.");
        std::thread::sleep(Duration::from_millis(100));
    }
    let _ = fs::remove_file(stop);
    Ok(())
}

#[cfg(not(windows))]
pub fn stop_background(_: &Path) -> Result<()> { Ok(()) }

#[test]
fn quarantines_bad_download_and_retries_without_touching_saves() -> Result<()> {
    struct Mock(&'static [u8]);
    impl super::HttpClient for Mock {
        fn get_bytes(&self, url: &str, _: usize) -> Result<Vec<u8>> {
            assert!(url.starts_with("https://github.com/Huatweni/"));
            Ok(self.0.to_vec())
        }
    }
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    fs::create_dir(root.join("bin"))?;
    fs::create_dir_all(root.join("data/native"))?;
    fs::write(root.join(EXE), b"old")?;
    fs::write(root.join("data/native/render.pack"), b"pack")?;
    fs::write(root.join("data/native/save"), b"keep")?;
    let m = Manifest { version:"1".into(), file:"huatweni-native.exe".into(), size:3,
        sha256:"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".into() };
    assert!(download(root,&m,&Mock(b"bad")).is_err());
    assert_eq!(fs::read(root.join(EXE))?,b"old");
    download(root,&m,&Mock(b"abc"))?;
    assert!(current(root,&m));
    remove(root,false)?;
    assert!(root.join("data/native/render.pack").exists());
    remove(root,true)?;
    assert!(root.join("data/native/save").exists());
    Ok(())
}
