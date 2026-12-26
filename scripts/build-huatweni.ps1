<#
.SYNOPSIS
Builds huatweni-native.exe, the native PC renderer of Huatweni's Launcher, from this source tree. Reads nothing of the game.
.DESCRIPTION
Needs Rust (rust-toolchain.toml), the Visual C++ build tools and dxc.exe of the Windows SDK. The program carries what Tequila's
own release script gives tequila.exe: the native library, the program maker, the list of often drawn pipelines
(apps/larp/often.pipelines: hashes and states) and, with -D3D12Core, Microsoft's runtime.
.PARAMETER Profile
A .profdata of a converter run (make-pack --some 12, built with -Cprofile-generate): the first start converts faster.
#>
param([Parameter(Mandatory)][string]$TargetDir, [string]$BuildId = 'huatweni-dev', [string]$D3D12Core, [string]$Profile, [ValidateSet('fat','thin')][string]$Lto = 'fat', [int]$Jobs = 0)
$ErrorActionPreference = 'Stop'
$TargetDir = [IO.Path]::GetFullPath($TargetDir)
$repo = (Resolve-Path "$PSScriptRoot/..").Path
$triple = 'x86_64-pc-windows-msvc'
$user = [Environment]::GetFolderPath('UserProfile')
$flags = '-C', 'target-cpu=x86-64-v3', "--remap-path-prefix=$user=~", "--remap-path-prefix=$repo=tequila", "--remap-path-prefix=$TargetDir=target", "--remap-path-prefix=$user\.rustup=rustup", "--remap-path-prefix=$user\.cargo=cargo"
$j = @(if ($Jobs) { '-j', $Jobs })
$env:TEQUILA_BUILD_ID = $BuildId
$env:CC_SHELL_ESCAPED_FLAGS = '1'
$env:CFLAGS = "'/d1trimfile:$repo\' '/d1trimfile:$TargetDir\'"
$env:CARGO_PROFILE_RELEASE_LTO = $Lto
$env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS = $(if ($Lto -eq 'fat') { '1' } else { '16' })
Remove-Item Env:RUSTFLAGS, Env:LARP_PROMOTE_BINDINGS -ErrorAction SilentlyContinue
function Build([string]$at, [string]$target, [string[]]$with, [string[]]$what) {
    $env:CARGO_ENCODED_RUSTFLAGS = ($flags + $with) -join [string][char]0x1F
    $env:CARGO_TARGET_DIR = $target
    Push-Location -LiteralPath $at
    try {
        $ErrorActionPreference = 'Continue'
        & cargo build --release --locked --target $triple @j @what
        if ($LASTEXITCODE) { throw "cargo build $what failed" }
    } finally { $ErrorActionPreference = 'Stop'; Pop-Location }
}
# (Library and tool one after the other: at once they write over each other's files.)
Build "$repo\native" "$TargetDir\native" @() @('-p', 'tequila-game', '--lib')
Build "$repo\native" "$TargetDir\native" @() @('-p', 'tequila-game', '--bin', 'tequila-native')
$env:TEQUILA_NATIVE_DIR = "$TargetDir\native\$triple\release"
$env:TEQUILA_NATIVE_LIST = "$repo\apps\larp\often.pipelines"
if ($D3D12Core) { $env:TEQUILA_NATIVE_D3D12 = (Resolve-Path -LiteralPath $D3D12Core).Path } else { Remove-Item Env:TEQUILA_NATIVE_D3D12 -ErrorAction SilentlyContinue }
Build $repo "$TargetDir\host" @(if ($Profile) { "-Cprofile-use=$((Resolve-Path -LiteralPath $Profile).Path)" }) @('-p', 'larp', '--bin', 'tequila', '--features', 'native-pack')
Copy-Item -LiteralPath "$TargetDir\host\$triple\release\tequila.exe" -Destination "$TargetDir\huatweni-native.exe" -Force
$out = Get-Item -LiteralPath "$TargetDir\huatweni-native.exe"
'{0}  {1}  {2}' -f (Get-FileHash -LiteralPath $out.FullName).Hash.ToLower(), $out.Length, $out.Name
