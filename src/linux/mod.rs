//! Drift on Linux: startup, the one window, and the jobs run from the main loop.

mod blocker;
mod browser;
#[cfg(feature = "test-door")]
mod door;
mod keynames;
mod suggest;
mod ui;

use browser::App;
use crate::fortress;
use gtk::{gio, glib, prelude::*};
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    hash::{DefaultHasher, Hash, Hasher},
    path::{Path, PathBuf},
    process::ExitCode,
};

type Job = Box<dyn FnOnce(&mut App)>;
enum Queued {
    WithApp(Job),
    /// For dialogs and anything else that runs a main loop of its own, when nothing may hold the app.
    Free(Box<dyn FnOnce()>),
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    static JOBS: RefCell<VecDeque<Queued>> = const { RefCell::new(VecDeque::new()) };
    static POSTED: Cell<bool> = const { Cell::new(false) };
}

fn queue(job: Queued) {
    JOBS.with_borrow_mut(|j| j.push_back(job));
    if !POSTED.replace(true) {
        glib::idle_add_local_full(glib::Priority::DEFAULT, || {
            POSTED.set(false);
            drain();
            glib::ControlFlow::Break
        });
    }
}

/// Runs a job from the main loop, in order. What changes the app must not run inside a signal of its own making.
pub fn later(job: impl FnOnce(&mut App) + 'static) {
    queue(Queued::WithApp(Box::new(job)));
}

pub fn later_free(job: impl FnOnce() + 'static) {
    queue(Queued::Free(Box::new(job)));
}

/// Runs a job after some time.
pub fn after(ms: u64, job: impl FnOnce(&mut App) + 'static) {
    glib::timeout_add_local_once(std::time::Duration::from_millis(ms), || later(job));
}

/// Runs at once, for signals that need an answer. None: the app is busy further up the stack.
/// Jobs still queued stay queued: one of them may close the very view this signal comes from.
pub fn now<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    let (result, dirty) = APP.with(|app| {
        app.try_borrow_mut().ok()?.as_mut().map(|a| {
            let r = f(a);
            (r, a.is_dirty())
        })
    })?;
    if dirty || JOBS.with_borrow(|j| !j.is_empty()) {
        later(|_| {});
    }
    Some(result)
}

fn drain() {
    loop {
        if APP.with(|a| a.try_borrow_mut().is_err()) {
            return;
        }
        let Some(job) = JOBS.with_borrow_mut(|j| j.pop_front()) else { break };
        match job {
            Queued::WithApp(f) => APP.with_borrow_mut(|a| _ = a.as_mut().map(f)),
            Queued::Free(f) => f(),
        }
    }
    APP.with(|a| {
        if let Some(app) = a.try_borrow_mut().ok().as_mut().and_then(|a| a.as_mut()) {
            app.flush();
        }
    });
}

/// Saves everything and closes the window, which ends Drift. Runs outside any use of the app.
pub fn close_window() {
    later_free(|| {
        if let Some(app) = APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.take())) {
            app.shut_down();
        }
    });
}

/// Where Drift keeps its things, and what goes to the cache.
struct Places {
    data: PathBuf,
    cache: PathBuf,
    downloads: PathBuf,
}

const NAME: &str = if fortress::ON { "app.drift.fortress" } else { "app.drift.browser" };
const FOLDER: &str = if fortress::ON { "drift-fortress" } else { "drift" };

pub fn main() -> ExitCode {
    let mut chosen = None;
    let mut open: Vec<String> = vec![];
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--data" {
            chosen = args.next().map(PathBuf::from);
        } else if arg == "--version" {
            println!("{} {}", fortress::NAME, env!("DRIFT_VERSION"));
            return ExitCode::SUCCESS;
        } else if arg == "--help" || arg == "-h" {
            println!("Usage: drift [--data FOLDER] [ADDRESS...]");
            return ExitCode::SUCCESS;
        } else if let Ok(text) = arg.into_string() {
            open.push(text);
        }
    }
    let (id, places) = match chosen {
        Some(folder) => {
            let folder = std::path::absolute(&folder).unwrap_or(folder);
            // One window per data folder: a second launch only brings the first window forward.
            let mut hash = DefaultHasher::new();
            folder.hash(&mut hash);
            (format!("{NAME}.d{:016x}", hash.finish()), Places { cache: folder.join("cache"), data: folder, downloads: downloads() })
        }
        None => (NAME.into(), Places { data: glib::user_data_dir().join(FOLDER), cache: glib::user_cache_dir().join(FOLDER), downloads: downloads() }),
    };
    if let Err(e) = make_private(&places.data) {
        eprintln!("Drift can't use the folder {}: {e}", places.data.display());
        return ExitCode::FAILURE;
    }

    // Without a graphics card GTK would have a stand-in for one worked out by the processor, which takes 50 to 150 MB and is slower
    // than plain drawing. Nothing else runs yet that could be reading the environment.
    if !has_graphics_card() {
        let no_card = if gtk::minor_version() < 16 { ("GDK_DEBUG", "gl-disable") } else { ("GDK_DISABLE", "gl") };
        for (name, value) in [("GSK_RENDERER", "cairo"), no_card] {
            if std::env::var_os(name).is_none() {
                std::env::set_var(name, value);
            }
        }
    }
    if fortress::ON {
        // The engine's processes read these: scripts are only interpreted, no WebAssembly, and it is Greenwich everywhere.
        for (name, value) in [("JSC_useJIT", "0"), ("JSC_useWasm", "0"), ("JSC_useWebAssembly", "0"), ("TZ", "UTC"), ("WEBKIT_INSPECTOR_SERVER", ""), ("WEBKIT_INSPECTOR_HTTP_SERVER", "")] {
            if value.is_empty() { std::env::remove_var(name) } else { std::env::set_var(name, value) }
        }
    }
    glib::set_prgname(Some(NAME));
    glib::set_application_name(fortress::NAME);
    let app = gtk::Application::new(Some(&id), gio::ApplicationFlags::HANDLES_COMMAND_LINE);
    let places = RefCell::new(Some(places));
    app.connect_command_line(move |app, line| {
        if let Some(places) = places.take() {
            APP.set(Some(App::new(app, places.data, places.cache, places.downloads.to_string_lossy().into_owned())));
            _ = now(|a| a.start());
        }
        let open: Vec<String> = line.arguments().into_iter().skip(1).filter_map(|a| a.into_string().ok()).collect();
        later(move |a| {
            a.present();
            open.iter().for_each(|text| a.open_from_outside(text));
        });
        glib::ExitCode::SUCCESS
    });
    // Logging out ends programs this way.
    for signal in [1, 2, 15] {
        glib_unix::unix_signal_add_local_once(signal, close_window);
    }
    open.insert(0, NAME.into());
    let code = app.run_with_args(&open);
    // Closed from outside, as by the desktop's own Quit.
    if let Some(app) = APP.take() {
        app.shut_down();
    }
    ExitCode::from(code.get())
}

fn has_graphics_card() -> bool {
    let drawn_by_software = std::env::var_os("LIBGL_ALWAYS_SOFTWARE").is_some_and(|v| v != "0" && v != "false");
    !drawn_by_software && std::fs::read_dir("/dev/dri").is_ok_and(|all| all.flatten().any(|f| f.file_name().to_string_lossy().starts_with("renderD")))
}

fn downloads() -> PathBuf {
    glib::user_special_dir(glib::UserDirectory::Downloads).unwrap_or_else(|| glib::home_dir().join("Downloads"))
}

/// History and sign-ins are nobody else's business.
fn make_private(folder: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(folder)
}
