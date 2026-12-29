# Drift on Linux and Android

Windows came first, then Android, then Linux.

## Shared
`src/address.rs`, `keys.rs`, `prefs.rs`, `scripts.rs` and `store.rs` contain no Windows calls. The interface in `ui/` is for Windows, and talks to its host only through `chrome.webview`. Linux and Android draw their own. `data/settings.json` describes every setting; each host lists the ids it really implements.

## Linux
GTK 4.14 and WebKitGTK 6.0 (2.44 or later), crates `gtk4` 0.11 and `webkit6` 0.6. Built and tested on Ubuntu 24.04 with WebKitGTK 2.52, under Xvfb.

| File | Purpose |
|---|---|
| `src/linux/mod.rs` | startup, single instance, addresses from other apps, jobs run from the main loop |
| `src/linux/browser.rs` | tabs, commands, what the engine reports, downloads, permissions, finding words, the window |
| `src/linux/browser/tiling.rs` | tiles and workspaces: the Windows host's rules, with pages placed and the pointer heard GTK's way |
| `src/linux/ui.rs` | the interface, in GTK widgets: menus, questions, notes, the hidden column, where the keyboard is |
| `src/linux/ui/column.rs`, `field.rs`, `settings.rs` | the column of tabs, the address field, Settings |
| `src/linux/ui/parts.rs` | small widgets of our own: icons, the frames the pages are in, tiles' borders |
| `src/linux/ui.css` | how it looks; the colours come from the theme |
| `src/linux/keynames.rs` | the names of keys |
| `src/linux/blocker.rs` | ad blocking: Android's list of domains as a WebKit content filter |
| `src/linux/suggest.rs` | search suggestions, through libsoup |
| `src/linux/door.rs` | only in builds for tests: says what the interface shows, and runs scripts in the page |
| `data/settings-linux.json` | words of settings that differ here, laid over `settings.json` |
| `assets/icons-linux.txt` | outlines of the interface's icons, under Windows' codes; made by `scripts/linux-icons.py` |

- **Layers:** a `GtkOverlay` holds the pages, each in a `Frame` that cuts it to its rounded place, and over them the parts of the interface, each only as big as it looks.
- **Tiles:** a page gets its new size at once, and only its frame glides there. An event controller above all views hears the pointer first, and keeps what pulls a border or, with Alt, moves a page. Over a border an empty box (`veil`) takes the pointer, because web views set cursors of their own. Many desktops keep Ctrl+Alt+arrows and Alt with the mouse, so going to a tile has second keys (`go!` in `keys.rs`).
- **Memory:** no web engine runs until a page opens, and it goes 12 seconds after the last one. WebKit keeps the processes of closed and sleeping pages for their sites to come back, so `end_spares` ends them. Without a card (`has_graphics_card`) GTK draws with cairo and never loads the driver; pages still use it, for WebGL and video. `context` has big pages give back what they can do without. Measured without a card, as proportional set size: 45 MB empty (225 before, with the interface as a web page); five sites 1,080 MB just opened, 290 once the four unseen ones sleep.
- **Private tabs** share a network session kept in memory, dropped with the last of them.
- **Page pictures** come from the engine's own snapshot, which refuses very long pages.
- **Messages** are the same as on Windows, passed straight to the widgets (`Ui::hear`) and back (`App::command`).
- **Not here:** floating video (WebKitGTK has no picture-in-picture), glass, a list of downloads (Ctrl+J opens the folder), and the window's place on screen (only the desktop knows it).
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
