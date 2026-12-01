# Sets one version on every app: Desqu, Screenbound, Vials, Workspaces (apps/<app>-gpui). They move together.
# The browser extension keeps its own version: pass -Extension to set it to the same one.
#   pwsh scripts/bump-version.ps1 -Version 0.10.0 [-Extension]
# An app with a CHANGELOG gets its "## Unreleased" notes moved under the new version.
param(
    [Parameter(Mandatory)][string]$Version,
    [switch]$Extension
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'versions-lib.ps1')

if (-not (Test-SemVer $Version)) { throw "'$Version' is not a semantic version (e.g. 1.2.3 or 1.2.3-rc.1)" }

foreach ($app in Get-Products) {
    foreach ($f in @(Get-VersionFiles -App $app)) {
        $old = Get-FileVersion $f
        Set-FileVersion $f $Version
        Write-Host ("{0,-48} {1} -> {2}" -f $f.Path, $old, $Version)
    }
    Set-ChangelogRelease -App $app -Version $Version
}

if ($Extension) {
    foreach ($f in @(Get-ExtensionVersionFiles)) {
        $old = Get-FileVersion $f
        Set-FileVersion $f $Version
        Write-Host ("{0,-48} {1} -> {2}" -f $f.Path, $old, $Version)
    }
    Set-LockWorkspaceVersions
}

# Each app is its own cargo workspace, and its Cargo.lock records its own version: update only that.
foreach ($app in Get-Products) {
    Push-Location (Join-Path $script:RepoRoot "apps/$app-gpui")
    try { cargo update --workspace 2>&1 | Out-Host } finally { Pop-Location }
}

& (Join-Path $PSScriptRoot 'check-versions.ps1')
Write-Host ''
Write-Host "Next: commit, then tag v$Version (see docs/releasing.md)."
