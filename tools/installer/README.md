# Huatweni's Launcher Setup

`Huatweni-Launcher-Setup-<Version>.exe` installs, updates and removes Huatweni's Launcher.
It is a small Rust program (`huatweni-setup.exe`) with the release `-full.zip` appended.
It needs no admin rights and installs for the current Windows account only.

## Build

```powershell
# Needs rc.exe from the Windows Kits (build-setup.ps1 adds it to PATH when found).
powershell -ExecutionPolicy Bypass -File tools\installer\build-setup.ps1 `
    -Payload <...>\Huatweni-Launcher-1.6.5-TEST7-full.zip -Version 1.6.5-TEST7 -Out <folder>
```

The payload zip root must be the install root (`huatweni-launcher.exe`, `bin\...`, `mods\...`).
The script refuses a payload that contains `lmb.toml`, `data\`, `logs\`, `settings-backup\`,
game files, `winmm.dll` or `MFGUnlocker.dll`. When it is done it prints the setup's SHA256.

Tests: `cargo test --locked --offline --release --target x86_64-pc-windows-msvc` (run from this folder).

## What it does

- **Fresh install.** The default folder is `%LOCALAPPDATA%\Programs\Huatweni Launcher`. The setup
  copies all files after checking the SHA256 of the payload, finds the game folder (the folder
  with `MicrosoftGame.config`) and writes it to `game-dir.txt`. It adds Start menu shortcuts
  (launcher and uninstall), an optional desktop shortcut, and an entry in Windows
  "Installed apps".
- **Update in place.** You can run a newer setup over an existing install, or the launcher
  can start it with `/UPDATE /WAITPID=<pid> /DIR="<root>"`. It first backs up the launcher,
  the engines, `bin\version.json`, `lmb.toml` and `mods\*.ini` to
  `settings-backup\pre-<version>-setup-<UTC time>\`. Files that the previous setup installed
  but that this version no longer ships are moved into that backup.
- **Never touched.** `lmb.toml`, `data\`, `logs\`, `cache\`, `keybinds\`, `screenshots\`,
  `settings-backup\` and `game-dir.txt` (once it exists). Existing `mods\*.ini` files are kept,
  except that Setup repairs missing Discord app details in `mods\HuatweniPresence.ini`.
- **Uninstall.** Use `uninstall.exe` (also in the Start menu and in Installed apps). It removes
  only the files listed in `setup-installed.json`, plus `bin\mfg\MFGUnlocker.dll`, the
  shortcuts and the registry entries. Settings, saves, logs, mod settings and backups stay.

## Frame generation (`fg-component.json`)

| GPU | Path | What setup does |
| --- | --- | --- |
| NVIDIA RTX 20 / 30 | MFG Unlocker + Streamline | Offers (checked by default) to download MFG Unlocker 1.7.3 from the author's GitHub release, checks the archive SHA256 and the DLL SHA256, and installs it to `bin\mfg\MFGUnlocker.dll` |
| NVIDIA RTX 40 / 50 | Engine's built-in unlocker | Nothing to download |
| Others | AMD FSR frame generation | Already included |

MFG Unlocker has no redistribution licence that we can rely on, so it is never bundled. If the
download fails, setup still finishes and shows the manual step: put `MFGUnlocker.dll` from
<https://github.com/dashdogy/MFG-Unlocker/releases/tag/v1.7.3> in `<install>\bin\mfg\`.
An old `bin\winmm.dll` with the same SHA256 is moved to `bin\mfg` so the unlocker never loads
twice. A `winmm.dll` with a different hash is left alone.

The GPU is read from the Windows display device list, so no graphics driver is loaded.

## Command line

| Switch | Meaning |
| --- | --- |
| `/DIR="<folder>"` | Install folder (default: the existing install from `HKCU\Software\Huatweni\Launcher\InstallDir`, otherwise the folder above) |
| `/WAITPID=<pid>` | Wait up to 60 s for that process (the launcher) to exit before writing files |
| `/UPDATE` | Start at once, then start the launcher and close when done (the window is still shown) |
| `/UNINSTALL` | Remove the install |
| `/SILENT` | No window, defaults, exit code 0 = ok; log in `%TEMP%\huatweni-setup.log` (for tests) |
| `/NOFG` | Do not download the frame generation component |
| `/INFO` | Print version, payload hash, detected GPU and frame generation path |

Git Bash rewrites arguments that start with `/`. When you test from Git Bash, set `MSYS_NO_PATHCONV=1`.

## Payload format

`[stub exe][zip][meta json][meta_len u64 LE][zip_len u64 LE]["HUATSET1"]`. The meta JSON
holds `title`, `version`, `channel`, `payload_sha256` and `stub_len`. `uninstall.exe` is the
stub without the payload.

### Menu upgrades

Setup updates a disabled menu in place under `mods/HuatweniMenu.asi.disabled`.
It records the installed name and checks both names during cleanup and uninstall
because the MODS switch renames the file. Setup backs up the plugin and
`mods/ViceHook.dll` before replacing them. If the installed hook has a higher
Windows file version, Setup leaves it in place and excludes it from uninstall.
Existing menu INIs, original theme backups and unlisted files such as loadouts stay in place.
