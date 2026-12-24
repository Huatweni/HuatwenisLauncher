#requires -Version 5.1
[CmdletBinding()]
param(
    [string]$Root,
    [switch]$AllowRunning,
    [switch]$NoExplorer
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.IO.Compression

function Test-LauncherFolder([string]$Path) {
    return (Test-Path -LiteralPath (Join-Path $Path 'huatweni-launcher.exe') -PathType Leaf)
}

if (!$Root) {
    $Root = $PSScriptRoot
    if (!(Test-LauncherFolder $Root)) {
        Add-Type -AssemblyName System.Windows.Forms
        $picker = New-Object System.Windows.Forms.FolderBrowserDialog
        try {
            $picker.Description = 'Select the folder containing huatweni-launcher.exe'
            $picker.ShowNewFolderButton = $false
            if ($picker.ShowDialog() -ne 'OK') { return }
            $Root = $picker.SelectedPath
        } finally { $picker.Dispose() }
    }
}
$Root = (Get-Item -LiteralPath $Root).FullName
if (!(Test-LauncherFolder $Root)) { throw 'Select the folder containing huatweni-launcher.exe.' }
$desktop = [Environment]::GetFolderPath('DesktopDirectory')
if (!$desktop -or $desktop.StartsWith('\\') -or $Root.StartsWith('\\')) {
    throw 'Please use a local installation and a local Desktop.'
}
foreach ($path in @($Root, $desktop)) {
    if ([IO.DriveInfo]::new([IO.Path]::GetPathRoot($path)).DriveType -eq 'Network') {
        throw 'Network drives are not supported.'
    }
}
if (($desktop + '\').StartsWith($Root.TrimEnd('\') + '\', 'OrdinalIgnoreCase')) {
    throw 'Desktop is inside the launcher folder. No archive created.'
}

function Get-LauncherProcesses {
    Get-Process -Name 'larp','larp-*','huatweni-launcher' -ErrorAction SilentlyContinue |
        Select-Object -ExpandProperty ProcessName -Unique
}
$initial = @(Get-LauncherProcesses)
if ($initial.Count) {
    Write-Warning "Running: $($initial -join ', '). Close the game and launcher, including the tray, for complete logs."
    if (!$AllowRunning) {
        [void](Read-Host 'Press Enter after closing both, or Ctrl+C to cancel')
        if (Get-LauncherProcesses) { throw 'Still running. Close both and try again.' }
    }
}

# Only collect direct children from this list. Never traverse links or recurse.
$inputs = @()
$inventory = @()
$notes = @()
foreach ($dir in @('', 'logs', 'mods', 'bin')) {
    $folder = if ($dir) { Join-Path $Root $dir } else { $Root }
    if (!(Test-Path -LiteralPath $folder -PathType Container)) { continue }
    if ((Get-Item -LiteralPath $folder -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) {
        throw "Linked folder skipped for safety. Select a local install without links ($dir)."
    }
    foreach ($file in Get-ChildItem -LiteralPath $folder -File) {
        if ($file.Attributes -band [IO.FileAttributes]::ReparsePoint) { continue }
        $entry = if ($dir) { "$dir/$($file.Name)" } else { $file.Name }
        if ($entry -in @('lmb.toml','logs/play.log','logs/play.log.err',
                'logs/play.log.prev','logs/play.log.err.prev','logs/session.json',
                'logs/system.log','logs/launcher.log','logs/performance-history.jsonl',
                'logs/prewarm-progress.json') -or $entry -like 'mods/*.log') {
            $inputs += [pscustomobject]@{ Name = $entry; Path = $file.FullName }
        } elseif ($entry -eq 'huatweni-launcher.exe' -or $entry -like 'bin/larp*.exe' -or $entry -like 'mods/*.asi') {
            if ($entry -eq 'huatweni-launcher.exe') {
                $version = $file.VersionInfo.ProductVersion
                if (!$version) { $version = $file.VersionInfo.FileVersion }
            }
            $hash = (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash
            $inventory += "$entry | $($file.Length) | $($file.LastWriteTimeUtc.ToString('o')) | $hash"
        }
    }
}
if (!$inputs.Count) { throw 'No diagnostic files found.' }
$info = @(
    "Collected locally at $(Get-Date -Format o)"
    "Launcher executable version (may be upstream): $version"
    "Running at start: $(if ($initial.Count) { $initial -join ', ' } else { 'none' })"
    "Running at capture: $(@(Get-LauncherProcesses) -join ', ')"
)
try {
    $os = Get-CimInstance Win32_OperatingSystem
    $info += "Windows: $($os.Caption) $($os.Version) build $($os.BuildNumber)"
} catch { $info += "Windows: $([Environment]::OSVersion.VersionString)" }
try {
    foreach ($gpu in Get-CimInstance Win32_VideoController) {
        $info += "GPU: $($gpu.Name) | driver $($gpu.DriverVersion) | CIM AdapterRAM bytes $($gpu.AdapterRAM)"
    }
    $info += 'CIM AdapterRAM is a 32-bit field and can underreport VRAM. Check system.log vram_mib.'
} catch { $info += 'GPU details unavailable from CIM.' }
$info += @('', 'File | bytes | last modified UTC | SHA-256') + $inventory

# Stream directly into a new ZIP on the Desktop. Never overwrite an earlier capture.
$name = 'Huatweni-logs-' + (Get-Date -Format yyyyMMdd-HHmm)
$target = Join-Path $desktop "$name.zip"
for ($n = 2; Test-Path -LiteralPath $target; $n++) { $target = Join-Path $desktop "$name-$n.zip" }
$out = [IO.File]::Open($target, 'CreateNew', 'Write', 'None')
try {
    $zip = [IO.Compression.ZipArchive]::new($out, 'Create', $true)
    try {
        foreach ($inputFile in $inputs) {
            try { $source = [IO.File]::Open($inputFile.Path, 'Open', 'Read', 'ReadWrite') }
            catch {
                $notes += "Could not read $($inputFile.Name)"
                Write-Warning $notes[-1]
                continue
            }
            try {
                $stream = $zip.CreateEntry($inputFile.Name).Open()
                try { $source.CopyTo($stream) } finally { $stream.Dispose() }
            } finally { $source.Dispose() }
        }
        $writer = [IO.StreamWriter]::new($zip.CreateEntry('info.txt').Open())
        try { $writer.WriteLine(($info + $notes) -join [Environment]::NewLine) }
        finally { $writer.Dispose() }
    } finally { $zip.Dispose() }
} finally { $out.Dispose() }
Write-Host "Saved $target"
Write-Host 'Review before sharing. Logs and settings may contain usernames and local paths.'
if (!$NoExplorer) { Start-Process explorer.exe -ArgumentList ('/select,"' + $target + '"') }
