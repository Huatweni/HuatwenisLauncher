//! Frame generation component (see `fg-component.json`).

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

use crate::payload::{sha256_bytes, sha256_file};
use crate::shell::Gpu;

pub const MANIFEST: &str = include_str!("../fg-component.json");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FgPath {
    /// RTX 20/30: download MFG Unlocker.
    Download,
    /// RTX 40/50: engine built-in unlocker.
    Builtin,
    /// Everything else: bundled FSR frame generation.
    Fsr,
}

#[derive(Clone, Debug)]
pub struct Plan {
    pub gpu: Option<Gpu>,
    pub path: FgPath,
    pub summary: String,
    pub default_on: bool,
}

#[derive(Clone, Debug)]
pub struct Download {
    pub label: String,
    pub release_page: String,
    pub archive_url: String,
    pub archive_sha256: String,
    pub file: String,
    pub file_sha256: String,
    pub install_to: String,
    pub copy_also: Vec<String>,
    pub max_bytes: u64,
    pub legacy: String,
}

fn manifest() -> Value {
    serde_json::from_str(MANIFEST).expect("fg-component.json is valid JSON")
}

pub fn download_info() -> Download {
    let m = manifest();
    let d = &m["download"];
    let s = |k: &str| d[k].as_str().unwrap_or("").to_owned();
    Download {
        label: s("label"),
        release_page: s("release_page"),
        archive_url: s("archive_url"),
        archive_sha256: s("archive_sha256").to_ascii_uppercase(),
        file: s("file"),
        file_sha256: s("file_sha256").to_ascii_uppercase(),
        install_to: s("install_to"),
        copy_also: d["copy_also"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect()).unwrap_or_default(),
        max_bytes: d["max_bytes"].as_u64().unwrap_or(100 << 20),
        legacy: m["legacy"]["path"].as_str().unwrap_or("bin/winmm.dll").to_owned(),
    }
}

/// "NVIDIA GeForce RTX 3080" -> Some(30); "TITAN RTX" -> Some(20).
pub fn rtx_series(name: &str) -> Option<u32> {
    let up = name.to_ascii_uppercase();
    if up.contains("TITAN RTX") {
        return Some(20);
    }
    let i = up.find("RTX")?;
    let digits: String = up[i + 3..].trim_start().chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.len() != 4 {
        return None; // RTX A4000 / RTX 6000 Ada etc.: no reliable series
    }
    let n: u32 = digits.parse().ok()?;
    Some(n / 1000 * 10)
}

fn parse_vendor(v: &Value) -> Option<u32> {
    let s = v.as_str()?;
    u32::from_str_radix(s.trim_start_matches("0x").trim_start_matches("0X"), 16).ok()
}

pub fn plan_for(gpus: &[Gpu]) -> Plan {
    let m = manifest();
    let rules = m["rules"].as_array().cloned().unwrap_or_default();
    // Prefer an NVIDIA RTX card when there are several adapters.
    let gpu = gpus
        .iter()
        .find(|g| g.vendor == 0x10DE && rtx_series(&g.name).is_some())
        .or_else(|| gpus.first())
        .cloned();
    for r in &rules {
        let mt = &r["match"];
        let ok = match &gpu {
            Some(g) => {
                let vendor_ok = parse_vendor(&mt["vendor_id"]).is_none_or(|v| v == g.vendor);
                let series_ok = match mt["rtx_series"].as_array() {
                    None => true,
                    Some(list) => rtx_series(&g.name).is_some_and(|s| list.iter().any(|x| x.as_u64() == Some(s as u64))),
                };
                vendor_ok && series_ok
            }
            None => mt.as_object().is_none_or(|o| o.is_empty()),
        };
        if ok {
            let path = match r["path"].as_str() {
                Some("mfg-unlocker-download") => FgPath::Download,
                Some("builtin") => FgPath::Builtin,
                _ => FgPath::Fsr,
            };
            return Plan {
                gpu,
                path,
                summary: r["summary"].as_str().unwrap_or("").to_owned(),
                default_on: r["default_on"].as_bool().unwrap_or(false),
            };
        }
    }
    Plan { gpu, path: FgPath::Fsr, summary: String::new(), default_on: false }
}

pub enum Outcome {
    Downloaded,
    Failed(String),
}

fn backup(root: &Path, backup_dir: &Path, rel: &str) {
    let src = root.join(rel);
    let dst = backup_dir.join(rel);
    if let Some(p) = dst.parent() {
        let _ = fs::create_dir_all(p);
    }
    let _ = fs::copy(&src, &dst);
}

/// Moves a matching legacy `bin\winmm.dll` into `bin\mfg` (always; the engine
/// should only ever find one copy). Returns true when the mfg copy is in place.
pub fn adopt_legacy(root: &Path, backup_dir: &Path, d: &Download) -> bool {
    let target = root.join(&d.install_to);
    let legacy = root.join(&d.legacy);
    if !legacy.is_file() || sha256_file(&legacy).ok().as_deref() != Some(d.file_sha256.as_str()) {
        return false;
    }
    backup(root, backup_dir, &d.legacy);
    if let Some(p) = target.parent() {
        let _ = fs::create_dir_all(p);
    }
    if target.is_file() && sha256_file(&target).ok().as_deref() == Some(d.file_sha256.as_str()) {
        return fs::remove_file(&legacy).is_ok();
    }
    fs::rename(&legacy, &target).is_ok()
}

pub fn installed(root: &Path, d: &Download) -> bool {
    let t = root.join(&d.install_to);
    t.is_file() && sha256_file(&t).ok().as_deref() == Some(d.file_sha256.as_str())
}

