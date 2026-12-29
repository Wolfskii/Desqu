# Releasing

One release covers the four apps (Desqu, Screenbound, Vials, Workspaces) and the browser add-on. Pushing a
tag `v<version>` runs the **Release** workflow: it builds every installer, publishes one GitHub release with
all of them, and updates each app's feed so installed apps say a new version is out.

## One-time setup (owner)

**GitHub Pages for the feeds.** The feeds live on the `gh-pages` branch. Enable Pages once if it is not on:
Settings → Pages → *Deploy from a branch* → `gh-pages` / `(root)`. Feeds are then at
`https://wolfskii.github.io/Desqu/feeds/<app>/latest.json`.

No signing key is needed: the apps never install an update themselves, they only link to the installer.

## Versions

The four apps share one version (`apps/<app>/Cargo.toml`; `apps/desqu` is the source of truth).
The browser add-on has its own version in `apps/browser-extension/package.json`, because the add-on stores
see it.

```powershell
pwsh scripts/bump-version.ps1 -Version 0.10.0              # the four apps (and their Cargo.lock files)
pwsh scripts/bump-version.ps1 -Version 0.10.0 -Extension   # ... and the add-on to the same version
pwsh scripts/check-versions.ps1                            # every app agrees
```

## Making a release

1. Bump the version (above), commit, and merge to `develop`.
2. Tag and push:

   ```powershell
   git tag v0.10.0
   git push origin v0.10.0
   ```

   Or run the **Release** workflow by hand (Actions → Release → *Run workflow*) with the version.

The workflow then:

1. checks that every app's version matches the tag (`scripts/check-versions.ps1`),
2. builds each app's installer (`scripts/package-app.ps1`; Desqu's carries all four programs and the
   browser host) and its feed (`scripts/write-update-feed.ps1`),
3. builds the add-on's store zips,
4. creates the GitHub release with every installer, the zips and one `SHA256SUMS.txt`,
5. publishes the feeds to `gh-pages` under `feeds/<app>/`, and once more under `updates/<app>-gpui/`, where
   versions 0.9 and 0.10 look (without it they would never hear of a newer version), leaving everything else there untouched.

## Building locally

```powershell
task package APP=desqu        # apps/desqu/dist/Desqu_<version>_x64-setup.exe
pwsh scripts/write-update-feed.ps1 -App desqu -Tag v0.10.0   # optional: dist/feed/latest.json
```

`package-app.ps1` finds `makensis.exe` on PATH or in `%ProgramFiles(x86)%\NSIS`. The installer runs
silently with `/S`.

## What users see

- The apps check the feed shortly after start and then daily. A newer version shows in Settings and the
  tray menu with a *Download* link to its installer. Running the installer over an install keeps the
  settings; it quits the running copy first, so desktop items and windows are put back.

## Coming from 0.9 or 0.10

Those versions were installed as "<App> (GPUI)", in `%LOCALAPPDATA%\Programs\<App> GPUI`, with programs named
`<app>-gpui.exe`. The installer closes and removes such an install, keeps its settings, and hands its startup
entry to the new program (`--adopt-startup`). Desqu renames its own settings file and logs at the first start.

## The Tauri builds (0.3.x and older)

Versions up to 0.3.0 were Tauri apps with their own signed updater, reading `updates/<app>/latest.json` (so
nothing may be published there: it expects signed updates). Those installs stay at 0.3.0 until the user installs
a newer version by hand. Uninstall the old one first: both use the same Start menu name and settings folders.

## Code signing and SmartScreen

The installers are not Authenticode-signed (no certificate). Windows SmartScreen may warn on first run
("Windows protected your PC": *More info → Run anyway*).

## Undoing a release

Delete the GitHub release and tag, and revert the apps' `latest.json` on `gh-pages` (or publish a fixed
version). Apps only move forward, so a bad release is fixed by releasing a higher version.
