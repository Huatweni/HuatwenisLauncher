# GitHub updates

The public repository already exists. Use the [browser instructions](../tools/release/README.md) or the CLI below. Never send a password or token. Anyone can download public assets, including experimental builds. Only publish binaries you have permission to share. Private repositories require authenticated reads, which this launcher does not support.

## One-time setup

Install [GitHub CLI](https://cli.github.com/) if needed. Open PowerShell outside the source checkout. Sign in locally using the browser. Skip the create command if the public repository already exists and has a commit.

    gh auth login --hostname github.com --web
    gh repo create Huatweni/HuatwenisLauncher --public --add-readme

Keep this repository separate from the local source tree. No git push is needed. See [repository creation](https://cli.github.com/manual/gh_repo_create).

On each PC with a GitHub-capable launcher, close the launcher and set this key under the existing [ui] section in lmb.toml.

    update_feed = "github:Huatweni/HuatwenisLauncher"

Stable releases trigger a prompt. Enable Test builds under Tools for experimental releases.

## Prepare locally

From the source root, after installation, confirm the installed version matches the version below. The script uses the supplied label and does not compile or detect versions.

    $version = "1.6.5-TEST6"
    .\tools\release\package.ps1 -InstallDir "..\Huatweni Launcher Test" -Version $version

The new $HOME\Huatweni-Releases\VERSION folder contains a release-notes.md stub, SHA256SUMS and a ZIP with only huatweni-launcher.exe, bin/larp.exe and bin/larp-alderlake.exe. This updates an existing installation. No settings, plugins, credentials or game files are copied. The script refuses to overwrite an existing version folder. Stop if packaging fails.

## Publish after approval

Fill in release-notes.md first. Use the same PowerShell session. Check the repository and version before running this [release command](https://cli.github.com/manual/gh_release_create). It makes both files public.

    $dir = "$HOME\Huatweni-Releases\$version"
    $zip = "$dir\Huatweni-Launcher-$version.zip"
    $sums = "$dir\SHA256SUMS"
    $flags = @()
    if ($version -match '-TEST[0-9]+$') { $flags += '--prerelease' }
    gh release create "v$version" $zip $sums --repo Huatweni/HuatwenisLauncher --title "Huatweni Launcher $version" --notes-file "$dir\release-notes.md" @flags

For a stable release, package the approved stable installation with a plain version such as 1.6.5. The same command then omits --prerelease. Use a fresh version for every release.
