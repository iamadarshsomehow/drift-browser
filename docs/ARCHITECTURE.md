# How Drift is built

This is about Windows. What differs elsewhere is in `docs/PLATFORMS.md`.

Drift is one Rust process (`windows` 0.62 + `webview2-com` 0.39, target x86_64-pc-windows-gnu) driving the WebView2 engine Windows already has.
**The Rust host owns all state.** The interface is HTML/CSS/JS in one transparent WebView2 that only draws the state it is sent and sends commands back.

## Layers (DirectComposition, bottom to top)
1. Window: standard Win32 title bar, frame coloured to match (or acrylic when `window.glass` is on).
2. One composition-hosted WebView2 per loaded tab, clipped to the card with rounded corners. Each has a visual and a clip of its own. The active one is visible, and with it the others of its group of tiles.
3. The interface WebView2: covers the whole client area, transparent, always on top.

Mouse input arrives at the window. If the point is inside the card and not inside a rectangle the interface has claimed (`regions`), it goes to the page; otherwise to the interface. While a button is held, input stays with the layer that got the press. Cursor comes from `CursorChanged`. Keyboard focus is moved with `MoveFocus`.

## Tiles, workspaces and private tabs
- `src/tiles.rs` is pure: a group is a tree of splits (`Node`), the pages that float over it, and whether one fills the window. It turns an area and a gap into places, and finds neighbours and borders. Four styles build the tree: Dwindle, Master, Columns, Grid.
- `src/browser/tiling.rs` joins it to the browser. A tab is in at most one group, and a group's tabs share a workspace. **The page you're on is always `active`**: a press, a command or, if wanted, the pointer moves it, and the engine's focus is given back when another tile takes it. A page that isn't active can't open windows.
- `arrange` works out the places and sets every view's bounds at once; for 0.19 s `draw` moves only the visuals there. Borders and Alt with a drag are handled before the interface or a page hears of the mouse. The interface draws rims, handles and the drop hint from `state.tiles`.
- `tabs` holds all workspaces in order, pins first in each; `span` says where one lies. An empty workspace goes when you leave it.
- Private tabs use InPrivate controllers and share one profile until the last is closed. Ad blocking is added to that profile separately. They are left out of the session, history, icons, zoom, the closed list and `places` given to `save_tiles`.

## Drift Fortress
The same program built with `--features fortress`; `fortress::ON` is where it differs, and `src/fortress.rs` says how. On Android it is a flavour of the app.
- **Scripts** are a switch of the view, not of the page. So it is only ever turned on after an empty page has taken the place of the one before (`clearing`): otherwise a page that is being left could run its scripts until the next one comes, or for good when none does.
- **A site is one host**, with or without `www.`. What lies under it may be somebody else's.
- **`data/fortress.js`** runs before a page's own scripts, in frames and workers, on all three systems. A page can replace any built-in, so whatever the shield needs later is taken at its start, and nothing that runs later uses `.call`, spread lists or `for of`.
- What the engine can do itself is left to it: `fortress::ENGINE` on Windows, `WITHOUT` and the environment on Linux. Android has no such switches.
- **`tests/test_fortress.py`** and **`tests/test_fortress_linux.py`** are a website that attacks it. A new lock isn't one until a test there has seen it hold.

## Files
| File | Owner | Purpose |
|---|---|---|
| `src/main.rs` | shared | picks the system's host, and joins the interface into one page |
| `src/windows.rs` | host | startup, single instance, message loop, window procedure |
| `src/layers.rs` | host | DirectComposition, WebView2 creation, input routing, focus |
| `src/browser.rs` | host | tabs, commands, events, popups, full screen, crash recovery, downloads |
| `src/browser/tiling.rs`, `src/tiles.rs` | host | tiles and workspaces; the second is pure and unit tested |
| `src/prefs.rs` | host | typed access to settings with defaults, atomic save, change notifications |
| `src/store.rs` | host | session, history, bookmarks, icons, hidden elements; atomic files |
| `src/address.rs` | host | what typed text means; pure and unit tested |
| `src/keys.rs` | host | shortcuts, rebinding; pure parts unit tested |
| `src/scripts.rs` | host | small scripts run in pages |
| `src/fortress.rs`, `data/fortress.js` | shared | what makes Drift Fortress, and what it tells pages |
| `ui/index.html`, `ui/ui.css`, `ui/ui.js` | interface | column, field, menus, toasts |
| `ui/settings.css`, `ui/settings.js` | interface | the Settings page |
| `data/settings.json` | shared | every setting: id, group, title, detail, more, keys, parent, within, adv, find, kind. The words of the settings Drift has say what Drift does; the rest are still Search's |
| `tests/driver.py` | tests | starts Drift the way the rules below ask and drives it from inside |
| `tests/test_browser.py`, `tests/test_settings.py`, `tests/test_tiles.py` | tests | how it browses; every setting, before and after a restart; tiles, workspaces, private tabs, bookmarks and commands |
| `tests/screenshots.py` | tests | makes `docs/images` |
| `scripts/test-hands-on.ps1` | tests | what needs the real keyboard, pointer or screen; run it only when nobody is working |

