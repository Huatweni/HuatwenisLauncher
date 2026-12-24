<#
.SYNOPSIS
  Builds Huatweni-Launcher-Setup-<Version>.exe: the setup stub with a release -full.zip appended.

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File tools\installer\build-setup.ps1 `
      -Payload Ports\release-staging\2.0.0\Huatweni-Launcher-2.0.0-full.zip `
      -Version 2.0.0 -Out Ports\release-staging\2.0.0

.NOTES
  Layout: [stub][zip][meta json][meta_len u64][zip_len u64]["HUATSET1"]. See src\payload.rs.
  The zip root must be the install root (huatweni-launcher.exe, bin\..., mods\...).
  Never put game files, lmb.toml, data\ or the MFG Unlocker DLL in the payload.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)] [string] $Payload,
    [Parameter(Mandatory)] [string] $Version,
    [string] $Out = ".",
    [string] $Channel = "",
    [string] $Stub = "",
    [string] $Title = "Huatweni's Launcher"
)
$ErrorActionPreference = 'Stop'
$here = Split-Path -Parent $MyInvocation.MyCommand.Path

if (-not $Channel) { $Channel = if ($Version -match '-(TEST|rc\.)') { 'test' } else { 'stable' } }

if (-not $Stub) {
    $kits = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin" -Directory -ErrorAction SilentlyContinue |
        Where-Object { Test-Path (Join-Path $_.FullName 'x64\rc.exe') } | Sort-Object Name | Select-Object -Last 1
    if ($kits) { $env:PATH = "$env:PATH;$(Join-Path $kits.FullName 'x64')" }
    Push-Location $here
    try {
        & cargo build --locked --offline --release --target x86_64-pc-windows-msvc
        if ($LASTEXITCODE -ne 0) { throw "cargo build failed ($LASTEXITCODE)" }
    } finally { Pop-Location }
    $Stub = Join-Path $here 'target\x86_64-pc-windows-msvc\release\huatweni-setup.exe'
}
$Payload = (Resolve-Path $Payload).Path
$Stub = (Resolve-Path $Stub).Path
New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path

# Sanity: the zip must look like an install root and must not carry forbidden files.
Add-Type -AssemblyName System.IO.Compression.FileSystem
$z = [System.IO.Compression.ZipFile]::OpenRead($Payload)
try {
    $names = $z.Entries | ForEach-Object { $_.FullName -replace '\\', '/' }
} finally { $z.Dispose() }
if ($names -notcontains 'huatweni-launcher.exe') { throw "payload has no huatweni-launcher.exe at its root" }
foreach ($need in 'bin/larp.exe', 'bin/version.json') {
    if ($names -notcontains $need) { throw "payload is missing $need" }
}
$bad = $names | Where-Object {
    $_ -match '^(data|logs|settings-backup|keybinds|game|personal-presets|presets)/' -or $_ -ieq 'lmb.toml' -or
    $_ -match '(?i)(^|/)(MFGUnlocker\.dll|winmm\.dll)$' -or $_ -match '(?i)MicrosoftGame\.config$'
}
if ($bad) { throw "payload contains files that must not ship: $($bad -join ', ')" }

$zipHash = (Get-FileHash -Algorithm SHA256 $Payload).Hash.ToUpperInvariant()
$stubLen = (Get-Item $Stub).Length
$zipLen = (Get-Item $Payload).Length
$meta = [ordered]@{
    title          = $Title
    version        = $Version
    channel        = $Channel
    payload_sha256 = $zipHash
    stub_len       = $stubLen
} | ConvertTo-Json -Compress
$metaBytes = [System.Text.Encoding]::UTF8.GetBytes($meta)

$dest = Join-Path $Out "Huatweni-Launcher-Setup-$Version.exe"
$tmp = "$dest.partial"
$fs = [System.IO.File]::Create($tmp)
try {
    foreach ($src in $Stub, $Payload) {
        $in = [System.IO.File]::OpenRead($src)
        try { $in.CopyTo($fs, 4MB) } finally { $in.Dispose() }
    }
    $fs.Write($metaBytes, 0, $metaBytes.Length)
    $fs.Write([BitConverter]::GetBytes([UInt64]$metaBytes.Length), 0, 8)
    $fs.Write([BitConverter]::GetBytes([UInt64]$zipLen), 0, 8)
    $magic = [System.Text.Encoding]::ASCII.GetBytes('HUATSET1')
    $fs.Write($magic, 0, 8)
} finally { $fs.Dispose() }
Move-Item -Force $tmp $dest

# Self-check: the stub reads its own footer.
$info = & $dest /INFO 2>&1 | Out-String
if ($info -notmatch [regex]::Escape($Version) -or $info -notmatch $zipHash) {
    Write-Warning "setup /INFO did not echo the version/hash (console output may be hidden): $info"
}
$setupHash = (Get-FileHash -Algorithm SHA256 $dest).Hash
Write-Host "Built $dest"
Write-Host "  version  $Version ($Channel)"
Write-Host "  payload  $zipHash ($zipLen bytes)"
Write-Host "  setup    $setupHash"
[pscustomobject]@{ Path = $dest; Sha256 = $setupHash; PayloadSha256 = $zipHash }
