# Huatweni's Launcher

Huatweni's Launcher is a personal Windows build that combines two open-source projects: [larp-more-better](https://github.com/larp-more-better/larp-more-better) and [VODKA](https://github.com/skuza-oss/vodka). Together they form an unofficial runtime that runs Xbox Series (GDK) game builds on PC. It bundles:

- the engine (`bin\larp.exe` and a CPU-tuned `bin\larp-alderlake.exe`),
- a desktop launcher (`huatweni-launcher.exe`) with settings (GitHub update checks start with v1.6.5-TEST6),
- an optional Discord Rich Presence plugin, included only in the full ZIP.

The goal is a stable frame rate that still looks close to the console version. Stability comes before sharpness.

## Releases

- **[v1.6.3](https://github.com/Huatweni/HuatwenisLauncher/releases/tag/v1.6.3)**: latest stable release.
- **[v1.6.5-TEST6](https://github.com/Huatweni/HuatwenisLauncher/releases/tag/v1.6.5-TEST6)**: prerelease for testing. Expect changes and bugs.

Each release has a full ZIP for a fresh install, an update ZIP for an existing install, a `SHA256SUMS` file to check the downloads, and release notes.

## Install

1. Download the full ZIP and `SHA256SUMS` from the release page.
2. Check the ZIP against `SHA256SUMS` before you extract it.
3. Extract it into a new folder.
4. Start `huatweni-launcher.exe` and point it at your game folder.

To update, extract the update ZIP over your existing install, or follow the release notes if they say otherwise. Back up your `lmb.toml` settings file before you update.

## You need your own game

**No game files are included.** You must supply your own legally owned Xbox Series (GDK) copy of the game. Nothing in this repository or its releases contains copyrighted game assets.

## Source code and license

Huatweni's Launcher is free software under the **GNU General Public License v3.0**. See [LICENSE](LICENSE).

The source for each release is published in this repository as tagged snapshots (`v1.6.3`, `v1.6.5-TEST6`). Each release page also has a separate source ZIP asset.

## Credits

- **[larp-more-better](https://github.com/larp-more-better/larp-more-better)** and **[VODKA](https://github.com/skuza-oss/vodka)** are the two upstream projects this build combines. Credit goes to both.
- The original larp-more-better README is kept at [docs/larp-more-better-README.md](docs/larp-more-better-README.md).
- The build lineage, including the larp-frontier foundation, is recorded in [CREDITS.md](CREDITS.md).

Huatweni's Launcher is an unofficial project. It is not affiliated with, endorsed by or sponsored by any game developer or publisher, Microsoft or Xbox. All trademarks belong to their owners.
