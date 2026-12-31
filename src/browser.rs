//! The browser itself: tabs, commands, what the engine reports, and what the settings do.

mod rest;
mod tiling;

use crate::{
    address, fortress,
    keys::{key_name, Combo, Shortcuts},
    later, later_free,
    layers::{self, flag, text, Drag, Input, Layer, Look, Scene, Stage, Which},
    now,
    prefs::Prefs,
    say, scripts,
    store::{self, bare, log, matches, SavedTab, Saver, Session, Store},
    tiles,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    cell::Cell,
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    rc::Rc,
    time::{Duration, Instant},
};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::{
    core::{*, Error, Result},
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{Com::*, DataExchange::*, Memory::*, Ole::*, Registry::*, Threading::GetCurrentProcessId},
        UI::{Controls::WM_MOUSELEAVE, HiDpi::GetDpiForWindow, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
};

/// Subscribes to one of the engine's events.
macro_rules! on {
    ($from:expr, $add:ident, $handler:ident, $f:expr) => {{
        let mut token = 0;
        $from.$add(&$handler::create(Box::new($f)), &mut token)?;
    }};
}

const TIMER_STATE: usize = 1;
const TIMER_SAVE: usize = 2;
const TIMER_TICK: usize = 3;
const TIMER_BLOCKER: usize = 4;
const TIMER_UPGRADE: usize = 5;
const TIMER_ENGINE: usize = 6;
const TIMER_UI: usize = 7;
const TIMER_GLIDE: usize = 8;
const TIMER_SUGGEST: usize = 9;
const TIMER_REST: usize = 10;
const TIMER_WOKEN: usize = 11;
const TIMER_BLOCKER_AGAIN: usize = 12;
/// The name in the manifest scripts/build.ps1 writes.
const BLOCKER: &str = "Drift block lists";
const FRAME: Duration = Duration::from_millis(16);

/// Answers from the thread that asks the search engine.

fn page() -> String {
    crate::page(include_str!("../data/settings.json"))
}

/// What the interface may ask for. Anything else is dropped.
#[derive(Deserialize)]
#[serde(tag = "cmd", rename_all = "kebab-case")]
enum Cmd {
    Ready,
    Regions { rects: Vec<Area> },
    Activate { id: u32 },
    Close { id: u32 },
    Newtab,
    Move { id: u32, to: usize },
    Pin { id: u32 },
    Tabmenu { id: u32, x: f64, y: f64 },
    MenuPick { token: u32, id: Option<String> },
    Answer { token: u32, yes: bool },
    Back,
    Forward,
    Reload,
    FieldOpen { mode: Mode },
    FieldClose,
    Suggest { query: String, mode: Mode },
    Go { text: String, #[serde(default)] shift: Option<bool> },
    GoUrl { url: String },
    Float,
    Read,
    Hide,
    ToggleBlocking,
    Fold,
    /// The column's edge being pulled. It is kept once it is let go.
    Width { w: f64, #[serde(default)] done: bool },
    Set { key: String, value: Value },
    Reset { key: String },
    Action { id: String },
    Bind { id: String, keys: Option<String> },
    Recording { on: bool },
    SettingsOpen { #[serde(default)] page: Option<String> },
    SettingsClose,
    FocusPage,
    /// A command by its name, from the list of them.
    Run { id: String },
    Mute { id: u32 },
    Space { n: u8 },
    TileGrab { id: u32 },
    TileFocus { id: u32 },
}

#[derive(Deserialize)]
struct Area {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Mode {
    Address,
    Tabs,
    History,
    Bookmarks,
    Commands,
}

/// A window a page asked for, waiting for the tab that will be it.
struct Popup(ICoreWebView2NewWindowRequestedEventArgs, ICoreWebView2Deferral);

impl Drop for Popup {
    fn drop(&mut self) {
        _ = unsafe { self.1.Complete() };
    }
}

/// An http address being tried over https: where to go back to, and who asked.
struct Upgrade {
    url: String,
    since: Instant,
    ours: bool,
    from: String,
}

#[derive(Default)]
struct Tab {
    id: u32,
    /// The address of the page really shown, as the engine says. Only while nothing is shown is it where the tab will go.
    url: String,
    title: String,
    /// On its way, but not shown yet. Never put forward as the page's own address.
    pending: Option<String>,
    icon: Option<String>,
    pinned: bool,
    loading: bool,
    /// The page has something to show.
    painted: bool,
    asleep: bool,
    layer: Option<Layer>,
    /// Which view this is, so news from one already gone is ignored. 0: none, not even on its way.
    view: u32,
    /// Where to go once the view and the ad blocker are there.
    target: Option<String>,
    popup: Option<Popup>,
    /// Scripts being put in place. A page that started without them would miss them.
    waits: u32,
    /// Files still coming, which would stop if the view were closed.
    files: Rc<Cell<u32>>,
    seen: u64,
    order: u64,
    crashed: Option<Instant>,
    script: Option<String>,
    navigation: u64,
    /// Drift started that navigation, not the page.
    ours: bool,
    /// What Drift last asked the engine for, until its navigation starts.
    sent: Option<String>,
    /// The address an empty page takes first, before the site there may run scripts: see `starting`.
    clearing: Option<String>,
    /// What it shows is that empty page.
    hollow: bool,
    /// Between a page's start and its first content, when the engine's zoom isn't the user's doing.
    starting: bool,
    upgrade: Option<Upgrade>,
    cleaned: Option<(String, Instant)>,
    /// The workspace it is in, 1 to 9. The tabs of one lie together in the row, in the order of the workspaces.
    space: u8,
    /// Nothing of it is written down.
    private: bool,
    audible: bool,
    muted: bool,
}

impl Tab {
    fn host(&self) -> String {
        address::host(&self.url)
    }
    fn blank(&self) -> bool {
        self.url.is_empty()
    }
    /// Where it will be if nothing stops it.
    fn going(&self) -> &str {
        self.pending.as_deref().filter(|p| address::is_web(p)).unwrap_or(&self.url)
    }
    fn shown(&self) -> Option<&Layer> {
        self.layer.as_ref().filter(|_| self.painted)
    }
}

pub struct App {
    hwnd: HWND,
    folder: PathBuf,
    saver: Saver,
    prefs: Prefs,
    keys: Shortcuts,
    store: Store,

    stage: Stage,
    env: Option<ICoreWebView2Environment>,
    /// The engine that died and all its views, held until its process is gone.
    dying: Option<(ICoreWebView2Environment, Vec<Layer>)>,
    engine_died: Option<Instant>,
    ui: Option<Layer>,
    ui_view: u32,
    ui_ready: bool,
    ui_crashed: Option<Instant>,
    views: u32,

    tabs: Vec<Tab>,
    active: u32,
    ids: u32,
    order: u64,
    closed: Vec<(String, String)>,
    /// Views of closed tabs, kept until their files are down.
    parked: Vec<(Layer, Rc<Cell<u32>>)>,

    blocker: Option<ICoreWebView2BrowserExtension>,
    /// Pages wait for the ad blocker, so the first one is covered too.
    blocker_done: bool,
    /// It failed once and is tried again.
    blocker_again: bool,
    /// Hosts that turned out to have no https, until Drift closes.
    http_only: HashSet<String>,
    /// Sites that may run scripts in Drift Fortress, until it closes. Never written down.
    trusted: HashSet<String>,

    folded: bool,
    settings: bool,
    field: Option<Mode>,
    /// The open field makes a new tab instead of moving this one.
    field_new: bool,
    recording: bool,
    menu: Option<(u32, u32)>,
    question: Option<(u32, Question)>,
    tokens: u32,
    asked: String,
    rows: Vec<Value>,
    /// The words to ask the search engine about, and the address that answers.
    asking: Option<(String, String)>,

    floating: Option<u32>,
    /// The video came out because Drift was left, and goes back in on return.
    floated_away: bool,

    scale: f64,
    /// What the pages have to share.
    area: RECT,
    /// The pages on screen, bottom to top, and where each belongs.
    places: Vec<(u32, RECT)>,
    gliding: Vec<tiling::Glide>,
    groups: Vec<tiles::Group>,
    space: u8,
    carry: Option<tiling::Carry>,
    /// Where the pointer was last, and which page it was over.
    pointer: (f64, f64),
    hovering: Option<Which>,
    /// Whether ads are blocked in private tabs too. None: not known yet.
    private_blocker: Option<bool>,
    private_shield: Option<ICoreWebView2BrowserExtension>,
    /// Private views waiting for it, and which set of private pages it is being added for.
    private_waiting: Vec<(u32, u32)>,
    private_round: u32,
    regions: Vec<RECT>,
    input: Input,
    focus: Which,
    /// The last press on a page: when, and whether its link should open behind.
    press: Option<(Instant, bool)>,
    page_full: bool,
    window_full: bool,
    before_full: Option<WINDOWPLACEMENT>,
    minimized: bool,
    rest: rest::Rest,
    /// When something was last done with the window itself.
    used: Instant,
    /// The column's width while its edge is pulled.
    side: Option<f64>,
    /// The page a video was floated from without a click, and when. The engine takes that for a click of the user's.
    lent: Option<(u32, Instant)>,

    dirty: bool,
    sent: Instant,
    title: String,
}

fn seconds_since(at: Option<Instant>) -> f64 {
    at.map_or(f64::MAX, |t| t.elapsed().as_secs_f64())
}

fn windows_is_dark() -> bool {
    let (mut light, mut size) = (1u32, 4u32);
    _ = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"), w!("AppsUseLightTheme"), RRF_RT_REG_DWORD, None, Some(&mut light as *mut u32 as _), Some(&mut size))
    };
    light == 0
}

/// What a question on screen is about.
#[derive(Clone, Copy, PartialEq)]
enum Question {
    Quit,
    /// What of the engine's to clear, and whether Drift's own history goes too.
    Clear(COREWEBVIEW2_BROWSING_DATA_KINDS, bool),
}

/// Runs outside any use of the app, which closing the window takes apart.
fn blocker_folder() -> PathBuf {
    std::env::current_exe().ok().and_then(|p| Some(p.parent()?.join("blocker"))).unwrap_or_default()
}

/// Whether Windows was told of a proxy. Without one, the engine would ask the network for it, and anyone there could answer.
fn has_proxy() -> bool {
    let key = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings");
    let (mut on, mut size) = (0u32, 4u32);
    unsafe {
        let set = RegGetValueW(HKEY_CURRENT_USER, key, w!("ProxyEnable"), RRF_RT_REG_DWORD, None, Some(&mut on as *mut _ as _), Some(&mut size)).is_ok() && on != 0;
        set || RegGetValueW(HKEY_CURRENT_USER, key, w!("AutoConfigURL"), RRF_RT_REG_SZ, None, None, None).is_ok()
    }
}

/// Asks before a file that can run. The engine asks nobody about it here.
fn dare(hwnd: HWND, path: &str) -> bool {
    let name = Path::new(path).file_name().unwrap_or_default().to_string_lossy().into_owned();
    let text = format!("{name} can run on this computer when it is opened, and could do harm. Nobody has checked it.\n\nSave it anyway?");
    unsafe { MessageBoxW(Some(hwnd), &HSTRING::from(text), w!("Drift Fortress"), MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2) == IDYES }
}

fn close_window() {
    later_free(|| {
        if let Some(hwnd) = now(|a| a.hwnd) {
            _ = unsafe { DestroyWindow(hwnd) };
        }
    });
}

impl App {
    pub fn new(hwnd: HWND, folder: PathBuf, downloads: String) -> Result<Self> {
        let saver = Saver::default();
        let prefs = Prefs::load(folder.join("settings.json"), downloads, saver.clone());
        Ok(Self {
            hwnd,
            keys: Shortcuts::load(&prefs.shortcuts),
            store: Store::load(folder.clone(), saver.clone()),
            prefs,
            folder,
            saver,
            stage: Stage::new(hwnd)?,
            env: None,
            dying: None,
            engine_died: None,
            ui: None,
            ui_view: 0,
            ui_ready: false,
            ui_crashed: None,
            views: 0,
            tabs: vec![],
            active: 0,
            ids: 0,
            order: 0,
            closed: vec![],
            parked: vec![],
            blocker: None,
            blocker_done: false,
            blocker_again: false,
            http_only: HashSet::new(),
            trusted: HashSet::new(),
            folded: false,
            settings: false,
            field: None,
            field_new: false,
            recording: false,
            menu: None,
            question: None,
            tokens: 0,
            asked: String::new(),
            rows: vec![],
            asking: None,
            floating: None,
            floated_away: false,
            scale: 1.0,
            area: RECT::default(),
            places: vec![],
            gliding: vec![],
            groups: vec![],
            space: 1,
            carry: None,
            pointer: (0.0, 0.0),
            hovering: None,
            private_blocker: None,
            private_shield: None,
            private_waiting: vec![],
            private_round: 0,
            regions: vec![],
            input: Input::default(),
            focus: Which::Ui,
            press: None,
            page_full: false,
            window_full: false,
            before_full: None,
            minimized: false,
            rest: Default::default(),
            used: Instant::now(),
            side: None,
            lent: None,
            dirty: false,
            sent: Instant::now(),
            title: String::new(),
        })
    }

    /// Brings back the last session and starts the engine. Returns where the window goes, and whether it fills the screen.
    pub fn start(&mut self) -> (WINDOWPLACEMENT, bool) {
        let saved = self.store.session();
        self.folded = saved.folded || self.prefs.on("sidebar.hides");
        let fresh = self.prefs.on("start.fresh");
        let life = self.life();
        let mut tabs: Vec<(u32, SavedTab)> = (0..).zip(saved.tabs).collect();
        tabs.sort_by_key(|(_, t)| (t.space, !t.pinned));
        let mut ids = HashMap::new();
        for (place, t) in tabs {
            if !t.pinned && (fresh || !t.active && life.is_some_and(|l| t.seen + l < store::now())) {
                self.closed.push((t.url, t.title));
                continue;
            }
            self.space = t.space;
            let id = self.add_tab(&t.url, self.tabs.len());
            ids.insert(place, id);
            let tab = self.tab_mut(id);
            (tab.title, tab.pinned, tab.seen) = (t.title, t.pinned, t.seen);
            if t.active && !fresh {
                self.active = id;
            }
        }
        self.load_tiles(&saved.tiles, &ids);
        self.space = self.tab(self.active).map_or(1, |t| t.space);
        let first = if self.active == 0 { self.add_tab("", self.end()) } else { std::mem::take(&mut self.active) };
        self.dress();
        self.activate(first);
        self.layout();
        // With nothing to load, `begin` decides once the window is on screen.
        self.rest.undecided = self.visible().iter().all(|id| self.tab(*id).is_some_and(Tab::blank));
        if !self.rest.undecided {
            self.start_engine();
        }
        _ = layers::accept_drops(self.hwnd, |step, keys, at, effect| _ = now(|a| a.drag(step, keys, at, effect)));
        self.timer(TIMER_TICK, 30_000);

        unsafe {
            let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
            let mut area = RECT::default();
            _ = SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&mut area as *mut _ as _), Default::default());
            let (w, h) = (area.right - area.left, area.bottom - area.top);
            p.rcNormalPosition = RECT { left: area.left + w / 10, top: area.top + h / 12, right: area.left + w * 9 / 10, bottom: area.top + h * 11 / 12 };
            p.showCmd = SW_HIDE.0 as u32;
            if let Some(([x, y, w, h], _)) = saved.window {
                let r = RECT { left: x, top: y, right: x.saturating_add(w), bottom: y.saturating_add(h) };
                // Not on a screen that is no longer there.
                if !MonitorFromRect(&r, MONITOR_DEFAULTTONULL).is_invalid() {
                    p.rcNormalPosition = r;
                }
            }
            (p, saved.window.is_some_and(|w| w.1))
        }
    }

    fn timer(&self, id: usize, ms: u32) {
        unsafe { SetTimer(Some(self.hwnd), id, ms, None) };
    }

    fn stop_timer(&self, id: usize) {
        _ = unsafe { KillTimer(Some(self.hwnd), id) };
    }

    fn log(&self, what: &str, e: impl std::fmt::Display) {
        log(Some(&self.folder), &format!("{what}: {e}"));
    }

    // ---------- The engine ----------

    fn start_engine(&mut self) {
        let options = CoreWebView2EnvironmentOptions::default();
        unsafe { options.set_are_browser_extensions_enabled(true) };
        if fortress::ON {
            unsafe {
                options.set_additional_browser_arguments(format!("{}{}", fortress::ENGINE, if has_proxy() { "" } else { " --no-proxy-server" }));
                options.set_language("en-US".into());
                // Reports of a crash hold parts of the page.
                options.set_is_custom_crash_reporting_enabled(true);
            }
        }
        let options: ICoreWebView2EnvironmentOptions = options.into();
        let handler = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(|error, env| {
            later(move |a| match error.and(env.ok_or(E_POINTER.into())) {
                Ok(env) => a.engine_ready(env),
                Err(e) => a.no_engine(e),
            });
            Ok(())
        }));
        let data = HSTRING::from(self.folder.join("WebView2").as_os_str());
        if let Err(e) = unsafe { CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &data, &options, &handler) } {
            self.no_engine(e);
        }
    }

    fn no_engine(&mut self, e: Error) {
        self.log("engine", &e);
        later_free(|| {
            say("Drift needs the Microsoft Edge WebView2 Runtime, which couldn't be started. It comes with Windows 11 and can be downloaded from Microsoft.");
            close_window();
        });
    }

    fn engine_ready(&mut self, env: ICoreWebView2Environment) {
        self.views += 1;
        let view = self.views;
        let watched = || -> Result<()> {
            unsafe {
                on!(env.cast::<ICoreWebView2Environment5>()?, add_BrowserProcessExited, BrowserProcessExitedEventHandler, move |_, _| {
                    // Late news of an engine already replaced is not about this one.
                    later(move |a| if a.dying.is_some() || a.ui_view == view { a.engine_exited() });
                    Ok(())
                })
            };
            Ok(())
        };
        if let Err(e) = watched() {
            self.log("engine", e);
        }
        self.env = Some(env.clone());
        self.ui_view = view;
        let made = self.stage.create(&env, self.hwnd, true, false, move |layer| later(move |a| a.ui_made(view, layer)));
        if let Err(e) = made {
            self.no_engine(e);
        }
        let waiting: Vec<u32> = self.tabs.iter().filter(|t| t.target.is_some()).map(|t| t.id).collect();
        for id in waiting {
            self.make_view(id);
        }
        if self.typing_at_rest() {
            self.get_page_ready();
        }
    }

    fn ui_made(&mut self, view: u32, layer: Result<Layer>) {
        if view != self.ui_view {
            return;
        }
        let ready = layer.and_then(|l| {
            self.set_up_ui(&l, view)?;
            Ok(l)
        });
        match ready {
            Ok(l) => {
                self.ui = Some(l);
                self.apply_profile();
                self.load_blocker();
                self.layout();
                if !self.waking() {
                    self.focus_now();
                }
            }
            Err(e) => self.no_engine(e),
        }
    }

    fn set_up_ui(&self, l: &Layer, view: u32) -> Result<()> {
        unsafe {
            l.ctl.cast::<ICoreWebView2Controller2>()?.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR::default())?;
            let s = l.wv.Settings()?;
            s.SetAreHostObjectsAllowed(false)?;
            s.SetAreDevToolsEnabled(false)?;
            s.SetIsStatusBarEnabled(false)?;
            s.SetIsZoomControlEnabled(false)?;
            s.SetAreDefaultScriptDialogsEnabled(false)?;
            s.cast::<ICoreWebView2Settings3>()?.SetAreBrowserAcceleratorKeysEnabled(false)?;
            s.cast::<ICoreWebView2Settings4>()?.SetIsGeneralAutofillEnabled(false)?;
            s.cast::<ICoreWebView2Settings4>()?.SetIsPasswordAutosaveEnabled(false)?;
            s.cast::<ICoreWebView2Settings5>()?.SetIsPinchZoomEnabled(false)?;
            s.cast::<ICoreWebView2Settings6>()?.SetIsSwipeNavigationEnabled(false)?;
            if fortress::ON {
                // The engine asks Microsoft about every address while even one view wants it to.
                s.cast::<ICoreWebView2Settings8>()?.SetIsReputationCheckingRequired(false)?;
            }

            // It draws the one page it was given and can never leave it.
            on!(l.wv, add_NavigationStarting, NavigationStartingEventHandler, move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let uri = text(|p| args.Uri(p));
                if !uri.starts_with("data:text/html") && uri != "about:blank" {
                    args.SetCancel(true)?;
                }
                Ok(())
            });
            on!(l.wv, add_NewWindowRequested, NewWindowRequestedEventHandler, |_, args| args.map_or(Ok(()), |a| a.SetHandled(true)));
            on!(l.wv, add_WebMessageReceived, WebMessageReceivedEventHandler, move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let message = text(|p| args.WebMessageAsJson(p));
                later(move |a| {
                    if a.ui_view == view {
                        match serde_json::from_str(&message) {
                            Ok(cmd) => a.command(cmd),
                            Err(e) => a.log("message", e),
                        }
                    }
                });
                Ok(())
            });
            on!(l.wv, add_ProcessFailed, ProcessFailedEventHandler, move |_, args| {
                let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
                args.map_or(Ok(()), |a| a.ProcessFailedKind(&mut kind))?;
                later(move |a| a.ui_failed(view, kind));
                Ok(())
            });
            on!(l.ctl.cast::<ICoreWebView2Controller3>()?, add_RasterizationScaleChanged, RasterizationScaleChangedEventHandler, |_, _| {
                later(|a| a.layout());
                Ok(())
            });
            self.wire_input(l, Which::Ui)?;
            l.wv.NavigateToString(&HSTRING::from(page()))?;
            l.ctl.SetIsVisible(true)
        }
    }

    fn wire_input(&self, l: &Layer, which: Which) -> Result<()> {
        unsafe {
            on!(l.comp, add_CursorChanged, CursorChangedEventHandler, |_, _| {
                later(|a| _ = a.set_cursor());
                Ok(())
            });
            on!(l.ctl, add_GotFocus, FocusChangedEventHandler, move |_, _| {
                later(move |a| match which {
                    // The keys belong to the page that is marked as having them, whatever another one beside it does.
                    Which::Page(id) if id != a.active => a.focus_now(),
                    _ => a.focus = which,
                });
                Ok(())
            });
            on!(l.ctl, add_AcceleratorKeyPressed, AcceleratorKeyPressedEventHandler, move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let mut kind = COREWEBVIEW2_KEY_EVENT_KIND::default();
                args.KeyEventKind(&mut kind)?;
                if kind != COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN && kind != COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN {
                    return Ok(());
                }
                let (mut key, mut status) = (0, COREWEBVIEW2_PHYSICAL_KEY_STATUS::default());
                args.VirtualKey(&mut key)?;
                args.PhysicalKeyStatus(&mut status)?;
                if now(|a| a.key(key, status.WasKeyDown.as_bool(), which)).unwrap_or(false) {
                    args.SetHandled(true)?;
                }
                Ok(())
            });
        }
        Ok(())
    }

    fn ui_failed(&mut self, view: u32, kind: COREWEBVIEW2_PROCESS_FAILED_KIND) {
        if view != self.ui_view {
            return;
        }
        if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED {
            self.engine_gone();
        } else if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED {
            (self.ui_ready, self.question, self.menu) = (false, None, None);
            // One that dies at once again gets some time in between.
            if seconds_since(self.ui_crashed.replace(Instant::now())) > 5.0 { self.load_ui() } else { self.timer(TIMER_UI, 5000) }
        }
    }

    fn load_ui(&self) {
        self.stop_timer(TIMER_UI);
        if let Some(ui) = &self.ui {
            _ = unsafe { ui.wv.NavigateToString(&HSTRING::from(page())) };
        }
    }

    /// The engine's main process died. Its DLL still has news of that for every view on its way, and crashes if a view
    /// is released first; a new engine started meanwhile would share the old one's remains. So the views are only set
    /// aside here, and `engine_exited`, which comes when the process is really gone, releases them and starts anew.
    fn engine_gone(&mut self) {
        let Some(env) = self.env.take() else { return };
        self.log("engine", "the browser process exited");
        let mut old: Vec<Layer> = self.ui.take().into_iter().chain(self.parked.drain(..).map(|p| p.0)).collect();
        old.extend(self.tabs.iter_mut().filter_map(unload));
        self.dying = Some((env, old));
        (self.ui_view, self.ui_ready, self.question, self.menu) = (0, false, None, None);
        (self.blocker, self.blocker_done, self.floating) = (None, false, None);
        self.forget_private();
        self.stop_timer(TIMER_BLOCKER);
        self.page_full = false;
        self.update_full();
        self.show();
        // In case the engine never says so.
        self.timer(TIMER_ENGINE, 5000);
    }

    fn engine_exited(&mut self) {
        if self.rested() {
            return;
        }
        self.engine_gone();
        if self.dying.take().is_none() {
            return;
        }
        self.stop_timer(TIMER_ENGINE);
        // A page that takes the whole engine down would do it again.
        let again = seconds_since(self.engine_died.replace(Instant::now())) < 15.0;
        self.start_engine();
        if !again {
            self.open_visible();
        }
    }

    /// Settings the engine keeps for every page at once.
    fn apply_profile(&self) {
        if let Some(profile) = self.profile() {
            self.dress_profile(&profile, false);
        }
        // One private page speaks for all of them.
        if let Some(l) = self.tabs.iter().filter(|t| t.private).find_map(|t| t.layer.as_ref()) {
            _ = l.wv.cast::<ICoreWebView2_13>().and_then(|w| unsafe { w.Profile() }).map(|p| self.dress_profile(&p, true));
        }
    }

    fn dress_profile(&self, profile: &ICoreWebView2Profile, private: bool) {
        let look = match self.prefs.text("look").as_str() {
            // Dark pages would tell sites something.
            _ if fortress::ON && private => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_LIGHT,
            "light" => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_LIGHT,
            "dark" => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_DARK,
            _ => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_AUTO,
        };
        // Balanced stops known trackers on sites never visited; strict stops most, and shortens what sites keep.
        let trackers = if self.prefs.on("sites.keep") && !private { COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BALANCED } else { COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_STRICT };
        let done = unsafe {
            profile.SetPreferredColorScheme(look).and_then(|_| profile.SetDefaultDownloadFolderPath(&HSTRING::from(self.prefs.text("downloads")))).and_then(|_| profile.cast::<ICoreWebView2Profile3>()?.SetPreferredTrackingPreventionLevel(trackers))
        };
        if let Err(e) = done {
            self.log("profile", e);
        }
    }

    fn profile(&self) -> Option<ICoreWebView2Profile> {
        unsafe { self.ui.as_ref()?.wv.cast::<ICoreWebView2_13>().ok()?.Profile().ok() }
    }

    // ---------- Ad blocking (uBlock Origin Lite's block lists, which the engine applies by itself) ----------

    fn load_blocker(&mut self) {
        self.timer(TIMER_BLOCKER, 8000);
        let handler = ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(|error, list| {
            let (mut found, mut old) = (None, vec![]);
            if let (Ok(()), Some(list)) = (&error, &list) {
                let mut n = 0;
                unsafe { list.Count(&mut n)? };
                for x in (0..n).filter_map(|i| unsafe { list.GetValueAtIndex(i) }.ok()) {
                    match text(|p| unsafe { x.Name(p) }) {
                        name if name == BLOCKER => found = Some(x),
                        name if name.starts_with("uBlock") => old.push(x),
                        _ => {}
                    }
                }
            }
            // Up to 2.0.2 Drift had the whole of uBlock Origin Lite, with its background program.
            for x in old {
                _ = unsafe { x.Remove(&BrowserExtensionRemoveCompletedHandler::create(Box::new(|_| Ok(())))) };
            }
            later(move |a| match (error, found) {
                (Err(e), _) => a.blocker_failed(e),
                (_, Some(x)) => a.blocker_loaded(x, false),
                _ if a.prefs.on("shield") => a.add_blocker(false),
                _ => a.blocker_ready(),
            });
            Ok(())
        }));
        let asked = self.profile().ok_or(E_POINTER.into()).and_then(|p| unsafe { p.cast::<ICoreWebView2Profile7>()?.GetBrowserExtensions(&handler) });
        if let Err(e) = asked {
            self.blocker_failed(e);
        }
    }

    fn add_blocker(&mut self, reload: bool) {
        let folder = blocker_folder();
        if !folder.join("manifest.json").is_file() {
            self.log("ad blocking", "the blocker folder that belongs beside drift.exe is missing");
            self.toast("Ad blocking is missing from this copy of Drift");
            return self.blocker_ready();
        }
        let handler = ProfileAddBrowserExtensionCompletedHandler::create(Box::new(move |error, x| {
            later(move |a| match error.and(x.ok_or(E_POINTER.into())) {
                Ok(x) => a.blocker_loaded(x, reload),
                Err(e) => a.blocker_failed(e),
            });
            Ok(())
        }));
        let asked = self.profile().ok_or(E_POINTER.into()).and_then(|p| unsafe { p.cast::<ICoreWebView2Profile7>()?.AddBrowserExtension(&HSTRING::from(folder.as_os_str()), &handler) });
        if let Err(e) = asked {
            self.blocker_failed(e);
        }
    }

    fn blocker_loaded(&mut self, x: ICoreWebView2BrowserExtension, reload: bool) {
        let on = self.prefs.on("shield");
        let right = flag(|p| unsafe { x.IsEnabled(p) }) == on;
        self.blocker = Some(x);
        self.blocker_again = false;
        if !right {
            return self.enable_blocker(reload);
        }
        self.blocker_ready();
        if reload {
            self.reload();
        }
    }

    fn enable_blocker(&mut self, reload: bool) {
        let Some(x) = &self.blocker else { return };
        let handler = BrowserExtensionEnableCompletedHandler::create(Box::new(move |error| {
            later(move |a| match error {
                Ok(()) => {
                    a.blocker_ready();
                    if reload {
                        a.reload();
                    }
                }
                Err(e) => a.blocker_failed(e),
            });
            Ok(())
        }));
        if let Err(e) = unsafe { x.Enable(self.prefs.on("shield"), &handler) } {
            self.blocker_failed(e);
        }
    }

    fn blocker_failed(&mut self, e: Error) {
        self.log("ad blocking", e);
        // On a busy PC the engine now and then refuses it at first.
        if !std::mem::replace(&mut self.blocker_again, true) {
            return self.timer(TIMER_BLOCKER_AGAIN, 400);
        }
        self.toast("Ad blocking couldn't start");
        self.blocker_ready();
    }

    fn blocker_ready(&mut self) {
        self.stop_timer(TIMER_BLOCKER);
        self.blocker_done = true;
        self.dirty = true;
        for id in self.tabs.iter().map(|t| t.id).collect::<Vec<_>>() {
            self.set_off(id);
        }
    }

    fn shield_changed(&mut self) {
        let on = self.prefs.on("shield");
        self.toast(if on { "Ad blocking is on" } else { "Ad blocking is off" });
        let private = self.active().private;
        if self.blocker.is_some() {
            self.enable_blocker(!private);
        } else if on && self.ui.is_some() {
            self.add_blocker(!private);
        }
        // Private pages have a blocker of their own.
        if self.private_shield.is_some() {
            self.enable_private(on);
        } else if on {
            self.private_blocker = None;
            if let Some((id, view)) = self.tabs.iter().find(|t| t.private && t.layer.is_some()).map(|t| (t.id, t.view)) {
                self.set_up_private(id, view, true);
            }
        }
    }

    fn enable_private(&mut self, on: bool) {
        if let Some(x) = self.private_shield.clone() {
            let handler = BrowserExtensionEnableCompletedHandler::create(Box::new(move |error| {
                later(move |a| {
                    a.private_blocker = Some(on && error.is_ok());
                    a.dirty = true;
                    if a.active().private {
                        a.reload();
                    }
                });
                Ok(())
            }));
            _ = unsafe { x.Enable(on, &handler) };
        }
    }

    /// The last private page is gone, and its profile with it.
    fn forget_private(&mut self) {
        (self.private_blocker, self.private_shield) = (None, None);
        self.private_waiting.clear();
        self.private_round += 1;
    }

    // ---------- Tabs ----------

    fn tab(&self, id: u32) -> Option<&Tab> {
        self.tabs.iter().find(|t| t.id == id)
    }

    // There is always at least one tab from `start` on. `message` and `command` turn away what comes before.

    /// The tab, which the caller has just made or looked up.
    fn tab_mut(&mut self, id: u32) -> &mut Tab {
        let at = self.at(id);
        &mut self.tabs[at]
    }

    fn at(&self, id: u32) -> usize {
        self.tabs.iter().position(|t| t.id == id).unwrap_or(0)
    }

    fn active(&self) -> &Tab {
        &self.tabs[self.at(self.active)]
    }

    /// The tab, if this is still the view it has.
    fn seen_in(&mut self, id: u32, view: u32) -> Option<&mut Tab> {
        self.tabs.iter_mut().find(|t| t.id == id && t.view == view)
    }

    /// Where this workspace's pins end in the row of all tabs.
    fn pins(&self) -> usize {
        self.span(self.space).1
    }

    /// Where this workspace ends.
    fn end(&self) -> usize {
        self.span(self.space).2
    }

    fn add_tab(&mut self, url: &str, at: usize) -> u32 {
        self.ids += 1;
        let icon = self.store.icon(&address::host(url));
        self.tabs.insert(at, Tab { id: self.ids, url: url.into(), icon, seen: store::now(), space: self.space, private: fortress::ON, ..Default::default() });
        self.dirty = true;
        self.ids
    }

    /// Where a new tab goes: a link's beside its page, another where the settings say.
    fn place(&self, link_from: Option<u32>) -> usize {
        let after = |id| (self.at(id) + 1).max(self.pins());
        match self.prefs.text("tabs.newPlace").as_str() {
            "top" => self.pins(),
            "end" => self.end(),
            _ => match link_from {
                Some(id) => after(id),
                None if self.prefs.on("tabs.newAfterCurrent") && self.tab(self.active).is_some_and(|t| t.space == self.space) => after(self.active),
                None => self.end(),
            },
        }
    }

    fn new_tab(&mut self) {
        let from = self.active;
        let blank = self.tabs.iter().find(|t| t.blank() && t.space == self.space && t.private == fortress::ON && self.group(t.id).is_none()).map(|t| t.id).filter(|_| !self.prefs.on("tabs.newEveryTime"));
        let id = blank.unwrap_or_else(|| {
            let at = self.place(None);
            let id = self.add_tab("", at);
            self.welcome(id, from);
            id
        });
        self.activate(id);
    }

    /// Ctrl+T and the New tab row.
    fn new_tab_key(&mut self) {
        if self.prefs.on("newtab.floating") && !self.active().blank() { self.open_field(Mode::Address, true) } else { self.new_tab() }
    }

    fn new_private(&mut self) {
        let at = self.place(None);
        let id = self.add_tab("", at);
        self.tab_mut(id).private = true;
        self.welcome(id, self.active);
        self.activate(id);
    }

    fn activate(&mut self, id: u32) {
        let Some(space) = self.tab(id).map(|t| t.space) else { return };
        let last = std::mem::replace(&mut self.active, id);
        self.space = space;
        self.groups.iter_mut().for_each(|g| g.raise(id));
        self.let_go();
        let time = store::now();
        if last != id {
            if self.page_full {
                self.page_full = false;
                self.update_full();
            }
            if self.tab(last).is_some() {
                self.tab_mut(last).seen = time;
                if !self.visible().contains(&last) {
                    self.leave_video(last);
                }
            }
            self.tidy_spaces();
            if self.floating == Some(id) {
                self.floating = None;
                self.eval(id, scripts::UNFLOAT, |_, _| {});
            }
        }
        self.order += 1;
        let order = self.order;
        let t = self.tab_mut(id);
        (t.seen, t.order) = (time, order);
        t.seen = time;
        self.settings = false;
        self.field = None;
        self.field_new = false;
        self.send(json!({"type": "field", "open": false, "mode": "address", "text": "", "select": false}));
        self.open_visible();
        self.show();
        self.focus_now();
        self.save_soon();
    }

    /// Loads what is on screen and isn't there yet.
    fn open_visible(&mut self) {
        for id in self.visible() {
            if let Some(url) = self.tab(id).filter(|t| t.view == 0 && !t.blank()).map(|t| t.url.clone()) {
                self.open(id, &url);
            }
        }
    }

    fn close(&mut self, id: u32) {
        let Some(t) = self.tab(id) else { return };
        let (at, pinned, blank) = (self.at(id), t.pinned, t.blank());
        let (page, private) = ((t.url.clone(), t.title.clone()), t.private);
        if self.floating == Some(id) {
            self.floating = None;
        }
        let back = Some(()).filter(|_| self.prefs.on("tabs.closeGoesBack")).and_then(|_| self.tabs.iter().filter(|t| t.id != id && t.order > 0 && t.space == self.space).max_by_key(|t| t.order)).map(|t| t.id);
        // Among tiles the keys go to the one you were on before.
        let back = self.mate(id).or(back);
        let alone = self.group(id).is_none();
        if pinned {
            // A pin stays in the column. Closing it only puts its page away.
            self.ungroup(id);
            if id == self.active {
                match back.or_else(|| self.tabs.iter().find(|t| !t.pinned && t.space == self.space).map(|t| t.id)) {
                    Some(other) => self.activate(other),
                    None => self.new_tab(),
                }
            }
            // Nor may a new tab take it for its neighbour.
            self.ungroup(id);
            // A new tab may have moved it along.
            let at = self.at(id);
            let mut t = self.tabs.remove(at);
            self.park(&mut t);
            self.tabs.insert(at, t);
            self.show();
            return;
        }
        if blank && alone && self.end() - self.pins() == 1 {
            // The last, empty tab. Another workspace may still have some.
            if let Some(other) = self.latest_elsewhere() {
                self.activate(other);
                self.tabs.retain(|t| t.id != id);
                self.dirty = true;
            } else if !self.prefs.on("tabs.keepWindow") {
                self.quit();
            }
            return;
        }
        if address::is_web(&page.0) && !private {
            self.closed.push(page);
        }
        self.ungroup(id);
        let mut gone = self.tabs.remove(at);
        self.park(&mut gone);
        self.dirty = true;
        if private && self.tabs.iter().all(|t| !t.private || t.view == 0) {
            self.forget_private();
        }
        if id == self.active {
            let (pins, end) = (self.pins(), self.end());
            match back.or_else(|| (end > pins).then(|| self.tabs[at.clamp(pins, end - 1)].id)) {
                Some(next) => self.activate(next),
                None => self.new_tab(),
            }
        } else {
            self.show();
        }
        self.save_soon();
    }

    /// Puts a page away, but lets its files finish.
    fn park(&mut self, t: &mut Tab) {
        let files = std::mem::take(&mut t.files);
        if let Some(l) = unload(t).filter(|_| files.get() > 0) {
            _ = unsafe { l.ctl.SetIsVisible(false) };
            self.parked.push((l, files));
        }
    }

    fn quit(&self) {
        _ = unsafe { PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) };
    }

    /// Closes the window, after a question if there is a reason to ask one.
    pub fn close_asked(&mut self) {
        let busy = self.parked.iter().map(|p| &p.1).chain(self.tabs.iter().map(|t| &t.files)).any(|f| f.get() > 0);
        // An interface that is down can't ask.
        if !self.ui_ready || !busy && !self.prefs.on("quit.confirm") {
            return close_window();
        }
        if unsafe { IsIconic(self.hwnd) }.as_bool() {
            _ = unsafe { ShowWindow(self.hwnd, SW_RESTORE) };
        }
        self.ask(Question::Quit, if fortress::ON { "Quit and forget everything?" } else { "Quit Drift?" }, if busy { "A file is still downloading, and would stop." } else if fortress::ON { "Your tabs, cookies and history are gone after this." } else { "Your tabs come back next time." }, "Quit");
    }

    fn ask(&mut self, about: Question, title: &str, detail: &str, yes: &str) {
        self.tokens += 1;
        self.question = Some((self.tokens, about));
        self.send(json!({"type": "ask", "token": self.tokens, "title": title, "detail": detail, "yes": yes}));
        self.focus_ui();
    }

    fn answered(&mut self, token: u32, yes: bool) {
        let Some((_, about)) = self.question.take_if(|q| q.0 == token) else { return };
        match about {
            Question::Quit if yes => return close_window(),
            Question::Clear(kinds, history) if yes => self.clear(kinds, history),
            _ => {}
        }
        self.focus_now();
    }

    fn reopen(&mut self) {
        let Some((url, title)) = self.closed.pop() else { return self.toast("No closed tab to bring back") };
        let (at, from) = (self.end(), self.active);
        let id = self.add_tab(&url, at);
        self.tab_mut(id).title = title;
        self.welcome(id, from);
        self.activate(id);
    }

    fn step(&mut self, by: usize) {
        let (start, _, end) = self.span(self.space);
        let next = self.tabs[start + (self.at(self.active) - start + by) % (end - start)].id;
        self.activate(next);
    }

    fn step_back(&mut self) {
        let (start, _, end) = self.span(self.space);
        self.step(end - start - 1);
    }

    fn pin(&mut self, id: u32) {
        if self.tab(id).is_none_or(|t| t.blank() || t.private || t.space != self.space) {
            return;
        }
        let mut t = self.tabs.remove(self.at(id));
        t.pinned = !t.pinned;
        self.tabs.insert(self.pins(), t);
        self.dirty = true;
        self.save_soon();
    }

    fn move_tab(&mut self, id: u32, to: usize) {
        let Some(t) = self.tab(id) else { return };
        if t.space != self.space {
            return;
        }
        let (pinned, (start, pins, end)) = (t.pinned, self.span(self.space));
        let (low, high) = if pinned { (start, pins - 1) } else { (pins, end - 1) };
        let t = self.tabs.remove(self.at(id));
        self.tabs.insert(start.saturating_add(to).clamp(low, high), t);
        self.dirty = true;
        self.save_soon();
    }

    fn duplicate(&mut self, id: u32) {
        let Some(t) = self.tab(id).filter(|t| !t.blank()) else { return };
        let (url, title, private, at) = (t.url.clone(), t.title.clone(), t.private, (self.at(id) + 1).max(self.pins()));
        let copy = self.add_tab(&url, at);
        let t = self.tab_mut(copy);
        (t.title, t.private) = (title, private);
        self.welcome(copy, id);
        self.activate(copy);
    }

    fn close_others(&mut self, id: u32) {
        for other in self.tabs.iter().filter(|t| t.id != id && !t.pinned && t.space == self.space).map(|t| t.id).collect::<Vec<_>>() {
            self.close(other);
        }
        self.activate(id);
    }

    fn copy_address(&mut self, id: u32) {
        let Some(t) = self.tab(id).filter(|t| !t.blank()) else { return };
        let done = copy(self.hwnd, &t.url);
        self.toast(if done.is_ok() { "Address copied" } else { "The clipboard is busy. Try again." });
    }

    fn tab_menu(&mut self, id: u32, x: f64, y: f64) {
        let Some(t) = self.tab(id) else { return };
        let mut items = vec![];
        if !t.blank() {
            if !t.private {
                items.push(json!({"id": "pin", "label": if t.pinned { "Unpin" } else { "Pin" }}));
                items.push(json!({"id": "mark", "label": if self.store.bookmarked(&t.url) { "Remove bookmark" } else { "Bookmark" }}));
            }
            items.extend([json!({"id": "duplicate", "label": "Duplicate"}), json!({"id": "copy", "label": "Copy address"})]);
            if t.layer.is_some() {
                items.push(json!({"id": "mute", "label": if t.muted { "Unmute" } else { "Mute" }}));
            }
            items.push(json!({"sep": true}));
            if id != self.active && !self.active().blank() && self.group(self.active).is_none_or(|g| !g.has(id)) {
                items.push(json!({"id": "beside", "label": "Open beside this page"}));
            }
        }
        if let Some(g) = self.group(id) {
            let float = g.floating(id);
            items.push(json!({"id": "tiles.big", "label": if g.big { "Show all tiles" } else { "Make it large" }}));
            if float || g.tiled().len() > 1 {
                items.push(json!({"id": "tiles.lift", "label": if float { "Put back among the tiles" } else { "Float above the others" }}));
            }
            items.push(json!({"id": "tiles.leave", "label": "Take out of the tiles"}));
        }
        if !t.blank() {
            let others = self.spaces().into_iter().map(|s| s.0).filter(|n| *n != t.space);
            items.extend(others.map(|n| json!({"id": format!("space {n}"), "label": format!("Move to workspace {n}")})));
            items.extend(self.free_space().map(|n| json!({"id": format!("space {n}"), "label": "Move to a new workspace"})));
            items.push(json!({"sep": true}));
        }
        if self.tabs.iter().any(|o| o.id != id && !o.pinned && o.space == self.space) {
            items.push(json!({"id": "others", "label": "Close other tabs"}));
        }
        items.push(json!({"id": "close", "label": if t.pinned { "Put page away" } else { "Close" }}));
        self.tokens += 1;
        self.menu = Some((self.tokens, id));
        self.send(json!({"type": "menu", "x": x, "y": y, "items": items, "token": self.tokens}));
        self.focus_ui();
    }

    fn menu_picked(&mut self, token: u32, pick: Option<String>) {
        let Some((_, id)) = self.menu.take_if(|m| m.0 == token) else { return };
        // The menu of a tab that is out of sight by now.
        let pick = pick.filter(|_| self.tab(id).is_some_and(|t| t.space == self.space));
        match pick.as_deref() {
            Some("pin") => self.pin(id),
            Some("duplicate") => self.duplicate(id),
            Some("copy") => self.copy_address(id),
            Some("others") => self.close_others(id),
            Some("close") => self.close(id),
            Some("mark") => self.bookmark(id),
            Some("mute") => self.mute(id),
            Some("beside") => {
                if self.tile(id, self.active, None) { self.activate(id) } else { self.toast("There's no room for another tile here") }
            }
            Some(what) if what.starts_with("tiles.") => {
                self.activate(id);
                self.run_tiles(what);
            }
            Some(what) => _ = what.strip_prefix("space ").and_then(|n| n.parse().ok()).map(|n| self.send_to_space(id, n)),
            None => {}
        }
        self.focus_now();
    }

    fn bookmark(&mut self, id: u32) {
        let Some(t) = self.tab(id).filter(|t| address::is_web(&t.url)) else { return };
        let (url, title) = (t.url.clone(), if t.title.is_empty() { bare(&t.url).to_string() } else { t.title.clone() });
        let kept = self.store.bookmark(&url, &title);
        self.dirty = true;
        self.toast(if kept { "Bookmarked" } else { "Bookmark removed" });
    }

    fn mute(&mut self, id: u32) {
        let Some(t) = self.tab(id) else { return };
        let to = !t.muted;
        _ = t.layer.as_ref().and_then(|l| l.wv.cast::<ICoreWebView2_8>().ok()).map(|w| unsafe { w.SetIsMuted(to) });
    }

    /// The whole page, not only what is on screen, as a PNG in the downloads folder.
    fn picture(&mut self) {
        let t = self.active();
        let (id, view, name) = (t.id, t.view, t.host().replace([':', '[', ']'], "_"));
        let Some(wv) = t.shown().map(|l| l.wv.clone()) else { return };
        let sent = self.devtools(&wv, "Page.getLayoutMetrics", json!({}), move |a, size| {
            let (w, h) = (size["cssContentSize"]["width"].as_f64().unwrap_or(0.0), size["cssContentSize"]["height"].as_f64().unwrap_or(0.0));
            let Some(wv) = a.seen_in(id, view).and_then(|t| t.layer.as_ref()).map(|l| l.wv.clone()).filter(|_| w > 0.0 && h > 0.0) else { return };
            // More than this the engine can't draw at once.
            let clip = json!({"x": 0, "y": 0, "width": w.min(8000.0), "height": h.min(16000.0), "scale": 1});
            _ = a.devtools(&wv, "Page.captureScreenshot", json!({"format": "png", "captureBeyondViewport": true, "clip": clip}), move |a, reply| {
                let png = store::from_base64(reply["data"].as_str().unwrap_or(""));
                if png.is_empty() {
                    return a.toast("This page couldn't be saved as a picture");
                }
                let folder = PathBuf::from(a.prefs.text("downloads"));
                let free = (1..).map(|n| if n == 1 { format!("{name}.png") } else { format!("{name} ({n}).png") }).find(|f| !folder.join(f).exists());
                let Some(file) = free else { return };
                if std::fs::write(folder.join(&file), png).is_err() {
                    return a.toast("The picture couldn't be saved in your downloads folder");
                }
                a.toast(&if h > 16000.0 { format!("Saved the first part of this long page as {file}") } else { format!("Saved {file}") });
            });
        });
        if sent.is_err() {
            self.toast("This page couldn't be saved as a picture");
        }
    }

    // ---------- Pages ----------

    fn open(&mut self, id: u32, url: &str) {
        let icon = self.store.icon(&address::host(url));
        let t = self.tab_mut(id);
        // A page on screen keeps its name until the next one is there.
        if !t.painted {
            if t.url != url {
                t.title.clear();
            }
            (t.url, t.icon) = (url.into(), icon);
        }
        (t.loading, t.target, t.pending, t.upgrade) = (true, Some(url.into()), Some(url.into()), None);
        self.dirty = true;
        if self.active == id {
            self.settings = false;
        }
        self.save_soon();
        self.make_view(id);
        self.set_off(id);
    }

    fn make_view(&mut self, id: u32) {
        let Some(env) = self.env.clone() else { return };
        if self.tab(id).is_none_or(|t| t.view != 0) {
            return;
        }
        self.views += 1;
        let view = self.views;
        let t = self.tab_mut(id);
        t.view = view;
        let private = t.private;
        if let Err(e) = self.stage.create(&env, self.hwnd, false, private, move |layer| later(move |a| a.view_made(id, view, layer))) {
            self.page_failed(id, e);
        }
    }

    fn view_made(&mut self, id: u32, view: u32, layer: Result<Layer>) {
        if self.seen_in(id, view).is_none() {
            return;
        }
        let ready = layer.and_then(|l| {
            self.set_up_page(&l, id, view)?;
            Ok(l)
        });
        match ready {
            Ok(l) => {
                let t = self.tab_mut(id);
                (t.layer, t.script, t.waits) = (Some(l), None, 0);
                if t.private {
                    self.set_up_private(id, view, false);
                }
                self.page_script(id);
                self.key_script(id);
                self.zoom_page(id);
                self.show();
                self.set_off(id);
                if id == self.active {
                    self.focus_now();
                }
            }
            Err(e) => {
                unload(self.tab_mut(id));
                self.page_failed(id, e);
            }
        }
    }

    /// Private pages have a profile of their own, which starts empty and knows none of the settings.
    fn set_up_private(&mut self, id: u32, view: u32, reload: bool) {
        let Some(profile) = self.tab(id).and_then(|t| t.layer.as_ref()).and_then(|l| unsafe { l.wv.cast::<ICoreWebView2_13>().ok()?.Profile().ok() }) else { return };
        self.dress_profile(&profile, true);
        if !self.private_waiting.is_empty() {
            self.private_waiting.push((id, view));
            self.tab_mut(id).waits += 1;
            return;
        }
        if self.private_blocker.is_some() {
            return;
        }
        let folder = blocker_folder();
        let round = self.private_round;
        if !self.prefs.on("shield") || !folder.join("manifest.json").is_file() {
            self.private_blocker = Some(false);
            return;
        }
        let handler = ProfileAddBrowserExtensionCompletedHandler::create(Box::new(move |error, x| {
            let done = error.is_ok() && x.is_some();
            later(move |a| {
                if a.private_round != round {
                    return;
                }
                (a.private_blocker, a.private_shield) = (Some(done), x);
                a.dirty = true;
                if done && !a.prefs.on("shield") {
                    a.enable_private(false);
                }
                for (id, view) in std::mem::take(&mut a.private_waiting) {
                    a.script_ready(id, view);
                }
                if reload && a.active().private {
                    a.reload();
                }
            });
            Ok(())
        }));
        if profile.cast::<ICoreWebView2Profile7>().and_then(|p| unsafe { p.AddBrowserExtension(&HSTRING::from(folder.as_os_str()), &handler) }).is_ok() {
            self.private_waiting.push((id, view));
            self.tab_mut(id).waits += 1;
        } else {
            self.private_blocker = Some(false);
        }
    }

    fn page_failed(&mut self, id: u32, e: Error) {
        self.log("page", e);
        let t = self.tab_mut(id);
        (t.loading, t.target, t.popup, t.pending) = (false, None, None, None);
        self.dirty = true;
        self.toast("This page couldn't be opened. Press F5 to try again.");
    }

    /// Goes where the tab was told to, once everything is there.
    fn set_off(&mut self, id: u32) {
        if !self.blocker_done {
            return;
        }
        let Some(t) = self.tabs.iter_mut().find(|t| t.id == id && t.layer.is_some() && t.waits == 0) else { return };
        let Some(l) = &t.layer else { return };
        let done = if let Some(popup) = t.popup.take() {
            t.target = None;
            // Handing over the new view keeps the link to the opener, which sign-in windows need.
            unsafe { popup.0.SetNewWindow(&l.wv) }
        } else if let Some(url) = t.target.take() {
            t.sent = Some(url.clone());
            unsafe { l.wv.Navigate(&HSTRING::from(url)) }
        } else {
            return;
        };
        if let Err(e) = done {
            self.page_failed(id, e);
        }
    }

    fn set_up_page(&self, l: &Layer, id: u32, view: u32) -> Result<()> {
        unsafe {
            let s = l.wv.Settings()?;
            s.SetAreHostObjectsAllowed(false)?;
            s.SetIsWebMessageEnabled(false)?;
            s.cast::<ICoreWebView2Settings4>()?.SetIsGeneralAutofillEnabled(false)?;
            s.cast::<ICoreWebView2Settings4>()?.SetIsPasswordAutosaveEnabled(false)?;
            if fortress::ON {
                self.harden(l, &s)?;
            }

            on!(l.wv, add_NavigationStarting, NavigationStartingEventHandler, move |_, args| {
                let Some(args) = args else { return Ok(()) };
                now(|a| a.starting(id, view, &args)).unwrap_or_else(|| if fortress::ON { args.SetCancel(true) } else { Ok(()) })
            });
            on!(l.wv, add_ContentLoading, ContentLoadingEventHandler, move |wv, args| {
                let (Some(wv), Some(args)) = (wv, args) else { return Ok(()) };
                let mut navigation = 0;
                args.NavigationId(&mut navigation)?;
                let error = flag(|p| args.IsErrorPage(p));
                let (url, title) = (text(|p| wv.Source(p)), text(|p| wv.DocumentTitle(p)));
                later(move |a| a.content(id, view, navigation, error, url, title));
                Ok(())
            });
            on!(l.wv, add_NavigationCompleted, NavigationCompletedEventHandler, move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let (mut navigation, mut status) = (0, COREWEBVIEW2_WEB_ERROR_STATUS::default());
                args.NavigationId(&mut navigation)?;
                args.WebErrorStatus(&mut status)?;
                let ok = flag(|p| args.IsSuccess(p));
                later(move |a| a.completed(id, view, navigation, ok, status));
                Ok(())
            });
            on!(l.wv, add_SourceChanged, SourceChangedEventHandler, move |wv, args| {
                let url = wv.map(|w| text(|p| w.Source(p))).unwrap_or_default();
                let new = args.is_some_and(|a| flag(|p| a.IsNewDocument(p)));
                later(move |a| a.moved(id, view, url, new));
                Ok(())
            });
            on!(l.wv, add_DocumentTitleChanged, DocumentTitleChangedEventHandler, move |wv, _| {
                let title = wv.map(|w| text(|p| w.DocumentTitle(p))).unwrap_or_default();
                later(move |a| {
                    let Some(t) = a.seen_in(id, view) else { return };
                    t.title = given(title, &t.url);
                    let (url, title, private) = (t.url.clone(), t.title.clone(), t.private);
                    if !private {
                        a.store.remember(&url, &title, false);
                    }
                    a.dirty = true;
                    a.save_soon();
                });
                Ok(())
            });
            on!(l.wv, add_HistoryChanged, HistoryChangedEventHandler, |_, _| {
                later(|a| a.dirty = true);
                Ok(())
            });
            on!(l.wv.cast::<ICoreWebView2_15>()?, add_FaviconChanged, FaviconChangedEventHandler, move |_, _| {
                later(move |a| a.load_icon(id, view));
                Ok(())
            });
            on!(l.wv, add_ContainsFullScreenElementChanged, ContainsFullScreenElementChangedEventHandler, move |wv, _| {
                let full = wv.is_some_and(|w| flag(|p| w.ContainsFullScreenElement(p)));
                later(move |a| {
                    if a.active == id && a.seen_in(id, view).is_some() {
                        a.page_full = full;
                        a.update_full();
                    }
                });
                Ok(())
            });
            on!(l.wv, add_WindowCloseRequested, WindowCloseRequestedEventHandler, move |_, _| {
                later(move |a| {
                    if a.seen_in(id, view).is_some() {
                        a.close(id);
                    }
                });
                Ok(())
            });
            on!(l.wv, add_NewWindowRequested, NewWindowRequestedEventHandler, move |_, args| {
                let Some(args) = args else { return Ok(()) };
                args.SetHandled(true)?;
                now(|a| a.popup(id, &args)).unwrap_or(Ok(()))
            });
            on!(l.wv, add_ProcessFailed, ProcessFailedEventHandler, move |_, args| {
                let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
                args.map_or(Ok(()), |a| a.ProcessFailedKind(&mut kind))?;
                later(move |a| a.crashed(id, view, kind));
                Ok(())
            });
            on!(l.wv.cast::<ICoreWebView2_4>()?, add_DownloadStarting, DownloadStartingEventHandler, move |_, args| {
                args.map_or(Ok(()), |args| now(|a| a.download(id, &args)).unwrap_or(Ok(())))
            });
            let sound = l.wv.cast::<ICoreWebView2_8>()?;
            on!(sound, add_IsDocumentPlayingAudioChanged, IsDocumentPlayingAudioChangedEventHandler, move |_, _| {
                later(move |a| a.heard(id, view));
                Ok(())
            });
            on!(sound, add_IsMutedChanged, IsMutedChangedEventHandler, move |_, _| {
                later(move |a| a.heard(id, view));
                Ok(())
            });
            let env = self.env.clone();
            on!(l.wv, add_WebResourceRequested, WebResourceRequestedEventHandler, move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let request = args.Request()?;
                if fortress::ON && now(|a| {
                    let url = text(|p| request.Uri(p));
                    a.tab(id).is_some_and(|t| t.view == view && t.clearing.as_ref() == Some(&url))
                }) == Some(true) {
                    let Some(env) = &env else { return Ok(()) };
                    let empty = env.CreateWebResourceResponse(None, 200, w!("OK"), w!("Content-Type: text/html\r\nCache-Control: no-store"))?;
                    return args.SetResponse(&empty);
                }
                request.Headers()?.SetHeader(w!("Sec-GPC"), w!("1"))
            });
            on!(l.ctl, add_ZoomFactorChanged, ZoomFactorChangedEventHandler, move |_, _| {
                later(move |a| a.zoomed(id, view));
                Ok(())
            });
            on!(l.wv.GetDevToolsProtocolEventReceiver(w!("Runtime.bindingCalled"))?, add_DevToolsProtocolEventReceived, DevToolsProtocolEventReceivedEventHandler, move |_, args| {
                let said: Value = args.and_then(|a| serde_json::from_str(&text(|p| a.ParameterObjectAsJson(p))).ok()).unwrap_or_default();
                if let ("driftKey", Some(key)) = (said["name"].as_str().unwrap_or(""), said["payload"].as_str().map(String::from)) {
                    later(move |a| {
                        if a.active == id {
                            a.single_key(&key);
                        }
                    });
                }
                Ok(())
            });
            self.wire_input(l, Which::Page(id))
        }
    }

    /// What a page may do in Drift Fortress.
    unsafe fn harden(&self, l: &Layer, s: &ICoreWebView2Settings) -> Result<()> {
        s.SetIsScriptEnabled(false)?;
        s.SetAreDevToolsEnabled(false)?;
        // It would tell Microsoft where you go.
        s.cast::<ICoreWebView2Settings8>()?.SetIsReputationCheckingRequired(false)?;
        // Camera, microphone, location, notifications, what is copied, files, fonts, other devices: no.
        on!(l.wv, add_PermissionRequested, PermissionRequestedEventHandler, |_, args| {
            args.map_or(Ok(()), |a| {
                a.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY)?;
                a.cast::<ICoreWebView2PermissionRequestedEventArgs2>()?.SetHandled(true)
            })
        });
        // There is no going on past a bad certificate.
        on!(l.wv.cast::<ICoreWebView2_14>()?, add_ServerCertificateErrorDetected, ServerCertificateErrorDetectedEventHandler, |_, args| {
            args.map_or(Ok(()), |a| a.SetAction(COREWEBVIEW2_SERVER_CERTIFICATE_ERROR_ACTION_CANCEL))
        });
        // These reach a page's own frames and media queries too, which a script can't.
        for (method, args) in [
            ("Emulation.setDeviceMetricsOverride", json!({"width": 0, "height": 0, "deviceScaleFactor": 0, "mobile": false, "screenWidth": 1920, "screenHeight": 1080})),
            ("Emulation.setTimezoneOverride", json!({"timezoneId": "UTC"})),
            ("Emulation.setEmulatedMedia", json!({"features": [{"name": "prefers-color-scheme", "value": "light"}, {"name": "prefers-reduced-motion", "value": "no-preference"}, {"name": "prefers-contrast", "value": "no-preference"}, {"name": "color-gamut", "value": "srgb"}]})),
            ("Emulation.setHardwareConcurrencyOverride", json!({"hardwareConcurrency": 4})),
        ] {
            _ = self.devtools(&l.wv, method, args, |_, _| {});
        }
        let own = s.cast::<ICoreWebView2Settings2>()?;
        let agent = text(|p| own.UserAgent(p));
        let version = agent.split("Chrome/").nth(1).and_then(|v| v.split('.').next()).unwrap_or("150").to_string();
        let brands = |v: &str| json!([{"brand": "Chromium", "version": v}, {"brand": "Microsoft Edge", "version": v}, {"brand": "Not/A)Brand", "version": "8"}]);
        let about = json!({
            "brands": brands(&version), "fullVersionList": brands(&format!("{version}.0.0.0")), "platform": "Windows", "platformVersion": "10.0.0",
            "architecture": "x86", "bitness": "64", "model": "", "mobile": false, "wow64": false,
        });
        _ = self.devtools(&l.wv, "Emulation.setUserAgentOverride", json!({"userAgent": agent, "acceptLanguage": "en-US,en", "userAgentMetadata": about}), |_, _| {});
        Ok(())
    }

    fn trusts(&self, host: &str) -> bool {
        !fortress::ON || self.trusted.contains(fortress::site(host))
    }

    /// Lets the site in front run its scripts, or stops it from now on.
    fn turn_scripts(&mut self) {
        let host = self.active().host();
        if !fortress::ON || host.is_empty() {
            return;
        }
        let site = fortress::site(&host).to_string();
        let on = !self.trusts(&host);
        if on { _ = self.trusted.insert(site.clone()) } else { _ = self.trusted.remove(&site) }
        self.dirty = true;
        self.toast(&if on { format!("{site} may run scripts until you close Drift Fortress") } else { format!("Scripts are blocked on {site}") });
        // Pages of it that are open elsewhere go by the new rule too.
        for t in self.tabs.iter().filter(|t| t.painted && fortress::site(&t.host()) == site) {
            _ = t.layer.as_ref().map(|l| unsafe { l.wv.Reload() });
        }
    }

    fn heard(&mut self, id: u32, view: u32) {
        let Some(t) = self.seen_in(id, view) else { return };
        let Some(w) = t.layer.as_ref().and_then(|l| l.wv.cast::<ICoreWebView2_8>().ok()) else { return };
        (t.audible, t.muted) = unsafe { (flag(|p| w.IsDocumentPlayingAudio(p)), flag(|p| w.IsMuted(p))) };
        self.dirty = true;
    }

    /// A page is about to load. The place to clean its address and to try https.
    ///
    /// The engine can't change an address, only refuse it, so the new one has to be asked for again. If Drift did that
    /// for a page, the site would take it for an address the user typed, and trust it as such. So what a page asked for
    /// is asked for by that page again, and left alone when that page belongs to the site it leads to: someone else,
    /// like the page that opened it, may have been the one who asked.
    fn starting(&mut self, id: u32, view: u32, args: &ICoreWebView2NavigationStartingEventArgs) -> Result<()> {
        let (clean, secure) = (self.prefs.on("privacy.clickIDs"), self.prefs.on("privacy.httpsFirst"));
        let url = text(|p| unsafe { args.Uri(p) });
        let host = address::host(&url);
        let (mut navigation, mut kind) = (0, COREWEBVIEW2_NAVIGATION_KIND_NEW_DOCUMENT);
        // Something being sent, like a form, must go where it was sent.
        let (sends, redirected) = unsafe {
            args.NavigationId(&mut navigation)?;
            _ = args.cast::<ICoreWebView2NavigationStartingEventArgs3>().and_then(|a| a.NavigationKind(&mut kind));
            (flag(|p| args.RequestHeaders().and_then(|h| h.Contains(w!("Content-Type"), p))), flag(|p| args.IsRedirected(p)))
        };
        let given_up = self.http_only.contains(&host);
        let Some(t) = self.seen_in(id, view) else { return Ok(()) };
        let ours = if redirected && t.navigation == navigation { t.ours } else { t.sent.take_if(|s| address::split(s) == address::split(&url)).is_some() };
        let page = t.layer.as_ref().map(|l| text(|p| unsafe { l.wv.Source(p) })).unwrap_or_default();
        let from = address::host(&page);
        let may = ours || page.is_empty() || page == "about:blank" || address::is_web(&page) && !address::related(&from, &host);
        if t.upgrade.as_ref().is_some_and(|u| address::host(&u.url) != host) {
            t.upgrade = None;
        }
        if !sends && may && kind == COREWEBVIEW2_NAVIGATION_KIND_NEW_DOCUMENT && address::is_web(&url) {
            let mut instead = None;
            if let Some(c) = clean.then(|| address::without_click_ids(&url)).flatten() {
                // A site that puts them straight back is let have them.
                if !t.cleaned.as_ref().is_some_and(|(u, at)| *u == c && at.elapsed().as_secs() < 10) {
                    t.cleaned = Some((c.clone(), Instant::now()));
                    instead = Some(c);
                }
            }
            let to = instead.clone().unwrap_or_else(|| url.clone());
            if secure && !given_up && !address::is_local(&host) && address::split(&to).is_some_and(|s| s.0 == "http") {
                if t.upgrade.take().is_some() {
                    // https sent us back to http.
                    self.http_only.insert(host.clone());
                } else {
                    t.upgrade = Some(Upgrade { url: to.clone(), since: Instant::now(), ours, from: from.clone() });
                    instead = Some(format!("https{}", &to[4..]));
                    self.timer(TIMER_UPGRADE, 1000);
                }
            }
            if let Some(to) = instead.filter(|to| address::is_web(to)) {
                unsafe { args.SetCancel(true)? };
                // What the engine says about the refused one is no news.
                let t = self.tab_mut(id);
                (t.navigation, t.loading, t.pending) = (0, true, Some(to.clone()));
                later(move |a| {
                    if a.seen_in(id, view).is_some() {
                        a.ask_again(id, to, ours, from);
                    }
                });
                return Ok(());
            }
        }
        if fortress::ON {
            if address::split(&url).is_some_and(|s| s.0 == "http") && !address::is_loopback(&host) {
                unsafe { args.SetCancel(true)? };
                later(move |a| {
                    a.toast(&fortress::no_https(&host));
                    a.stayed(id);
                });
                return Ok(());
            }
            // The switch is the view's, not the page's. If it were turned on for a page to come, the one still there could run its scripts
            // until then, or for as long as it likes when nothing comes. So an empty page takes the place first: `content` goes on from there.
            let may = self.trusts(&host);
            if let Some(s) = self.tab(id).and_then(|t| t.layer.as_ref()).and_then(|l| unsafe { l.wv.Settings().ok() }) {
                let on = unsafe { flag(|p| s.IsScriptEnabled(p)) };
                // What isn't a web page, like a link to a mail program, takes no page's place.
                if !address::is_web(&url) {
                } else if !may {
                    unsafe { s.SetIsScriptEnabled(false)? };
                } else if !on && !sends {
                    // What a form sends can't be asked for twice, so its answer comes without scripts, and the page after it has them.
                    if redirected {
                        unsafe { args.SetCancel(true)? };
                        let t = self.tab_mut(id);
                        (t.navigation, t.loading, t.pending) = (0, true, Some(url.clone()));
                        later(move |a| {
                            if a.seen_in(id, view).is_some() {
                                a.ask_again(id, url, ours, from);
                            }
                        });
                        return Ok(());
                    }
                    self.tab_mut(id).clearing = Some(url.clone());
                }
            }
        }
        let Some(t) = self.seen_in(id, view) else { return Ok(()) };
        (t.navigation, t.ours, t.loading, t.starting) = (navigation, ours, true, true);
        // What a form sends can't be asked for a second time.
        t.pending = (!sends).then_some(url);
        self.dirty = true;
        Ok(())
    }

    /// Asks for another address in place of one that was refused, in the name of whoever asked for that one.
    /// `from` is the host of the page that did.
    fn ask_again(&mut self, id: u32, to: String, ours: bool, from: String) {
        let Some(t) = self.tabs.iter_mut().find(|t| t.id == id && t.pending.as_ref() == Some(&to)) else { return };
        let Some(l) = &t.layer else { return };
        // The engine ignores an address it is already on its way to, and lets no script run in a page being left.
        t.navigation = 0;
        _ = unsafe { l.wv.Stop() };
        if ours {
            t.sent = Some(to.clone());
            _ = unsafe { l.wv.Navigate(&HSTRING::from(to)) };
            return;
        }
        let view = t.view;
        self.eval(id, &scripts::leave_for(&to, &from), move |a, said| {
            if said.as_deref() != Some("left") && a.seen_in(id, view).is_some_and(|t| t.pending.as_ref() == Some(&to)) {
                a.stayed(id);
            }
        });
    }

    /// The new page is there: from here on the tab bears its address and its name, and no other.
    fn content(&mut self, id: u32, view: u32, navigation: u64, error: bool, url: String, title: String) {
        let Some(t) = self.seen_in(id, view) else { return };
        let awaited = t.navigation == navigation;
        // The empty page every view starts with.
        if url == "about:blank" && !awaited && !t.painted && t.pending.is_some() {
            return;
        }
        if fortress::ON && awaited && t.clearing.take_if(|c| *c == url).is_some() {
            t.hollow = true;
            // Asked for as it was the first time, so the site still sees who sent the visitor.
            if let Some(l) = &t.layer {
                _ = unsafe { l.wv.Settings().and_then(|s| s.SetIsScriptEnabled(true)).and_then(|_| l.wv.Reload()) };
            }
            return;
        }
        (t.painted, t.starting, t.hollow) = (true, false, false);
        if awaited {
            t.pending = None;
            if !error {
                t.upgrade = None;
            }
        }
        if !url.is_empty() {
            t.title = given(title, &url);
            self.arrived(id, url);
        }
        self.zoom_page(id);
        if self.visible().contains(&id) {
            self.show();
        }
        if id == self.active {
            self.focus_now();
        }
        self.dirty = true;
    }

    fn completed(&mut self, id: u32, view: u32, navigation: u64, ok: bool, status: COREWEBVIEW2_WEB_ERROR_STATUS) {
        let Some(t) = self.seen_in(id, view) else { return };
        // One that was replaced says so too, after the next has begun.
        if t.navigation != navigation {
            return;
        }
        (t.loading, t.starting, t.pending) = (false, false, None);
        let (url, title, private) = (t.url.clone(), t.title.clone(), t.private);
        self.dirty = true;
        if ok && private {
        } else if ok {
            self.store.remember(&url, &title, true);
            self.save_soon();
        } else if status == COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED {
            self.stayed(id);
        } else if ![COREWEBVIEW2_WEB_ERROR_STATUS_DISCONNECTED, COREWEBVIEW2_WEB_ERROR_STATUS_HOST_NAME_NOT_RESOLVED].contains(&status) {
            self.without_https(id);
        }
    }

    /// The tab went nowhere after all, as when a link turns out to be a file: it shows the page it still has.
    fn stayed(&mut self, id: u32) {
        let Some(t) = self.tabs.iter_mut().find(|t| t.id == id) else { return };
        (t.loading, t.starting, t.pending, t.sent, t.target, t.upgrade) = (false, false, None, None, None, None);
        self.dirty = true;
        t.clearing = None;
        let hollow = std::mem::take(&mut t.hollow);
        let Some(l) = t.layer.as_ref().filter(|_| t.painted) else { return };
        let (url, title) = unsafe { (text(|p| l.wv.Source(p)), text(|p| l.wv.DocumentTitle(p))) };
        if fortress::ON {
            // The page that stays goes by its own rule again. If only an empty one is left, as when a link turns out to be a file, the one before comes back.
            let may = self.trusted.contains(fortress::site(&address::host(&url)));
            _ = unsafe { l.wv.Settings().and_then(|s| s.SetIsScriptEnabled(may)) };
            if hollow && unsafe { flag(|p| l.wv.CanGoBack(p)) } {
                _ = unsafe { l.wv.GoBack() };
                return;
            }
        }
        if !url.is_empty() {
            t.title = given(title, &url);
            self.arrived(id, url);
        }
    }

    /// The site has no https after all: the page loads as asked.
    fn without_https(&mut self, id: u32) {
        let Some(u) = self.tab_mut(id).upgrade.take() else { return };
        if fortress::ON {
            return self.toast(&fortress::no_https(&address::host(&u.url)));
        }
        self.http_only.insert(address::host(&u.url));
        let t = self.tab_mut(id);
        (t.loading, t.pending) = (true, Some(u.url.clone()));
        self.dirty = true;
        self.ask_again(id, u.url, u.ours, u.from);
    }

    fn moved(&mut self, id: u32, view: u32, url: String, new: bool) {
        let Some(t) = self.seen_in(id, view) else { return };
        if url.is_empty() || url == "about:blank" && !t.painted {
            return;
        }
        if new {
            t.title.clear();
        }
        self.arrived(id, url);
    }

    fn arrived(&mut self, id: u32, url: String) {
        let icon = self.store.icon(&address::host(&url));
        let t = self.tab_mut(id);
        if t.host() != address::host(&url) || t.icon.is_none() {
            t.icon = icon;
        }
        t.url = url;
        self.dirty = true;
        self.save_soon();
    }

    fn crashed(&mut self, id: u32, view: u32, kind: COREWEBVIEW2_PROCESS_FAILED_KIND) {
        let Some(t) = self.seen_in(id, view) else { return };
        if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED {
            self.engine_gone();
        } else if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED {
            let again = seconds_since(t.crashed) < 15.0;
            t.crashed = Some(Instant::now());
            t.loading = false;
            self.dirty = true;
            if again {
                self.toast("This page keeps crashing. Press F5 to try again.");
            } else if let Some(l) = &self.tab_mut(id).layer {
                _ = unsafe { l.wv.Reload() };
            }
        }
    }

    fn popup(&mut self, opener: u32, args: &ICoreWebView2NewWindowRequestedEventArgs) -> Result<()> {
        let clicked = self.press.map(|p| p.0);
        let lent = self.lent.is_some_and(|(id, at)| id == opener && at.elapsed().as_secs() < 6 && clicked.is_none_or(|c| c < at));
        // Nobody clicks in a page that isn't on screen.
        if opener != self.active || lent || !flag(|p| unsafe { args.IsUserInitiated(p) }) {
            if opener == self.active {
                self.toast("Popup blocked");
            }
            return Ok(());
        }
        let behind = self.press.is_some_and(|(at, behind)| behind && at.elapsed().as_secs() < 2);
        let url = text(|p| unsafe { args.Uri(p) });
        let at = self.place(Some(opener));
        let web = address::is_web(&url);
        let private = self.active().private;
        if behind && web && self.prefs.on("tabs.lazy") && !private {
            self.add_tab(&url, at);
            self.save_soon();
            return Ok(());
        }
        // Until the page is there, the one that asked for it can fill the window, so it bears no other name.
        let id = self.add_tab("about:blank", at);
        let deferral = unsafe { args.GetDeferral()? };
        let t = self.tab_mut(id);
        t.popup = Some(Popup(args.clone(), deferral));
        (t.loading, t.pending, t.private) = (true, web.then_some(url), private);
        self.save_soon();
        self.make_view(id);
        if !behind {
            self.welcome(id, opener);
            self.activate(id);
        }
        Ok(())
    }

    fn load_icon(&mut self, id: u32, view: u32) {
        let Some(t) = self.seen_in(id, view) else { return };
        let host = t.host();
        let Some(wv) = t.layer.as_ref().and_then(|l| l.wv.cast::<ICoreWebView2_15>().ok()).filter(|_| !host.is_empty()) else { return };
        if text(|p| unsafe { wv.FaviconUri(p) }).is_empty() {
            return;
        }
        let handler = GetFaviconCompletedHandler::create(Box::new(move |error, stream| {
            error?;
            let png = stream.map(|s| read_all(&s)).unwrap_or_default();
            later(move |a| {
                let Some(url) = store::data_url(&png) else { return };
                let Some(t) = a.seen_in(id, view).filter(|t| t.host() == host) else { return };
                t.icon = Some(url);
                if !t.private {
                    a.store.keep_icon(&host, png);
                }
                a.dirty = true;
            });
            Ok(())
        }));
        _ = unsafe { wv.GetFavicon(COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG, &handler) };
    }

    fn download(&mut self, id: u32, args: &ICoreWebView2DownloadStartingEventArgs) -> Result<()> {
        let Some(t) = self.tab(id) else { return Ok(()) };
        let files = t.files.clone();
        files.set(files.get() + 1);
        // One that was cut off can go on again.
        let counted = Cell::new(true);
        // A tab that was only opened for the file has nothing to show.
        let empty = !t.painted && !t.pinned;
        later(move |a| if empty { a.close(id) } else { a.stayed(id) });
        let done = move |file: ICoreWebView2DownloadOperation| {
            let mut state = COREWEBVIEW2_DOWNLOAD_STATE::default();
            unsafe { file.State(&mut state)? };
            let coming = state == COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS;
            if counted.replace(coming) == coming {
                return Ok(());
            }
            files.set(if coming { files.get() + 1 } else { files.get().saturating_sub(1) });
            if !coming {
                let path = text(|p| unsafe { file.ResultFilePath(p) });
                later(move |a| {
                    a.parked.retain(|p| p.1.get() > 0);
                    if state == COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED {
                        a.toast(&format!("Saved {}", Path::new(&path).file_name().unwrap_or_default().to_string_lossy()));
                    }
                });
            }
            Ok(())
        };
        unsafe { on!(args.DownloadOperation()?, add_StateChanged, StateChangedEventHandler, move |file, _| file.map_or(Ok(()), &done)) };
        if self.prefs.on("downloads.ask") {
            let (args, deferral, hwnd) = (args.clone(), unsafe { args.GetDeferral()? }, self.hwnd);
            later_free(move || {
                let path = text(|p| unsafe { args.ResultFilePath(p) });
                _ = unsafe {
                    match Some(()).filter(|_| !fortress::ON || !fortress::risky(&path) || dare(hwnd, &path)).and_then(|_| choose(hwnd, Pick::Save(Path::new(&path)))) {
                        Some(to) => args.SetResultFilePath(&HSTRING::from(to)),
                        None => args.SetCancel(true),
                    }
                };
                _ = unsafe { deferral.Complete() };
            });
        }
        Ok(())
    }

    /// Runs a script in a page and hands on its text result. It runs in a world of its own, so the page can't change
    /// what it does, and it doesn't pass for a click, which would let the page open windows.
    fn eval(&self, id: u32, script: &str, then: impl FnOnce(&mut App, Option<String>) + 'static) {
        self.eval_as(id, script, false, then);
    }

    fn eval_as(&self, id: u32, script: &str, clicked: bool, then: impl FnOnce(&mut App, Option<String>) + 'static) {
        let Some((view, l)) = self.tab(id).and_then(|t| Some((t.view, t.layer.as_ref()?))) else { return later(|a| then(a, None)) };
        let still = move |a: &App| a.tab(id).filter(|t| t.view == view).and_then(|t| t.layer.as_ref()).map(|l| l.wv.clone());
        let script = script.to_string();
        _ = self.devtools(&l.wv, "Page.getFrameTree", json!({}), move |a, tree| {
            let Some(wv) = still(a) else { return then(a, None) };
            let world = json!({"frameId": tree["frameTree"]["frame"]["id"], "worldName": "drift-tools"});
            _ = a.devtools(&wv, "Page.createIsolatedWorld", world, move |a, made| {
                let (Some(wv), Some(world)) = (still(a), made["executionContextId"].as_i64()) else { return then(a, None) };
                let args = json!({"expression": script, "contextId": world, "userGesture": clicked, "awaitPromise": true, "returnByValue": true});
                _ = a.devtools(&wv, "Runtime.evaluate", args, move |a, reply| then(a, reply["result"]["value"].as_str().map(String::from)));
            });
        });
    }

    /// Floats a page's video, for which the engine wants a click.
    fn float(&mut self, id: u32, script: String, then: impl FnOnce(&mut App, Option<String>) + 'static) {
        self.lent = Some((id, Instant::now()));
        self.eval_as(id, &script, true, then);
    }

    fn devtools(&self, wv: &ICoreWebView2, method: &str, args: Value, then: impl FnOnce(&mut App, Value) + 'static) -> Result<()> {
        let handler = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |_, reply| {
            later(move |a| then(a, serde_json::from_str(&reply).unwrap_or_default()));
            Ok(())
        }));
        unsafe { wv.CallDevToolsProtocolMethod(&HSTRING::from(method), &HSTRING::from(args.to_string()), &handler) }
    }

    /// What runs in every page before the page itself: hidden things, and the privacy signal.
    fn page_script(&mut self, id: u32) {
        let mut script = if fortress::ON { fortress::shield() } else { String::new() };
        let signal = self.prefs.on("privacy.gpc");
        if signal {
            script += scripts::PRIVACY_SIGNAL;
        }
        if !self.store.hidden.is_empty() {
            script += &scripts::hide(&json!(self.store.hidden).to_string());
        }
        let t = self.tab_mut(id);
        let (old, view) = (t.script.take(), t.view);
        let Some(l) = &t.layer else { return };
        unsafe {
            if let Some(old) = old {
                _ = l.wv.RemoveScriptToExecuteOnDocumentCreated(&HSTRING::from(old));
            }
            if let Ok(wv) = l.wv.cast::<ICoreWebView2_22>() {
                let (all, kind, from) = (w!("*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT, COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL);
                _ = wv.RemoveWebResourceRequestedFilterWithRequestSourceKinds(all, kind, from);
                if signal {
                    _ = wv.AddWebResourceRequestedFilterWithRequestSourceKinds(all, kind, from);
                }
            }
            if !script.is_empty() {
                let handler = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |_, script| {
                    later(move |a| {
                        if let Some(t) = a.seen_in(id, view) {
                            t.script = Some(script);
                        }
                        a.script_ready(id, view);
                    });
                    Ok(())
                }));
                if l.wv.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(script), &handler).is_ok() {
                    t.waits += 1;
                }
            }
        }
    }

    fn script_ready(&mut self, id: u32, view: u32) {
        if let Some(t) = self.seen_in(id, view) {
            t.waits = t.waits.saturating_sub(1);
            self.set_off(id);
        }
    }

    fn page_scripts(&mut self) {
        for id in self.tabs.iter().map(|t| t.id).collect::<Vec<_>>() {
            self.page_script(id);
        }
    }

    /// Keys pressed alone never reach the host by themselves, so a script tells of the ones chosen in Settings.
    fn key_script(&mut self, id: u32) {
        let mut keys = vec![];
        if self.prefs.on("keys.singleNavigation") {
            keys.extend(["J", "K", "D", "/", "Space"]);
        }
        if self.prefs.on("keys.backspaceBack") {
            keys.extend(["Backspace", "Shift+Backspace"]);
        }
        let Some((view, l)) = self.tab(id).and_then(|t| Some((t.view, t.layer.as_ref()?))).filter(|_| !keys.is_empty()) else { return };
        _ = self.devtools(&l.wv, "Page.enable", json!({}), |_, _| {});
        _ = self.devtools(&l.wv, "Runtime.enable", json!({}), |_, _| {});
        _ = self.devtools(&l.wv, "Runtime.addBinding", json!({"name": "driftKey", "executionContextName": "drift"}), |_, _| {});
        let sent = self.devtools(&l.wv, "Page.addScriptToEvaluateOnNewDocument", json!({"source": scripts::single_keys(&json!(keys)), "worldName": "drift", "runImmediately": true}), move |a, _| a.script_ready(id, view));
        self.tab_mut(id).waits += sent.is_ok() as u32;
    }

    fn single_key(&mut self, key: &str) {
        let back = key.ends_with("Backspace");
        if !self.prefs.on(if back { "keys.backspaceBack" } else { "keys.singleNavigation" }) {
            return;
        }
        match key {
            "J" => self.step(1),
            "K" => self.step_back(),
            "D" => self.close(self.active),
            "/" | "Space" => self.new_tab_key(),
            "Backspace" => self.back(),
            "Shift+Backspace" => self.forward(),
            _ => {}
        }
    }

    // ---------- Zoom ----------

    fn zoom_of(&self, host: &str) -> f64 {
        self.store.zoom.get(host).copied().unwrap_or_else(|| self.prefs.num("pageZoom"))
    }

    fn zoom_page(&self, id: u32) {
        let Some(t) = self.tab(id) else { return };
        let Some(l) = &t.layer else { return };
        let (mut has, wants) = (0.0, self.zoom_of(&t.host()));
        unsafe {
            if l.ctl.ZoomFactor(&mut has).is_ok() && (has - wants).abs() > 0.005 {
                _ = l.ctl.SetZoomFactor(wants);
            }
        }
    }

    fn zoomed(&mut self, id: u32, view: u32) {
        let Some(t) = self.seen_in(id, view).filter(|t| !t.starting && t.painted) else { return };
        // How large a private page was is nobody's business later.
        if t.private {
            return;
        }
        let (host, mut z) = (t.host(), 0.0);
        if t.layer.as_ref().is_some_and(|l| unsafe { l.ctl.ZoomFactor(&mut z) }.is_ok()) && !host.is_empty() && (z - self.zoom_of(&host)).abs() > 0.005 {
            self.keep_zoom(host, z);
        }
    }

    fn keep_zoom(&mut self, host: String, z: f64) {
        if (z - self.prefs.num("pageZoom")).abs() < 0.005 { self.store.zoom.remove(&host) } else { self.store.zoom.insert(host, z) };
        self.store.save_zoom();
    }

    fn zoom_by(&mut self, factor: f64) {
        let (id, host) = (self.active, self.active().host());
        if host.is_empty() {
            return;
        }
        if self.active().private {
            let Some(l) = &self.active().layer else { return };
            let mut z = 1.0;
            _ = unsafe { l.ctl.ZoomFactor(&mut z) };
            z = if factor == 1.0 { self.prefs.num("pageZoom") } else { ((z * factor * 100.0).round() / 100.0).clamp(0.25, 5.0) };
            _ = unsafe { l.ctl.SetZoomFactor(z) };
            return self.toast(&format!("{}%", (z * 100.0).round()));
        }
        let z = if factor == 1.0 { self.prefs.num("pageZoom") } else { ((self.zoom_of(&host) * factor * 100.0).round() / 100.0).clamp(0.25, 5.0) };
        self.keep_zoom(host.clone(), z);
        for id in self.tabs.iter().filter(|t| t.host() == host || t.id == id).map(|t| t.id).collect::<Vec<_>>() {
            self.zoom_page(id);
        }
        self.toast(&format!("{}%", (z * 100.0).round()));
    }

    // ---------- Page tools ----------

    fn float_video(&mut self) {
        let old = self.floating.take();
        let id = self.active;
        let float = move |a: &mut App| {
            a.eval(id, scripts::UNFLOAT, move |a, said| {
                if said.as_deref() == Some("closed") {
                    return;
                }
                a.float(id, scripts::float(), move |a, said| if said.as_deref() == Some("opened") { a.floating = Some(id) } else { a.toast("No video here that can float") });
            });
        };
        match old {
            Some(old) => self.eval(old, scripts::UNFLOAT, move |a, said| if said.as_deref() != Some("closed") { float(a) }),
            None => float(self),
        }
    }

    fn leave_video(&mut self, id: u32) {
        if self.floating.is_some() || !self.prefs.on("float.leave") || self.tab(id).is_none_or(|t| !t.painted) {
            return;
        }
        self.float_if_watched(id, move |a, said| {
            if said.as_deref() == Some("opened") {
                if a.active == id { a.eval(id, scripts::UNFLOAT, |_, _| {}) } else { a.floating = Some(id) }
            }
        });
    }

    /// Only a page with such a video is given the click.
    fn float_if_watched(&mut self, id: u32, then: impl FnOnce(&mut App, Option<String>) + 'static) {
        self.eval(id, &scripts::watched(), move |a, said| {
            if said.as_deref() == Some("watched") { a.float(id, scripts::float(), then) } else { then(a, said) }
        });
    }

    /// Another app came to the front, or Drift came back.
    fn app_activated(&mut self, active: bool) {
        if active {
            if std::mem::take(&mut self.floated_away) {
                if let Some(id) = self.floating.take_if(|f| *f == self.active) {
                    self.eval(id, scripts::UNFLOAT, |_, _| {});
                }
            }
            return;
        }
        let mut engine = 0;
        _ = self.ui.as_ref().map(|u| unsafe { u.wv.BrowserProcessId(&mut engine) });
        let mut front = 0;
        unsafe { GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut front)) };
        // The engine's own windows, like developer tools and the floating video, are still Drift.
        if !self.prefs.on("float.away") || self.floating.is_some() || front == engine || front == unsafe { GetCurrentProcessId() } || !self.active().painted {
            return;
        }
        let id = self.active;
        self.float_if_watched(id, move |a, said| {
            if said.as_deref() == Some("opened") {
                (a.floating, a.floated_away) = (Some(id), true);
            }
        });
    }

    fn read(&mut self) {
        if self.active().painted {
            self.eval(self.active, scripts::READ, |a, said| if said.as_deref() == Some("none") { a.toast("There's no article here to read") });
        }
    }

    fn hide(&mut self) {
        let (id, host) = (self.active, self.active().host());
        if host.is_empty() || !self.active().painted {
            return;
        }
        self.toast("Click something to hide it. Esc cancels.");
        self.focus_page();
        self.eval(id, scripts::PICK, move |a, picked| {
            let Some(picked) = picked.filter(|p| !p.is_empty()) else { return };
            if a.tab(id).is_some_and(|t| t.private) {
                // Until the page is left: nothing of a private tab is written down.
                return a.eval(id, &scripts::hide(&json!({&host: [picked]}).to_string()), |_, _| {});
            }
            a.store.hidden.entry(host.clone()).or_default().push(picked);
            a.store.save_hidden();
            a.page_scripts();
            // Only this site's: the page is running, and the others are none of its business.
            let here = json!({&host: a.store.hidden.get(&host)});
            a.eval(id, &scripts::hide(&here.to_string()), |_, _| {});
            a.toast(&match a.keys.held("view.hidden") {
                Some(key) => format!("Hidden on this site. {key} brings it back."),
                None => "Hidden on this site".into(),
            });
        });
    }

    fn unhide(&mut self) {
        let host = self.active().host();
        if self.store.hidden.remove(&host).is_none() {
            return self.toast("Nothing is hidden on this site");
        }
        self.store.save_hidden();
        self.page_scripts();
        self.reload();
        self.toast("Everything is back on this site");
    }

    fn page(&self) -> Option<&ICoreWebView2> {
        self.active().layer.as_ref().map(|l| &l.wv)
    }

    fn back(&self) {
        _ = self.page().map(|p| unsafe { p.GoBack() });
    }

    fn forward(&self) {
        _ = self.page().map(|p| unsafe { p.GoForward() });
    }

    fn reload(&mut self) {
        let t = self.active();
        if t.blank() {
            return;
        }
        let (id, ours) = (t.id, t.ours);
        match (&t.layer, t.pending.clone()) {
            (Some(l), None) if t.painted => {
                // Something being sent is on its way, and can't be sent twice.
                if !t.loading {
                    _ = unsafe { l.wv.Reload() };
                }
            }
            (Some(_), Some(to)) if t.painted => {
                let from = t.host();
                // Asked for by the page: see `starting`.
                if ours || !address::related(&from, &address::host(&to)) {
                    self.ask_again(id, to, ours, from);
                }
            }
            _ => {
                let url = t.going().to_string();
                self.open(id, &url);
            }
        }
    }

    fn reload_or_stop(&mut self) {
        if self.active().loading {
            self.stop();
        } else {
            self.reload();
        }
    }

    fn stop(&mut self) {
        _ = self.page().map(|p| unsafe { p.Stop() });
        self.stayed(self.active);
    }

    fn find(&self) -> Result<()> {
        let (Some(env), Some(page)) = (&self.env, self.page()) else { return Ok(()) };
        let handler = FindStartCompletedHandler::create(Box::new(|_| Ok(())));
        unsafe { page.cast::<ICoreWebView2_28>()?.Find()?.Start(&env.cast::<ICoreWebView2Environment15>()?.CreateFindOptions()?, &handler) }
    }

    fn downloads(&self) -> Result<()> {
        let Some(page) = self.page() else { return Ok(()) };
        let wv = page.cast::<ICoreWebView2_9>()?;
        unsafe { if flag(|p| wv.IsDefaultDownloadDialogOpen(p)) { wv.CloseDefaultDownloadDialog() } else { wv.OpenDefaultDownloadDialog() } }
    }

    // ---------- Every half minute ----------

    fn life(&self) -> Option<u64> {
        Some(self.prefs.num("tabs.close.after") as u64 * 3600).filter(|s| *s > 0)
    }

    /// Puts tabs left alone to sleep, and closes those left alone much longer.
    fn tick(&mut self) {
        let (time, sleep, life) = (store::now(), self.prefs.sleep_after().map(|m| m * 60), self.life());
        let visible = self.visible();
        self.tabs.iter_mut().filter(|t| visible.contains(&t.id)).for_each(|t| t.seen = time);
        let unseen = |t: &&Tab| Some(t.id) != self.floating && !t.audible && (self.minimized || !visible.contains(&t.id) && t.seen + 60 < time);
        self.tabs.iter().filter(unseen).filter_map(|t| t.layer.as_ref()).chain(self.ui.iter().filter(|_| self.minimized)).for_each(|l| l.lean(true));
        let due = |t: &Tab, after: Option<u64>| after.is_some_and(|a| t.seen + a < time);
        let idle: Vec<(u32, bool, bool)> = self
            .tabs
            .iter()
            .filter(|t| !visible.contains(&t.id) && Some(t.id) != self.floating && !t.pinned && !t.blank())
            .filter(|t| !t.layer.as_ref().and_then(|l| l.wv.cast::<ICoreWebView2_8>().ok()).is_some_and(|w| flag(|p| unsafe { w.IsDocumentPlayingAudio(p) })))
            .map(|t| (t.id, due(t, life), due(t, sleep) && t.painted && !t.asleep))
            .collect();
        for (id, over, tired) in idle {
            if over && self.tab(id).is_some_and(|t| t.layer.is_none() || t.asleep) {
                self.close(id);
            } else if over || tired {
                self.eval(id, scripts::BUSY, move |a, said| {
                    if said.as_deref() != Some("idle") || a.visible().contains(&id) || a.tab(id).is_none() {
                    } else if over {
                        a.close(id);
                    } else {
                        a.sleep(id);
                    }
                });
            }
        }
    }

    /// The page stops and gives most of its memory back, and goes on where it was when it is next shown.
    fn sleep(&mut self, id: u32) {
        let Some(t) = self.tab(id) else { return };
        let view = t.view;
        let Some(wv) = t.layer.as_ref().and_then(|l| l.wv.cast::<ICoreWebView2_3>().ok()) else { return };
        let handler = TrySuspendCompletedHandler::create(Box::new(move |_, slept| {
            later(move |a| {
                let active = a.visible().contains(&id);
                if let Some(t) = a.seen_in(id, view).filter(|_| slept && !active) {
                    t.asleep = true;
                    a.dirty = true;
                }
            });
            Ok(())
        }));
        _ = unsafe { wv.TrySuspend(&handler) };
    }

    fn check_upgrades(&mut self) {
        let slow: Vec<u32> = self.tabs.iter().filter(|t| t.upgrade.as_ref().is_some_and(|u| u.since.elapsed().as_secs() >= 5)).map(|t| t.id).collect();
        for id in slow {
            self.without_https(id);
        }
        if self.tabs.iter().all(|t| t.upgrade.is_none()) {
            self.stop_timer(TIMER_UPGRADE);
        }
    }

    // ---------- The field ----------

    fn open_field(&mut self, mode: Mode, new: bool) {
        self.field = Some(mode);
        self.field_new = new;
        self.settings = false;
        self.asked.clear();
        let text = if mode == Mode::Address && !new { self.active().url.clone() } else { String::new() };
        let mode = json!(format!("{mode:?}").to_lowercase());
        self.send(json!({"type": "field", "open": true, "mode": mode, "text": text, "select": true, "new": new}));
        self.dirty = true;
        self.focus_ui();
    }

    fn close_field(&mut self) {
        self.field_new = false;
        if self.field.take().is_some() {
            self.send(json!({"type": "field", "open": false, "mode": "address", "text": "", "select": false}));
        }
        self.focus_now();
    }

    fn offer(&mut self, query: String, mode: Mode) {
        if query.len() > 2000 {
            return;
        }
        let q = query.trim();
        let past = |v: &store::Visit| json!({"kind": "history", "title": if v.title.is_empty() { bare(&v.url) } else { &v.title }, "sub": bare(&v.url), "url": v.url, "tab": null, "icon": self.store.icon(&address::host(&v.url))});
        let mark = |b: &store::Bookmark| json!({"kind": "bookmark", "title": b.title, "sub": bare(&b.url), "url": b.url, "tab": null, "icon": self.store.icon(&address::host(&b.url))});
        let mut ask = None;
        self.rows = match mode {
            Mode::Tabs => self.tabs.iter().filter(|t| !t.blank() && matches(q, &t.title, &t.url)).take(8).map(|t| json!({"kind": "tab", "title": if t.title.is_empty() { bare(&t.url) } else { &t.title }, "sub": if t.space == self.space { t.host() } else { format!("Workspace {} · {}", t.space, t.host()) }, "url": t.url, "tab": t.id, "icon": t.icon})).collect(),
            Mode::Bookmarks => self.store.marks(q, 50).into_iter().map(mark).collect(),
            Mode::Commands => {
                let list = self.keys.list();
                let all = list.as_array().map(Vec::as_slice).unwrap_or_default().iter().filter(|c| c["id"] != "app.commands");
                let fits = |c: &&Value| matches(q, c["title"].as_str().unwrap_or(""), c["group"].as_str().unwrap_or(""));
                all.filter(fits).map(|c| json!({"kind": "command", "id": c["id"], "title": c["title"], "sub": c["keys"], "url": null, "tab": null})).collect()
            }
            Mode::History => self.store.recent(q, 8).into_iter().map(past).collect(),
            Mode::Address if q.is_empty() => vec![],
            Mode::Address => {
                let words = self.prefs.keywords();
                if let Some((k, rest)) = address::keyword(q, &words) {
                    let to = address::written(&k.template);
                    vec![json!({"kind": "keyword", "title": rest, "sub": format!("Search {}", bare(&address::host(&to))), "url": address::search(&to, rest), "tab": null})]
                } else {
                    if self.prefs.on("search.suggest") && !self.active().private && address::sendable(q) {
                        ask = address::suggest_engine(&self.prefs.text("search.engine"), &self.prefs.text("search.customSuggest")).map(|t| address::search(&t, q));
                    }
                    let marks = self.store.marks(q, 3);
                    let places = self.store.places(q, 6).into_iter().filter(|v| marks.iter().all(|b| b.url != v.url)).map(past).collect::<Vec<_>>();
                    marks.iter().map(|b| mark(b)).chain(places).take(7).collect()
                }
            }
        };
        let typed = address::to_url(q).is_some();
        self.send(json!({"type": "rows", "query": query, "rows": self.rows, "address": typed}));
        // Only the last of several quick questions is worth asking.
        self.asking = ask.map(|url| (q.to_string(), url));
        if self.asking.is_some() { self.timer(TIMER_SUGGEST, 120) } else { self.stop_timer(TIMER_SUGGEST) }
        self.asked = query;
    }

    /// The engine asks, without cookies. If Drift went online itself, some antivirus programs would hold it up the first time,
    /// and keep it in memory after it was closed.
    fn ask_engine(&mut self) {
        self.stop_timer(TIMER_SUGGEST);
        let (Some((words, url)), Some(wv)) = (self.asking.take(), self.ui.as_ref().map(|u| u.wv.clone())) else { return };
        _ = self.devtools(&wv.clone(), "Page.getFrameTree", json!({}), move |a, tree| {
            let args = json!({"frameId": tree["frameTree"]["frame"]["id"], "url": url, "options": {"disableCache": true, "includeCredentials": false}});
            _ = a.devtools(&wv.clone(), "Network.loadNetworkResource", args, move |a, reply| {
                let Some(stream) = reply["resource"]["stream"].as_str().map(String::from) else { return };
                let good = reply["resource"]["httpStatusCode"].as_f64() == Some(200.0);
                let handle = json!({"handle": stream});
                _ = a.devtools(&wv.clone(), "IO.read", json!({"handle": stream, "size": 65536}), move |a, part| {
                    _ = a.devtools(&wv, "IO.close", handle, |_, _| {});
                    let data = part["data"].as_str().unwrap_or("");
                    let body = if part["base64Encoded"] == true { store::from_base64(data) } else { data.into() };
                    if good {
                        a.suggested(&words, address::suggestions(&body, &words));
                    }
                });
            });
        });
    }

    fn suggested(&mut self, asked: &str, words: Vec<String>) {
        if words.is_empty() || asked != self.asked.trim() || !self.prefs.on("search.suggest") || self.active().private {
            return;
        }
        self.rows.extend(words.into_iter().map(|w| json!({"kind": "suggest", "title": w, "sub": "", "url": null, "tab": null})));
        self.send(json!({"type": "rows", "query": self.asked, "rows": self.rows}));
    }

    /// Where typed text goes.
    fn meant(&self, text: &str, shift: bool) -> Option<String> {
        let text = text.trim();
        if text.is_empty() || text.len() > 20_000 {
            return None;
        }
        let second = self.prefs.text("search.shift");
        if shift && !second.is_empty() {
            return Some(address::search(&address::engine(&second, &self.prefs.text("search.shiftCustom")), text));
        }
        if let Some((k, rest)) = address::keyword(text, &self.prefs.keywords()) {
            return Some(address::search(&address::written(&k.template), rest));
        }
        address::to_url(text).or_else(|| Some(address::search(&address::engine(&self.prefs.text("search.engine"), &self.prefs.text("search.custom")), text)))
    }

    fn go(&mut self, url: Option<String>) {
        let Some(url) = url.filter(|u| address::is_web(u)) else { return };
        let mut id = self.active;
        if self.field_new {
            let (at, private) = (self.place(None), self.active().private);
            let from = id;
            id = self.add_tab("", at);
            self.tab_mut(id).private = private;
            self.welcome(id, from);
            self.open(id, &url);
            return self.activate(id);
        }
        self.close_field();
        self.open(id, &url);
        self.show();
        self.focus_now();
    }

    // ---------- Commands ----------

    fn command(&mut self, cmd: Cmd) {
        if self.tabs.is_empty() {
            return;
        }
        if !matches!(cmd, Cmd::Regions { .. }) {
            self.used = Instant::now();
        }
        match cmd {
            Cmd::Ready => {
                self.ui_ready = true;
                self.regions.clear();
                self.send(self.prefs.message());
                self.send(json!({"type": "shortcuts", "items": self.keys.list()}));
                self.dirty = true;
                self.sent = Instant::now() - FRAME;
                self.flush();
                if !self.active().blank() && self.active().view == 0 {
                    self.toast("This page keeps crashing. Press F5 to try again.");
                }
                self.woken();
                self.used = Instant::now();
                self.timer(TIMER_REST, 3000);
                self.focus_now();
            }
            Cmd::Regions { rects } => {
                let s = self.scale;
                self.regions = rects.iter().take(64).map(|r| RECT { left: (r.x * s).floor() as i32, top: (r.y * s).floor() as i32, right: ((r.x + r.w) * s).ceil() as i32, bottom: ((r.y + r.h) * s).ceil() as i32 }).collect();
            }
            Cmd::Activate { id } => self.activate(id),
            Cmd::Close { id } => {
                self.close(id);
                self.focus_now();
            }
            Cmd::Newtab => self.new_tab_key(),
            Cmd::Move { id, to } => {
                self.move_tab(id, to);
                self.focus_now();
            }
            Cmd::Pin { id } => self.pin(id),
            Cmd::Tabmenu { id, x, y } => self.tab_menu(id, x, y),
            Cmd::MenuPick { token, id } => self.menu_picked(token, id),
            Cmd::Answer { token, yes } => self.answered(token, yes),
            Cmd::Back => self.run("tabs.back"),
            Cmd::Forward => self.run("tabs.forward"),
            Cmd::Reload => self.run("view.reload"),
            Cmd::FieldOpen { mode } => self.open_field(mode, false),
            Cmd::FieldClose => self.close_field(),
            Cmd::Suggest { query, mode } => {
                if !query.is_empty() && mode == Mode::Address {
                    self.get_page_ready();
                }
                self.offer(query, mode);
            }
            Cmd::Go { text, shift } => self.go(self.meant(&text, shift.unwrap_or(false))),
            Cmd::GoUrl { url } => self.go(Some(url)),
            Cmd::Float => self.run("view.float"),
            Cmd::Read => self.run("view.reader"),
            Cmd::Hide => self.run("view.hide"),
            Cmd::ToggleBlocking => self.run("view.blocking"),
            Cmd::Fold => self.run("view.fold"),
            Cmd::Width { w, done } => {
                let w = w.clamp(120.0, 440.0).round();
                self.side = (!done).then_some(w);
                if done {
                    self.set("sidebar.width", json!(w));
                }
                self.layout();
            }
            Cmd::Set { key, value } => self.set(&key, value),
            Cmd::Reset { key } => {
                if let Some(value) = Prefs::default_of(&key) {
                    self.set(&key, value);
                }
            }
            Cmd::Action { id } => self.action(&id),
            Cmd::Bind { id, keys } => {
                match self.keys.bind(&id, keys.as_deref()) {
                    Ok(taken) => {
                        self.prefs.shortcuts = self.keys.save();
                        self.prefs.save();
                        if taken.is_some() {
                            self.toast("That key was taken from another command");
                        }
                    }
                    Err(why) => self.toast(&why),
                }
                self.send(json!({"type": "shortcuts", "items": self.keys.list()}));
            }
            Cmd::Recording { on } => self.recording = on,
            Cmd::SettingsOpen { page } => self.open_settings(page),
            Cmd::SettingsClose => {
                self.settings = false;
                self.recording = false;
                self.dirty = true;
                self.focus_now();
            }
            Cmd::FocusPage => self.focus_now(),
            Cmd::Run { id } => {
                self.close_field();
                if id != "app.commands" {
                    self.run(&id);
                }
            }
            Cmd::Mute { id } => self.mute(id),
            Cmd::Space { n } => self.go_space(n),
            Cmd::TileGrab { id } => self.grab(id),
            Cmd::TileFocus { id } => {
                if self.visible().contains(&id) {
                    self.activate(id);
                }
            }
        }
    }

    fn open_settings(&mut self, page: Option<String>) {
        if self.field.is_some() {
            self.close_field();
        }
        self.settings = true;
        self.dirty = true;
        self.send(json!({"type": "open-settings", "page": page}));
        self.focus_ui();
    }

    /// A command by its name in keys.rs.
    fn run(&mut self, id: &str) {
        let active = self.active;
        match id {
            "app.settings" if self.settings => self.command(Cmd::SettingsClose),
            "app.settings" => self.open_settings(None),
            "app.quit" | "file.closeWindow" => self.quit(),
            "file.newTab" => self.new_tab_key(),
            "file.reopen" => self.reopen(),
            "file.openAddress" => self.open_field(Mode::Address, false),
            "file.closeTab" if self.settings => self.command(Cmd::SettingsClose),
            "file.closeTab" if self.field_new => self.close_field(),
            "file.closeTab" => self.close(active),
            "file.print" => _ = self.page().and_then(|p| p.cast::<ICoreWebView2_16>().ok()).map(|p| unsafe { p.ShowPrintUI(COREWEBVIEW2_PRINT_DIALOG_KIND_BROWSER) }),
            "edit.find" => _ = self.find(),
            "view.fold" => {
                self.folded = !self.folded;
                self.layout();
                self.focus_now();
                self.save_soon();
            }
            "view.reload" => {
                self.reload_or_stop();
                self.focus_now();
            }
            "view.reloadOrigin" => _ = self.active().layer.as_ref().map(|l| self.devtools(&l.wv, "Page.reload", json!({"ignoreCache": true}), |_, _| {})),
            "view.reader" => {
                self.focus_now();
                self.read();
            }
            "view.float" => {
                self.float_video();
                self.focus_now();
            }
            "view.hide" => self.hide(),
            "view.hidden" => self.unhide(),
            "view.blocking" => {
                self.set("shield", json!(!self.prefs.on("shield")));
                self.focus_now();
            }
            "view.scripts" => {
                self.turn_scripts();
                self.focus_now();
            }
            "view.look" => self.set("look", json!(if self.dark() { "light" } else { "dark" })),
            "view.zoomIn" => self.zoom_by(1.1),
            "view.zoomOut" => self.zoom_by(1.0 / 1.1),
            "view.actualSize" => self.zoom_by(1.0),
            "view.fullscreen" if self.page_full => {
                self.window_full = false;
                self.eval(active, "document.exitFullscreen()", |_, _| {});
            }
            "view.fullscreen" => {
                self.window_full = !self.window_full;
                self.update_full();
                self.focus_now();
            }
            "view.inspector" => _ = self.page().map(|p| unsafe { p.OpenDevToolsWindow() }),
            "tabs.back" => {
                self.back();
                self.focus_now();
            }
            "tabs.forward" => {
                self.forward();
                self.focus_now();
            }
            "tabs.next" => self.step(1),
            "tabs.previous" => self.step_back(),
            "tabs.search" => self.open_field(Mode::Tabs, false),
            "tabs.pin" => self.pin(active),
            "tabs.duplicate" => self.duplicate(active),
            "tabs.copyAddress" => self.copy_address(active),
            "tabs.closeOthers" => self.close_others(active),
            "history.show" => self.open_field(Mode::History, false),
            "history.downloads" => _ = self.downloads(),
            "history.clear" => self.action("clear.history"),
            "app.commands" => self.open_field(Mode::Commands, false),
            "bookmarks.show" => self.open_field(Mode::Bookmarks, false),
            "bookmarks.add" => self.bookmark(active),
            "file.newPrivate" => self.new_private(),
            "page.picture" => self.picture(),
            "tabs.mute" => self.mute(active),
            _ if id.starts_with("tiles.") || id.starts_with("space.") => self.run_tiles(id),
            _ => {}
        }
    }

    /// Whether the key is Drift's. What it does happens after the event it came in.
    fn key(&mut self, vk: u32, repeat: bool, from: Which) -> bool {
        if self.recording && from == Which::Ui {
            return false;
        }
        let held = |k: VIRTUAL_KEY| unsafe { GetKeyState(k.0 as i32) } < 0;
        let letter = char::from_u32(unsafe { MapVirtualKeyW(vk, MAPVK_VK_TO_CHAR) } & 0xffff);
        let Some(name) = key_name(vk, letter) else { return false };
        let combo = Combo::new(held(VK_CONTROL), held(VK_MENU), held(VK_SHIFT), &name);
        if name == "Escape" && self.carry.is_some() {
            later(|a| a.let_go());
            return true;
        }
        if name == "Escape" && from != Which::Ui && self.active().loading && self.prefs.on("keys.escapeStops") {
            later(|a| a.stop());
            return true;
        }
        if let Some(n) = combo.tab_number() {
            let (start, _, end) = self.span(self.space);
            let here = &self.tabs[start..end];
            let id = if n == 9 { here.last() } else { here.get(n - 1) }.map(|t| t.id);
            self.when_awake(move |a| id.into_iter().for_each(|id| a.activate(id)));
            return true;
        }
        if let Some(n) = combo.space_number() {
            if !repeat {
                self.when_awake(move |a| if combo.shift { a.send_to_space(a.active, n) } else { a.go_space(n) });
            }
            return true;
        }
        let Some(id) = self.keys.find(&combo) else { return self.keys.given_up(&combo) };
        // A held key counts once, except where going on is the point.
        if !repeat || ["tabs.next", "tabs.previous", "view.zoomIn", "view.zoomOut"].contains(&id) || id.starts_with("tiles.push") {
            self.when_awake(move |a| a.run(id));
        }
        true
    }

    // ---------- Settings ----------

    fn set(&mut self, key: &str, value: Value) {
        match self.prefs.set(key, value) {
            None => return self.send(self.prefs.message()),
            Some(false) => return,
            Some(true) => {}
        }
        self.dirty = true;
        match key {
            "look" => {
                self.dress();
                self.apply_profile();
            }
            "sidebar.hides" => {
                self.folded = self.prefs.on(key);
                self.layout();
                self.save_soon();
            }
            "layout.cards" | "window.glass" | "window.glass.dark" | "sidebar.position" | "sidebar.icons" | "sidebar.width" => {
                self.dress();
                self.layout();
            }
            "tiles.style" => self.restyle(),
            "tiles.gap" => self.layout(),
            "downloads" | "sites.keep" => self.apply_profile(),
            "privacy.gpc" => self.page_scripts(),
            "privacy.httpsFirst" => self.http_only.clear(),
            "shield" => self.shield_changed(),
            "pageZoom" => self.tabs.iter().for_each(|t| self.zoom_page(t.id)),
            "keys.backspaceBack" | "keys.singleNavigation" => self.tabs.iter().map(|t| t.id).collect::<Vec<_>>().into_iter().for_each(|id| self.key_script(id)),
            "tabs.sleep" if !self.prefs.on(key) => {
                for t in self.tabs.iter_mut().filter(|t| t.asleep) {
                    t.asleep = false;
                    _ = t.layer.as_ref().and_then(|l| l.wv.cast::<ICoreWebView2_3>().ok()).map(|w| unsafe { w.Resume() });
                }
            }
            "tabs.close.after" | "tabs.sleep.pace" | "tabs.sleep" => self.tick(),
            _ => {}
        }
        self.send(self.prefs.message());
    }

    fn action(&mut self, id: &str) {
        let hwnd = self.hwnd;
        let (kinds, title, detail, yes) = match id {
            "downloads.folder" => {
                return later_free(move || {
                    if let Some(folder) = unsafe { choose(hwnd, Pick::Folder) } {
                        now(|a| a.set("downloads", json!(folder)));
                    }
                });
            }
            "bookmarks.import" => {
                return later_free(move || {
                    let Some(file) = (unsafe { choose(hwnd, Pick::Open) }) else { return };
                    let text = std::fs::read(&file).map(|b| String::from_utf8_lossy(&b).into_owned());
                    now(|a| {
                        let said = match text {
                            Ok(text) => match a.store.import(&text) {
                                0 => "No new bookmarks in that file".into(),
                                1 => "Added 1 bookmark".into(),
                                n => format!("Added {n} bookmarks"),
                            },
                            Err(_) => "That file couldn't be read".into(),
                        };
                        a.toast(&said);
                    });
                });
            }
            "bookmarks.export" => {
                let file = Path::new(&self.prefs.text("downloads")).join("Drift bookmarks.html");
                let text = self.store.export();
                return later_free(move || {
                    if let Some(to) = unsafe { choose(hwnd, Pick::Save(&file)) } {
                        let done = std::fs::write(to, text).is_ok();
                        now(|a| a.toast(if done { "Bookmarks saved" } else { "They couldn't be saved there" }));
                    }
                });
            }
            "clear.history" => (COREWEBVIEW2_BROWSING_DATA_KINDS_BROWSING_HISTORY, "Clear your history?", "Every address you have been to is forgotten. Zoom and hidden things you set for a site are kept. This can't be undone.", "Clear"),
            "clear.cookies" => (COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_SITE, "Clear cookies and sign-ins?", "This signs you out of every site and can't be undone.", "Sign out"),
            "clear.cache" => (COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE, "Clear the cache?", "Only the saved copies of pages' pictures and files go.", "Clear"),
            _ => return,
        };
        self.ask(Question::Clear(kinds, id == "clear.history"), title, detail, yes);
    }

    fn clear(&mut self, kinds: COREWEBVIEW2_BROWSING_DATA_KINDS, history: bool) {
        if history {
            self.store.clear_history();
            self.closed.clear();
            self.save_soon();
        }
        let handler = ClearBrowsingDataCompletedHandler::create(Box::new(|error| {
            later(move |a| match error {
                Ok(()) => a.toast("Cleared"),
                Err(e) => {
                    a.log("clear", e);
                    a.toast("That couldn't be cleared. Try again.");
                }
            });
            Ok(())
        }));
        let asked = self.profile().ok_or(E_POINTER.into()).and_then(|p| unsafe { p.cast::<ICoreWebView2Profile2>()?.ClearBrowsingData(kinds, &handler) });
        if let Err(e) = asked {
            self.log("clear", e);
            self.toast("That couldn't be cleared. Try again.");
        }
    }

    // ---------- Look and layout ----------

    fn dark(&self) -> bool {
        match self.prefs.text("look").as_str() {
            "light" => false,
            "dark" => true,
            _ => windows_is_dark(),
        }
    }

    fn is_full(&self) -> bool {
        self.before_full.is_some()
    }

    fn look(&self) -> Look {
        let dark = self.dark();
        let frame = match (self.prefs.on("layout.cards"), dark) {
            (true, false) => 0xf4f4f4,
            (true, true) => 0x131313,
            (false, false) => 0xffffff,
            (false, true) => 0x1c1c1c,
        };
        let glass = (self.prefs.on("window.glass") && !self.is_full()).then(|| self.prefs.num("window.glass.dark"));
        Look { dark, frame, glass }
    }

    fn dress(&self) {
        layers::dress(self.hwnd, self.look());
    }

    pub fn paint(&self) {
        if self.paint_still() {
            return;
        }
        let radius = self.radius() * self.scale;
        let bare: Vec<RECT> = self.places.iter().filter(|p| self.tab(p.0).is_none_or(|t| t.shown().is_none())).map(|p| p.1).collect();
        layers::paint(self.hwnd, self.look(), &bare, radius);
    }

    fn fold(&self) -> &'static str {
        if self.folded { "hidden" } else if self.prefs.on("sidebar.icons") { "icons" } else { "open" }
    }

    /// The card's corners, in the interface's pixels.
    fn radius(&self) -> f64 {
        let tiled = self.places.len() > 1 && self.prefs.num("tiles.gap") > 0.0;
        if self.is_full() && !tiled || !self.prefs.on("layout.cards") { 0.0 } else { 10.0 }
    }

    /// The column's width, which always leaves the page some room.
    fn side_now(&self) -> f64 {
        let mut r = RECT::default();
        _ = unsafe { GetClientRect(self.hwnd, &mut r) };
        self.side.unwrap_or_else(|| self.prefs.num("sidebar.width")).min(r.right as f64 / self.scale - 180.0).max(120.0)
    }

    /// Puts everything where it belongs for the window's size and the settings.
    fn layout(&mut self) {
        let mut r = RECT::default();
        if unsafe { GetClientRect(self.hwnd, &mut r) }.is_err() || r.right == 0 {
            return;
        }
        self.scale = self.ui.as_ref().map_or_else(|| unsafe { GetDpiForWindow(self.hwnd) } as f64 / 96.0, |u| u.scale());
        let px = |v: f64| (v * self.scale).round() as i32;
        let gap = if self.prefs.on("layout.cards") { 8.0 } else { 0.0 };
        let column = match self.fold() {
            "open" => self.side_now(),
            "icons" => 52.0,
            _ => gap,
        };
        let (mut left, mut right) = (px(column), px(gap));
        if self.prefs.text("sidebar.position") == "right" {
            std::mem::swap(&mut left, &mut right);
        }
        self.area = if self.is_full() { r } else { RECT { left, top: 0, right: (r.right - right).max(left + 1), bottom: (r.bottom - px(gap)).max(1) } };
        if let Some(ui) = &self.ui {
            _ = unsafe { ui.ctl.SetBounds(r) };
        }
        self.arrange(false);
    }

    /// Puts the pages that belong on screen there, and lets the others rest.
    fn show(&mut self) {
        self.arrange(true);
    }

    fn update_full(&mut self) {
        let full = self.page_full || self.window_full;
        if full == self.is_full() {
            return;
        }
        unsafe {
            let style = GetWindowLongPtrW(self.hwnd, GWL_STYLE);
            let flags = SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_FRAMECHANGED;
            if full {
                let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
                let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
                if GetWindowPlacement(self.hwnd, &mut p).is_err() || !GetMonitorInfoW(MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST), &mut m).as_bool() {
                    return;
                }
                self.before_full = Some(p);
                SetWindowLongPtrW(self.hwnd, GWL_STYLE, style & !(WS_OVERLAPPEDWINDOW.0 as isize));
                let r = m.rcMonitor;
                _ = SetWindowPos(self.hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, flags);
            } else if let Some(p) = self.before_full.take() {
                SetWindowLongPtrW(self.hwnd, GWL_STYLE, style | WS_OVERLAPPEDWINDOW.0 as isize);
                _ = SetWindowPlacement(self.hwnd, &p);
                _ = SetWindowPos(self.hwnd, None, 0, 0, 0, 0, flags | SWP_NOMOVE | SWP_NOSIZE);
            }
        }
        self.dress();
        self.layout();
    }

    // ---------- Focus ----------

    /// The keyboard goes to the page, unless something of the interface is up.
    fn focus_now(&mut self) {
        if self.active().blank() || self.settings || self.field.is_some() || self.menu.is_some() || self.question.is_some() { self.focus_ui() } else { self.focus_page() }
    }

    fn focus_ui(&mut self) {
        self.focus = Which::Ui;
        self.take_focus();
    }

    fn focus_page(&mut self) {
        self.focus = Which::Page(self.active);
        self.take_focus();
    }

    fn take_focus(&self) {
        // Never away from another app.
        if unsafe { GetForegroundWindow() } == self.hwnd {
            let l = if self.focus != Which::Ui { self.active().layer.as_ref() } else { None };
            _ = l.or(self.ui.as_ref()).map(|l| l.focus());
        }
    }

    // ---------- What the interface is told ----------

    fn send(&self, message: Value) {
        if let Some(ui) = self.ui.as_ref().filter(|_| self.ui_ready) {
            _ = unsafe { ui.wv.PostWebMessageAsJson(&HSTRING::from(message.to_string())) };
        }
    }

    fn toast(&self, text: &str) {
        self.send(json!({"type": "toast", "text": text}));
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// Sends the state if something changed, at most once a frame.
    pub fn flush(&mut self) {
        if !self.dirty || self.tabs.is_empty() {
            return;
        }
        if let Some(wait) = FRAME.checked_sub(self.sent.elapsed()) {
            return self.timer(TIMER_STATE, wait.as_millis().max(1) as u32);
        }
        self.dirty = false;
        self.sent = Instant::now();
        self.stop_timer(TIMER_STATE);
        let t = self.active();
        let title = format!("{}{}", address::window_title(&t.url, &t.title), if fortress::ON && !t.blank() { " \u{b7} Fortress" } else if t.private && !fortress::ON { " (private)" } else { "" });
        if title != self.title {
            _ = unsafe { SetWindowTextW(self.hwnd, &HSTRING::from(&title)) };
            self.title = title;
        }
        self.send(self.state());
    }

    fn state(&self) -> Value {
        let (t, s, look) = (self.active(), self.scale, self.look());
        let tabs: Vec<Value> = self
            .tabs
            .iter()
            .filter(|t| t.space == self.space)
            .map(|t| json!({"id": t.id, "private": t.private && !fortress::ON, "audible": t.audible, "muted": t.muted, "tiled": self.group(t.id).map(|g| g.pages()[0]), "title": t.title, "url": t.url, "host": t.host(), "icon": t.icon, "pinned": t.pinned, "loading": t.loading, "asleep": t.asleep, "loaded": t.layer.is_some()}))
            .collect();
        let can = |get: fn(&ICoreWebView2, *mut BOOL) -> Result<()>| t.layer.as_ref().is_some_and(|l| flag(|p| get(&l.wv, p)));
        let (c, all) = (self.card(), self.area);
        json!({
            "type": "state", "tabs": tabs, "active": self.active,
            "canBack": can(|w, p| unsafe { w.CanGoBack(p) }), "canForward": can(|w, p| unsafe { w.CanGoForward(p) }),
            "blocking": self.prefs.on("shield") && if t.private && !t.blank() { self.private_blocker != Some(false) } else { self.blocker.is_some() || !self.blocker_done },
            "tiles": self.tiles_state(), "glide": !self.gliding.is_empty(), "space": self.space, "spaces": self.spaces().iter().map(|s| s.0).collect::<Vec<_>>(), "marked": self.store.bookmarked(&t.url), "private": t.private && !fortress::ON, "scripts": self.trusts(&t.host()),
            "fold": self.fold(), "side": self.side_now(), "fullscreen": self.is_full(), "dark": look.dark, "tint": format!("#{:06x}", look.frame),
            "card": {"x": c.left as f64 / s, "y": c.top as f64 / s, "w": (c.right - c.left) as f64 / s, "h": (c.bottom - c.top) as f64 / s, "r": self.radius()},
            "area": {"x": all.left as f64 / s, "y": all.top as f64 / s, "w": (all.right - all.left) as f64 / s, "h": (all.bottom - all.top) as f64 / s},
            "blank": t.blank(), "settings": self.settings,
            "platform": {"name": fortress::NAME, "missing": if fortress::ON { json!(["blocking"]) } else { json!(["scripts"]) }, "version": env!("DRIFT_VERSION"), "engine": self.env.as_ref().map(|e| text(|p| unsafe { e.BrowserVersionString(p) }))}
        })
    }

    // ---------- Saving ----------

    fn save_soon(&self) {
        self.timer(TIMER_SAVE, 400);
    }

    fn session(&self) -> Session {
        let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        let placed = self.before_full.or_else(|| unsafe { GetWindowPlacement(self.hwnd, &mut p) }.ok().map(|_| p));
        let visible = self.visible();
        // What is written is what can be read back, so that tiles name the right ones.
        let kept: Vec<&Tab> = self.tabs.iter().filter(|t| !t.private && address::is_web(t.going())).collect();
        // A private tab isn't there next time: the one before it is in front then.
        let front = if self.active().private { self.latest(|t| !t.private && !t.blank()).unwrap_or(0) } else { self.active };
        let places: HashMap<u32, u32> = kept.iter().map(|t| t.id).zip(0..).collect();
        Session {
            tiles: self.save_tiles(&places),
            window: placed.map(|p| {
                let r = p.rcNormalPosition;
                let max = p.showCmd == SW_SHOWMAXIMIZED.0 as u32 || p.showCmd == SW_SHOWMINIMIZED.0 as u32 && p.flags.contains(WPF_RESTORETOMAXIMIZED);
                ([r.left, r.top, r.right - r.left, r.bottom - r.top], max)
            }),
            folded: self.folded,
            tabs: kept.into_iter().map(|t| SavedTab { url: t.going().into(), title: if t.going() == t.url { t.title.clone() } else { String::new() }, pinned: t.pinned, active: t.id == front, seen: if visible.contains(&t.id) { store::now() } else { t.seen }, space: t.space }).collect(),
        }
    }

    pub fn save_and_wait(&mut self) {
        self.save_all();
        self.saver.finish();
    }

    fn save_all(&mut self) {
        self.stop_timer(TIMER_SAVE);
        if !self.tabs.is_empty() {
            let session = self.session();
            self.store.save(&session);
        }
    }

    pub fn shut_down(mut self) {
        self.save_all();
        _ = unsafe { RevokeDragDrop(self.hwnd) };
        // The pages go first, then everything still being written gets its time.
        self.tabs.clear();
        self.ui = None;
        self.saver.finish();
    }

    // ---------- The window ----------

    fn scene(&self) -> Scene<'_> {
        let pages = self.places.iter().filter(|_| !self.settings).filter_map(|(id, r)| Some((*id, self.tab(*id)?.shown()?, *r))).collect();
        Scene { pages, ui: self.ui.as_ref(), regions: &self.regions }
    }

    /// Lets input use the scene, which borrows the rest of the app.
    fn with_input<R>(&mut self, f: impl FnOnce(&mut Input, &Scene) -> R) -> R {
        let mut input = std::mem::take(&mut self.input);
        let result = f(&mut input, &self.scene());
        self.input = input;
        result
    }

    fn pressed(&mut self, on: Which) {
        if let Which::Page(id) = on {
            if id != self.active {
                self.activate(id);
            }
        }
        self.focus = on;
        self.take_focus();
        if on != Which::Ui && self.field.is_some() {
            self.close_field();
        }
    }

    fn set_cursor(&mut self) -> bool {
        if let Some(c) = self.border_cursor() {
            unsafe { SetCursor(LoadCursorW(None, c).ok()) };
            return true;
        }
        self.with_input(|i, s| i.cursor(s)).map(|c| unsafe { SetCursor(Some(c)) }).is_some()
    }

    fn drag(&mut self, step: Drag, keys: u32, at: POINTL, effect: *mut DROPEFFECT) {
        self.wake();
        let hwnd = self.hwnd;
        if let Err(e) = self.with_input(|i, s| i.drag(hwnd, step, keys, at, effect, s)) {
            self.log("drag", e);
        }
    }

    /// The window's own messages. None: Windows does what it always does.
    pub fn message(&mut self, msg: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
        if self.tabs.is_empty() {
            return None;
        }
        if matches!(msg, WM_KEYDOWN | WM_SYSKEYDOWN | WM_CHAR | WM_POINTERDOWN) || (WM_MOUSEFIRST..=WM_MOUSELAST).contains(&msg) && msg != WM_MOUSEMOVE {
            self.used = Instant::now();
        }
        if let Some(done) = self.still_message(msg, w, l) {
            return Some(done);
        }
        let hwnd = self.hwnd;
        match msg {
            WM_MOUSEFIRST..=WM_MOUSELAST => {
                if self.carried(msg, l) {
                    self.set_cursor();
                    return Some(LRESULT(0));
                }
                let keys = w.0 as u32 & 0xffff;
                if msg == WM_LBUTTONUP || msg == WM_MBUTTONUP {
                    let behind = msg == WM_MBUTTONUP || keys & 0x8 != 0 && keys & 0x4 == 0; // MK_CONTROL without MK_SHIFT
                    self.press = Some((Instant::now(), behind));
                }
                if let Some(on) = self.with_input(|i, s| i.mouse(hwnd, msg, w, l, s)) {
                    self.pressed(on);
                }
                if msg == WM_MOUSEMOVE {
                    self.hovered();
                }
                // Windows wants to hear that the side buttons were used.
                Some(LRESULT(matches!(msg, WM_XBUTTONDOWN | WM_XBUTTONUP | WM_XBUTTONDBLCLK) as isize))
            }
            WM_MOUSELEAVE => {
                self.with_input(|i, s| i.left(s));
                Some(LRESULT(0))
            }
            WM_CAPTURECHANGED if HWND(l.0 as _) != hwnd => {
                self.input.capture_lost();
                self.let_go();
                Some(LRESULT(0))
            }
            WM_POINTERDOWN | WM_POINTERUPDATE | WM_POINTERUP | WM_POINTERENTER | WM_POINTERLEAVE => {
                let env = self.env.clone()?;
                match self.with_input(|i, s| i.pointer(hwnd, &env, msg, w, s)) {
                    Ok((true, down)) => {
                        down.into_iter().for_each(|on| self.pressed(on));
                        Some(LRESULT(0))
                    }
                    Ok(_) => None,
                    Err(e) => {
                        self.log("pointer", e);
                        None
                    }
                }
            }
            WM_SETCURSOR if l.0 as u32 & 0xffff == HTCLIENT => self.set_cursor().then_some(LRESULT(1)),
            WM_KEYDOWN | WM_SYSKEYDOWN => self.key(w.0 as u32, l.0 >> 30 & 1 == 1, Which::Ui).then_some(LRESULT(0)),
            WM_SETFOCUS => {
                self.take_focus();
                Some(LRESULT(0))
            }
            WM_ACTIVATEAPP => {
                self.app_activated(w.0 != 0);
                None
            }
            WM_SIZE => {
                let minimized = w.0 as u32 == SIZE_MINIMIZED;
                if minimized != self.minimized {
                    self.minimized = minimized;
                    _ = self.ui.as_ref().map(|u| {
                        u.lean(false);
                        _ = unsafe { u.ctl.SetIsVisible(!minimized) };
                    });
                    self.show();
                }
                if !minimized {
                    self.layout();
                    self.check_still();
                }
                self.save_soon();
                Some(LRESULT(0))
            }
            WM_MOVE => {
                // Menus and lists the engine opens follow the window's place on screen.
                let all = self.ui.iter().chain(self.tabs.iter().filter(|t| self.places.iter().any(|p| p.0 == t.id)).filter_map(|t| t.layer.as_ref()));
                all.for_each(|l| _ = unsafe { l.ctl.NotifyParentWindowPositionChanged() });
                self.save_soon();
                Some(LRESULT(0))
            }
            WM_DPICHANGED => {
                let r = unsafe { *(l.0 as *const RECT) };
                _ = unsafe { SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE) };
                self.layout();
                self.check_still();
                Some(LRESULT(0))
            }
            WM_GETMINMAXINFO => {
                let s = unsafe { GetDpiForWindow(hwnd) } as f64 / 96.0;
                unsafe { (*(l.0 as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: (420.0 * s) as i32, y: (320.0 * s) as i32 } };
                Some(LRESULT(0))
            }
            WM_SETTINGCHANGE => {
                self.dress();
                self.layout();
                self.check_still();
                None
            }
            WM_GETOBJECT => layers::accessible(hwnd, w, l, if self.focus != Which::Ui { self.active().shown() } else { None }.or(self.ui.as_ref())?),
            WM_TIMER => {
                match w.0 {
                    TIMER_STATE => self.stop_timer(TIMER_STATE),
                    TIMER_SAVE => self.save_all(),
                    TIMER_TICK => self.tick(),
                    TIMER_BLOCKER => {
                        self.log("ad blocking", "took too long to start");
                        self.blocker_ready();
                    }
                    TIMER_UPGRADE => self.check_upgrades(),
                    TIMER_ENGINE => self.engine_exited(),
                    TIMER_UI => self.load_ui(),
                    TIMER_GLIDE => self.draw(),
                    TIMER_SUGGEST => self.ask_engine(),
                    TIMER_REST => self.consider_rest(),
                    TIMER_WOKEN => self.picture_gone(),
                    TIMER_BLOCKER_AGAIN => {
                        self.stop_timer(TIMER_BLOCKER_AGAIN);
                        if self.ui.is_some() && self.blocker.is_none() {
                            self.load_blocker();
                        }
                    }
                    _ => return None,
                }
                Some(LRESULT(0))
            }
            _ => None,
        }
    }
}

