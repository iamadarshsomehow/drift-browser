# Drift on Linux and Android

**Version 1:** Windows, then Android. **Version 2:** Linux.

## Shared
`src/address.rs`, `keys.rs`, `prefs.rs`, `scripts.rs` and `store.rs` contain no Windows calls. The interface in `ui/` talks to its host only through `chrome.webview`, so another host needs a small shim. `data/settings.json` describes every setting; each host lists the ids it really implements.

## Linux
- GTK 4.14 and WebKitGTK 6.0 (2.52), crates `gtk4` 0.11 (feature `v4_14`, which `webkit6` needs) and `webkit6` 0.6.
- Ubuntu 24.04 packages: `libwebkitgtk-6.0-dev build-essential pkg-config`; `xvfb` for tests.
- Proven: a transparent interface view in a `GtkOverlay` above a page view with rounded corners. **Not proven:** passing clicks through the clear parts of the interface to the page.
- WebKitGTK takes no browser extensions. Ad blocking has to use WebKit content filters.

## Android
- Kotlin host, Android Gradle plugin 9.1.0, Gradle 9.3.1, JDK 21, compile SDK 36.1, minimum Android 10, `androidx.webkit` 1.14.0.
- Proven: the test app builds, installs, opens and loads a page on an Android 14 emulator with WebView 113.
- Testing: an Android 14 emulator, run with `-no-window -no-audio`, driven with `adb`.
- Android's WebView takes no extensions. Ad blocking has to filter requests in the app.
