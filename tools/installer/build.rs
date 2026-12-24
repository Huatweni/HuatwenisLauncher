//! Embeds the Windows manifest (per-monitor DPI, common controls v6, asInvoker),
//! the launcher icon and version info into the setup stub.

use std::{env, fs, path::PathBuf, process::Command};

const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0" xmlns:asmv3="urn:schemas-microsoft-com:asm.v3">
  <assemblyIdentity version="2.1.4.0" processorArchitecture="amd64" name="Huatweni.Launcher.Setup" type="win32"/>
  <description>Huatweni's Launcher Setup</description>
  <dependency><dependentAssembly>
    <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
  </dependentAssembly></dependency>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges>
    <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
  </requestedPrivileges></security></trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application>
    <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
  </application></compatibility>
  <asmv3:application><asmv3:windowsSettings>
    <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
    <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2, PerMonitor</dpiAwareness>
  </asmv3:windowsSettings></asmv3:application>
</assembly>
"#;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=fg-component.json");
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") {
        return;
    }
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let icon = root.join("../../launcher/apps/larp-launcher/assets/huatweni.ico");
    println!("cargo:rerun-if-changed={}", icon.display());
    fs::write(out.join("setup.manifest"), MANIFEST).unwrap();
    let mut rc = String::from("1 24 \"setup.manifest\"\n");
    if icon.is_file() {
        fs::copy(&icon, out.join("setup.ico")).unwrap();
        rc.push_str("1 ICON \"setup.ico\"\n");
    }
    let ver = env::var("CARGO_PKG_VERSION").unwrap();
    let parts: Vec<&str> = ver.split('-').next().unwrap().split('.').collect();
    let comma = format!("{},{},{},0", parts[0], parts[1], parts.get(2).unwrap_or(&"0"));
    rc.push_str(&format!(
        r#"1 VERSIONINFO
FILEVERSION {comma}
PRODUCTVERSION {comma}
FILEOS 0x40004
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "CompanyName", "Huatweni\0"
      VALUE "FileDescription", "Huatweni's Launcher Setup\0"
      VALUE "FileVersion", "{ver}\0"
      VALUE "ProductName", "Huatweni's Launcher\0"
      VALUE "ProductVersion", "{ver}\0"
      VALUE "OriginalFilename", "huatweni-setup.exe\0"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x0409, 1200
  END
END
"#
    ));
    fs::write(out.join("setup.rc"), rc).unwrap();
    let res = out.join("setup.res");
    let ok = Command::new("rc.exe")
        .current_dir(&out)
        .args(["/nologo", "/fo"])
        .arg(&res)
        .arg(out.join("setup.rc"))
        .status()
        .is_ok_and(|s| s.success());
    if ok {
        println!("cargo:rustc-link-arg={}", res.display());
    } else {
        println!("cargo:warning=rc.exe not found: setup.exe has no icon/manifest (add the Windows Kits bin folder to PATH)");
    }
}
