# Drift on Linux and Android

Windows came first, then Android, then Linux.

## Shared
`src/address.rs`, `keys.rs`, `prefs.rs`, `scripts.rs` and `store.rs` contain no Windows calls. The interface in `ui/` talks to its host only through `chrome.webview`, so another host needs a small shim. `data/settings.json` describes every setting; each host lists the ids it really implements.

## Linux
GTK 4.14 and WebKitGTK 6.0 (2.44 or later), crates `gtk4` 0.11 and `webkit6` 0.6. Built and tested on Ubuntu 24.04 with WebKitGTK 2.52, under Xvfb.

| File | Purpose |
|---|---|
| `src/linux/mod.rs` | startup, single instance, addresses from other apps, jobs run from the main loop |
| `src/linux/browser.rs` | tabs, commands, what the engine reports, downloads, permissions, finding words, the window |
| `src/linux/view.rs` | the interface's web view, and the names of keys |
| `src/linux/blocker.rs` | ad blocking: Android's list of domains as a WebKit content filter |
| `src/linux/suggest.rs` | search suggestions, through libsoup |
| `src/linux/door.rs` | only in builds for tests: runs scripts in the interface and the page |
| `data/settings-linux.json` | words of settings that differ here, laid over `settings.json` |
| `assets/icons-linux.woff2` | the interface's icons under Windows' codes; made by `scripts/linux-icons.py` |

- **Layers:** a `GtkOverlay` holds the card with the pages, and over it the see-through interface. The interface's view is a subclass whose `contains` says no wherever the page shows through, so GTK gives those clicks to the page.
- **Messages** are the same as on Windows. A small script gives the interface a `chrome.webview` over WebKit's message handler. `platform.missing` names the buttons this system can't have.
- **Not here:** tiles, workspaces, private tabs and page pictures, which are only in the Windows host so far (`keys.rs` and `prefs.rs` leave them out); floating video (WebKitGTK has no picture-in-picture), glass, a list of downloads (Ctrl+J opens the folder), and the window's place on screen (only the desktop knows it).
- **Sleeping tabs:** WebKitGTK can't suspend a page, so its view is put away and its Back history kept. The page loads again when shown. Answers to a form are never put away.
- **Whose address it is:** the engine doesn't say which frame a navigation belongs to, so `decide` never redirects one. Click ids are taken out inside the page as a link is clicked, and HTTPS first covers only addresses Drift itself goes to.
- **Scripts Drift runs** count as a click for the engine. Popups from that page are refused for the next seconds unless the user clicks.
- **Sec-GPC** goes only with addresses Drift itself asks for. Pages can always read the signal.
- **Sandbox:** WebKitGTK's own, on by default. Only the tests turn it off, and only when run as root.

Tests: `cargo test`, then the commands at the top of `tests/test_linux.py`. Not tested yet: Wayland, a real graphics card, touch, printing, and video and calls on real sites.

## Android
- Kotlin host, Android Gradle plugin 9.1.0, Gradle 9.3.1, JDK 21, compile SDK 36.1, minimum Android 10, `androidx.webkit` 1.14.0.
- Proven: the test app builds, installs, opens and loads a page on an Android 14 emulator with WebView 113.
- Testing: an Android 14 emulator, run with `-no-window -no-audio`, driven with `adb`.
- Android's WebView takes no extensions. Ad blocking has to filter requests in the app.