The host embeds `ui/*` and `data/settings.json` with `include_str!` and joins them into one document for `NavigateToString` at the markers `/*UI_CSS*/ /*SETTINGS_CSS*/ /*SETTINGS_JSON*/ /*UI_JS*/ /*SETTINGS_JS*/` in `index.html`. The interface makes no network requests of its own. Search suggestions are fetched by the engine for the host (`ask_engine`), without cookies; the host never goes online itself, because antivirus programs hold up a new program that does. Page titles and addresses are untrusted: always `textContent`, never `innerHTML`.

## Messages
Host to interface (`PostWebMessageAsJson`), each `{type, ...}`:
- `state`: `{tabs:[{id,title,url,host,icon,pinned,loading,asleep,loaded}], active:id, canBack, canForward, blocking, fold:"open"|"icons"|"hidden", side, fullscreen, dark, tint:"#rrggbb", card:{x,y,w,h,r}, blank:bool, settings:bool, platform:{version,engine}, area:{x,y,w,h}, tiles:[{id,x,y,w,h,float,blank}], glide, space, spaces:[n], marked, private}`, each tab also with `private, audible, muted, tiled`, with sizes in CSS pixels. Sent whole after any change, at most once per frame. `url`, `host` and `title` are always those of the page really shown. `side` is the open column's width. `icon` is a data URL or null. `tint` is the colour of the title bar and the frame, `card.r` the radius of the card's corners (0 edge to edge and in full screen). `blocking` is true only while ads really are blocked, whatever the setting says.
- `prefs`: `{values:{key:value}, implemented:[item ids]}`: every current value. Sent at start and after changes.
- `field`: `{open:bool, mode:"address"|"tabs"|"history", text, select:bool, new:bool}`: `new` when the address opens in a new tab
- `rows`: `{query, rows:[{kind:"history"|"tab"|"suggest"|"keyword", title, sub, url, tab, icon?}], address:bool}` answers `suggest`. The search engine's suggestions follow in a second, longer `rows`.
- `hint`: `{at:{x,y,w,h}|null}`: where a page being moved would land
- `toast`: `{text}`
- `shortcuts`: `{items:[{id,title,group,keys,default}]}`
- `open-settings`: `{page?}`
- `menu`: `{x,y,items:[{id,label,danger?}|{sep:true}],token}`
- `ask`: `{token,title,detail,yes}`: a question before quitting or clearing something, drawn in the window. Windows' own message boxes come to the front by themselves, so only a missing engine or an unusable data folder uses one.

