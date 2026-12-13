[CmdletBinding()]
param([switch]$PrepareOnly)

$ErrorActionPreference = 'Stop'
$project = Split-Path -Parent $PSScriptRoot
Set-Location -LiteralPath $project
if (-not $env:INCLUDE) {
    $locator = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
    $tools = 'Microsoft.VisualStudio.Component.VC.Tools.x86.x64'
    $vs = & $locator -latest -products '*' -requires $tools -property installationPath
    if (-not $vs) { throw 'Install Visual Studio C++ desktop build tools and the Windows SDK.' }
    Import-Module (Join-Path $vs 'Common7\Tools\Microsoft.VisualStudio.DevShell.dll')
    Enter-VsDevShell -VsInstallPath $vs -SkipAutomaticLocation -DevCmdArguments '-arch=x64'
}
if (-not (Get-Command cargo.exe -CommandType Application -ErrorAction SilentlyContinue)) {
    $cargoHomes = @($env:CARGO_HOME, (Join-Path $env:USERPROFILE '.cargo'))
    $cargoBin = $cargoHomes | Where-Object { $_ } | ForEach-Object { Join-Path $_ 'bin' } |
        Where-Object { Test-Path -LiteralPath (Join-Path $_ 'cargo.exe') -PathType Leaf } |
        Select-Object -First 1
    if (-not $cargoBin) {
        throw 'Cargo was not found. Install stable Rust with rustup or add its bin folder to PATH.'
    }
    $env:Path = "$cargoBin;$env:Path"
}
if (-not $env:BINDGEN_EXTRA_CLANG_ARGS) {
    $includes = $env:INCLUDE.Split(';', [StringSplitOptions]::RemoveEmptyEntries)
    $env:BINDGEN_EXTRA_CLANG_ARGS = ($includes | ForEach-Object { '-I"' + $_ + '"' }) -join ' '
}
$clang = Get-Command clang -ErrorAction SilentlyContinue
if (-not $env:LIBCLANG_PATH -and $clang) {
    $bin = Split-Path -Parent $clang.Source
    if (Test-Path -LiteralPath (Join-Path $bin 'libclang.dll')) { $env:LIBCLANG_PATH = $bin }
}
if (-not $env:LIBCLANG_PATH) {
    $package = 'libclang.runtime.win-x64'
    $version = '20.1.2'
    $hash = '9ABC7F0A31FF399D5482812B3633A8BE64A21B1770F094822FB9AF9EDDEF1E24'
    $cache = Join-Path $project '.cache\llvm'
    $native = Join-Path $cache 'runtimes\win-x64\native'
    if (-not (Test-Path -LiteralPath (Join-Path $native 'libclang.dll'))) {
        $null = New-Item -ItemType Directory -Force -Path $cache
        $archive = Join-Path $cache 'libclang.zip'
        $base = 'https://api.nuget.org/v3-flatcontainer'
        Invoke-WebRequest "$base/$package/$version/$package.$version.nupkg" -OutFile $archive
        if ((Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash -ne $hash) {
            throw 'The downloaded LLVM package failed verification.'
        }
        Expand-Archive -LiteralPath $archive -DestinationPath $cache -Force
    }
    $env:LIBCLANG_PATH = $native
}
. (Join-Path $PSScriptRoot 'vision-env.ps1')
if (-not $PrepareOnly) {
    cargo.exe run --locked
    exit $LASTEXITCODE
}
