# Releasing

One release covers the four apps (Desqu, Screenbound, Vials, Workspaces) and the browser add-on. Pushing a
tag `v<version>` runs the **Release** workflow: it builds every installer, publishes one GitHub release with
all of them, and updates each app's feed so installed apps say a new version is out.

## One-time setup (owner)

**GitHub Pages for the feeds.** The feeds live on the `gh-pages` branch. Enable Pages once if it is not on:
Settings → Pages → *Deploy from a branch* → `gh-pages` / `(root)`. Feeds are then at
`https://wolfskii.github.io/Desqu/updates/<app>-gpui/latest.json`.

No signing key is needed: the apps never install an update themselves, they only link to the installer.

## Versions

The four apps share one version (`apps/<app>-gpui/Cargo.toml`; `apps/desqu-gpui` is the source of truth).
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
2. builds each app's installer (`scripts/package-gpui-app.ps1`; Desqu's carries all four programs and the
   browser host) and its feed (`scripts/write-gpui-update-feed.ps1`),
3. builds the add-on's store zips,
4. creates the GitHub release with every installer, the zips and one `SHA256SUMS.txt`,
5. publishes the feeds to `gh-pages` under `updates/<app>-gpui/`, leaving everything else there untouched.

## Building locally

```powershell
task gpui:package APP=desqu        # apps/desqu-gpui/dist/Desqu-GPUI_<version>_x64-setup.exe
pwsh scripts/write-gpui-update-feed.ps1 -App desqu -Tag v0.10.0   # optional: dist/feed/latest.json
```

`package-gpui-app.ps1` finds `makensis.exe` on PATH or in `%ProgramFiles(x86)%\NSIS`. The installer runs
silently with `/S`.

## What users see

- The apps check the feed shortly after start and then daily. A newer version shows in Settings and the
  tray menu with a *Download* link to its installer. Running the installer over an install keeps the
  settings; it quits the running copy first, so desktop items and windows are put back.

## The Tauri builds (0.3.x and older)

Versions up to 0.3.0 were Tauri apps with their own signed updater, reading `updates/<app>/latest.json`
(without `-gpui`). Those feeds are no longer written, so those installs stay at 0.3.0 until the user
installs a GPUI build. Both can be installed side by side (the GPUI builds install as "<App> (GPUI)").
They share the settings folders, so only run one of the two at a time.

## Code signing and SmartScreen

The installers are not Authenticode-signed (no certificate). Windows SmartScreen may warn on first run
("Windows protected your PC": *More info → Run anyway*).

## Undoing a release

Delete the GitHub release and tag, and revert the apps' `latest.json` on `gh-pages` (or publish a fixed
version). Apps only move forward, so a bad release is fixed by releasing a higher version.
