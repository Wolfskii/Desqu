# Builds a Desqu app in release mode and packs it into a per-user installer with NSIS.
#   pwsh scripts/package-app.ps1 -App vials        -> apps/vials/dist/Vials_<version>_x64-setup.exe
#   pwsh scripts/package-app.ps1 -App workspaces | screenbound
#   pwsh scripts/package-app.ps1 -App desqu        (the shell, with Vials, Workspaces and Screenbound inside)
# NSIS is found on PATH, in %ProgramFiles(x86)%\NSIS, or where an old Tauri build downloaded it.
param([Parameter(Mandatory)][ValidateSet('vials', 'workspaces', 'screenbound', 'desqu')][string]$App)
$ErrorActionPreference = 'Stop'
$root = Resolve-Path (Join-Path $PSScriptRoot '..')

# What differs per app: names, how it is started, what else the uninstaller removes, and which other apps
# travel with it.
$apps = @{
    vials       = @{ Display = 'Vials'; Key = 'VialsApp'; Exe = 'vials.exe'; Args = '--live'
                     Menu = 'Software\Classes\DesktopBackground\Shell\DesquVials'; With = @(); Host = $false }
    workspaces  = @{ Display = 'Workspaces'; Key = 'WorkspacesApp'; Exe = 'workspaces.exe'; Args = ''; Menu = ''; With = @(); Host = $false }
    screenbound = @{ Display = 'Screenbound'; Key = 'ScreenboundApp'; Exe = 'screenbound.exe'; Args = ''; Menu = ''; With = @(); Host = $true }
    desqu       = @{ Display = 'Desqu'; Key = 'DesquApp'; Exe = 'desqu.exe'; Args = ''
                     Menu = 'Software\Classes\DesktopBackground\Shell\DesquVials'; With = @('vials', 'workspaces', 'screenbound'); Host = $true }
}
$a = $apps[$App]

$makensis = (Get-Command makensis -ErrorAction SilentlyContinue)?.Source
if (-not $makensis) {
    # Where the NSIS installer puts it, or the copy an old Tauri build downloaded.
    $makensis = @((Join-Path ${env:ProgramFiles(x86)} 'NSIS/makensis.exe'), (Join-Path $env:LOCALAPPDATA 'tauri/NSIS/makensis.exe')) |
        Where-Object { Test-Path $_ } | Select-Object -First 1
}
if (-not $makensis) { throw 'makensis.exe not found: install NSIS (winget install NSIS.NSIS).' }

function Build-App([string]$name) {
    Push-Location (Join-Path $root "apps/$name")
    try {
        cargo build --release
        if ($LASTEXITCODE -ne 0) { throw "cargo build failed for $name" }
    } finally { Pop-Location }
}
$dir = Join-Path $root "apps/$App"
foreach ($name in @($App) + $a.With) { Build-App $name }

$version = (Select-String -Path (Join-Path $dir 'Cargo.toml') -Pattern '^version = "([^"]+)"').Matches[0].Groups[1].Value
$dist = Join-Path $dir 'dist'
New-Item -ItemType Directory -Force $dist | Out-Null
$out = Join-Path $dist "$($a.Display)_${version}_x64-setup.exe"
$nsisArgs = @('/V2', "/DAPP=$($a.Display)", "/DKEY=$($a.Key)", "/DEXEFILE=$($a.Exe)", "/DVERSION=$version",
    "/DEXE=$(Join-Path $dir "target/release/$($a.Exe)")", "/DOUT=$out")
$n = 2
foreach ($name in $a.With) {
    $other = $apps[$name]
    $nsisArgs += "/DEXE$n=$(Join-Path $root "apps/$name/target/release/$($other.Exe)")"
    $nsisArgs += "/DEXEFILE$n=$($other.Exe)"
    $n++
}
# Screenbound's browser integration needs the native messaging host next to it; uninstalling asks
# Screenbound to remove the browser entries first.
if ($a.Host) {
    Push-Location $root
    try {
        cargo build --release -p desqu-browser-host
        if ($LASTEXITCODE -ne 0) { throw 'cargo build failed for desqu-browser-host' }
    } finally { Pop-Location }
    $nsisArgs += "/DEXE$n=$(Join-Path $root 'target/release/desqu-browser-host.exe')"
    $nsisArgs += "/DEXEFILE$n=desqu-browser-host.exe"
    $nsisArgs += '/DUNINSTALL_EXE=screenbound.exe'
    $nsisArgs += '/DUNINSTALL_ARGS=--unregister-browser'
}
if ($a.Args) { $nsisArgs += "/DEXTRA_ARGS=$($a.Args)" }
if ($a.Menu) { $nsisArgs += "/DDESKTOP_MENU_KEY=$($a.Menu)" }
& $makensis @nsisArgs (Join-Path $root 'scripts/nsis/app.nsi')
if ($LASTEXITCODE -ne 0) { throw 'makensis failed' }
Write-Host "Built $out"
