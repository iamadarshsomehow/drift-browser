# Third-party notices

Copyright (c) 2026 Drift contributors

Drift is free software: you can redistribute it and/or modify it under the terms of the GNU General Public License as published by the Free Software Foundation, either version 3 of the License, or (at your option) any later version. It comes without any warranty; see the licence for details.

The licence is in `LICENSE` (`LICENSE.txt` beside the program), and the source is at <https://github.com/iamadarshsomehow/drift-browser>. Drift contains, or comes with, the work of others.

## Search, by Office Commun

Drift is adapted in part from Search, a browser for the Mac: <https://github.com/driceroland/Search>. Drift is a separate project with its own name and icon, and is not made or endorsed by Office Commun.

| In Drift | Adapted from (`Sources/Search`) |
|---|---|
| `data/settings.json` | `SettingsIndex.swift`: the texts and their structure |
| `ui/ui.css`, `src/linux/ui.css` | `Design.swift`, `Side.swift`, `SideIcons.swift`, `Omnibox.swift`: colours, measurements, motion |
| `ui/ui.js`, `src/linux/ui.rs`, `src/linux/ui/column.rs`, `src/linux/ui/field.rs` | `Side.swift`, `Omnibox.swift`, `HomeTheme.swift`, `Fold.swift`, `AtRest.swift` |
| `ui/settings.css`, `ui/settings.js`, `src/linux/ui/settings.rs`, `src/linux/ui/settings/controls.rs` | `Settings.swift`, `ShortcutsPage.swift`, `ThemesPage.swift`, `HomeTheme.swift`, `Sleep.swift` |
| `src/address.rs` | `EngineSuggest.swift`, `Engine.swift`, `CleanLink.swift` |

Other parts of Drift, `android/` included, use these files or do the same jobs with code of their own.

```
MIT License

Copyright (c) 2026 Office Commun

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## uBlock Origin Lite, by Raymond Hill

GNU General Public License, version 3 (GPL-3.0). Fetched when Drift is built. Only its default block lists and the empty scripts they refer to are used, unchanged, with a shorter `manifest.json` written for Drift. They are kept apart from the program in the `blocker` folder, with the licence in `blocker/LICENSE.txt`. `scripts/build.ps1` names the exact version. Source: <https://github.com/gorhill/uBlock> (folder `platform/mv3`); releases: <https://github.com/uBlockOrigin/uBOL-home>.

## Fluent UI System Icons, by Microsoft

On Linux only. `assets/icons-linux.txt` holds the outlines of 65 of them, under other codes. Source: <https://github.com/microsoft/fluentui-system-icons>. The MIT License, with the same terms as above:

```
Copyright (c) 2020 Microsoft Corporation
```

## WebView2Loader.dll, by Microsoft

From the Microsoft Edge WebView2 SDK, <https://www.nuget.org/packages/Microsoft.Web.WebView2>, not changed.

```
Copyright (C) Microsoft Corporation. All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are
met:

   * Redistributions of source code must retain the above copyright
notice, this list of conditions and the following disclaimer.
   * Redistributions in binary form must reproduce the above
copyright notice, this list of conditions and the following disclaimer
in the documentation and/or other materials provided with the
distribution.
   * The name of Microsoft Corporation, or the names of its contributors
