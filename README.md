# Huatweni's Launcher

Huatweni's Launcher combines [larp-more-better](https://github.com/larp-more-better/larp-more-better) and [VODKA](https://github.com/skuza-oss/vodka) to run Xbox Series (GDK) builds on Windows. The goal is a steady frame rate with a console-like picture.

**[Download TEST7 for Windows](https://github.com/Huatweni/HuatwenisLauncher/releases/tag/v1.6.5-TEST7)** and choose the setup EXE for a new installation or an upgrade. TEST7 is an experimental prerelease.

The older [stable v1.6.3](https://github.com/Huatweni/HuatwenisLauncher/releases/tag/v1.6.3) and [TEST6](https://github.com/Huatweni/HuatwenisLauncher/releases/tag/v1.6.5-TEST6) ZIPs require an existing runtime. Follow the instructions on their release pages.

## First install

Use 64-bit Windows with a DirectX 12 GPU, a current graphics driver and your own legally obtained Xbox Series (GDK) game files. Setup installs the launcher, engines and runtime support files. You don't need separate larp-more-better or VODKA downloads. No game files are included.

1. Open [TEST7](https://github.com/Huatweni/HuatwenisLauncher/releases/tag/v1.6.5-TEST7) and expand **Assets**. Download `Huatweni-Launcher-Setup-1.6.5-TEST7.exe` and `SHA256SUMS`. You can skip the ZIPs.
2. Open PowerShell in your download folder and run the command below. Compare the result with the line for the installer in `SHA256SUMS`. Stop if they differ.

   ```powershell
   Get-FileHash .\Huatweni-Launcher-Setup-1.6.5-TEST7.exe -Algorithm SHA256
   ```

3. Run setup and accept `%LOCALAPPDATA%\Programs\Huatweni Launcher` or choose another writable folder separate from your game files.
4. Check **Game folder** in setup. If detection fails, click **Browse** and choose the folder containing `MicrosoftGame.config`. You can also select it later in the launcher.
5. Finish setup and open `huatweni-launcher.exe`. Try one launch with frame generation off before enabling optional features.

## Update an existing installation

Close the game and back up your launcher folder, including `lmb.toml` and `mods`.

- **From an older release or for a manual update**, close the launcher. Download and verify the newer installer using its own release's filename and checksum. Run it and choose the existing folder containing `huatweni-launcher.exe`, one level above `bin`. Setup backs up settings under `settings-backup` and keeps `lmb.toml`, keybinds and mod INI files. It replaces `mods\HuatweniPresence.ini` only if the existing application ID is missing or blank and the new package supplies one.
- **From TEST7 onward**, turn on **Test builds** if you want prereleases. When a newer build appears, click **Update**. The launcher verifies the installer and closes so setup can update the same folder. Wait for setup to finish before launching a game.

To restore startup checks, close the launcher and edit these keys under `[ui]` in `lmb.toml`. Add the heading only if it's missing.

```toml
[ui]
check_updates = true
update_feed = "github:Huatweni/HuatwenisLauncher"
```

Setting `check_updates = false` stops startup checks. An explicitly empty `update_feed = ""` disables manual checks too.

## Frame generation

- **RTX 20 and 30 series** — Leave the optional MFG Unlocker download selected in setup. Setup checks the archive and DLL hashes before installing the file. It can reuse a matching `bin\winmm.dll` from an earlier installation.
- **RTX 40 and 50 series** — Use the built-in frame generation path. Skip the separate DLL download.
- **Other GPUs** — Try FSR frame generation if supported.

Available modes depend on your GPU and driver. We leave the DLL out of the package pending clarification of redistribution rights for [embedded Intel XeSS shader data](https://github.com/dashdogy/MFG-Unlocker/blob/v1.7.3/NOTICE.md).

For a manual install, close the launcher and game. If you already have a working copy in `bin\mfg`, `mfg` or as `bin\winmm.dll`, avoid installing a second copy.

1. Download `MFGUnlocker-v1.7.3.zip` from [dashdogy's MFG Unlocker 1.7.3 release](https://github.com/dashdogy/MFG-Unlocker/releases/tag/v1.7.3) and run `Get-FileHash .\MFGUnlocker-v1.7.3.zip -Algorithm SHA256` in PowerShell from your download folder. Extract to a temporary folder only if the hash matches

   ```text
   004A22747FD00AA0EA906B5D9A6F2F7EF35578631B7F3849DA73CBA811CD1222
   ```

2. Open PowerShell beside the extracted DLL and run `Get-FileHash .\MFGUnlocker.dll -Algorithm SHA256`. Proceed only if the hash matches

   ```text
   AE31D1D40AD47C017E7A61C94B40EE828475EBC544BF4A84711C70B7FA46DB7C
   ```

3. Create `bin\mfg` inside the launcher folder if needed. Copy the verified `MFGUnlocker.dll` there. Never replace a Windows system file.
4. Reopen the launcher and select a supported frame generation mode. If the download fails, you can continue with frame generation off.

## Discord Rich Presence

Setup includes the presence plugin. Open the Discord desktop app, sign in and allow activity sharing before starting the game. If activity is missing, check `mods\HuatweniPresence.log`. Presence works out of the box: `mods\HuatweniPresence.ini` already contains the launcher's public Discord Application ID. To opt out, set `mode=off`. To use your own Discord application instead, replace `client_id` under `[presence]` with its public Application ID and restart the game; updates keep your own ID. Never enter a token or secret.

## Troubleshooting

- **Missing VCRUNTIME140 or MSVCP140** — Install or repair the [Microsoft Visual C++ x64 Redistributable](https://aka.ms/vs/17/release/vc_redist.x64.exe).
- **Read only banner** — Close the launcher and run `.\huatweni-launcher.exe --inventory` in PowerShell from the launcher folder. Look for `Verified`. If files are missing or verification fails, rerun the verified installer.
- **Rollback** — Close the game and launcher and restore the complete backup you made before updating.

## License and credits

Huatweni's Launcher is distributed under [GPL v3](LICENSE). See the release tag for the corresponding source. Third-party components have their own terms.

Thanks to [larp-more-better](https://github.com/larp-more-better/larp-more-better) and [VODKA](https://github.com/skuza-oss/vodka) for the upstream projects. See the [original README](docs/larp-more-better-README.md) and [credits](CREDITS.md) for project history and contributors.

This unofficial project is independent of the game developer, publisher, Microsoft and Xbox. All trademarks belong to their owners.
