# Copies the Vials, Workspaces and Screenbound programs next to desqu.exe, where Desqu looks for
# them. Build output only (ignored by git). Used by `task desqu`.
$ErrorActionPreference = 'Stop'
$apps = Join-Path $PSScriptRoot '..\apps'
foreach ($name in 'vials', 'workspaces', 'screenbound') {
    Copy-Item (Join-Path $apps "$name\target\release\$name.exe") (Join-Path $apps 'desqu\target\release') -Force
}