may not be used to endorse or promote products derived from this
software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS
"AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT
LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR
A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT
OWNER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL,
SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT
LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY
THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
(INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```

## Rust crates built into drift.exe

`webview2-com` 0.39.1 and `webview2-com-sys` 0.39.1 (<https://github.com/wravery/webview2-rs>) are under the MIT licence, and ship no notice of their own. The others that offer a choice are used under MIT.

### equivalent 1.0.3

```
Copyright (c) 2016--2023

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

### hashbrown 0.17.2

```
Copyright (c) 2016 Amanieu d'Antras

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

### indexmap 2.15.0

```
Copyright (c) 2016--2017

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

### itoa 1.0.19, serde 1.0.230, serde_core 1.0.230, serde_json 1.0.157, thiserror 2.0.24, zmij 1.0.23

```
Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

### memchr 2.8.4

```
The MIT License (MIT)

Copyright (c) 2015 Andrew Gallant

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in
all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN
THE SOFTWARE.
```

### windows 0.62.2, windows-collections 0.3.2, windows-core 0.62.2, windows-future 0.3.2, windows-link 0.2.1, windows-numerics 0.3.1, windows-result 0.4.1, windows-strings 0.5.1, windows-threading 0.2.1

```
MIT License

    Copyright (c) Microsoft Corporation.

    Permission is hereby granted, free of charge, to any person obtaining a copy
    of this software and associated documentation files (the "Software"), to deal
    in the Software without restriction, including without limitation the rights
    to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
    copies of the Software, and to permit persons to whom the Software is
    furnished to do so, subject to the following conditions:

    The above copyright notice and this permission notice shall be included in all
    copies or substantial portions of the Software.

    THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
    IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
    FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
    AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
    LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
    OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
    SOFTWARE
```

### foldhash 0.2.0

```
Copyright (c) 2024 Orson Peters

This software is provided 'as-is', without any express or implied warranty. In
no event will the authors be held liable for any damages arising from the use of
this software.

Permission is granted to anyone to use this software for any purpose, including
commercial applications, and to alter it and redistribute it freely, subject to
the following restrictions:

1. The origin of this software must not be misrepresented; you must not claim
    that you wrote the original software. If you use this software in a product,
    an acknowledgment in the product documentation would be appreciated but is
    not required.

2. Altered source versions must be plainly marked as such, and must not be
    misrepresented as being the original software.

3. This notice may not be removed or altered from any source distribution.
```

## Rust crates built into Drift for Linux only

Those named under `drift.exe` above that don't begin with `windows` or `webview2` are in it too. These are all used under the MIT licence, with the same terms as above.

`bitflags` 2.13.2

```
Copyright (c) 2014 The Rust Project Developers
```

`cairo-rs` 0.22.11, `gdk-pixbuf` 0.22.11, `gdk4` 0.11.5, `gio` 0.22.11, `glib` 0.22.11, `glib-unix` 0.22.8, `glib-unix-sys` 0.22.9, `graphene-rs` 0.22.8, `gsk4` 0.11.5, `gtk4` 0.11.5, `pango` 0.22.9

```
Copyrights in the gtk-rs Project project are retained by their contributors.
```

`field-offset` 0.3.7

```
Copyright (c) 2016-2021 Diggory Blake, and other contributors.
```

`futures-channel` 0.3.34, `futures-core` 0.3.34, `futures-executor` 0.3.34, `futures-io` 0.3.34, `futures-task` 0.3.34, `futures-util` 0.3.34

```
Copyright (c) 2016 Alex Crichton
Copyright (c) 2017 The Tokio Authors
```

`libc` 0.2.192

```
Copyright (c) The Rust Project Developers
```

`memoffset` 0.9.1

```
Copyright (c) 2017 Gilad Naaman
```

`slab` 0.4.12

```
Copyright (c) 2019 Carl Lerche
```

`smallvec` 1.16.7

```
Copyright (c) 2018 The Servo Project Developers
```

`soup3` 0.9.0, `soup3-sys` 0.9.0

```
Copyright (c) 2013-2017, The Gtk-rs Project Developers.
```

`cairo-sys-rs` 0.22.9, `gdk-pixbuf-sys` 0.22.9, `gdk4-sys` 0.11.5, `gio-sys` 0.22.11, `glib-sys` 0.22.11, `gobject-sys` 0.22.9, `graphene-sys` 0.22.9, `gsk4-sys` 0.11.5, `gtk4-sys` 0.11.5, `javascriptcore6` 0.6.0, `javascriptcore6-sys` 0.6.0, `pango-sys` 0.22.11, `pin-project-lite` 0.2.19, `webkit6` 0.6.1, `webkit6-sys` 0.6.0 ship no notice of their own.

## AndroidX, by the Android Open Source Project

The Android app contains `androidx.webkit` and the AndroidX libraries it needs, and the Kotlin standard library by JetBrains, not changed, under the Apache License 2.0: <https://www.apache.org/licenses/LICENSE-2.0>. Sources: <https://android.googlesource.com/platform/frameworks/support>, <https://github.com/JetBrains/kotlin>.
