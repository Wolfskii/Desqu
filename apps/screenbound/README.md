# Screenbound

<p align="center">
  <img src="assets/logo.webp" alt="Screenbound" width="160" />
</p>

<p align="center">
  <a href="https://www.buymeacoffee.com/wolfskii">
    <img src="../../assets/buymeacoffee-button.png" alt="Buy me a coffee" height="50" />
  </a>
</p>

<p align="center"><strong>Make fullscreen mean fullscreen <em>inside the part of the screen you choose</em>.</strong></p>

Fullscreen on an ultrawide is mostly wasted space. A 16:9 video stretched across a 32:9 monitor
ends up as a small picture between two huge black bars, and your chat, notes and music are hidden
behind it.

Screenbound fixes that. When an app goes fullscreen, it stays in the area you picked. Everything
else stays visible next to it.

## Why you'll like it

- **No more black bars.** Fit fullscreen video to a 16:9 area and use the rest of the monitor for
  other things.
- **Keep your side apps visible.** Discord, Spotify, a stream chat or a guide stays on screen while
  the video, game or slideshow plays.
- **Just press fullscreen.** Double-click the video, press F11 or hit the fullscreen button like you
  always do. Screenbound handles the rest.
- **Real fullscreen, not an overlay.** It moves the app's actual window: no picture-in-picture, no
  capture, no lag.
- **Works with PowerToys FancyZones.** Already snap windows with Microsoft PowerToys FancyZones?
  Snap an app into a zone, go fullscreen, and it fills that same FancyZones zone. No extra setup.
- **You choose which apps.** Turn it on for browsers and media players and leave games or anything
  else alone.
- **Undoes itself.** Exit fullscreen or quit Screenbound and every window goes back to where it was.

## Who it's for

- **Ultrawide and super-ultrawide owners** (21:9, 32:9) who want videos to fill one area instead of
  the whole monitor.
- **Streamers and multitaskers** who want a big video or preview plus chat and tools beside it.
- **Anyone with a large display** who likes fullscreen but doesn't want it to take over the whole
  screen.

## How it works

1. **Draw a zone.** Drag it out on a preview of your monitor, pick a preset, or type an exact size
   in **percent** (scales with any resolution) or **pixels** (e.g. exactly 3840 × 2160).
2. **Choose your apps.** Turn apps on in the **Apps** tab, or sort them into **Groups** like
   "Browsers" or "Media" and turn a whole group on at once.
3. **Go fullscreen as usual.** The app fills your zone instead of the whole monitor. Leave
   fullscreen and it goes back to normal.

Screenbound runs quietly in the system tray, reacts only when windows change (it doesn't poll in
the background), and keeps your settings across updates. Turn on **Start with system** in Settings if
you want it ready from sign-in without opening the window.

## What to expect

**You may see a brief fullscreen flash.** When you hit fullscreen, the app still asks Windows for
real fullscreen first. Screenbound only finds out *after* that and then moves the window into your
zone. That tiny gap can look like a quick flicker of the monitor filling up before it snaps into
place.

**Why we can't remove it (yet).** Screenbound works from the outside: it watches window changes
and resizes the real window. It does not run inside the app or block Windows from honouring a
fullscreen request. To shrink the window, the app has to enter fullscreen first so we know it
happened. We apply the zone as fast as we can; on most setups the flash is very short.

## Install

Download `Screenbound-GPUI_<version>_x64-setup.exe` from a release and run it. It installs for your user only
(no administrator rights) into `%LOCALAPPDATA%\Programs\Screenbound GPUI`; uninstall it from Windows' app list.
Windows SmartScreen may warn on first run because the installer is not code-signed
(*More info → Run anyway*). It is also part of [Desqu](../desqu-gpui/README.md).

Windows 10/11. Settings live in
`%APPDATA%\io.github.wolfskii.screenbound` and survive reinstalls unless you check **Delete app data** when
uninstalling.

## Build from source

Prerequisites: Rust (stable, MSVC), [Task](https://taskfile.dev), and [NSIS](https://nsis.sourceforge.io) for
the installer. The app is `apps/screenbound-gpui`; the engine it runs is the library in `module/`. From the
repository root (see [README](../../README.md)):

```powershell
task gpui:screenbound                 # run locally
task gpui:ci                          # tests and clippy for every app
task gpui:package APP=screenbound     # installer into apps/screenbound-gpui/dist/
```

## Upgrading from ScreenBound 0.1.0

See [the migration guide](../../docs/migration-screenbound.md). Your settings are copied automatically.

## Docs

- [AGENTS.md](AGENTS.md) — Screenbound architecture and engineering rules
- [PLAN.md](PLAN.md) — status, decisions, limitations
- [docs/fullscreen-research.md](docs/fullscreen-research.md) — observed native behavior
- [docs/manual-testing.md](docs/manual-testing.md) — test procedures
