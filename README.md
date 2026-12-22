# Huatweni's Launcher 2.1.2

Huatweni's Launcher combines **LMB (larp-more-better)** and **VODKA** in one Windows port. Pick a quality preset, check your system and launch from one window. The installer includes the launcher, engines and runtime support files. Bring your own legally obtained Xbox Series GDK game files.

[Download the Windows installer](https://github.com/Huatweni/HuatwenisLauncher/releases/tag/v2.1.2) | [Release history](https://github.com/Huatweni/HuatwenisLauncher/releases) | [Credits](CREDITS.md)

## Updating from 2.1.0 or 2.1.1

2.1.0 Hotfix 2 uses version **2.1.2** so launchers on 2.1.0 and 2.1.1 can detect it. Close the game, open the version menu at the bottom left and choose **Check for updates**. If your update feed is disabled, run the installer over your existing folder. Back up your settings and mods first.

## Install and play

1. On 64-bit Windows with a DirectX 12 GPU, download **Huatweni-Launcher-Setup-2.1.2.exe** and **SHA256SUMS**. Run the command below in PowerShell in your download folder. Check that the hash matches the installer entry before opening it.
2. Run setup. Choose a writable folder separate from your game files. If setup misses your game, browse to the folder containing `MicrosoftGame.config`.
3. Open **Huatweni's Launcher** and click **Play**. To compile shaders first, use the arrow beside Play. Two cats mark progress on the centered bar. The first run can take longer while caches fill.

~~~powershell
Get-FileHash .\Huatweni-Launcher-Setup-2.1.2.exe -Algorithm SHA256
~~~

For an upgrade, close the game and launcher, back up your installation and select the existing launcher folder in setup. Setup keeps your configuration and creates a backup under **settings-backup**. Click the version at the bottom left for updates, release notes and older versions. Keep your backup if you plan to downgrade.

## Home

Start with the preset recommended for your hardware. If busy scenes stutter, try one level lower before changing individual settings.

| Preset | Starting point |
| --- | --- |
| Low End PC | Lower memory use on 6-8 GB graphics cards |
| Xbox Series S | A conservative 30 fps target |
| Xbox Series X | More detail at a 30 fps target |
| PS5 Pro | Highest detail with DLSS ray reconstruction on supported hardware |

Save settings under your own name, switch between profiles or delete old ones. Export writes a TOML file to **presets\exported**. To transfer a preset, put the file in **presets\import** on the other PC and use **Import**. Hardware recommendations and frame rates are estimates.

## Settings

Use **Graphics**, **Display** and **HDR** for image quality and output. **Controls** covers key bindings and controllers. **Audio** and **Tools** group sound options and utilities. Open **UI** for theme previews and overlay settings.

## Frame generation

Start with frame generation off and choose a preset that keeps normal gameplay smooth. Generated frames can make motion look smoother, but input still depends on the real frame rate.

- **RTX 20 and 30 series** select the optional MFG Unlocker download during setup for DLSS frame generation. Setup checks the download against a pinned SHA-256 hash. The ZIPs omit this component.
- **RTX 40 and 50 series** use the built-in DLSS frame generation path. No separate unlocker download is needed.
- **Other GPUs** can try FSR frame generation where supported.

Check **System > Runtimes** and **Overview**, then restart the game after changing the upscaler or frame generation. If motion looks unstable, compare the same scene with frame generation off.

## Mods

**Catalog** offers VISE and two Luau scripts, No Filter and Sorry Officer. Install VISE first. The separate VISE menu is optional and defaults to off for new installations. Install only software you trust. Mods run with your account's permissions when you play.

Downloads use HTTPS and a pinned SHA-256 digest. The launcher stages each file in quarantine and checks it before installation. This verifies the release bytes. It cannot guarantee that third-party code is safe or compatible with your build.

**Installed** lists managed mods and local files. Use the switch to disable a managed mod or select **Uninstall** and confirm. Disable scripts before removing VISE. Close the game before changing mods. The launcher keeps verified packages in **mods\.managed** and installs VISE beside the engine in **bin**. Hand-installed plugins remain under your control. Back up any existing loader before switching.

## System

- **Overview** shows hardware, driver and Windows details alongside readiness checks.
- **Runtimes** checks required components and offers downloads for missing items.
- **Benchmarking** downloads VIrage on first use. Choose a track and compare runs with the same route, time of day and resolution. Results go to **logs\benchmarks**.
- **Logs** exports up to 200 recent session summaries as text. Review paths and personal details before sharing a report.

## Known bugs

2.1.2 (2.1.0 Hotfix 2) changes several of these, but none of the engine changes has been confirmed in gameplay yet.

- Changing graphics options during play can cause a large, lasting frame rate drop. Quick changes are now applied one reset at a time. If it still happens, restart the game. Upscaler changes apply at the next start.
- Frame generation can show artifacts or briefly stop after a long hitch. Repeated history resets during a slow stretch are fixed in the standard engines.
- Dense areas can stutter when video memory runs low. Reusable texture space is now counted, which should reduce repeated reloading. The cause of texture pop-in is still unknown.
- Some 8 GB cards have reported GPU timeouts. The cause is not confirmed.
- The mod menu may not open. The VISE menu is off until you turn it on under **MODS**. A different VISE version copied in by hand can still block another loader, so back up hand-installed plugins before changing them.

## Troubleshooting

If the launcher opens read-only, run `.\huatweni-launcher.exe --inventory` from its folder in PowerShell. Look for **Verified**. If verification fails, rerun the installer. For missing VCRUNTIME140 or MSVCP140 files, repair the [Visual C++ x64 Redistributable](https://aka.ms/vs/17/release/vc_redist.x64.exe).

For Discord presence, open the desktop app and enable activity sharing. To opt out, set **mode=off** in **mods\HuatweniPresence.ini**. A custom **client_id** takes a public application ID only. Never enter a token or secret.

## License and credits

Built on [larp-more-better](https://github.com/larp-more-better/larp-more-better) and [VODKA](https://github.com/skuza-oss/vodka). See the [license](LICENSE), [credits and third-party notices](CREDITS.md) and corresponding release tag for source. Third-party components have their own terms.

This unofficial project is independent of the game developer, publisher, Microsoft and Xbox. All trademarks belong to their owners.
