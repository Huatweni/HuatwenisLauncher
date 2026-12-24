# Package an installed build for GitHub Releases. No network operations.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$InstallDir,
    [Parameter(Mandatory)][ValidatePattern('^\d+\.\d+\.\d+(-(TEST|rc\.)\d+)?$')][string]$Version,
    [string]$OutputRoot = "$HOME\Huatweni-Releases",
    # Staged menu payload, with paths relative to this directory. Defaults to InstallDir.
    [string]$MenuRoot,
    # Optional: installer built by tools/installer (Setup.exe). Copied as Huatweni-Launcher-Setup-<Version>.exe.
    [string]$SetupExe,
    # Only include a separately built experimental engine when its build digest is supplied.
    [ValidatePattern('^[0-9a-fA-F]{64}$')][string]$BeerRRSha256,
    # Include custom MP3s in both archives. The built-in title sound ships either way.
    # Off by default. Get the owner's approval before distributing these music files.
    [switch]$IncludeSfx,
    # Assemble Setup from the exact full archive before writing SHA256SUMS.
    [switch]$BuildSetup,
    # Public Discord Application ID for the shipped presence ini (not a secret). Default: read from the
    # installed mods/HuatweniPresence.ini. The ID is never stored in git.
    [ValidatePattern('^(\d{17,20})?$')][string]$DiscordClientId
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.IO.Compression.FileSystem
if ($BuildSetup -and $SetupExe) { throw 'Use -BuildSetup or -SetupExe individually.' }
$Version = $Version.ToUpperInvariant().Replace('-RC.', '-rc.')
$root = (Get-Item -LiteralPath $InstallDir).FullName
$entries = 'huatweni-launcher.exe','bin/larp.exe','bin/larp-alderlake.exe','bin/version.json'
if ($BeerRRSha256) {
    $beer = 'bin/larp-beer-rr.exe'
    $entries += $beer
}
foreach ($name in $entries) {
    $file = Get-Item -LiteralPath (Join-Path $root $name)
    if ($file.PSIsContainer -or !$file.Length -or ($file.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw "Expected a nonempty regular file for $name"
    }
}
if ($BeerRRSha256 -and (Get-FileHash -LiteralPath (Join-Path $root $beer) -Algorithm SHA256).Hash -ne $BeerRRSha256) {
    throw 'Experimental Beer RR engine hash mismatch'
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
# Stage the unmodified Intel XeSS SDK 3.0.2 binaries and notice under bin/xess.
# https://github.com/intel/xess/releases/download/v3.0.2/XeSS_SDK_3.0.2.zip
$xessHashes = [ordered]@{
    'bin/xess/libxess.dll' = '251659DD84A3E84DE67C886A4186E01F3ECA49B00641906FE38BB6B807E5D5B7'
    'bin/xess/libxess_fg.dll' = 'EC5E0C65E075570C6EDE72618BB666D0BE0C2E10B2EA9762C0FE8CB8E375AB27'
    'bin/xess/libxell.dll' = 'D2030DCD694FDA8F2EC7E044B13E6DB8F0B56D4BA9113A5EFAD334E3F3DED8C7'
    'bin/xess/LICENSE.txt' = '784BE42C39A4A4D03CF85D88E15E59D75828FCA773CE45B8DBFFFBD7EAF208DF'
}
foreach ($name in $xessHashes.Keys) {
    $hash = (Get-FileHash -LiteralPath (Join-Path $root $name) -Algorithm SHA256).Hash
    if ($hash -ne $xessHashes[$name]) { throw "Intel XeSS SDK 3.0.2 hash mismatch for $name" }
    $runtimeFiles += $name
}
if ($IncludeSfx) {
    foreach ($name in 'sfx/bootup.mp3','sfx/loadingscreen.mp3') {
        $file = Get-Item -LiteralPath (Join-Path $root $name)
        if ($file.PSIsContainer -or !$file.Length -or ($file.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
            throw "Expected a nonempty regular file for $name"
        }
        $entries += $name
    }
} else {
    Write-Warning 'Custom MP3s omitted. Without them, the titles use the built-in sound and loading keeps its usual audio. Use -IncludeSfx to include both files.'
}
# Hard exclusions: never ship user data, game files, logs, settings or private config.
$forbidden = '(^|/)(data|game|logs|personal-presets|settings-backup|saves|screenshots|bug_pictures|research|keybinds)/|\.log$|\.lock$|(^|/)lmb\.toml$|\.(pak|rpf|xvd|xcrd)$|HANDOFF'
foreach ($name in $runtimeFiles) {
    if ($name -match $forbidden) { throw "Forbidden path in runtime list: $name" }
    $file = Get-Item -LiteralPath (Join-Path $root $name)
    if ($file.PSIsContainer -or !$file.Length -or ($file.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw "Expected a nonempty regular file for $name"
    }
}
# Freeze the verified bytes for both archives. Never enumerate an installed mods directory.
if (!$MenuRoot) { $MenuRoot = $root }
$menu = [ordered]@{}
$manifestPath = Join-Path $PSScriptRoot 'huatweni-menu.json'
foreach ($item in (Get-Content -Raw -LiteralPath $manifestPath -Encoding UTF8 | ConvertFrom-Json)) {
    $name = [string]$item.path
    if ($name -match $forbidden -or $name -match '(^|/)\.{1,2}(/|$)|[\\:]|//|[. ](/|$)' -or
        $name -cnotmatch '^mods/(HuatweniMenu\.asi|ViceHook\.dll|HuatweniMenu/.+)$' -or $menu.Contains($name)) {
        throw "Forbidden or duplicate menu path: $name"
    }
    $file = Get-Item -LiteralPath (Join-Path $MenuRoot $name)
    if ($file.PSIsContainer -or !$file.Length -or ($file.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw "Expected a nonempty regular file for $name"
    }
    $bytes = [IO.File]::ReadAllBytes($file.FullName)
    $stream = [IO.MemoryStream]::new($bytes, $false)
    try { $hash = (Get-FileHash -InputStream $stream -Algorithm SHA256).Hash }
    finally { $stream.Dispose() }
    if ($hash -ne [string]$item.sha256) { throw "Menu SHA-256 mismatch: $name" }
    $menu[$name] = $bytes
}
foreach ($name in 'mods/HuatweniMenu.asi','mods/ViceHook.dll') {
    if (!$menu.Contains($name)) { throw "Menu manifest missing $name" }
}
foreach ($notice in 'Kerosene-LICENSE.txt','Kerosene-THIRD-PARTY.txt','ViceHook-LICENSE.txt','ViceHook-NOTICE.md') {
    $menu["bin/legal/$notice"] = [IO.File]::ReadAllBytes((Join-Path $PSScriptRoot "legal/$notice"))
}
function Add-MenuFiles($Archive, [switch]$Update) {
    foreach ($name in $menu.Keys) {
        # The 2.1.2 updater overwrites existing files, including customized themes.
        $dest = $name
        if ($Update -and $name -eq 'mods/HuatweniMenu/themes/huatweni.ini') { $dest += '.stock' }
        $stream = $Archive.CreateEntry($dest).Open()
        try { $stream.Write($menu[$name], 0, $menu[$name].Length) }
        finally { $stream.Dispose() }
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
        '; Turn Discord presence off in Settings > Tools > Discord status. Never put a token or secret here.'
        '[presence]'
        "client_id=$DiscordClientId"
        'large_image=logo'
        'large_text=Huatweni Launcher'
        'show_location=1'
        'mode=full'
    ) -join "`r`n"
    $iniText += "`r`n"
}
# The engine uses "version" for its compatibility checks. Keep the launcher version separate.
function Add-ReleaseEntry($Archive, $Name) {
    $source = Join-Path $root $Name
    if ($Name -ne 'bin/version.json') {
        [void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile($Archive, $source, $Name)
        return
    }
    $manifest = Get-Content -Raw -LiteralPath $source | ConvertFrom-Json
    $manifest | Add-Member -NotePropertyName launcher_version -NotePropertyValue $Version -Force
    $entry = $Archive.CreateEntry($Name)
    $writer = [IO.StreamWriter]::new($entry.Open(), [Text.UTF8Encoding]::new($false))
    try { $writer.Write(($manifest | ConvertTo-Json -Depth 16).Replace("`r`n", "`n") + "`n") }
    finally { $writer.Dispose() }
}
# A fresh directory keeps the checksum paired with exactly one archive.
$dir = (New-Item -ItemType Directory -Path (Join-Path $OutputRoot $Version)).FullName
$base = "Huatweni-Launcher-$Version.zip"
$zip = Join-Path $dir $base
$archive = [IO.Compression.ZipFile]::Open($zip, 'Create')
try {
    Add-MenuFiles $archive -Update
    foreach ($name in $entries) {
        Add-ReleaseEntry $archive $name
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
            Add-ReleaseEntry $archive $name
        }
        Add-MenuFiles $archive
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
            'Huatweni''s Menu and ViceHook are included. See bin/legal/Kerosene-* and bin/legal/ViceHook-* for credits and terms.'
            'Intel XeSS SDK 3.0.2 binaries and Intel Simplified Software License are in bin\xess (LICENSE.txt).'
            'CORRECTION to THIRD-PARTY.txt: the AMD FidelityFX DLLs in bin\fsr are signed binaries under the AMD FidelityFX binary terms, not plain MIT:'
            'https://raw.githubusercontent.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/main/docs/license.md'
            ''
            'Frame generation on RTX 20/30: Setup offers a separate download of MFG Unlocker 1.7.3 by dashdogy.'
            'The ZIP contains no unlocker. Setup verifies the file before installing it in bin\mfg.'
            'Project notice: https://github.com/dashdogy/MFG-Unlocker/blob/v1.7.3/NOTICE.md'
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
if ($BuildSetup) {
    if (!$hasPlugin) { throw 'Building Setup requires the full runtime bundle and Discord plugin.' }
    $builder = Join-Path $PSScriptRoot '..\installer\build-setup.ps1'
    $built = & $builder -Payload $fullZip -Version $Version -Out $dir
    $SetupExe = (Join-Path $dir "Huatweni-Launcher-Setup-$Version.exe")
}
if ($SetupExe) {
    $setupItem = Get-Item -LiteralPath $SetupExe
    if ($setupItem.PSIsContainer -or !$setupItem.Length) { throw "Expected a nonempty setup file: $SetupExe" }
    $setupBase = "Huatweni-Launcher-Setup-$Version.exe"
    if (!$BuildSetup) { Copy-Item -LiteralPath $setupItem.FullName -Destination (Join-Path $dir $setupBase) -Force }
    $sumLines += "$((Get-FileHash -LiteralPath (Join-Path $dir $setupBase) -Algorithm SHA256).Hash.ToLowerInvariant())  $setupBase`n"
}
$sums = Join-Path $dir SHA256SUMS
[IO.File]::WriteAllText($sums, $sumLines, [Text.Encoding]::ASCII)
$notes = Join-Path $dir release-notes.md
$channel = if ($Version.Contains('-')) { 'Experimental prerelease' } else { 'Stable release' }
if ($hasPlugin) {
    $dl = "Downloads: $fullBase is the complete install. It contains the launcher, engines, all required runtime support files, Huatweni's Menu, ViceHook and the Discord presence plugin. $base is a small update package (launcher, engines, Huatweni's Menu and ViceHook) for people who already have the complete install."
    $dp = "The launcher can show its own Discord status. Turn it off in Settings > Tools > Discord status."
    $setup = "First-time setup (full ZIP): 1) Extract the -full ZIP to a new folder. 2) Run huatweni-launcher.exe. 3) Point it at your own legally obtained game files. No separate runtime download is needed. Updating an existing complete install: extract the small ZIP over it, then check with: huatweni-launcher.exe --inventory (should report Verified)."
    if ($SetupExe) {
        $setup = "Run $setupBase and select the folder for your launcher. Point the launcher at your own game files. To update an existing installation, choose its current folder."
    }
    $fgText = "On RTX 20 and 30 series cards, Setup offers a separate SHA-256 verified download of MFG Unlocker. Both ZIPs exclude it. RTX 40 and 50 series cards use built-in support."
} else {
    $dl = "Downloads: $base is an update package (launcher, engines, Huatweni's Menu and ViceHook). It does not include the runtime support files; use a full install ZIP for a first-time setup."
    $dp = "This package does not include the Discord presence plugin."
    $setup = "Setup: this ZIP is an update package only. It needs an existing complete install. Extract it over that install, then check with: huatweni-launcher.exe --inventory (should report Verified)."
    $fgText = ""
}
@(
    "## Huatweni Launcher $Version"
    ""
    "$channel."
    ""
    if ($Version -eq '2.1.9-rc.1') {
        "## Changes since 2.1.8"
        ""
        "This is a test build. The start checks are short automated flights. How it looks and runs while you play still needs your eyes."
        ""
        "### Picture"
        ""
        "- **Done:** The sun's shadows are drawn with all four shadow steps at full size. The game's own rule used three and halved the size under load. **Goal:** Shadows at mid distance no longer go out and come back, and the shadow under the car stays steady. This can cost some GPU time. Set LARP_CSM_NO_HALFRES=0 to go back."
        "- **Done:** Ray Reconstruction no longer drops out for single frames when the card is busy. **Goal:** Best Look FG stops flicking between pixelated and normal."
        "- **Done:** Textures shown a moment ago are not faded in again. **Goal:** No flicking between pixelated and normal."
        "- **Done:** Finer textures are requested ahead of the car, and new detail blends in. **Goal:** Less visible change while driving. Switches: Detail while driving, Fade in detail."
        "- **Done:** Fixes for rain, wet skies, water and reflections. **Goal:** Steady weather and reflections."
        ""
        "### Presets (Home, My presets)"
        ""
        "- **Done:** Huatweni 8 Stable 30: DLSS Quality, 30 fps cap, no frame generation. **Goal:** A steady 30 in busy streets."
        "- **Done:** Huatweni 7 Native FPS VRR: native resolution with Auto VRR. **Goal:** Best picture on VRR screens such as 165 Hz."
        "- **Done:** YouTube1: 1440p, DLSS Quality, 60 fps shown as 120. Made from a community preset for an RTX 3070 8 GB. **Goal:** A good balance of picture and speed."
        "- All nine presets come with the launcher. Your own presets are kept."
        ""
        "### Counter"
        ""
        "- **Done:** The detailed fps counter (F9) shows the render size, the output size and the upscaler. **Goal:** See what is really rendered."
        ""
        "### Please check"
        ""
        "- Shadows ahead of the car, the road under and behind the car with Smooth 120, and textures with Best Look FG and Most Stable. Please note the preset, place and time of day."
        "- To get test builds inside the launcher, switch on Test builds."
        ""
        "## Installation"
        ""
    }
    if ($Version -eq '2.1.8') {
        "## Changes since 2.1.7"
        ""
        "- The opening titles play their built-in sound again. Add your own sfx\bootup.mp3 to replace it."
        "- Both engines are unchanged. Updating from 2.1.7 requires no shader rebuild."
        ""
        "## Installation"
        ""
    }
    if ($Version -eq '2.1.7') {
        "## Changes since 2.1.6"
        ""
        "- Hitting and picking up have separate keys. With empty hands R only picks up, and left click or K hits. Switch: Separate hit and pick up. Reload, Grab person and Pick up can each be moved to another key."
        "- The opening titles play sfx\bootup.mp3. A missing file means silence."
        "- A loading screen song, sfx\loadingscreen.mp3, starts with the shader screen and fades out when the world appears. The usual loading sound is muted meanwhile. Switch: Loading screen song."
        if (!$IncludeSfx) { "- Both sound files are not part of this download. Without them the opening titles are silent and loading keeps its usual sound. To use your own, put bootup.mp3 and loadingscreen.mp3 in the sfx folder next to the launcher." }
        "- Startup and loading volume sets how loud both are. It starts at 15%."
        "- Distant buildings should keep their lit windows at night."
        "- Power lines and thin cables should stay whole with DLSS and FSR."
        "- Some ray-traced lighting read a number as a yes/no mask. That is fixed."
        "- DLSS models L and M judge brightness themselves, and the light meter can no longer be replaced while it is being read. This should mean fewer flashes and brightness jumps."
        "- Texture loading follows the order the game asked for, so textures should arrive earlier while driving."
        "- Without frame generation, a frame rate cap waits once per frame instead of twice, for steadier frame times."
        "- On NVIDIA cards each new pipeline is first used by one thread at a time, to avoid a known driver crash."
        "- If the graphics driver loses the card, the game closes with a clear report instead of freezing."
        "- Geometry is only drawn once its data has arrived, and copies wait for the shaders that wrote the data."
        "- Starting is more reliable when Windows has little low memory free."
        "- The first start after this update builds the shaders once more."
        ""
        "## Installation"
        ""
    }
    if ($Version -eq '2.1.6') {
        "## Changes since 2.1.5"
        ""
        "- The opening titles have sound: a deep hit and a rising build as the text types out, leading into the shimmer. Turn off Startup sound to mute it."
        "- The engines are unchanged from 2.1.5."
        ""
        "## Installation"
        ""
    }
    if ($Version -eq '2.1.5') {
        "## Changes since 2.1.3"
        ""
        "- The first sweep of light over the title plays a short shimmer. Turn off Startup sound to mute it."
        "- Standard engines should fix issues with distant trees, window lighting, grainy reflections, glass reflections and dotted ray-traced shadows."
        "- Quick changes between upscaling modes now share a single history reset on standard engines."
        "- Standard engines can fall back to FSR frame generation if DLSS frame generation cannot start."
        "- Frame generation is off with the experimental Beer engine because it could crash the graphics driver there."
        "- LARP_FIRST_SPEED, LARP_FG_FALLBACK and LARP_SHARPEN_COMPUTE_SYNC default to 1. Experimental LARP_FG_KEEP_HISTORY defaults to 0."
        "- Average frame rates for 3080 were similar to 2.1.3."
        "- Fixed a rare crash when the game read memory while it was being moved."
        "- Standard engines finish mesh pipelines on worker threads and request a video memory reservation on smaller cards."
        "- Standard engines reset native DLSS frame generation after a hitch and clear texture recovery delays when memory pressure drops."
        "- DLSS Stabiliser is available in F10 on standard engines without Ray Reconstruction. It starts off."
        ""
        "## Installation"
        ""
    }
    if ($Version -eq '2.1.4-rc.1') {
        "## Changes since 2.1.3"
        ""
        "- All engines adjust motion vectors when render size changes, reset DLSS history after gaps over one second and reuse Streamline frame tokens."
        "- The standard engines reset native DLSS frame generation after a hitch and clear texture recovery delays once VRAM pressure subsides."
        "- The standard engines add DLSS Stabiliser in F10. It starts off and is unavailable with Ray Reconstruction."
        ""
        "This candidate has no gameplay or benchmark results yet. Back up your settings before testing. Enable Test builds in the launcher to receive experimental updates. Leave it off to stay on stable releases."
        ""
        "## Installation"
        ""
    }
    if ($Version -eq '2.1.3') {
        "## What's new"
        ""
        "- Setup and both ZIPs include Huatweni's Menu and ViceHook. Press F4 in game to open the active menu."
        "- In Mods, turn off Huatweni's Menu or select the VISE menu instead. Only one F4 menu can be active."
        "- The engines are unchanged from 2.1.2."
        ""
        "## Installation"
        ""
    }
    if ($Version -eq '2.1.2') {
        "## What's new"
        ""
        "- Both 2.1.0 and 2.1.1 can update in the launcher."
        "- Rapid graphics changes wait for earlier resources to clear. Upscaler changes still apply at the next start."
        "- Texture trimming counts reusable memory. After a paging timeout the engine waits for a new budget sample before resuming asynchronous paging."
        "- Standard engines reset frame generation history once per run of slow frames."
        "- The launcher handles manually installed VISE menu files and indicates when the menu is off."
        "- Automatic update offers wait for START and appear over a blurred launcher background."
        "- System shows your hardware in smaller, muted text next to each target."
        "- The shader screen has an additional safeguard against clicks starting the game early."
        "- Adaptive frame pacing from VODKA 0.9.0 is on by default. It yields to frame generation, FrameWarp, active Reflex limits, VSync holds and explicit legacy pacing modes."
        "- Archive reads now retry briefly under memory pressure."
        "- On the standard engines, DLSS Auto uses preset K on RTX 20 and 30 series cards. Beer RR keeps its own preset logic. Manual selections are kept."
        ""
        "## Testing notes"
        ""
        "Gameplay improvements remain unconfirmed. Check shader clicks, frame times and frame generation. Beer RR remains experimental."
        ""
        "## Installation"
        ""
    }
    if ($Version -eq '2.1.1') {
        "## What's new"
        ""
        "The 2.1.0 hotfix uses version 2.1.1 so existing installations can detect it. Close the game and choose Check for updates in the version menu."
        ""
        "- Controls fit the input selector, System compares detected hardware with targets, and TEST changelogs follow the Test builds switch."
        "- VISE's menu is optional and off on fresh installs. Huatweni's Mod Menu follows the launcher theme."
        "- Mouse input is blocked during shader loading. Check mouse release, F4, menu appearance and frame generation in game. These changes have not been play-tested."
        "- Beer RR is experimental. Previous GPU tests included failures and a DLSS shutdown crash. Performance gains have not been measured."
        "- Find SAVES in the left sidebar, switch sections across the top and use the arrow beside PLAY for launch options."
        "- Montserrat, new artwork and theme colors carry through to the launcher and in-game overlays."
        "- Shader loading shows two cats and holds the completed bar for two seconds. Release held keys and buttons before continuing."
        "- The launcher handles duplicate ViceHook installations and checks optional Intel XeSS files in the full package."
        "- Ray tracing can request lower memory use below a 9 GiB effective budget. Set LARP_RT_MINIMIZE to 0 and restart to disable the extra hint."
        if ($BeerRRSha256) {
            "- Beer RR uses a separate experimental RTX engine. Leave it off to use the standard engine. Gameplay performance and frame generation compatibility still need testing."
        }
        ""
        "## Installation"
        ""
    }
    if ($Version -eq '2.0.0') {
        "## What's new"
        ""
        "- Home offers four quality presets, a hardware recommendation, personal presets and a Play menu for shader preloading."
        "- Settings groups display, graphics, HDR, controls, audio, tools and interface options under one tab."
        "- Mods includes a download catalog and controls for installed mods."
        "- System shows hardware, runtime checks, VIrage route comparisons and exportable session summaries. The first benchmark downloads VIrage."
        "- Shader loading now shows a centered percentage and a running cat. Open the version menu for release history and updates."
        ""
        "## Installation"
        ""
    }
    $setup
    ""
    $dl
    ""
    $dp
    ""
    $fgText
) | Set-Content -LiteralPath $notes -Encoding ASCII
Get-ChildItem -LiteralPath $dir