/// A page's title, unless it has none, when the engine names it after its address.
fn given(title: String, url: &str) -> String {
    if bare(url) == bare(&title) { String::new() } else { title }
}

/// Puts a tab's page away and keeps the tab. Returns the view.
fn unload(t: &mut Tab) -> Option<Layer> {
    let layer = t.layer.take();
    // Nothing is shown now, so the tab is where it was going.
    let to = t.going().to_string();
    if to != t.url {
        (t.url, t.icon) = (to, None);
        t.title.clear();
    }
    (t.pending, t.sent, t.ours) = (None, None, false);
    (t.view, t.waits, t.popup, t.target, t.upgrade) = (0, 0, None, None, None);
    (t.painted, t.loading, t.asleep, t.starting) = (false, false, false, false);
    (t.audible, t.muted) = (false, false);
    layer
}

fn read_all(s: &IStream) -> Vec<u8> {
    let (mut all, mut part) = (vec![], [0u8; 4096]);
    loop {
        let mut n = 0;
        let ok = unsafe { s.Read(part.as_mut_ptr() as _, part.len() as u32, Some(&mut n)) }.is_ok();
        all.extend_from_slice(&part[..n as usize]);
        if !ok || n == 0 || all.len() > 300_000 {
            return all;
        }
    }
}

