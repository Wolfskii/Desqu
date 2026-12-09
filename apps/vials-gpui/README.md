# Vials

Tidy desktop containers for Windows, in the spirit of Stardock Fences. A **vial** is a named,
semi-transparent box on your desktop that holds shortcuts, files and folders. Items you drop into a
vial disappear from the loose desktop and live in the vial instead; take them out (or quit Vials)
and they come back exactly where they were.

## What it does

- **Make one right on the desktop.** Drag a selection box over empty desktop space (the same
  gesture you use to select icons). If it selects nothing, a small menu pops up at the cursor:
  *Create vial here*. The vial appears exactly where you dragged. Turn this off in Settings.
- **Or right-click the desktop.** *Create vial here* in the desktop's right-click menu makes a vial
  with its corner where you clicked (Windows 11: under *Show more options*). The entry exists only
  while Vials runs.
- **Drag icons in and out like Explorer.** Drag shortcuts, files and folders from the desktop onto a
  vial. Drag one out of a vial and drop it on the desktop (it lands where you drop it), on another
  vial, or in a folder: it is a normal Windows drag with the icon under the cursor; Ctrl, Shift and
  Alt choose copy, move or shortcut, Esc cancels. Click a vial's name on the desktop to rename it.
- **Vials on the desktop.** Drag the title bar to move one, collapse it to just its title, double
  click an item to open it, press × to take an item out. Vials sit below your other windows and
  never take focus or show up in Alt+Tab.
- **Your files are never moved.** Items stay in your Desktop folders. A vial only refers to them
  and hides them on the desktop view (parked off-screen, always put back on exit, also after a
  crash: the next start restores them).
- **Auto-sort rules.** Optional rules (by extension, kind or name pattern) send new desktop items
  to a vial. Items you took out by hand are remembered and not sorted again.
- **Steam vials.** *New Steam vial here...* shows your installed Steam games, or one of your Steam collections
  (Favorites, tags, your own), as box art. Double-click starts a game; games you do not have installed carry
  a small download mark. It reads what Steam keeps on this PC (library, collections, cached covers) and changes nothing of
  Steam's. Any other vial can show Steam game shortcuts as box art too (*Look... > Steam games as box art*). Right-click such a vial for *Only installed games*.
- **Works alone or inside Desqu.** The standalone app and [Desqu](../desqu-gpui/README.md) share the
  same settings; only one of them runs at a time.

Windows 10/11. Windows only for now.

## The Vials window

It only lists your vials (name and delete), the sort rules and the settings. There is no list of
all desktop items: icons go into a vial by dragging them there.

## Looks

Settings has a *Look of vials* choice: **Glass** (default; blurred desktop behind the vial, rounded
corners, light edges) or **Classic** (a plain dark panel). Glass has two knobs: *Glass blur* (Frosted =
Windows acrylic, Clear = plain blur without grain) and *Glass tint* (0 clearest to 100 nearly solid,
default 20). Changing any of them restyles the open vials in place.

## Known limits

- Vials start empty: nothing is created until you make a vial.
- The drag-a-box gesture needs a system-wide mouse hook that only looks at left-button presses and
  releases that start on the desktop icon view. It works only while Vials is on.

- Hiding uses the desktop's own icon view. It is verified on this project's test machine only;
  see [docs/desktop-research.md](docs/desktop-research.md) for what was observed and what was not.
- The desktop view takes about 4 seconds to notice a new file, so a new item can flash on the
  desktop before it moves into its vial.

## Develop

```powershell
task vials                 # run on your real desktop (vial items come back on quit)
task ci                    # tests and clippy for every app
task package APP=vials     # installer into apps/vials-gpui/dist/
```

End-to-end checks (temp configs; they refuse to run over a real install) are in `spikes/gpui-vials/*.ps1`.
How the desktop layer works: [docs/desktop-research.md](../../docs/desktop-research.md).
