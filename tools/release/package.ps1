# Package an installed build for GitHub Releases. No network operations.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$InstallDir,
    [Parameter(Mandatory)][ValidatePattern('^\d+\.\d+\.\d+(-TEST\d+)?$')][string]$Version,
    [string]$OutputRoot = "$HOME\Huatweni-Releases",
    # Optional: installer built by tools/installer (Setup.exe). Copied as Huatweni-Launcher-Setup-<Version>.exe.
    [string]$SetupExe,
    # Public Discord Application ID for the shipped presence ini (not a secret). Default: read from the
    # installed mods/HuatweniPresence.ini. The ID is never stored in git.
    [ValidatePattern('^(\d{17,20})?$')][string]$DiscordClientId
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.IO.Compression.FileSystem
$Version = $Version.ToUpperInvariant()
$root = (Get-Item -LiteralPath $InstallDir).FullName
$entries = 'huatweni-launcher.exe','bin/larp.exe','bin/larp-alderlake.exe','bin/version.json'
foreach ($name in $entries) {
    $file = Get-Item -LiteralPath (Join-Path $root $name)
    if ($file.PSIsContainer -or !$file.Length -or ($file.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw "Expected a nonempty regular file for $name"
    }
}
# Runtime support files bundled into the FULL zip so a first-time user needs no separate upstream download.
# Explicit allow-list (no wildcards over logs/settings). Licence notices in bin/legal and bin/streamline ship with the DLLs.
$runtimeFiles = @(
    'bin/msvcp140.dll','bin/vcruntime140.dll','bin/vcruntime140_1.dll','bin/SDL3.dll',
    'bin/shader_tune_table.json','bin/D3D12/D3D12Core.dll','bin/dlss/nvngx_dlssd.dll',
    'bin/fsr/amd_fidelityfx_framegeneration_dx12.dll','bin/fsr/amd_fidelityfx_loader_dx12.dll','bin/fsr/amd_fidelityfx_upscaler_dx12.dll',
    'bin/legal/LICENSE.txt','bin/legal/THIRD-PARTY.txt',
    'bin/presets/classic.ini','bin/presets/default.ini','bin/presets/vodka.ini','bin/shader-replace/MANIFEST.json',
    'bin/streamline/license.txt','bin/streamline/nis.license.txt','bin/streamline/nvngx_dlss.dll','bin/streamline/nvngx_dlss.license.txt',
    'bin/streamline/nvngx_dlssg.dll','bin/streamline/reflex.license.txt','bin/streamline/sl.common.dll','bin/streamline/sl.dlss.dll',
    'bin/streamline/sl.dlss_g.dll','bin/streamline/sl.interposer.dll','bin/streamline/sl.pcl.dll','bin/streamline/sl.reflex.dll'
)
# Hard exclusions: never ship user data, game files, logs, settings or private config.
$forbidden = '(^|/)(data|game|logs|settings-backup|saves|screenshots|bug_pictures|research|keybinds)/|\.log$|\.lock$|(^|/)lmb\.toml$|\.(pak|rpf|xvd|xcrd)$|HANDOFF'
foreach ($name in $runtimeFiles) {
    if ($name -match $forbidden) { throw "Forbidden path in runtime list: $name" }
    $file = Get-Item -LiteralPath (Join-Path $root $name)
    if ($file.PSIsContainer -or !$file.Length -or ($file.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw "Expected a nonempty regular file for $name"
    }
}
# Full install ZIP also carries the Discord presence plugin and a clean settings file.
$plugin = 'mods/HuatweniPresence.asi'
$iniSrc = Join-Path $root 'mods/HuatweniPresence.ini'
$hasPlugin = (Test-Path -LiteralPath (Join-Path $root $plugin)) -and (Test-Path -LiteralPath $iniSrc)
$iniText = $null
if ($hasPlugin) {
    # Generate a fixed-default ini that carries only the public Application ID (owner-approved to ship).
    if (!$DiscordClientId) {
        $m = Select-String -LiteralPath $iniSrc -Pattern '^\s*client_id\s*=\s*(\S*)\s*$' | Select-Object -First 1
        if ($m) { $DiscordClientId = $m.Matches[0].Groups[1].Value }
    }
    if ($DiscordClientId -notmatch '^\d{17,20}$') {
        throw "No valid Discord client_id found in $iniSrc; pass -DiscordClientId <public Application ID>"
    }
    $iniText = @(
        '; Huatweni Presence: Discord Rich Presence for Huatweni Launcher.'
        '; client_id: public Application ID of a Discord application (Developer Portal > General Information).'
        '; Set mode=off to switch Discord presence off. Never put a token or secret here.'
        '[presence]'
        "client_id=$DiscordClientId"
        'large_image=logo'
        'large_text=Huatweni Launcher'
        'show_location=1'
        'mode=full'
    ) -join "`r`n"
    $iniText += "`r`n"
}
# A fresh directory keeps the checksum paired with exactly one archive.
$dir = (New-Item -ItemType Directory -Path (Join-Path $OutputRoot $Version)).FullName
$base = "Huatweni-Launcher-$Version.zip"
$zip = Join-Path $dir $base
$archive = [IO.Compression.ZipFile]::Open($zip, 'Create')
try {
    foreach ($name in $entries) {
        [void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile(
            $archive, (Join-Path $root $name), $name)
    }
} finally {
    $archive.Dispose()
}
$sumLines = "$((Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash.ToLowerInvariant())  $base`n"
$fullBase = "Huatweni-Launcher-$Version-full.zip"
if ($hasPlugin) {
    $fullZip = Join-Path $dir $fullBase
    $archive = [IO.Compression.ZipFile]::Open($fullZip, 'Create')
    try {
        foreach ($name in ($entries + $runtimeFiles + $plugin)) {
            [void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile(
                $archive, (Join-Path $root $name), $name)
        }
        $nt = @(
            'Huatweni Launcher - bundled runtime notice'
            '=========================================='
            'This full ZIP bundles the runtime support files so no separate download is needed.'
            'It is built on larp-more-better (GPL-3.0-or-later): https://github.com/larp-more-better/larp-more-better'
            'and VODKA: https://github.com/skuza-oss/vodka'
            'Our corresponding source (launcher, packaging, dated changes): https://github.com/Huatweni/HuatwenisLauncher'
            'Each release also attaches its source ZIP.'
            ''
            'Bundled third-party files keep their makers'' licences; see bin\legal\THIRD-PARTY.txt and bin\streamline\*license*.txt.'
            'CORRECTION to THIRD-PARTY.txt: the AMD FidelityFX DLLs in bin\fsr are signed binaries under the AMD FidelityFX binary terms, not plain MIT:'
            'https://raw.githubusercontent.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/main/docs/license.md'
            ''
            'Frame generation file (NOT included): bin\winmm.dll'
            'What it is: MFG Unlocker 1.7.3 by dashdogy. It enables DLSS frame generation / multi-frame generation.'
            'Why it is not included: we leave this third-party DLL out pending a licence review of the binary. The project LICENSE is MIT, but its NOTICE.md excludes the Intel XeSS shader data embedded in MFGUnlocker.dll, and we have not verified redistribution rights for that data.'
            '  Project notice: https://github.com/dashdogy/MFG-Unlocker/blob/v1.7.3/NOTICE.md'
            'How to add it: get your own copy of MFG Unlocker 1.7.3 (file 1.7.3.5) from a source you trust, for example the upstream larp-more-better project: https://github.com/larp-more-better/larp-more-better'
            '  Preferred: install it through the upstream larp-more-better launcher, which places it at bin\mfg\MFGUnlocker.dll. Do not keep a second copy.
  Manual fallback: put your own verified copy in the bin folder, next to larp.exe, and rename it to winmm.dll. Never use a Windows system DLL.'
            '  Check its SHA256: AE31D1D40AD47C017E7A61C94B40EE828475EBC544BF4A84711C70B7FA46DB7C'
            '  The upstream larp-more-better launcher installs this file separately (it is not in its release ZIP); its v0.8.1 source, launcher/apps/larp-launcher/src/mfg_unlocker.rs, uses the same hash.'
            '  Use it at your own risk and follow its own terms.'
            'Without it: the launcher and game still run; frame generation through the unlocker stays off.'
        ) -join "`r`n"
        [void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile(
            $archive, (Join-Path $PSScriptRoot 'legal/AMD-FidelityFX.txt'), 'bin/legal/AMD-FidelityFX.txt')
        $e = $archive.CreateEntry('bin/legal/HUATWENI-BUNDLE-NOTICE.txt')
        $w = New-Object IO.StreamWriter($e.Open(), (New-Object Text.UTF8Encoding($false)))
        $w.Write($nt + "`r`n"); $w.Dispose()
        $e = $archive.CreateEntry('mods/HuatweniPresence.ini')
        $w = New-Object IO.StreamWriter($e.Open(), (New-Object Text.UTF8Encoding($false)))
        $w.Write($iniText); $w.Dispose()
    } finally {
        $archive.Dispose()
    }
    $sumLines += "$((Get-FileHash -LiteralPath $fullZip -Algorithm SHA256).Hash.ToLowerInvariant())  $fullBase`n"
}
if ($SetupExe) {
    $setupItem = Get-Item -LiteralPath $SetupExe
    if ($setupItem.PSIsContainer -or !$setupItem.Length) { throw "Expected a nonempty setup file: $SetupExe" }
    $setupBase = "Huatweni-Launcher-Setup-$Version.exe"
    Copy-Item -LiteralPath $setupItem.FullName -Destination (Join-Path $dir $setupBase) -Force
    $sumLines += "$((Get-FileHash -LiteralPath (Join-Path $dir $setupBase) -Algorithm SHA256).Hash.ToLowerInvariant())  $setupBase`n"
}
$sums = Join-Path $dir SHA256SUMS
[IO.File]::WriteAllText($sums, $sumLines, [Text.Encoding]::ASCII)
$notes = Join-Path $dir release-notes.md
$channel = if ($Version.Contains('-TEST')) { 'Experimental prerelease' } else { 'Stable release' }
if ($hasPlugin) {
    $dl = "Downloads: $fullBase is the complete install. It contains the launcher, engines, all required runtime support files and the Discord presence plugin, so nothing else needs to be downloaded. $base is a small update package (launcher + engines only) for people who already have the complete install."
    $dp = "Discord presence: works out of the box. Open the Discord desktop app and allow activity sharing before starting the game. To switch it off, set mode=off in mods\HuatweniPresence.ini. To use your own Discord app instead, replace client_id there with its Application ID; updates keep your own ID."
    $setup = "First-time setup (full ZIP): 1) Extract the -full ZIP to a new folder. 2) Run huatweni-launcher.exe. 3) Point it at your own legally obtained game files. No separate runtime download is needed. Updating an existing complete install: extract the small ZIP over it, then check with: huatweni-launcher.exe --inventory (should report Verified)."
    $fgText = "Frame generation (optional, manual step): winmm.dll (MFG Unlocker 1.7.3 by dashdogy) is NOT in any ZIP. We leave this third-party DLL out pending a licence review of its embedded Intel XeSS shader data. To enable it, install MFG Unlocker 1.7.3 (file 1.7.3.5) through the upstream larp-more-better launcher, which places it at bin\mfg\MFGUnlocker.dll; do not keep a second copy. Manual fallback: put your own verified copy in bin\ next to larp.exe as winmm.dll. Its SHA256 is AE31D1D40AD47C017E7A61C94B40EE828475EBC544BF4A84711C70B7FA46DB7C. Use it at your own risk. Without it, the launcher and game still run and unlocker-based frame generation stays off. Full notes: bin\legal\HUATWENI-BUNDLE-NOTICE.txt."
} else {
    $dl = "Downloads: $base is an update package (launcher + engines only). It does not include the runtime support files; use a full install ZIP for a first-time setup."
    $dp = "This package does not include the Discord presence plugin."
    $setup = "Setup: this ZIP is an update package only. It needs an existing complete install. Extract it over that install, then check with: huatweni-launcher.exe --inventory (should report Verified)."
    $fgText = ""
}
@(
    "## Huatweni Launcher $Version"
    ""
    "$channel."
    ""
    $setup
    ""
    $dl
    ""
    $dp
    ""
    $fgText
) | Set-Content -LiteralPath $notes -Encoding ASCII
Get-ChildItem -LiteralPath $dir
