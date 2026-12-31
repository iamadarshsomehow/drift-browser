<div align="center">

<img src="docs/images/banner.svg" width="100%" alt="Drift. The page gets the room. The rest drifts away.">

**A small, quiet browser for Windows, Android and Linux, with tiles like Hyprland and almost no weight when idle.**

<a href="../../releases/download/v3.0.2/Drift-3.0.2-windows-x64.zip"><img src="docs/images/get-windows.svg" height="60" alt="Get Drift 3.0.2 for Windows"></a>
<a href="../../releases/download/v3.0.1/Drift-3.0.1-android.apk"><img src="docs/images/get-android.svg" height="60" alt="Get Drift 3.0.1 for Android"></a>
<a href="../../releases/download/v3.0.0/Drift-3.0.0-linux-amd64.deb"><img src="docs/images/get-linux.svg" height="60" alt="Get Drift 3.0.0 for Linux, as a .deb"></a>

![Windows, Android and Linux](https://img.shields.io/badge/runs%20on-Windows%20%C2%B7%20Android%20%C2%B7%20Linux-2379F4?style=flat-square)
![Downloads under 4 MB](https://img.shields.io/badge/download-under%204%20MB-2379F4?style=flat-square)
![Made with Rust and Kotlin](https://img.shields.io/badge/made%20with-Rust%20%2B%20Kotlin-2379F4?style=flat-square)
[![Licence: GPL 3.0 or later](https://img.shields.io/badge/licence-GPL--3.0--or--later-2379F4?style=flat-square)](LICENSE)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/hero-dark.webp">
  <img src="docs/images/hero-light.webp" width="100%" alt="Drift on Windows, Linux and Android, with pages side by side in each">
</picture>

**Want more privacy than comfort?** There is a second download: [Drift Fortress](#drift-fortress).

</div>

## Light as air

Most browsers keep a whole web engine running even when no page is open. Drift doesn't, on any system: the engine starts when a page needs it. That makes it **about 10 to 90 times lighter than Chrome** with no page open, and lighter with websites too.

<div align="center"><img src="docs/images/memory.svg" width="820" alt="Memory, Chrome against Drift. No page open: Windows 200 against 2 to 3 MB, Android 265 against 27 MB, Linux 540 against 47 MB. With websites open: Windows 669 against 250 MB, Android 562 against 291 MB, Linux 1113 against 808 MB."></div>

<details>
<summary><b>How this was measured</b></summary>

Chrome 159 and the newest Drift for each system, both starting fresh, in December 2026. Memory of all their processes is added up. The systems count memory differently, so compare Drift with Chrome on the same system, not one system with another. Pages change from minute to minute, and so do these numbers.

| | Chrome | Drift |
|---|---|---|
| **Windows**, no page open | 193 and 206 MB | 2.2 MB |
| **Windows**, five sites, after a minute and a half | 549 and 789 MB | 223 to 292 MB |
| **Android**, no page open | 256 to 283 MB | 25 to 29 MB |
| **Android**, Wikipedia alone | 292 and 375 MB | 148 to 162 MB |
| **Android**, three sites | 443 and 681 MB | 255 to 316 MB |
| **Linux**, no page open | 539 and 540 MB | 46 and 47 MB |
| **Linux**, Wikipedia alone | 560 and 561 MB | 314 to 318 MB |
| **Linux**, five sites, after a minute and a half | 1,097 and 1,129 MB | 782 to 831 MB |

- **The sites:** Wikipedia, GitHub, BBC News, MDN and The Guardian; on Android Wikipedia, The Guardian and BBC News. The chart shows averages.
- **Where:** a Windows 11 PC (private working set, as in Task Manager), Android 14 in an emulator, and Ubuntu 24.04 on a virtual screen without a graphics card (both proportional set size).
- **No page open** is Drift just opened; Chrome shows its new tab page. After you close your last page, Drift lets the engine go within about 12 seconds on Windows, where it then takes about 4 MB, and on Linux. On Android it stays loaded until the app is closed. The first start ever on Windows still needs the engine.
- **Why the difference with websites:** Drift blocks ads from the start and Chrome doesn't, and on Windows pages you aren't looking at are asked to give memory back. The rest is the pages themselves, and the system's own web engine.

</details>

## Open before you blink

On Windows, Drift's window is there **almost four times sooner than Chrome's**. And while you type your first address, Drift quietly gets the page ready, so it is on screen about a twentieth of a second after Enter.

<div align="center"><img src="docs/images/speed.svg" width="820" alt="Time to open on Windows, shorter is better. The window: Chrome 0.65 seconds, Drift 0.17. Straight to a page: Chrome 0.93 seconds, Drift 0.82."></div>

<details>
<summary><b>How this was measured</b></summary>

Chrome 159 and Drift 3.0.2 on the same Windows 11 laptop (Ryzen 7 7735HS, on battery) in December 2026, taking turns, with windows of the same size and profiles that had been used before. These are the middle values, with the fastest and slowest in brackets.

| | Chrome | Drift | Tries each |
|---|---|---|---|
| **Window open** | 0.65 s (0.59 to 0.70) | 0.17 s (0.16 to 0.24) | 12 |
| **Opened straight to a page** | 0.93 s (0.87 to 1.04) | 0.82 s (0.80 to 0.91) | 12 |
| **First page after Enter** | 0.07 s (0.06 to 0.10) | 0.05 s (0.04 to 0.06) | 8 |
| **Changing tabs** | 0.04 s (0.02 to 0.05) | 0.02 s (0.01 to 0.03) | 30 |
| **Speedometer 3.1**, higher is better | 12.8 (12.6 and 13.0) | 11.8 (11.3 and 12.2) | 2 |

- **Chrome wins Speedometer** by about 9%. It tests heavy web apps. Both browsers are built on the same kind of engine, so in everyday use they should feel alike, as they do when changing tabs.
- **Window open** is the moment the window appears. Chrome's is still empty then; Drift's is drawn, and takes what you type.
- **First page after Enter** is with the address typed at ten keys a second. Drift's engine starts at the first key. If you paste an address and press Enter at once, you wait for the engine, and the page takes about 0.6 s. Chrome's engine was already running, and it was told the address directly.
- **The page** was a small one on the same PC, so the internet plays no part. How fast real websites load was not compared, because the antivirus on that laptop slowed Chrome's connections and not Drift's.
- **Not measured:** the first start after turning on the PC, and Android and Linux.

</details>

## What you get

| | Windows | Linux | Android |
|---|:---:|:---:|:---:|
| **Pages side by side** | Tiles, like Hyprland | Tiles, like Hyprland | Two at once |
| **Nine workspaces**, each with its own tabs and tiles | ✓ | ✓ | |
| **Fewer ads and trackers**, with no extension to install | ✓ | ✓ | ✓ |
| **Private tabs**, gone when closed | ✓ | ✓ | |
| **Bookmarks** that move between your devices as a file | ✓ | ✓ | ✓ |
| **Reading mode**, just the words | ✓ | ✓ | ✓ |
| **Hide anything** on a page, for good | ✓ | ✓ | ✓ |
| **Floating video** over other apps | ✓ | | ✓ |
| **Every command by keyboard**, and shortcuts you can change | ✓ | ✓ | |
| **Tabs that sleep** when you leave them | ✓ | ✓ | ✓ |
| **Light and dark**, and an honest "Not secure" on plain http | ✓ | ✓ | ✓ |

### On your computer

Tiles share the window by themselves, in four layouts, with borders you can drag and a neon ring round the page you're on. Tabs sit at the side: fold them to icons, or hide them.

| A new tab | Settings |
|---|---|
| ![A new tab with the address field](docs/images/home-dark.png) | ![The Settings page](docs/images/settings-dark.png) |

### On your phone

The address sits at the bottom, by your thumb. Swipe it to change tabs, or pull it up for all of them.

| Split view | Tabs | Settings | New tab |
|---|---|---|---|
| ![Two pages in split view](docs/images/android-split.png) | ![The tab list](docs/images/android-tabs.png) | ![Settings](docs/images/android-settings.png) | ![A new tab](docs/images/android-home.png) |

## Drift Fortress

<img src="assets/drift-fortress.png" width="96" align="right" alt="The Drift Fortress icon: a shield with waves">

**The same browser with the drawbridge up.** A separate app that lives beside Drift, for when privacy comes before comfort. Everything is on from the first start, and there is nothing to set up.

<a href="../../releases/download/fortress-v1.0.0/Drift-Fortress-1.0.0-windows-x64.zip"><img src="docs/images/fortress-windows.svg" height="56" alt="Get Drift Fortress 1.0.0 for Windows"></a>
<a href="../../releases/download/fortress-v1.0.0/Drift-Fortress-1.0.0-android.apk"><img src="docs/images/fortress-android.svg" height="56" alt="Get Drift Fortress 1.0.0 for Android"></a>
<a href="../../releases/download/fortress-v1.0.0/Drift-Fortress-1.0.0-linux-amd64.deb"><img src="docs/images/fortress-linux.svg" height="56" alt="Get Drift Fortress 1.0.0 for Linux, as a .deb"></a>

| | Drift | Drift Fortress |
|---|---|---|
| **Scripts** | Run | **Blocked on every site** until you allow that one site, and forgotten when you close |
| **Cookies, history, cache** | Kept | **Gone when you close.** Only your bookmarks and settings stay |
| **Plain http** | Marked "Not secure" | **Not opened** |
| **Camera, microphone, location, notifications** | Sites may ask | **Always refused** |
| **What your device looks like** | As it is | Processor, memory, screen, time zone and language **answer the same for everyone** |
| **Graphics card, drawings, sound** | Readable | **Nothing to read**: no WebGL, and drawings and sound come back empty |
| **Video calls (WebRTC)** | Allowed | **Off**, so they can't give away your network address |
| **WebAssembly** | On | **Off** |
| **Fast script compiler (JIT)**, where many browser attacks begin | On | **Off** on Windows and Linux |
| **Search** | Your choice, Google at first | Your choice, DuckDuckGo at first, and nothing sent while you type |

To let a site run its scripts, press the script button or <kbd>Alt</kbd> <kbd>S</kbd>. On Android it is in the menu.

### What it can't do

No browser can leave *no* fingerprint, so here is what is left:

- **Sites still see your IP address**, your kind of browser and system, and the size of the page. Fortress does not make you anonymous. For that, use [Tor Browser](https://www.torproject.org).
- **A site you allow gets a chance to try tricks.** Only allow sites you trust.
- **Few people use it**, so its unusual answers can stand out by themselves.
- Pages can still work out some things without scripts: the fonts that come with your system, and on Android and Linux the real size and sharpness of the screen.
- **Android** has no switch to turn off the fast compiler, and its other protections are done by a script of ours rather than by the engine.
- On Windows, Microsoft's check for dangerous sites (SmartScreen) is **off**, because it tells Microsoft where you go. Nothing else warns you.
- Your internet provider can still see which sites you visit. Files you download stay until you delete them. On Android, screenshots of Fortress are blocked.
- **Some sites will look plain or not work**, and allowed ones run slower. Signing in often needs scripts.

It was attacked from the side of a website, with over a hundred checks on Windows, Ubuntu and an Android emulator. It has **not** had a professional security audit, and has not been tried on a real phone. The attacks for Windows and Linux are in [`tests/`](tests).

## Install

### Windows 11
[Download the zip](../../releases/download/v3.0.2/Drift-3.0.2-windows-x64.zip), unzip it, and open `drift.exe`. Nothing is installed. Windows may warn about an unknown publisher, because Drift is not signed with a paid certificate. It should work on Windows 10 with the [WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/).

### Android 10 or newer
[Download the APK](../../releases/download/v3.0.1/Drift-3.0.1-android.apk) and open it. It goes over earlier versions and keeps your tabs. Android first asks you to allow apps from your browser, because Drift is not on the Play Store.

### Linux, 64-bit Intel or AMD
On Ubuntu 24.04 or Debian 13, [download the .deb](../../releases/download/v3.0.0/Drift-3.0.0-linux-amd64.deb) and run:

```sh
sudo apt install ./Drift-3.0.0-linux-amd64.deb
```

Elsewhere, [download the .tar.gz](../../releases/download/v3.0.0/Drift-3.0.0-linux-x86_64.tar.gz), unpack it and run `bin/drift`. It needs GTK 4.14 and WebKitGTK 6.0.

## Keys worth knowing

The same on Windows and Linux. <kbd>F1</kbd> lists every command.

| | Keys |
|---|---|
| Open a page beside this one | <kbd>Alt</kbd> <kbd>T</kbd> |
| Tile every tab | <kbd>Alt</kbd> <kbd>A</kbd> |
| Go to the page beside | <kbd>Ctrl</kbd> <kbd>Alt</kbd> <kbd>arrows</kbd>, and on Linux also <kbd>Alt</kbd> <kbd>Shift</kbd> <kbd>H</kbd> <kbd>J</kbd> <kbd>K</kbd> <kbd>L</kbd> |
| Change places with it | <kbd>Ctrl</kbd> <kbd>Alt</kbd> <kbd>Shift</kbd> <kbd>arrows</kbd> |
| Move the border | <kbd>Alt</kbd> <kbd>Shift</kbd> <kbd>arrows</kbd>, or drag it |
| Large, floating, next layout | <kbd>Alt</kbd> <kbd>F</kbd>, <kbd>Alt</kbd> <kbd>V</kbd>, <kbd>Alt</kbd> <kbd>Y</kbd> |
| Take a page out of the tiles | <kbd>Alt</kbd> <kbd>O</kbd> |
| Go to a workspace, or send the tab there | <kbd>Alt</kbd> <kbd>1</kbd> to <kbd>9</kbd>, with <kbd>Shift</kbd> to send |
| Private tab | <kbd>Ctrl</kbd> <kbd>Shift</kbd> <kbd>N</kbd> |
| Bookmark this page | <kbd>Ctrl</kbd> <kbd>Shift</kbd> <kbd>D</kbd> |

## Good to know

- Drift does not update itself. New versions are on the [releases page](../../releases/latest).
- Video ads, such as YouTube's, may still show, and some sites leave an empty box where an ad was.
- Some sites, Google among them, may refuse sign-in inside smaller browsers.
- There are no saved passwords or sync yet, and no private tabs on Android.
- Tested on a Windows 11 PC, on Android 14 in an emulator, and on Ubuntu 24.04 on a virtual screen. Not yet tested on a real phone, a real Linux desktop or Wayland.
- On Windows the block lists are those of [uBlock Origin Lite](https://github.com/uBlockOrigin/uBOL-home). Android and Linux use a shorter list of our own.
- Many Linux desktops keep `Ctrl+Alt+arrows` and `Alt` with the mouse for themselves. Use the other keys above, and the handles on the tiles.

## Build it yourself

<details>
<summary><b>Windows</b></summary>

You need [Rust](https://rustup.rs) with the `x86_64-pc-windows-gnu` toolchain, [w64devkit](https://github.com/skeeto/w64devkit) on your `PATH`, and the WebView2 Runtime (part of Windows 11).

```powershell
powershell -ExecutionPolicy Bypass -File scripts\build.ps1
```

The script downloads the ad blocker, checks its fingerprint, and puts everything in `dist`. Add `-Fortress` for Drift Fortress, which goes to `dist-fortress`. Drift keeps its data in `%LOCALAPPDATA%\Drift`.

</details>

<details>
<summary><b>Linux</b></summary>

You need [Rust](https://rustup.rs), GTK 4.14 and WebKitGTK 6.0 (2.44 or newer). On Ubuntu 24.04 or Debian 13:

```sh
sudo apt install libwebkitgtk-6.0-dev build-essential pkg-config dpkg-dev
scripts/build-linux.sh
sudo apt install ./dist/Drift-3.0.2-linux-amd64.deb
```

For Drift Fortress, run `scripts/build-linux.sh fortress`. On other systems, use the `.tar.gz` in `dist`: unpack it and run `bin/drift`. Drift keeps its data in `~/.local/share/drift`.

</details>

<details>
<summary><b>Android</b></summary>

See [android/README.md](android/README.md).

</details>

How it all fits together: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## Credits and licence

Drift is free software under the [GNU General Public License](LICENSE), version 3 or later. You may use it, study it, change it and share it. If you share a changed version, share its source under the same licence, so everyone after you can do the same. Versions up to 2.0.2 came out under the MIT licence, and stay under it.

Its look, its settings and parts of its code are adapted from **[Search](https://github.com/driceroland/Search)**, a lovely browser for the Mac by Office Commun, which is under the MIT licence. Drift is a separate project with its own name and icon, and is not made or endorsed by them. The full notices are in [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
