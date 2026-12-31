//! What makes Drift Fortress another browser than Drift. It is the same program, built with `--features fortress`:
//! every tab is a private one, sites run no scripts until told they may, and nothing goes out unencrypted.

use serde_json::json;

pub const ON: bool = cfg!(feature = "fortress");
pub const NAME: &str = if ON { "Drift Fortress" } else { "Drift" };

/// Settings that are what Fortress is for, so nothing changes them.
const FIXED: &[(&str, &str)] = &[
    ("shield", "true"), ("sites.keep", "false"), ("privacy.clickIDs", "true"), ("privacy.gpc", "true"), ("privacy.httpsFirst", "true"), ("start.fresh", "true"),
    ("search.suggest", "false"), ("downloads.ask", "true"), ("tabs.lazy", "false"),
];

pub fn fixed(key: &str) -> Option<&'static str> {
    FIXED.iter().find(|f| ON && f.0 == key).map(|f| f.1)
}

/// Runs before each page's own scripts, on sites that may have them. What it says is the same on every computer.
pub fn shield() -> String {
    let start = json!({"cores": 4, "touch": 0, "screen": [1920, 1080], "bar": 40, "ratio": 1, "utc": cfg!(target_os = "linux")});
    format!("{}({start});", include_str!("../data/fortress.js").trim_end())
}

/// The name a site goes by, with or without www. What is under it, or beside it, may be somebody else's.
pub fn site(host: &str) -> &str {
    host.strip_prefix("www.").unwrap_or(host)
}

pub fn no_https(host: &str) -> String {
    format!("{host} has no secure connection, so Drift Fortress didn't open it")
}

/// Files that can do something by themselves when opened.
pub fn risky(name: &str) -> bool {
    const KINDS: &[&str] = &[
        "exe", "msi", "msix", "appx", "appinstaller", "bat", "cmd", "com", "scr", "pif", "ps1", "psm1", "vbs", "vbe", "js", "jse", "wsf", "wsh", "hta", "jar", "lnk", "url", "reg", "cpl", "dll",
        "sys", "msc", "chm", "gadget", "iso", "img", "vhd", "vhdx", "one", "docm", "xlsm", "pptm", "xll", "settingcontent-ms", "application", "library-ms", "search-ms", "deb", "rpm", "appimage",
        "sh", "run", "desktop", "flatpakref", "py", "pl", "rb", "apk", "html", "htm", "svg", "xhtml", "mht", "mhtml",
    ];
    // Windows drops dots and spaces at the end.
    name.trim_end_matches(['.', ' ']).rsplit_once('.').is_some_and(|(_, end)| KINDS.contains(&end.to_ascii_lowercase().as_str()))
}

/// How the engine is started on Windows. All of it was tried: tests/test_fortress.py looks for each from inside a page.
#[cfg(windows)]
pub const ENGINE: &str = "--js-flags=--jitless,--no-expose-wasm --webrtc-ip-handling-policy=disable_non_proxied_udp --force-webrtc-ip-handling-policy=disable_non_proxied_udp \
--disable-reading-from-canvas --disable-3d-apis --site-per-process --no-pings --disable-domain-reliability --disable-background-networking --disable-breakpad --disable-speech-api \
--dns-prefetch-disable --disable-features=msSmartScreenProtection,BackForwardCache --disable-blink-features=WebBluetooth,WebUSB,WebHID,Serial,WebXR,SharedWorker,ScriptedSpeechSynthesis,ScriptedSpeechRecognition,FontAccess,EyeDropperAPI";

/// Parts of WebKit no page gets. Those that spare the user's own fonts and other ways to be told apart, and those that are rarely
/// needed and often broken into.
#[cfg(target_os = "linux")]
pub const WITHOUT: &[&str] = &[
    "WebGL", "AllowWebGLInWorkers", "WebGPU", "WebRTC", "PeerConnection", "PeerConnectionEnabled", "WebXR", "Gamepads", "ServiceWorkers", "ServiceWorkersEnabled", "MediaDevices", "MediaRecorder", "GeolocationAPI",
    "Notifications", "PushAPI", "SpeechRecognition", "SpeechSynthesisAPI", "PrivateClickMeasurement", "PrivateTokenUsageByThirdParty", "ShouldAllowUserInstalledFonts", "ScreenOrientationAPI", "WebAuthentication",
    "SharedWorker", "OffscreenCanvasInWorkers", "LinkDNSPrefetch", "LinkPreconnect", "LinkPreconnectEarlyHints", "PDFJSViewer", "MathML", "LargestContentfulPaint", "PermissionsAPI", "DeviceOrientationEvent", "WebCodecsVideo",
    "WebCodecsAudio", "WebTransport", "WebAssemblyESMIntegration",
];
#[cfg(target_os = "linux")]
pub const WITH: &[&str] = &["ForceLockdownFontParser", "LockdownFontParser", "LinkSanitizer", "FilterLinkDecorationByDefault", "LocalNetworkAccess"];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_site_is_itself_alone() {
        for (host, yes) in [("example.com", true), ("www.example.com", true), ("a.example.com", false), ("badexample.com", false), ("example.com.evil.net", false), ("", false)] {
            assert_eq!(site("www.example.com") == site(host), yes, "{host}");
        }
        assert!(site("www.co.uk") != site("bank.co.uk"));
    }

    #[test]
    fn files_that_run() {
        for (name, yes) in [("a.pdf.exe", true), ("a.EXE", true), ("a.exe. ", true), ("a.pdf", false), ("exe", false), ("photo.jpg", false)] {
            assert_eq!(risky(name), yes, "{name}");
        }
    }
}
