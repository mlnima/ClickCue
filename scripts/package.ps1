[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'dev.ps1') -PrepareOnly
$binary = 'target/release/clickcue.exe'
$dependencies = & dumpbin /nologo /dependents $binary
if ($LASTEXITCODE -ne 0) { throw 'Could not inspect the executable dependencies.' }
if ($dependencies -match '(?i)(vcruntime|msvcp|concrt|ggml|whisper).*\.dll') {
    throw 'Build with scripts/release.ps1 before packaging the standalone executable.'
}
$dest = New-Item 'target/packages' -ItemType Directory -Force
$executable = Join-Path $dest 'ClickCue-windows-x64.exe'
Copy-Item -LiteralPath $binary -Destination $executable -Force
Get-Item -LiteralPath $executable | Select-Object Name, Length
Get-FileHash -LiteralPath $executable -Algorithm SHA256
