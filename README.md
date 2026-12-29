<div align="center">

<img src="assets/drift.png" width="112" alt="Drift icon: three white waves on a blue square">

# Drift

**A small, quiet web browser for Windows, Linux and Android.**<br>
Your tabs stay to the side. The page gets the rest.

[![Licence: GPL 3.0 or later](https://img.shields.io/badge/licence-GPL--3.0--or--later-00aeff)](LICENSE)
![Windows 10 and 11](https://img.shields.io/badge/Windows-10%20%7C%2011-0a122c)
![Linux with GTK 4.14](https://img.shields.io/badge/Linux-GTK%204.14%2B-0a122c)
![Android 10 or newer](https://img.shields.io/badge/Android-10%2B-0a122c)
![Made with Rust and Kotlin](https://img.shields.io/badge/made%20with-Rust%20%2B%20Kotlin-0a122c)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/tiles-dark.png">
  <img src="docs/images/tiles-light.png" width="860" alt="Four pages tiled side by side in Drift, with a neon blue border round the one in use">
</picture>

</div>

## What it does

- **Shows pages side by side.** On Windows and Linux, pages tile the way windows do in Hyprland: they share the room by themselves, and a neon border marks the one you're on. On Android, two pages split the screen.
- **Sorts tabs into workspaces.** Up to nine on Windows and Linux, each with its own tabs, pins and tiles.
- **Keeps out of the way.** Tabs and pinned sites sit in a column you can resize, fold to icons or hide completely.
- **Blocks ads and trackers.** On Windows with [uBlock Origin Lite](https://github.com/uBlockOrigin/uBOL-home), on Linux and Android with a simpler built-in list.
- **Shows where you really are.** The address always belongs to the page on screen, and plain http says "Not secure".
- **Stays light.** The Windows program is 1.5 MB, because it uses the web engine Windows already has.
- **Helps you read and watch.** Reading mode, floating video (not on Linux), and a tool for hiding anything on a page.
- **Is yours to set up.** Themes, tab behaviour, search engines, privacy, and every keyboard shortcut.

| A new tab | Settings |
|---|---|
| ![A new tab with the address field](docs/images/home-dark.png) | ![The Settings page](docs/images/settings-dark.png) |

## New in version 2

**Windows and Linux**

- **Tiles and split view**, in four layouts: Dwindle, Master, Columns and Grid. Pull a tab onto the page, drag a border, swap two pages, make one large, or let one float above the rest.
- **Workspaces** 1 to 9.
- **Private tabs** with cookies of their own. They are kept out of history and are gone when closed.
- **Bookmarks**, which can come from another browser's file and go back to one.
- **A list of every command** (`F1`), a **picture of a whole page**, and **mute** for a noisy tab.

**Android**

- **Split view**: two pages above each other, or side by side when the phone is turned. Pull the divider to share the room.
- **Bookmarks**, swiping along the address to change tabs, printing or saving as PDF, and sites on your home screen.

| Do this on Windows and Linux | Keys |
|---|---|
| Open a page beside this one | `Alt+T` or `Ctrl+\` |
| Tile every tab here | `Alt+A` |
| Go to the page beside | `Ctrl+Alt+arrows`, on Linux also `Alt+Shift+H`, `J`, `K`, `L` |
| Change places with it | `Ctrl+Alt+Shift+arrows` |
| Move the border | `Alt+Shift+arrows`, or drag it |
| Large, floating, next layout | `Alt+F`, `Alt+V`, `Alt+Y` |
| Take a page out of the tiles | `Alt+O` |
| Go to a workspace, or send the tab there | `Alt+1` to `9`, `Alt+Shift+1` to `9` |
| Move a page with the mouse | hold `Alt` and drag, or drag the small handle at its top |

Every shortcut can be changed in Settings. Many Linux desktops keep `Ctrl+Alt+arrows` and `Alt` with the mouse for themselves; there, use the other keys and the handles.

## On your phone

| Split view | Tabs | Settings | New tab |
|---|---|---|---|
| ![Two pages in split view](docs/images/android-split.png) | ![The tab list](docs/images/android-tabs.png) | ![Settings](docs/images/android-settings.png) | ![A new tab](docs/images/android-home.png) |

## Download

Everything is on the [latest release](../../releases/latest).

- **Windows:** get `Drift-2.0.2-windows-x64.zip`, unzip it, and open `drift.exe`. Nothing is installed. It is made for Windows 11, and should work on Windows 10 with the [WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/). Windows may warn about an unknown publisher, because Drift is not signed with a paid certificate.
- **Linux (64-bit Intel or AMD):** on Ubuntu 24.04 or Debian 13, get `Drift-2.0.2-linux-amd64.deb` and run `sudo apt install ./Drift-2.0.2-linux-amd64.deb`. It goes over version 1 and keeps your tabs. On other systems, get the `.tar.gz`, unpack it, and run `bin/drift`; it needs GTK 4.14 and WebKitGTK 6.0.
- **Android 10 or newer:** get `Drift-2.0.2-android.apk` and open it on your phone. It goes over version 1 and keeps your tabs. Android asks you to allow installing apps from your browser first, because Drift is not on the Play Store. It has been tested on Android 14, in an emulator.

## Good to know

- Drift does not update itself. Get new versions from this page.
- Some sites, Google among them, may refuse sign-in inside smaller browsers like this one.
- There are no saved passwords or sync yet, and no private tabs on Android.
- The Linux version has been tested on Ubuntu 24.04 under X11, on a virtual screen, and not yet on Wayland or a real desktop.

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
sudo apt install ./dist/Drift-2.0.2-linux-amd64.deb
```

On other systems, use the `.tar.gz` in `dist`: unpack it and run `bin/drift`. Drift keeps its data in `~/.local/share/drift`.

</details>

<details>
<summary><b>Android</b></summary>

See [android/README.md](android/README.md).

</details>

How it all fits together: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## Credits and licence

Drift is free software under the [GNU General Public License](LICENSE), version 3 or later. You may use it, study it, change it and share it. If you share a changed version, share its source under the same licence, so everyone after you can do the same. Versions up to 2.0.2 came out under the MIT licence, and stay under it.

Its look, its settings and parts of its code are adapted from **[Search](https://github.com/driceroland/Search)**, a lovely browser for the Mac by Office Commun, which is under the MIT licence. Drift is a separate project with its own name and icon, and is not made or endorsed by them. The full notices are in [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
