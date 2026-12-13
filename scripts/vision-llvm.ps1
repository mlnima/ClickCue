[CmdletBinding()]
param()

$ErrorActionPreference = 'Stop'
if (Get-Command clang -CommandType Application -ErrorAction SilentlyContinue) { return }
if ($env:CLANG_PATH -and (Test-Path -LiteralPath $env:CLANG_PATH)) { return }
$cache = Join-Path (Split-Path -Parent $PSScriptRoot) '.cache/vision'
$prefix = Join-Path $cache 'llvm'
$binary = Join-Path $prefix 'bin/clang.exe'
if (-not (Test-Path -LiteralPath $binary)) {
    $archive = Join-Path $cache 'llvm-20.1.2.tar.xz'
    New-Item -ItemType Directory -Force -Path $prefix | Out-Null
    if (-not (Test-Path -LiteralPath $archive)) {
        $base = 'https://github.com/llvm/llvm-project/releases/download/llvmorg-20.1.2'
        $file = 'clang+llvm-20.1.2-x86_64-pc-windows-msvc.tar.xz'
        Invoke-WebRequest "$base/$file" -OutFile $archive
    }
    $hash = '8E771A685CD718303EA0D632A8A95AD7B3CB17068F3952FBEFA64A77290324D8'
    if ((Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash -ne $hash) {
        throw 'LLVM archive checksum mismatch.'
    }
    $folder = 'clang+llvm-20.1.2-x86_64-pc-windows-msvc'
    tar -xf $archive -C $prefix --strip-components 1 "$folder/bin/clang.exe" `
        "$folder/lib/clang/20/include"
    if ($LASTEXITCODE -ne 0) { throw 'Clang extraction failed.' }
}
$env:CLANG_PATH = $binary
