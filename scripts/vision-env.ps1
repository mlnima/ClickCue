[CmdletBinding()]
param([switch]$StaticCrt)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'vision-llvm.ps1')
$mode = if ($StaticCrt) { 'static' } else { 'dynamic' }
$argsForVision = @((Join-Path $PSScriptRoot 'vision-prepare.js'))
if ($StaticCrt) { $argsForVision += '--static-crt' }
node @argsForVision
if ($LASTEXITCODE -ne 0) { throw 'OpenCV development preparation failed.' }
$prefix = Join-Path (Split-Path -Parent $PSScriptRoot) ".cache/vision/install-$mode"
$libraries = @(Get-ChildItem -LiteralPath $prefix -Recurse -Filter 'opencv_*.lib')
if ($libraries.Count -ne 2) { throw 'OpenCV core and imgproc static libraries are missing.' }
$libraries += @(Get-ChildItem -LiteralPath $prefix -Recurse -Filter 'zlib*.lib')
$env:OPENCV_LINK_PATHS = ($libraries.DirectoryName | Select-Object -Unique) -join ','
$env:OPENCV_LINK_LIBS = ($libraries | ForEach-Object { 'static=' + $_.BaseName }) -join ','
$env:OPENCV_INCLUDE_PATHS = Join-Path $prefix 'include'
