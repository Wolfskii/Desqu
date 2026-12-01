# Desqu

One app for a growing set of small Windows utilities. Turn each one on or off from a single place,
choose which ones start with Windows, and keep everything in one tray icon.

## What it does

- **One window, many apps.** The Home page has a card per utility with an on/off switch, a
  *Start with system* switch and an *Open* button. A master switch starts all of them with Windows.
- **Start with system needs the app to be on.** The switch is disabled while an app is off, and
  turning an app off clears it.
- **Truly off means off.** Turning an app off stops it completely: no background threads, no hooks,
  and anything it changed (for example constrained windows) is put back.
- **Shares settings with the standalone apps.** If you also have an app installed on its own
  (for example Screenbound), both read the same settings. Only one of them runs at a time; if the
  standalone copy is running, Desqu offers to take over from it.
- **One tray icon.** Show Desqu, switch apps on and off, pause or release Screenbound's windows,
  check for updates, exit.
- **Updates** are checked shortly after start and then daily; a new version links to its download.

## Apps

| App | What it does | Status |
| --- | --- | --- |
| [Screenbound](../screenbound/README.md) | Keeps fullscreen windows inside a zone of your monitor | Included |
| [Vials](../vials-gpui/README.md) | Desktop containers for shortcuts, apps and folders | Included |
| [Workspaces](../workspaces-gpui/README.md) | Desktop icons that belong to a virtual desktop | Included |

Each app is its own program (`vials-gpui.exe`, `workspaces-gpui.exe`, `screenbound-gpui.exe`) that Desqu
starts, so a crash in one does not take the others down. Windows 10/11. Windows only for now.

## Install

Download `Desqu-GPUI_<version>_x64-setup.exe` from a release and run it. It installs for your user only
(no administrator rights) into `%LOCALAPPDATA%\Programs\Desqu GPUI`; uninstall it from Windows' app list.
Windows SmartScreen may warn on first run because the installer is not code-signed
(*More info → Run anyway*). The installer carries all four programs.

## Where things are stored

| What | Where |
| --- | --- |
| Which apps are on, and which start with Windows | `%APPDATA%\io.github.wolfskii.desqu\modules.json` |
| Desqu's own settings (start minimized, close to tray, updates) | `%APPDATA%\io.github.wolfskii.desqu\shell.json` |
| An app's own settings (e.g. Screenbound's zones) | the standalone app's folder, e.g. `%APPDATA%\io.github.wolfskii.screenbound` |

Uninstalling a standalone app with **Delete app data** checked removes the settings Desqu shares
with it.

## Build from source

Prerequisites: Rust (stable, MSVC), [Task](https://taskfile.dev), and [NSIS](https://nsis.sourceforge.io) for
the installer. From the repository root:

```powershell
task dev                      # build the four apps and run Desqu with them, no install
task gpui:package APP=desqu   # installer into apps/desqu-gpui/dist/
```

See [../../docs/architecture.md](../../docs/architecture.md) for how the pieces fit together and
[../../docs/releasing.md](../../docs/releasing.md) for releases.