Interface to host (`chrome.webview.postMessage(object)`), each `{cmd, ...}`:
`ready`; `regions {rects:[{x,y,w,h}]}` (areas over the card the interface wants, sent whenever they change); `activate {id}`; `close {id}`; `newtab`; `move {id,to}`; `pin {id}`; `tabmenu {id,x,y}`; `menu-pick {token,id}` (`id` null when dismissed); `answer {token,yes}`; `back`; `forward`; `reload`; `field-open {mode}`; `field-close`; `suggest {query,mode}`; `go {text,shift}` (typed text); `go-url {url}`; `float`; `read`; `hide`; `toggle-blocking`; `fold`; `width {w,done}` (the column's edge being pulled; kept when `done`); `set {key,value}`; `reset {key}`; `action {id}` (settings buttons such as `clear.history`); `bind {id,keys}` (`keys` null restores the default); `recording {on}` (a shortcut is being recorded, so keys pressed in the interface go to it and not to their commands); `settings-open {page?}`; `settings-close`; `focus-page`; `run {id}` (any command, by its shortcut's id); `mute {id}`; `space {n}`; `tile-grab {id}` (a tile's handle, or a tab pulled out of the column); `tile-focus {id}`.

The host validates every command. Only the interface view may send them; page views have web messages turned off.

## Settings that must really work in stage 1
Only ids the host lists in `implemented` are shown. **Never list one that does nothing.** Values use the key names in `data/settings.json`; `src/prefs.rs` has the table of what each may be and its default. Some settings keep more than one key: `tabs.layout` (`sidebar.position`, `sidebar.icons`), `tabs.sleep` (`tabs.sleep`, `tabs.sleep.pace`: later, normal, sooner), `tabs.newRowTop` (`column.newTab.top`), `float.own` (`float.leave`, `float.away`), `search.engine` (`search.custom`, `search.customSuggest`), `search.shift` (null for off, `search.shiftCustom`), `home.theme` (`home.tuning`, one line of JSON), `downloads.folder` (`downloads`). `settings.json` in the data folder holds only what differs from the defaults, and changed shortcuts under `shortcuts`.
General: `downloads.folder` `downloads.ask` `quit.confirm`. Appearance: `look` (light/dark/system), `tabs.layout` (keys `sidebar.position` left/right and `sidebar.icons`), `sidebar.hides`, `layout.cards`, `fold.loadingLine`, `window.glass`, `window.glass.dark`, `sidebar.roomy`, `tabs.address`, `tabs.highContrast`, `glyph`, `motion.instant`. Themes: `home.theme` (none, colour, gradient). Tabs: `tabs.newPlace`, `tabs.newRowTop`, `tabs.newEveryTime`, `tabs.newAfterCurrent`, `tabs.keepWindow`, `tabs.closeGoesBack`, `tabs.sleep`, `tabs.sleep.dim`, `tabs.close.after`, `tabs.lazy`. Browsing: `search.engine` (with custom), `search.shift`, `search.suggest`, `field.top`, `search.keywords`, `float.own`, `pageZoom`. Spaces page, group opening: `newtab.floating`, `newtab.high`, `start.fresh`. Privacy: `shield`, `sites.keep`, `privacy.clickIDs`, `privacy.gpc`, `privacy.httpsFirst`, `clear.history`, `clear.cookies`, `clear.cache`. Keyboard: the shortcut list with rebinding, `keys.backspaceBack`, `keys.escapeStops`, `keys.singleNavigation`. About: `updates.version` (shows the version only).

## Whose address it is
- `Tab.url` and `Tab.title` come from the engine once a page is on screen. An address on its way is `Tab.pending` and is never shown as the page's. A window a page opened is `about:blank` until its own page is there.
- To clean an address or try https, the engine's navigation is refused and asked for again. What a page asked for is asked for by that page again (`ask_again`), never by the host, because the site would trust that as typed by the user. It is left alone when the page may belong to the same site as the address.
- Scripts Drift runs in pages run in a world of their own and don't pass for a click. Only floating a video does, and popups from that page are refused for the next seconds. A page that isn't in front can't open windows.
- `now()` never runs queued jobs, because one may close the view whose event is being answered.

## Rules carried over from the first version (tests rely on them)
- Only http/https open directly; everything else typed becomes a search. The window title always starts with the real host, with `Not secure: ` for http except loopback.
- Popups the user didn't start are refused; others get `NewWindow` through a deferral so the opener link survives.
- Host objects off, web messages off in pages, SmartScreen and certificate errors untouched, no debugging port, never elevated.
- Closing a pin puts its page away and keeps the pin. A held shortcut fires once. A crashed page reloads once, not in a loop; if the engine exits, every tab is recreated.
- When the engine's main process dies, everything of it is released at once, but a new one is started only after `BrowserProcessExited`. Started sooner, it shares the dying one's remains and crashes inside Microsoft's DLL. If it dies twice within 15 seconds, the page in front waits for F5 instead of loading again.
- Ads are blocked by the default lists of uBlock Origin Lite, applied by the engine itself. The rest of it, a background program and scripts in every page, cost 30 MB with nothing open and about 50 MB on a page.
- Pages nobody sees for a minute, and everything while the window is minimized, are set to the engine's low memory level (`Layer::lean`).
- With no page open for 12 seconds Drift lets the engine go and shows a picture of its own window, painted by the program (`src/browser/rest.rs`): about 2 MB instead of 113. A press, a key or a drop starts the engine again, and is passed on to it. While an address is typed, the view for its page is made beside the interface, and Enter works before the interface is there. The picture is kept in the data folder under `Resting`, named after everything it shows, so the next start can do without the engine too. Not while a screen reader is on.
- Without the `blocker` folder beside the exe Drift browses on, shows the shield as off and writes one line to `error.log`.
- The first version's `session.txt` and `history.txt` still load; lines it had and Drift doesn't are skipped.
- Session, history and settings are saved soon after each change, through a temporary file.
- `--data <folder>` uses another data folder. Default `%LOCALAPPDATA%\Drift`.

## Testing without getting in the way

The tests drive the real program while someone else uses the computer, so they must never disturb them.

- No real input, no focus changes, no clipboard, no sound, no full screen, no native dialogs.
- The window opens small at the right edge without being activated. One runs at a time, on its own `--data` folder.
- Clicks and keys go through the debugging port, which only the test's environment variable turns on, or are posted to Drift's own window.
- Pictures come from `Page.captureScreenshot` or `PrintWindow`, never from the screen. Wait half a second first: a window that is wholly covered draws slowly.

```powershell
$env:DRIFT_EXE = "dist\drift.exe"
python tests\test_browser.py
python tests\test_settings.py
python tests\test_tiles.py
```

Name one or more groups to run only those. Whatever needs a real keyboard, pointer or full screen is in `scripts/test-hands-on.ps1`, which takes over the screen for a short while.
