use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

const MANIFEST_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0" xmlns:asmv3="urn:schemas-microsoft-com:asm.v3">
  <assemblyIdentity version="@VERSION4@" processorArchitecture="amd64" name="Huatweni.Launcher" type="win32"/>
  <description>Huatweni's Launcher</description>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
  <asmv3:application>
    <asmv3:windowsSettings>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2, PerMonitor</dpiAwareness>
    </asmv3:windowsSettings>
  </asmv3:application>
</assembly>
"#;

const RC_SOURCE: &str = r#"1 24 "lmb-launcher.manifest"
1 ICON "lmb-launcher.ico"

1 VERSIONINFO
FILEVERSION @NUMERIC@
PRODUCTVERSION @NUMERIC@
FILEFLAGSMASK 0x3f
FILEFLAGS 0x0
FILEOS 0x40004
FILETYPE 0x1
FILESUBTYPE 0x0
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "CompanyName", "Huatweni\0"
      VALUE "FileDescription", "Huatweni's Launcher\0"
      VALUE "FileVersion", "@VERSION4@\0"
      VALUE "InternalName", "larp-launcher\0"
      VALUE "OriginalFilename", "huatweni-launcher.exe\0"
      VALUE "ProductName", "Huatweni's Launcher\0"
      VALUE "ProductVersion", "@VERSION@\0"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x0409, 1200
  END
END
"#;

fn compile_rc(out_dir: &Path, rc_path: &Path, res_path: &Path) -> Option<PathBuf> {
    // Try llvm-rc (Linux cross-compile via xwin) or rc.exe (native Windows MSVC)
    for (tool, args) in [
        (
            "llvm-rc",
            vec![
                "/FO".to_string(),
                res_path.to_string_lossy().into_owned(),
                rc_path.to_string_lossy().into_owned(),
            ],
        ),
        (
            "rc.exe",
            vec![
                "/nologo".to_string(),
                "/fo".to_string(),
                res_path.to_string_lossy().into_owned(),
                rc_path.to_string_lossy().into_owned(),
            ],
        ),
    ] {
        let ok = Command::new(tool)
            .current_dir(out_dir)
            .args(&args)
            .status()
            .is_ok_and(|s| s.success());
        if ok && res_path.is_file() {
            return Some(res_path.to_path_buf());
        }
    }
    None
}

fn versioned(template: &str) -> String {
    let version = concat!(
        env!("CARGO_PKG_VERSION_MAJOR"),
        ".",
        env!("CARGO_PKG_VERSION_MINOR"),
        ".",
        env!("CARGO_PKG_VERSION_PATCH"),
        ".0"
    );
    template
        .replace("@VERSION4@", version)
        .replace("@NUMERIC@", &version.replace('.', ","))
        .replace("@VERSION@", env!("CARGO_PKG_VERSION"))
}
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    // Nothing in the parked supervisor may eagerly import the GUI graphics stack.
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg=delayimp.lib");
        for name in ["dxgi", "d3d12", "xinput1_4"] {
            println!("cargo:rustc-link-arg=/DELAYLOAD:{name}.dll");
        }
        if let Ok(out_dir) = env::var("OUT_DIR").map(PathBuf::from) {
            let manifest_path = out_dir.join("lmb-launcher.manifest");
            let ico_path = out_dir.join("lmb-launcher.ico");
            let rc_path = out_dir.join("lmb-launcher.rc");
            let res_path = out_dir.join("lmb-launcher.res");
            let _ = fs::write(&manifest_path, versioned(MANIFEST_XML));
            let icon = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("assets")
                .join("huatweni.ico");
            println!("cargo:rerun-if-changed={}", icon.display());
            fs::copy(&icon, &ico_path).expect("copy launcher icon");
            let _ = fs::write(&rc_path, versioned(RC_SOURCE));
            if let Some(res) = compile_rc(&out_dir, &rc_path, &res_path) {
                println!("cargo:rustc-link-arg={}", res.display());
            }
        }
    }
}
