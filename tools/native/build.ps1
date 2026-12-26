# Build from a local, unmodified 0.7.0 source archive. Does not read the game.
param([Parameter(Mandatory)][string]$SourceZip, [Parameter(Mandatory)][string]$Work)
$ErrorActionPreference = 'Stop'
$zip = (Resolve-Path -LiteralPath $SourceZip).Path
if ((Get-FileHash -LiteralPath $zip).Hash -ne '56B11C97F115A0600255069166C791AC2107AFBC3E3C8C829513E12872DBE007') {
    throw 'Expected the original Tequila v0.7.0 source zip.'
}
if (Test-Path -LiteralPath $Work) { throw 'Choose a new, empty build directory.' }
$path = (New-Item -ItemType Directory -Path $Work).FullName
Push-Location -LiteralPath $path
try {
    tar -xf $zip --strip-components 1
    if ($LASTEXITCODE) { throw 'Unpack failed' }
    git -c core.autocrlf=false apply --no-index --whitespace=nowarn "$PSScriptRoot/helper.patch"
    if ($LASTEXITCODE) { throw 'Helper patch failed' }
    $env:RUSTFLAGS = "--remap-path-prefix=$env:USERPROFILE=C:/builder"
    $env:CARGO_TARGET_DIR = "$path/native/target"
    Set-Location native
    cargo build --release --locked -p tequila-game --lib
    if ($LASTEXITCODE) { throw 'Native DLL build failed' }
    cargo build --release --locked -p tequila-game --bin tequila-native
    if ($LASTEXITCODE) { throw 'Program maker build failed' }
    Set-Location ..
    $env:TEQUILA_NATIVE_DIR = "$path/native/target/release"
    $env:CARGO_TARGET_DIR = "$path/target"
    Remove-Item Env:TEQUILA_NATIVE_LIST -ErrorAction SilentlyContinue
    cargo build --release --locked -p larp --bin tequila --features native-pack
    if ($LASTEXITCODE) { throw 'Helper build failed' }
    Copy-Item target/release/tequila.exe huatweni-native.exe
    Get-FileHash huatweni-native.exe
} finally {
    Pop-Location
}
