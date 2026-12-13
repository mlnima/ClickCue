[CmdletBinding()]
param([int]$Jobs = 2)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'dev.ps1') -PrepareOnly
$project = (Get-Location).Path
$flags = @('-C', 'target-feature=+crt-static')
foreach ($mapping in @(@($env:USERPROFILE, '/user'), @($project, '/clickcue'))) {
    $flags += '--remap-path-prefix'
    $flags += $mapping -join '='
    $flags += '--remap-path-prefix'
    $flags += $mapping[0].Replace('\', '/') + '=' + $mapping[1]
}
$env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]31
$env:CARGO_BUILD_JOBS = [string]$Jobs
$env:CMAKE_BUILD_PARALLEL_LEVEL = [string]$Jobs
. (Join-Path $PSScriptRoot 'vision-env.ps1') -StaticCrt
cargo build --locked --release --bin clickcue --target x86_64-pc-windows-msvc
if ($LASTEXITCODE -ne 0) { throw 'Windows release compilation failed.' }
New-Item 'target/release' -ItemType Directory -Force | Out-Null
Copy-Item 'target/x86_64-pc-windows-msvc/release/clickcue.exe' 'target/release/clickcue.exe' -Force
& (Join-Path $PSScriptRoot 'package.ps1')
