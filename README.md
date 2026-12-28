<div align="center">

<img src="assets/drift.png" width="112" alt="Drift icon: three neon blue waves">

# Drift

**A small, quiet web browser for Windows, Linux and Android.**<br>
Your tabs stay to the side. The page gets the rest.

[![Licence: MIT](https://img.shields.io/badge/licence-MIT-00aeff)](LICENSE)
![Windows 10 and 11](https://img.shields.io/badge/Windows-10%20%7C%2011-0a122c)
![Linux with GTK 4.14](https://img.shields.io/badge/Linux-GTK%204.14%2B-0a122c)
![Android 10 or newer](https://img.shields.io/badge/Android-10%2B-0a122c)
![Made with Rust and Kotlin](https://img.shields.io/badge/made%20with-Rust%20%2B%20Kotlin-0a122c)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/home-dark.png">
  <img src="docs/images/home-light.png" width="860" alt="A new tab in Drift, with pinned sites and tabs in a column on the left">
</picture>

</div>

## What it does

- **Keeps out of the way.** Tabs and pinned sites sit in a column you can resize, fold to icons or hide completely.
- **Blocks ads and trackers.** On Windows with [uBlock Origin Lite](https://github.com/uBlockOrigin/uBOL-home), on Linux and Android with a simpler built-in list.
- **Shows where you really are.** The address always belongs to the page on screen, and plain http says "Not secure".
- **Stays light.** The Windows program is 1.3 MB, because it uses the web engine Windows already has.
- **Helps you read and watch.** Reading mode, floating video (not on Linux), and a tool for hiding anything on a page.
- **Is yours to set up.** Themes, tab behaviour, search engines, privacy, and every keyboard shortcut.

| A page | Settings |
|---|---|
| ![A page in the dark theme](docs/images/page-dark.png) | ![The Settings page](docs/images/settings-dark.png) |

## On your phone

| A page | Tabs | Settings | New tab |
|---|---|---|---|
| ![A page](docs/images/android-page.png) | ![The tab list](docs/images/android-tabs.png) | ![Settings](docs/images/android-settings.png) | ![A new tab](docs/images/android-home.png) |

## Download

Everything is on the [latest release](../../releases/latest).

- **Windows:** get `Drift-1.0.0-windows-x64.zip`, unzip it, and open `drift.exe`. Nothing is installed. It is made for Windows 11, and should work on Windows 10 with the [WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/). Windows may warn about an unknown publisher, because Drift is not signed with a paid certificate.
- **Linux (64-bit Intel or AMD):** on Ubuntu 24.04 or Debian 13, get `Drift-1.0.0-linux-amd64.deb` and run `sudo apt install ./Drift-1.0.0-linux-amd64.deb`. On other systems, get the `.tar.gz`, unpack it, and run `bin/drift`; it needs GTK 4.14 and WebKitGTK 6.0.
- **Android 10 or newer:** get `Drift-1.0.0-android.apk` and open it on your phone. Android asks you to allow installing apps from your browser first, because Drift is not on the Play Store. It has been tested on Android 14, in an emulator.

## Good to know

- Drift does not update itself. Get new versions from this page.
- Some sites, Google among them, may refuse sign-in inside smaller browsers like this one.
- There are no bookmarks, saved passwords, private windows or sync yet.
- The Linux version is new. It has been tested on Ubuntu 24.04 under X11, on a virtual screen, and not yet on Wayland or a real desktop.

## Build it yourself

<details>
<summary><b>Windows</b></summary>

You need [Rust](https://rustup.rs) with the `x86_64-pc-windows-gnu` toolchain, [w64devkit](https://github.com/skeeto/w64devkit) on your `PATH`, and the WebView2 Runtime (part of Windows 11).

```powershell
powershell -ExecutionPolicy Bypass -File scripts\build.ps1
```

The script downloads the ad blocker, checks its fingerprint, and puts everything in `dist`. Drift keeps its data in `%LOCALAPPDATA%\Drift`.

</details>

<details>
<summary><b>Linux</b></summary>

You need [Rust](https://rustup.rs), GTK 4.14 and WebKitGTK 6.0 (2.44 or newer). On Ubuntu 24.04 or Debian 13:

```sh
sudo apt install libwebkitgtk-6.0-dev build-essential pkg-config dpkg-dev
scripts/build-linux.sh
sudo apt install ./dist/Drift-1.0.0-linux-amd64.deb
```

On other systems, use the `.tar.gz` in `dist`: unpack it and run `bin/drift`. Drift keeps its data in `~/.local/share/drift`.

</details>

<details>
<summary><b>Android</b></summary>

See [android/README.md](android/README.md).

</details>

How it all fits together: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## Credits and licence

Drift is [MIT licensed](LICENSE).

Its look, its settings and parts of its code are adapted from **[Search](https://github.com/driceroland/Search)**, a lovely browser for the Mac by Office Commun, also MIT. Drift is a separate project with its own name and icon, and is not made or endorsed by them. The full notices are in [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
