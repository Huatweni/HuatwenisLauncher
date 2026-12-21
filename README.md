# Huatweni's Launcher

Huatweni's Launcher combines [larp-more-better](https://github.com/larp-more-better/larp-more-better) and [VODKA](https://github.com/skuza-oss/vodka) to run Xbox Series (GDK) builds on Windows. The goal is a steady frame rate with a console-like picture.

**Both downloads require a working larp-more-better installation.** Even the `-full.zip` leaves out the runtime support DLLs and data files. If you're starting from scratch, follow [First install](#first-install).

## Choose a download

- [v1.6.3 stable](https://github.com/Huatweni/HuatwenisLauncher/releases/tag/v1.6.3) is the default choice.
- [v1.6.5-TEST6 prerelease](https://github.com/Huatweni/HuatwenisLauncher/releases/tag/v1.6.5-TEST6) adds GitHub update checks and experimental performance changes. Try it in a copy of your working installation.

Under **Assets**, download `SHA256SUMS` and choose one ZIP.

| Filename ending | Contents |
| --- | --- |
| `1.6.3.zip` or `1.6.5-TEST6.zip` | Launcher, both engines (`bin\larp.exe` and `bin\larp-alderlake.exe`) and `bin\version.json` |
| `-full.zip` | Everything above plus Discord Rich Presence. The plugin ships with a blank client ID. |
| `-source.zip` | Source code for developers only |

## First install

You'll need 64-bit Windows, a DirectX 12 GPU with a current driver and your own legally obtained Xbox Series (GDK) game files. No game files are included.

1. Install a compatible Windows runtime from [larp-more-better releases](https://github.com/larp-more-better/larp-more-better/releases) in a writable folder separate from your game. Follow its setup instructions and confirm it works before continuing.
2. Follow the [update steps](#install-or-update-the-launcher) below to add Huatweni's Launcher to that folder. You don't need a separate VODKA install.

## Install or update the launcher

1. Close the game and launcher. Back up the runtime folder, including `lmb.toml` and `mods\HuatweniPresence.ini` if present.
2. In your downloads folder, run `Get-FileHash .\Huatweni-Launcher-*.zip -Algorithm SHA256` in PowerShell. Compare your ZIP's hash with its exact filename in the same release's `SHA256SUMS`. Stop if they differ.
3. Extract the ZIP into the existing runtime folder. Merge the two `bin` folders and replace matching files. Keep the other runtime files in place. If you installed the Discord plugin, restore your custom INI settings.
4. Open `huatweni-launcher.exe` beside `bin` and select your game folder. Start with frame generation off.

## Frame generation (optional, manual step)

The launcher runs without MFG Unlocker 1.7.3 by dashdogy. Modes that require the unlocker stay unavailable without it. Native frame generation depends on your hardware and driver.

We omit `bin\winmm.dll` because we haven't verified redistribution rights for the [embedded Intel XeSS shader data](https://github.com/dashdogy/MFG-Unlocker/blob/v1.7.3/NOTICE.md).

1. If you need the unlocker, use a trusted personal copy. The upstream larp-more-better v0.8.1 launcher offers it as a separate install. Its ZIP omits the DLL.
2. From the runtime folder in PowerShell, run `Get-FileHash .\bin\mfg\MFGUnlocker.dll -Algorithm SHA256` for the upstream install. If your copy is named `winmm.dll`, run `Get-FileHash .\winmm.dll -Algorithm SHA256` from its folder instead. For the version used here the expected hash is

   ```text
   AE31D1D40AD47C017E7A61C94B40EE828475EBC544BF4A84711C70B7FA46DB7C
   ```

3. If the hash differs, stop. Leave a verified upstream installation in `bin\mfg` without adding a second copy. For a loose `winmm.dll` only, close the launcher and game and copy the verified file to `bin\winmm.dll` beside `larp.exe`. Never replace a Windows system DLL.
4. Reopen the launcher and select a supported frame generation mode.

## Update checks

On TEST6, close the launcher and set the following in `lmb.toml`. If `[ui]` already exists, edit the key under that heading.

```toml
[ui]
update_feed = "github:Huatweni/HuatwenisLauncher"
```

Enable **Test builds** to include prereleases. On v1.6.3, check [Releases](https://github.com/Huatweni/HuatwenisLauncher/releases) manually.

## Troubleshooting

- **Read only banner** — Close the launcher and run `.\huatweni-launcher.exe --inventory` in PowerShell from the runtime folder. For a version warning, check that `bin\version.json` is in place. For a signature error, reinstall the current verified ZIP for your release. Look for `Verified` in the inventory output.
- **Missing VCRUNTIME140 or MSVCP140 DLL** — Install or repair the [Microsoft Visual C++ x64 Redistributable](https://aka.ms/vs/17/release/vc_redist.x64.exe).
- **Other missing DLLs or data** — Restore your working runtime backup and repeat the update. Extracting either launcher ZIP into an empty folder leaves support files missing.

## License and credits

Huatweni's Launcher is distributed under [GPL v3](LICENSE). Use the attached `-source.zip` for the source matching each release. Third-party components have their own terms.

Thanks to [larp-more-better](https://github.com/larp-more-better/larp-more-better) and [VODKA](https://github.com/skuza-oss/vodka) for the upstream projects. See the [original README](docs/larp-more-better-README.md) and [credits](CREDITS.md) for project history and contributors.

This unofficial project is independent of the game developer, publisher, Microsoft and Xbox. All trademarks belong to their owners.
