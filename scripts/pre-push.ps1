# The checks GitHub would run, before a push leaves this machine (called by .githooks/pre-push).
#   - every app has the same version (and a pushed release tag matches it),
#   - the workflow files are valid and call scripts that exist,
#   - `task ci`: type check, tests and clippy (same as the CI workflow). Skip it with SKIP_CI=1.
# git passes the refs being pushed on stdin: "<local ref> <local sha> <remote ref> <remote sha>".
$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')

function Fail([string]$why) { Write-Host "pre-push: $why" -ForegroundColor Red; exit 1 }

$tags = @()
foreach ($line in @($input)) {
    $parts = "$line" -split ' '
    if ($parts.Count -ge 3 -and $parts[2] -like 'refs/tags/*') { $tags += $parts[2] -replace '^refs/tags/', '' }
}

Write-Host '== versions' -ForegroundColor Cyan
& pwsh -NoProfile -File scripts/check-versions.ps1
if ($LASTEXITCODE -ne 0) { Fail 'the apps do not share one version (pwsh scripts/bump-version.ps1 -Version X.Y.Z)' }
foreach ($tag in $tags) {
    & pwsh -NoProfile -File scripts/check-versions.ps1 -Tag $tag
    if ($LASTEXITCODE -ne 0) { Fail "tag $tag does not match the version in the repository (bump it, commit, then tag)" }
}

Write-Host '== workflows' -ForegroundColor Cyan
foreach ($wf in Get-ChildItem .github/workflows -Filter *.yml) {
    $text = Get-Content -Raw $wf.FullName
    if ($text -match "`t") { Fail "$($wf.Name) contains a tab (YAML forbids them)" }
    foreach ($m in [regex]::Matches($text, 'scripts/[\w./-]+\.(?:ps1|js|nsi)')) {
        if (-not (Test-Path $m.Value)) { Fail "$($wf.Name) uses $($m.Value), which does not exist" }
    }
}
$yaml = Get-Command ConvertFrom-Yaml -ErrorAction SilentlyContinue
if ($yaml) {
    foreach ($wf in Get-ChildItem .github/workflows -Filter *.yml) {
        try { Get-Content -Raw $wf.FullName | ConvertFrom-Yaml | Out-Null } catch { Fail "$($wf.Name) is not valid YAML: $_" }
    }
}
if (Get-Command actionlint -ErrorAction SilentlyContinue) {
    & actionlint
    if ($LASTEXITCODE -ne 0) { Fail 'actionlint found problems in the workflows' }
}

if ($env:SKIP_CI -eq '1') { Write-Host 'pre-push: SKIP_CI=1, not running task ci' -ForegroundColor Yellow; exit 0 }
Write-Host '== task ci' -ForegroundColor Cyan
& task ci
if ($LASTEXITCODE -ne 0) { Fail 'task ci failed: GitHub would fail the same way' }
Write-Host 'pre-push: all good' -ForegroundColor Green
