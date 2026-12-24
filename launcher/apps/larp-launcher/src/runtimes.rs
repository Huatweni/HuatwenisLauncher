//! Verify presence and PE architecture without loading any plugin.
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
};
pub const SETUP: &str = concat!(
    "https://github.com/Huatweni/HuatwenisLauncher/releases/download/v",
    env!("CARGO_PKG_VERSION"),
    "/Huatweni-Launcher-Setup-",
    env!("CARGO_PKG_VERSION"),
    ".exe"
);
pub struct Check {
    pub name: &'static str,
    pub ok: bool,
    pub url: &'static str,
    pub detail: &'static str,
}
fn x64(path: &Path) -> bool {
    fn check(path: &Path) -> std::io::Result<bool> {
        let mut f = File::open(path)?;
        let mut header = [0; 64];
        f.read_exact(&mut header)?;
        if &header[..2] != b"MZ" {
            return Ok(false);
        }
        let offset = u32::from_le_bytes(header[60..].try_into().unwrap());
        f.seek(SeekFrom::Start(offset as u64))?;
        let mut pe = [0; 26];
        f.read_exact(&mut pe)?;
        Ok(&pe[..6] == b"PE\0\0\x64\x86" && pe[23] & 0x20 != 0 && pe[24..] == [11, 2])
    }
    check(path).unwrap_or(false)
}
pub fn scan(root: &Path) -> Vec<Check> {
    let bin = root.join("bin");
    let mut rows = vec![];
    let mut group = |name, files: &[&'static str], url, system: bool| {
        let missing = files.iter().find(|f| {
            !x64(&bin.join(f))
                && !(system
                    && std::env::var_os("SystemRoot")
                        .is_some_and(|s| x64(&Path::new(&s).join("System32").join(f))))
        });
        rows.push(Check {
            name,
            ok: missing.is_none(),
            detail: missing.copied().unwrap_or("x64 DLLs present"),
            url,
        });
    };
    group(
        "Visual C++ 2015–2022",
        &["msvcp140.dll", "vcruntime140.dll", "vcruntime140_1.dll"],
        "https://aka.ms/vc14/vc_redist.x64.exe",
        true,
    );
    group("DirectX 12 Agility", &["D3D12/D3D12Core.dll"], SETUP, false);
    group("SDL 3", &["SDL3.dll"], SETUP, false);
    group(
        "AMD FidelityFX",
        &[
            "fsr/amd_fidelityfx_loader_dx12.dll",
            "fsr/amd_fidelityfx_upscaler_dx12.dll",
            "fsr/amd_fidelityfx_framegeneration_dx12.dll",
        ],
        SETUP,
        false,
    );
    group(
        "NVIDIA Streamline",
        &[
            "streamline/sl.interposer.dll",
            "streamline/sl.common.dll",
            "streamline/sl.pcl.dll",
            "streamline/sl.reflex.dll",
            "streamline/sl.dlss.dll",
            "streamline/sl.dlss_g.dll",
        ],
        SETUP,
        false,
    );
    group(
        "DLSS · SR, FG, RR",
        &[
            "streamline/nvngx_dlss.dll",
            "streamline/nvngx_dlssg.dll",
            "dlss/nvngx_dlssd.dll",
        ],
        SETUP,
        false,
    );
    group(
        "Intel XeSS (optional)",
        &["xess/libxess.dll", "xess/libxess_fg.dll", "xess/libxell.dll"],
        SETUP,
        false,
    );
    rows
}
pub fn plugins(root: &Path, gpu: &str, rows: &[Check]) -> Vec<(&'static str, bool)> {
    let mut list: Vec<_> = rows.iter().skip(4).take(2).map(|r| (r.name, r.ok)).collect();
    if ["RTX 20", "RTX 30", "TITAN RTX"]
        .iter()
        .any(|s| gpu.contains(s))
    {
        list.push((
            "MFG Unlocker",
            ["bin/mfg/MFGUnlocker.dll", "bin/winmm.dll"]
                .iter()
                .any(|p| {
                    crate::discover::sha(&root.join(p)).is_ok_and(|h| {
                        h == "ae31d1d40ad47c017e7a61c94b40ee828475ebc544bf4a84711c70b7fa46db7c"
                    })
                }),
        ));
    }
    list.push((
        "Discord presence",
        x64(&root.join("mods/HuatweniPresence.asi")),
    ));
    list
}
#[test]
fn optional_xess_is_separate_from_required_plugins() {
    let dir = tempfile::tempdir().unwrap();
    let rows = scan(dir.path());
    let intel = rows.iter().find(|r| r.name.starts_with("Intel")).unwrap();
    assert!(!intel.ok);
    assert_eq!(intel.detail, "xess/libxess.dll");
    let plugins = plugins(dir.path(), "RTX 4090", &rows);
    assert!(plugins.iter().any(|(name, _)| name.starts_with("DLSS")));
    assert!(!plugins.iter().any(|(name, _)| name.starts_with("Intel")));
}

#[test]
fn rejects_empty_dll() {
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("SDL3.dll");
    std::fs::write(&path, b"MZ").unwrap();
    assert!(!x64(&path));
}

#[test]
#[ignore = "set LAUNCHER_BUNDLE to an extracted release"]
fn check_bundle() {
    let path = std::env::var_os("LAUNCHER_BUNDLE").expect("LAUNCHER_BUNDLE");
    let root = Path::new(&path);
    let rows = scan(root);
    for row in &rows {
        assert!(row.ok, "{}: {}", row.name, row.detail);
    }
    for (name, ok) in plugins(root, "RTX 3080", &rows) {
        assert_eq!(ok, name != "MFG Unlocker", "{name}");
    }
    assert!(plugins(root, "RTX 4090", &rows).iter().all(|(_, v)| *v));
}
