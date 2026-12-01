# Fails when any app's version differs from the shared version, or when a release tag does not match it.
# The shared version is the one in apps/desqu-gpui/Cargo.toml. A browser-v<version> tag is checked against
# the browser extension's own version instead.
#   pwsh scripts/check-versions.ps1
#   pwsh scripts/check-versions.ps1 -Tag v0.9.0
#   pwsh scripts/check-versions.ps1 -Tag browser-v0.3.1
param(
    # Accepted for compatibility with release.yml; every product is always checked.
    [string]$App,
    [string]$Tag
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'versions-lib.ps1')

$files = @()
foreach ($app in Get-Products) { $files += @(Get-VersionFiles -App $app) }

$truth = Get-FileVersion (Get-VersionFiles -App 'desqu' | Select-Object -First 1)
$extension = Get-FileVersion (Get-ExtensionVersionFiles)
Write-Host ("     {0,-48} {1} (its own version)" -f 'apps/browser-extension/package.json', $extension)
$bad = @()
foreach ($f in $files) {
    $v = Get-FileVersion $f
    $mark = if ($v -eq $truth) { 'ok  ' } else { 'FAIL'; $bad += $f.Path }
    Write-Host ("{0} {1,-48} {2}" -f $mark, $f.Path, $v)
}

if ($Tag) {
    if ($Tag -notmatch '^(?<product>(?:desqu|screenbound|vials|workspaces|browser)-)?v(?<version>.+)$') {
        $bad += "tag:$Tag"
        Write-Host "FAIL tag '$Tag' is not [<product>-]v<version>"
    } else {
        $want = if ($Matches['product'] -eq 'browser-') { $extension } else { $truth }
        if ($Matches['version'] -ne $want) {
            $bad += "tag:$Tag"
            Write-Host "FAIL tag '$Tag' does not match $want"
        } else {
            Write-Host "ok   tag '$Tag' matches $want"
        }
    }
}

if ($bad.Count -gt 0) {
    Write-Error "Version mismatch (shared version $truth): $($bad -join ', ')"
    exit 1
}
Write-Host "All products are $truth."
