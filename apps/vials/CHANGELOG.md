# Changelog

All notable changes to Vials. The release workflow publishes the section that matches the version
being released as the release notes and as the in-app update description.

## Unreleased

## 0.11.0

- The program, folder and Start menu entry are now simply called Vials (no more "GPUI"). Updating replaces the old
  install and keeps your settings and startup choice.

## 0.10.0

- Steam vials: "New Steam vial here..." shows your installed games or any of your Steam collections as box art
  (the cover Steam has cached for each game). Double-click starts the game; games you do not have installed carry
  a small download mark. The vial follows Steam: new games and changed collections appear by themselves. Dynamic collections
  (filters Steam works out itself) are not offered.
- Drag a game out of Steam's library onto a vial: it becomes a shortcut that starts the game, and the vial shows box art. Delete in its right-click menu takes it out of the vial again.
- "Only installed games" (right-click a Steam vial, or any vial showing box art) leaves out the games that are not installed.
- Any vial can show Steam game shortcuts as box art: Look... > Steam games as box art, then drag the games' shortcuts in.
- Game covers are drawn as tilted boxes with a spine (or flat: Settings > Game covers, or per vial in Look...).
  Under the pointer a cover lifts a little, and a box turns toward you. A selected game stays up, with a glow
  in the accent colour, instead of a box around it.
- Vials with more items than fit can be scrolled.
- Fixed: empty window frames could appear on the desktop after a monitor was unplugged or went to sleep.
- Fixed: hidden vials no longer stay on screen after a monitor was unplugged or went to sleep.

## 0.9.1

- Vials stay under your app windows when you click them, like the desktop itself.
- Clicking elsewhere (the desktop, an app, another vial) deselects the items you selected.
- The "Drop here" hint no longer stays on after a drag ends somewhere else.
- Vials come back after a restart even when Windows renumbers the monitors.

## 0.3.0

- Right-click an icon in a vial: Explorer's own context menu for that file, folder or shortcut
  (Shift for the extended one) instead of the web view's browser menu.
- Windows 11 build 26300 (October 2026 updates) pulls icons that were moved off-screen back onto the
  desktop, so items in a vial stayed visible next to it. Items in a vial are now hidden by giving the
  file the hidden attribute instead (nothing else about it changes; Windows' "Show hidden files" must
  be off): the desktop stays Windows' own, with its own menus, drag and drop and icon placement. The
  mark is removed when an item leaves its vial, when Vials stops, and after a crash at the next start.
- New setting "Draw the whole desktop in Vials" (off by default): Windows' own desktop icons are
  switched off, as "View, Show desktop icons" does, and a built-in "Desktop" vial shows every item in
  no other vial. For people who have hidden files shown.

## 0.1.0

- First release: Fences-style desktop vials. Drag a box on the empty desktop to create one, drag
  icons into it, auto-sort rules, items hidden from the loose desktop and always restored (also
  after a crash), in-app updates.
