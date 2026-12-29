# Architecture

Desqu is a set of desktop utilities for Windows: **Vials**, **Workspaces** and **Screenbound**, and the
**Desqu** shell that runs them together. Every app is native Rust with [GPUI](https://www.gpui.rs) for its
windows; there is no WebView.

```
apps/desqu                     the shell: one tray icon, one window (Home, a page per app, Tools, Settings)
apps/vials                     Vials (desktop containers)
apps/workspaces                Workspaces (desktop icons per virtual desktop)
apps/screenbound               Screenbound (fullscreen windows kept in a zone)
apps/screenbound/module        Screenbound's engine (core → engine → platform), used by the app and by Desqu
apps/screenbound/browser-host  native messaging host for the browser add-on
apps/browser-extension         the browser add-on (WXT + Svelte)
crates/vials-core, workspaces-core          pure logic (settings, rules, layout), unit-tested
crates/vials-platform, workspaces-platform  native Windows pieces for each
crates/desqu-desktop     the desktop icon layer: items, hiding, icons; shared between processes
crates/desqu-native-shell  one running copy, tray, autostart, update check, i18n: shared by every app
crates/desqu-ipc         length-prefixed frames over stdio and a named pipe (browser bridge)
```

## One program per app

Each app is its own program. Desqu starts the ones that are on (with `--no-tray-icon`, so there is only
Desqu's icon), opens their windows, shows their state, starts them at sign-in and quits them with itself.
A crash in one does not take the others down: Desqu restarts it. Each app also installs and runs alone.

An app and Desqu read and write the **same settings folder** (`%APPDATA%\io.github.wolfskii.<app>`), so
switching between them loses nothing.

## One running copy

A second launch of an app never runs: it hands its arguments to the first one (`--action=...`, for example
`--action=quit`). Quitting puts back what the app changed: Vials and Workspaces show the desktop items they
hid, Screenbound gives windows their places back.

## The desktop layer

Vials and Workspaces both hide desktop items. `crates/desqu-desktop` lets one process own the desktop at a
time: the first to open it hosts it and serves the other on a pipe; when the host ends, the other takes
over (restoring the old host's journal first). Every hidden item is journaled, so after a crash the next
start puts it back. Details: [desktop-research.md](desktop-research.md).

## Updates

Each app checks a small JSON feed (`https://wolfskii.github.io/Desqu/feeds/<app>/latest.json`) and,
when a newer version is out, links to its installer. Nothing installs by itself. See [releasing.md](releasing.md).

## Platforms

Windows only for now. Platform code lives in the platform crates or under `platform/<os>/` with an
`unsupported` stub, so other backends can be added later; nothing in the docs or UI claims support for
other systems.

## Browser bridge (optional Screenbound add-on)

A browser add-on decides per website how fullscreen video behaves. It talks to the Screenbound engine that
Desqu (or Screenbound alone) runs:

```
extension (MV3, apps/browser-extension)
  │ native messaging, stdio, length-prefixed JSON
desqu-browser-host.exe (apps/screenbound/browser-host, started by the browser)
  │ named pipe \\.\pipe\desqu-browser-bridge (DACL: SYSTEM + owner)
Screenbound engine (bridge/ accepts, engine/browser*.rs handles)
```

- Framing and pipe: `crates/desqu-ipc`. Messages: `bridge/protocol.rs`, mirrored in
  `apps/browser-extension/src/shared/protocol.ts`; the same JSON fixtures test both sides.
- The browser finds the host through per-user manifests and registry keys written by
  `platform/windows/native_host.rs` (`io.github.wolfskii.desqu.browser`). The Screenbound and Desqu
  installers carry the host.
- Only the process that runs the engine serves the pipe.
- Zone mode moves the browser window so its page lands on a zone and clips the tabs away. The window's
  state is journaled before it moves, so a crash gives it back on the next start.

Status and plan: [apps/browser-extension/PLAN.md](../apps/browser-extension/PLAN.md).

## Known risks

- The UI framework (GPUI) is pre-1.0 and made for the Zed editor: expect API changes on an upgrade, and pin the
  version. It has no text input, no accessibility and no shader hook (Vials' liquid glass is computed on the CPU).
- Icons of `.url` shortcuts only load in a single-threaded COM apartment, so they are fetched on a thread of
  their own.
