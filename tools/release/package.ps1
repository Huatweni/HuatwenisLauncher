# Package an installed build for GitHub Releases. No network operations.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$InstallDir,
    [Parameter(Mandatory)][ValidatePattern('^\d+\.\d+\.\d+(-TEST\d+)?$')][string]$Version,
    [string]$OutputRoot = "$HOME\Huatweni-Releases"
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.IO.Compression.FileSystem
$Version = $Version.ToUpperInvariant()
$root = (Get-Item -LiteralPath $InstallDir).FullName
$entries = 'huatweni-launcher.exe','bin/larp.exe','bin/larp-alderlake.exe'
foreach ($name in $entries) {
    $file = Get-Item -LiteralPath (Join-Path $root $name)
    if ($file.PSIsContainer -or !$file.Length -or ($file.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw "Expected a nonempty regular file for $name"
    }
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
$hash = (Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash.ToLowerInvariant()
$sums = Join-Path $dir SHA256SUMS
[IO.File]::WriteAllText($sums, "$hash  $base`n", [Text.Encoding]::ASCII)
$notes = Join-Path $dir release-notes.md
$channel = if ($Version.Contains('-TEST')) { 'Experimental prerelease' } else { 'Stable release' }
@(
    "## Huatweni Launcher $Version"
    ""
    "$channel for existing installations."
    ""
    "- Changes to review before publishing"
    "- Known issues and testing status to fill in"
) | Set-Content -LiteralPath $notes -Encoding ASCII
Get-Item -LiteralPath $zip,$sums,$notes