fn curl() -> PathBuf {
    let sys = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("C:\\Windows"));
    sys.join("System32").join("curl.exe")
}

/// Downloads the archive from the author, checks both hashes, installs the DLL.
pub fn download(root: &Path, d: &Download) -> Outcome {
    let tmp = std::env::temp_dir().join(format!("huatweni-setup-mfg-{}.zip", std::process::id()));
    let _ = fs::remove_file(&tmp);
    let out = Command::new(curl())
        .args(["--location", "--fail", "--silent", "--show-error", "--proto", "=https", "--max-time", "600"])
        .arg("--max-filesize")
        .arg(d.max_bytes.to_string())
        .arg("--output")
        .arg(&tmp)
        .arg(&d.archive_url)
        .output();
    let res = (|| -> Result<(), String> {
        let out = out.map_err(|e| format!("could not start the Windows download tool (curl.exe): {e}"))?;
        if !out.status.success() {
            return Err(format!("download failed: {}", String::from_utf8_lossy(&out.stderr).trim()));
        }
        let bytes = fs::read(&tmp).map_err(|e| format!("could not read the download: {e}"))?;
        if sha256_bytes(&bytes) != d.archive_sha256 {
            return Err("the downloaded archive does not match the expected checksum, so it was not used".into());
        }
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| format!("archive unreadable: {e}"))?;
        let mut dll = None;
        let mut extras = Vec::new();
        for i in 0..zip.len() {
            let mut e = zip.by_index(i).map_err(|e| e.to_string())?;
            if e.is_dir() {
                continue;
            }
            let base = e.name().rsplit(['/', '\\']).next().unwrap_or("").to_owned();
            if base.eq_ignore_ascii_case(&d.file) && dll.is_none() {
                let mut v = Vec::new();
                e.read_to_end(&mut v).map_err(|e| e.to_string())?;
                dll = Some(v);
            } else if d.copy_also.iter().any(|c| c.eq_ignore_ascii_case(&base)) && e.size() < (4 << 20) {
                let mut v = Vec::new();
                if e.read_to_end(&mut v).is_ok() {
                    extras.push((base, v));
                }
            }
        }
        let dll = dll.ok_or_else(|| format!("{} was not found in the archive", d.file))?;
        if sha256_bytes(&dll) != d.file_sha256 {
            return Err(format!("{} does not match the expected checksum, so it was not used", d.file));
        }
        let target = root.join(&d.install_to);
        let dir = target.parent().unwrap_or(root);
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let part = target.with_extension("dll.setup-new");
        fs::write(&part, &dll).map_err(|e| e.to_string())?;
        fs::rename(&part, &target).map_err(|e| e.to_string())?;
        for (name, data) in extras {
            let _ = fs::write(dir.join(format!("MFGUnlocker-{name}")), data);
        }
        Ok(())
    })();
    let _ = fs::remove_file(&tmp);
    match res {
        Ok(()) => Outcome::Downloaded,
        Err(e) => Outcome::Failed(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn g(name: &str, vendor: u32) -> Gpu {
        Gpu { name: name.into(), vendor, vram_mb: 8000 }
    }

    #[test]
    fn series() {
        assert_eq!(rtx_series("NVIDIA GeForce RTX 3080"), Some(30));
        assert_eq!(rtx_series("NVIDIA GeForce RTX 3060 Ti"), Some(30));
        assert_eq!(rtx_series("NVIDIA GeForce RTX 2060 SUPER"), Some(20));
        assert_eq!(rtx_series("NVIDIA GeForce RTX 4090 Laptop GPU"), Some(40));
        assert_eq!(rtx_series("NVIDIA GeForce RTX 5070"), Some(50));
        assert_eq!(rtx_series("NVIDIA TITAN RTX"), Some(20));
        assert_eq!(rtx_series("NVIDIA RTX A4000"), None);
        assert_eq!(rtx_series("NVIDIA GeForce GTX 1080"), None);
    }

    #[test]
    fn plans() {
        assert_eq!(plan_for(&[g("NVIDIA GeForce RTX 3080", 0x10DE)]).path, FgPath::Download);
        assert_eq!(plan_for(&[g("NVIDIA GeForce RTX 2070", 0x10DE)]).path, FgPath::Download);
        assert_eq!(plan_for(&[g("NVIDIA GeForce RTX 4070", 0x10DE)]).path, FgPath::Builtin);
        assert_eq!(plan_for(&[g("NVIDIA GeForce RTX 5080", 0x10DE)]).path, FgPath::Builtin);
        assert_eq!(plan_for(&[g("AMD Radeon RX 7800 XT", 0x1002)]).path, FgPath::Fsr);
        assert_eq!(plan_for(&[g("NVIDIA GeForce GTX 1660", 0x10DE)]).path, FgPath::Fsr);
        assert_eq!(plan_for(&[]).path, FgPath::Fsr);
        // iGPU + RTX: the RTX card wins.
        assert_eq!(
            plan_for(&[g("Intel(R) UHD Graphics 770", 0x8086), g("NVIDIA GeForce RTX 3060 Ti", 0x10DE)]).path,
            FgPath::Download
        );
    }

    #[test]
    fn manifest_ok() {
        let d = download_info();
        assert_eq!(d.file_sha256.len(), 64);
        assert_eq!(d.archive_sha256.len(), 64);
        assert!(d.archive_url.starts_with("https://github.com/dashdogy/"));
        assert_eq!(d.install_to, "bin/mfg/MFGUnlocker.dll");
    }
}
