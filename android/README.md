# Drift for Android

Version 3.0.1, package `app.drift.browser`, Android 10 and later. Kotlin and platform views over Android System WebView; the only library is `androidx.webkit`.

## Build
Needs JDK 21 and an Android SDK with platform 36.1 and build tools 36.0.0.

1. Keep `android/` and `data/` side by side: the build reads `../data/settings.json` and `../data/fortress.js`. On Windows, use a folder with a short path.
2. Write `android/local.properties` with one line, such as `sdk.dir=C\:/Users/you/AppData/Local/Android/Sdk`.
3. With `JAVA_HOME` set to the JDK, run in `android/`:

```
gradlew testDebugUnitTest assembleDebug assembleRelease
```

The build makes two apps: Drift, and Drift Fortress (`app.drift.fortress`), which is the same code with `BuildConfig.FORTRESS` on and the files in `app/src/fortress` laid over it. The results are in `app/build/outputs/apk/drift` and `app/build/outputs/apk/fortress`. The release ones must be signed before a phone accepts them.

## Files (`app/src/main/java/app/drift/browser`)
| File | Purpose |
|---|---|
| `Address.kt` | what typed text means; a port of `src/address.rs` with its test cases |
| `Tabs.kt`, `Store.kt`, `Prefs.kt`, `Disk.kt` | tabs; history and what is kept per site; settings; atomic files |
| `Blocker.kt` | ad blocking by domain, and which addresses a page may go to |
| `Page.kt`, `Scripts.kt` | one tab's WebView, and the scripts it runs |
| `Deck.kt` | where the pages lie: one, or two with a divider |
| `MainActivity.kt`, `Panels.kt`, `SettingsPanel.kt`, `Asks.kt`, `Ui.kt` | the window, address field, tab list, menu, Settings, questions, colours |

`app/settings-android.json` lists the settings that work here, with the phone's words laid over those of `data/settings.json`. The build fails when an id isn't in the shared file; a test fails when one has no control. `app/src/main/assets/blocked.txt` is the ad list: one domain a line, written by hand, not taken from a filter list.

## Rules
- The web engine loads with the first page (`MainActivity.start`). Until then nothing may touch `android.webkit` beyond asking which engine there is: loading it took an empty Drift from 24 to 75 MB.
- `tab.url` is written only in `Page.arrived`, when the engine says a document took the last one's place. `WebView.getUrl()` can name a page that hasn't arrived, so it is never shown.
- Pages get no JavaScript interface. Scripts run in the page's own world, so their answers are untrusted, and a page is only given its own site's hidden things.
- Drift never repeats a page's own request itself: the site would see it as typed by the user. Click ids are therefore taken out inside the page, and HTTPS first applies only to addresses the user typed or another app sent.
- Other apps are opened only after a tap and a question, and an `intent:` link loses its component, selector and flags.
- Certificate errors are never let through. A crashed page loads again once; a second crash within 15 seconds waits for the user.
- In split view one page is in front. A touch on the other brings it there first, and only the one in front may ask, open windows or start another app.
- Private tabs are written (`Tab.secret`, `Drift.secret`) but switched off by `Drift.TRIED`. They need an engine with profiles, and have not been tried on one.
- A file that can't be read is renamed to `.unreadable` and never written over.

## Known limits
- Ad blocking refuses whole domains only. Ads a site serves itself, such as those inside videos, stay.
- Global Privacy Control is only readable by the page. WebView can't add the header to every request.
- Reading mode, hiding and desktop layout work on the page, not inside its frames.
- Files a page makes itself (`blob:`, `data:`) can't be saved, sites that ask for a password in a browser dialog (HTTP sign-in) can't be opened, and the upload picker doesn't offer the camera.
- Android's download manager fetches the file again with the site's cookies, so downloads that answer a form may fail.
- After Android ends the app, tabs come back at their address, without their Back history.
