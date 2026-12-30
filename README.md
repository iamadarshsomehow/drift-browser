<div align="center">

<img src="docs/images/banner.svg" width="100%" alt="Drift. The page gets the room. The rest drifts away.">

**A small, quiet browser for Windows, Android and Linux, with tiles like Hyprland and almost no weight when idle.**

<a href="../../releases/download/v3.0.0/Drift-3.0.0-windows-x64.zip"><img src="docs/images/get-windows.svg" height="60" alt="Get Drift 3.0.0 for Windows"></a>
<a href="../../releases/download/v3.0.1/Drift-3.0.1-android.apk"><img src="docs/images/get-android.svg" height="60" alt="Get Drift 3.0.1 for Android"></a>
<a href="../../releases/download/v3.0.0/Drift-3.0.0-linux-amd64.deb"><img src="docs/images/get-linux.svg" height="60" alt="Get Drift 3.0.0 for Linux, as a .deb"></a>

![1.3 MB program](https://img.shields.io/badge/program-1.3%20MB-2379F4?style=flat-square)
![2 to 3 MB of memory with nothing open](https://img.shields.io/badge/idle%20memory-2%20to%203%20MB-2379F4?style=flat-square)
![Made with Rust and Kotlin](https://img.shields.io/badge/made%20with-Rust%20%2B%20Kotlin-2379F4?style=flat-square)
[![Licence: GPL 3.0 or later](https://img.shields.io/badge/licence-GPL--3.0--or--later-2379F4?style=flat-square)](LICENSE)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/tiles-dark.png">
  <img src="docs/images/tiles-light.png" width="900" alt="Pages tiled side by side in Drift, with a neon blue border round the one in use">
</picture>

</div>

## Light as air

Most browsers keep a whole web engine running even when you aren't looking at anything. Drift lets it go. Click or type, and it is back in well under a second, with every key you pressed.

<div align="center"><img src="docs/images/memory.svg" width="820" alt="Memory on Windows. Just opened, no page open: Chrome 200 MB, Drift 2 to 3 MB. Five sites after a minute and a half: Chrome 669, Drift 250. The same five, minimized: Chrome 662, Drift 205."></div>

<details>
<summary><b>How this was measured</b></summary>

Private working set, the number Task Manager shows, added up for every process of each browser. Drift 3.0.0 and Chrome 159.0.8154.113, both with a new profile and the same window size, on one Windows 11 PC, December 2026.

- **No page open:** Drift just opened, which needs no web engine, takes 2.2 MB. After you close your last page it lets the engine go within about 12 seconds, and then takes about 4 MB. The first start ever still needs the engine, and Drift keeps it on while a screen reader is in use. Chrome was showing its new tab page, 45 seconds after it opened: 193 and 206 MB.
- **Five sites:** Wikipedia, GitHub, BBC News, MDN and The Guardian. These are averages, and they vary because pages do: Drift took 223 to 292 MB in four runs, Chrome 549 and 789 MB in two. Right after opening, before Drift asks unseen pages to give memory back, it was 538 against 720 MB.
- **Why:** Drift blocks ads from the start and Chrome doesn't, so pages load less. Part of the rest is Windows moving memory of pages you aren't looking at out of RAM.
- **One site in front** takes Drift about 190 to 270 MB, and more with video. That is the page and Microsoft's WebView2, which Drift uses to show it.

</details>

## What you get

<table>
<tr>
<td width="50%" valign="top"><h3>Tiles, like Hyprland</h3>Pages share the window by themselves. Four layouts, borders you can drag, floating pages, and a neon ring round the one you're on.</td>
<td width="50%" valign="top"><h3>Nine workspaces</h3>Each with its own tabs, pins and tiles, one key away.</td>
</tr>
<tr>
<td valign="top"><h3>Fewer ads and trackers</h3>The block lists of <a href="https://github.com/uBlockOrigin/uBOL-home">uBlock Origin Lite</a>, applied by the engine itself, with nothing running in your pages.</td>
<td valign="top"><h3>Private tabs</h3>Cookies of their own, kept out of history, gone when closed.</td>
</tr>
<tr>
<td valign="top"><h3>Everything by keyboard</h3><kbd>F1</kbd> lists every command. Every shortcut can be changed.</td>
<td valign="top"><h3>Out of the way</h3>Tabs sit at the side. Fold them to icons, or hide them.</td>
</tr>
<tr>
<td valign="top"><h3>Better reading and watching</h3>Reading mode, floating video, and a tool that hides anything on a page for good.</td>
<td valign="top"><h3>Honest addresses</h3>The address always belongs to the page on screen, and plain http says "Not secure".</td>
</tr>
</table>

<sub>On Windows. Linux has most of it, without floating video. Android has its own list below.</sub>

| A new tab | Settings |
|---|---|
| ![A new tab with the address field](docs/images/home-dark.png) | ![The Settings page](docs/images/settings-dark.png) |

## Keys worth knowing

| On Windows | Keys |
|---|---|
| Open a page beside this one | <kbd>Alt</kbd> <kbd>T</kbd> |
| Tile every tab | <kbd>Alt</kbd> <kbd>A</kbd> |
| Go to the page beside | <kbd>Ctrl</kbd> <kbd>Alt</kbd> <kbd>arrows</kbd> |
| Change places with it | <kbd>Ctrl</kbd> <kbd>Alt</kbd> <kbd>Shift</kbd> <kbd>arrows</kbd> |
| Move the border | <kbd>Alt</kbd> <kbd>Shift</kbd> <kbd>arrows</kbd>, or drag it |
| Large, floating, next layout | <kbd>Alt</kbd> <kbd>F</kbd>, <kbd>Alt</kbd> <kbd>V</kbd>, <kbd>Alt</kbd> <kbd>Y</kbd> |
| Take a page out of the tiles | <kbd>Alt</kbd> <kbd>O</kbd> |
| Go to a workspace | <kbd>Alt</kbd> <kbd>1</kbd> to <kbd>9</kbd> |
| Send the tab there | <kbd>Alt</kbd> <kbd>Shift</kbd> <kbd>1</kbd> to <kbd>9</kbd> |
| Private tab | <kbd>Ctrl</kbd> <kbd>Shift</kbd> <kbd>N</kbd> |
| Bookmark this page | <kbd>Ctrl</kbd> <kbd>Shift</kbd> <kbd>D</kbd> |

## On your phone

Two pages at once, bookmarks that move between phone and PC as a file, ad blocking, and an address you can swipe to change tabs.

| Split view | Tabs | Settings | New tab |
|---|---|---|---|
| ![Two pages in split view](docs/images/android-split.png) | ![The tab list](docs/images/android-tabs.png) | ![Settings](docs/images/android-settings.png) | ![A new tab](docs/images/android-home.png) |

## Install

- **Windows 11:** [download the zip](../../releases/download/v3.0.0/Drift-3.0.0-windows-x64.zip), unzip it, and open `drift.exe`. Nothing is installed. It should work on Windows 10 with the [WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/). Windows may warn about an unknown publisher, because Drift is not signed with a paid certificate.
- **Android 10 or newer:** [download the APK](../../releases/download/v3.0.1/Drift-3.0.1-android.apk) and open it. It goes over earlier versions and keeps your tabs. Android first asks you to allow apps from your browser, because Drift is not on the Play Store.
- **Linux (64-bit Intel or AMD):** on Ubuntu 24.04 or Debian 13, [download the .deb](../../releases/download/v3.0.0/Drift-3.0.0-linux-amd64.deb) and run `sudo apt install ./Drift-3.0.0-linux-amd64.deb`. It goes over version 1 and keeps your tabs. Elsewhere, [download the .tar.gz](../../releases/download/v3.0.0/Drift-3.0.0-linux-x86_64.tar.gz), unpack it and run `bin/drift`; it needs GTK 4.14 and WebKitGTK 6.0.

## Good to know

- Drift does not update itself. New versions are on the [releases page](../../releases/latest).
- Video ads, such as YouTube's, may still show, and some sites leave an empty box where an ad was.
- Some sites, Google among them, may refuse sign-in inside smaller browsers.
- There are no saved passwords or sync yet, and no private tabs on Android.
- Tested on Windows 11 and on Android 14 in an emulator. The Linux version was tested on Ubuntu 24.04 under X11, on a virtual screen, and not yet on Wayland or a real desktop. Many Linux desktops keep `Ctrl+Alt+arrows` and `Alt` with the mouse for themselves; there, use `Alt+Shift+H`, `J`, `K`, `L` and the handles.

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
sudo apt install ./dist/Drift-3.0.0-linux-amd64.deb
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
