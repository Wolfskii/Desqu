# Build instructions (for Mozilla add-on reviewers)

Screenbound Companion is built with WXT (Vite) and Svelte 5, then minified by Vite.

Requirements
- Any OS (tested on Windows 11)
- Node.js 22.x (tested with 22.17.0) and npm 11.x (tested with 11.6.0)

Steps (run in the folder that contains this file)
1. `npm ci`
2. `npx wxt zip -b firefox --mv3`

Output
- `.output/screenbound-companion-<version>-firefox.zip` is the package uploaded to AMO.
- `.output/firefox-mv3/` holds the unpacked files.

`package-lock.json` pins every dependency. The extension makes no network requests.
The `innerHTML` validator warning comes from the Svelte runtime (it sets `innerHTML` on a
`<template>` element with compile-time strings); the extension's own code never uses it.