fn copy(hwnd: HWND, text: &str) -> Result<()> {
    let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
    unsafe {
        OpenClipboard(Some(hwnd))?;
        let put = || -> Result<()> {
            EmptyClipboard()?;
            let memory = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2)?;
            std::ptr::copy_nonoverlapping(wide.as_ptr(), GlobalLock(memory) as *mut u16, wide.len());
            _ = GlobalUnlock(memory);
            SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(memory.0)))?;
            Ok(())
        };
        let done = put();
        _ = CloseClipboard();
        done
    }
}

/// What a file dialog is for.
enum Pick<'a> {
    Save(&'a Path),
    Open,
    Folder,
}

/// Asks for a file or a folder. Runs a message loop of its own.
unsafe fn choose(hwnd: HWND, what: Pick) -> Option<String> {
    let dialog: IFileDialog = CoCreateInstance(if matches!(what, Pick::Save(_)) { &FileSaveDialog } else { &FileOpenDialog }, None, CLSCTX_INPROC_SERVER).ok()?;
    let options = dialog.GetOptions().ok()?;
    match what {
        Pick::Save(file) => {
            dialog.SetOptions(options | FOS_OVERWRITEPROMPT | FOS_FORCEFILESYSTEM).ok()?;
            dialog.SetFileName(&HSTRING::from(file.file_name()?)).ok()?;
            if let Ok(folder) = SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(file.parent()?.as_os_str()), None) {
                _ = dialog.SetFolder(&folder);
            }
        }
        Pick::Open => {
            dialog.SetOptions(options | FOS_FILEMUSTEXIST | FOS_FORCEFILESYSTEM).ok()?;
            let kinds = [Common::COMDLG_FILTERSPEC { pszName: w!("Bookmarks file"), pszSpec: w!("*.html;*.htm") }];
            _ = dialog.SetFileTypes(&kinds);
        }
        Pick::Folder => dialog.SetOptions(options | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM).ok()?,
    }
    dialog.Show(Some(hwnd)).ok()?;
    Some(take_pwstr(dialog.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?))
}
