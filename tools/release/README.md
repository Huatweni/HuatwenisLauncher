# Publish a launcher update

[Huatweni/HuatwenisLauncher](https://github.com/Huatweni/HuatwenisLauncher) is public and already has a main branch. For a replacement repo, create a public repository with a README and update the feed on each PC. Keep source and game files local.

1. Check the installed version. From the source root in PowerShell, run the following after TEST6 is installed.

       .\tools\release\package.ps1 -InstallDir "..\Huatweni Launcher Test" -Version 1.6.5-TEST6

2. Open %USERPROFILE%\Huatweni-Releases\1.6.5-TEST6. Fill in release-notes.md and review it for public sharing.
3. After approval, open [New release](https://github.com/Huatweni/HuatwenisLauncher/releases/new). Create tag v1.6.5-TEST6 on main. Paste the notes and attach only Huatweni-Launcher-1.6.5-TEST6.zip and SHA256SUMS.
4. Select **Set as a pre-release** for TEST versions before publishing. For stable releases use a new plain version such as 1.6.5 and leave the box clear.
5. On each compatible launcher, configure the [ui] feed if needed. Enable Test builds under Tools for prereleases. Stable releases prompt users.

       update_feed = "github:Huatweni/HuatwenisLauncher"

See the [CLI guide](../../docs/GITHUB-RELEASES.md) for optional command-line publishing.
