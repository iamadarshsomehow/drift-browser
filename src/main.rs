#![cfg_attr(windows, windows_subsystem = "windows")]
//! Drift. What the systems share is here; each has a host of its own.

mod address;
mod keys;
mod prefs;
mod scripts;
mod store;
#[cfg(windows)]
mod tiles;

#[cfg(windows)]
mod browser;
#[cfg(windows)]
mod layers;
#[cfg(windows)]
mod suggest;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows::{later, later_free, main as run, now, say, WM_SUGGESTED};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux::main as run;

/// The interface as one document, with the settings it draws.
fn page(settings: &str) -> String {
    // Inside a script element, only a closing tag could end the settings early.
    let settings = settings.replace("</", "<\\/");
    [
        ("/*UI_CSS*/", include_str!("../ui/ui.css")),
        ("/*SETTINGS_CSS*/", include_str!("../ui/settings.css")),
        ("/*SETTINGS_JSON*/", &settings),
        ("/*UI_JS*/", include_str!("../ui/ui.js")),
        ("/*SETTINGS_JS*/", include_str!("../ui/settings.js")),
    ]
    .iter()
    .fold(include_str!("../ui/index.html").to_string(), |page, (mark, part)| page.replacen(mark, part, 1))
}

fn main() -> impl std::process::Termination {
    run()
}
