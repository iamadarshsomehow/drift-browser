//! The browser itself on Linux: tabs, commands, what WebKitGTK reports, and what the settings do.
//! It says and hears the same messages as the Windows host, so both have one interface.

use super::{
    after, blocker, close_window, later, later_free, now,
    suggest::Suggest,
    view::{name_of, Area, UiView},
};
use crate::{
    address,
    keys::{Combo, Shortcuts},
    prefs::Prefs,
    scripts,
    store::{self, bare, log, matches, SavedTab, Saver, Session, Store},
};
use gtk::{gdk, gio, glib, prelude::*};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    cell::Cell,
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    rc::Rc,
    time::{Duration, Instant},
};
use webkit::prelude::*;

const FRAME: Duration = Duration::from_millis(16);

/// What stands in for WebView2's messages, and the icons Windows has a font for.
const SHIM: &str = "window.chrome={webview:{postMessage:m=>webkit.messageHandlers.drift.postMessage(JSON.stringify(m)),addEventListener:(_,f)=>{window.driftHost=data=>f({data})}}};";
const ICONS: &[u8] = include_bytes!("../../assets/icons-linux.woff2");

/// The shared settings with the words that differ here.
fn settings() -> Value {
    let mut all: Value = serde_json::from_str(include_str!("../../data/settings.json")).unwrap_or_default();
    let ours: Value = serde_json::from_str(include_str!("../../data/settings-linux.json")).unwrap_or_default();
    let words = |id: &Value| ours["items"].as_array()?.iter().find(|w| w["id"] == *id)?.as_object();
    for item in all["items"].as_array_mut().into_iter().flatten() {
        if let (Some(words), Some(item)) = (words(&item["id"]), item.as_object_mut()) {
            item.extend(words.clone());
        }
    }
    all
}

fn page() -> String {
    let font = glib::base64_encode(ICONS);
    let style = format!("<style>@font-face{{font-family:'Drift Icons';src:url(data:font/woff2;base64,{font})}}i{{font-family:'Drift Icons'}}body{{font-family:system-ui,sans-serif}}</style></head>");
    crate::page(&settings().to_string()).replacen("default-src 'none';", "default-src 'none'; font-src data:;", 1).replacen("</head>", &style, 1)
}

/// What the interface may ask for. Anything else is dropped.
#[derive(Deserialize)]
#[serde(tag = "cmd", rename_all = "kebab-case")]
enum Cmd {
    Ready,
    Regions { rects: Vec<Rect> },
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
}

#[derive(Deserialize)]
struct Rect {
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
}

#[derive(Clone, Copy, PartialEq)]
enum Clear {
    History,
    Cookies,
    Cache,
}

/// What a question on screen is about.
enum Question {
    Quit,
    Clear(Clear),
    /// Something a page wants to use: the request, whose page it is, and what it is called.
    Allow(webkit::PermissionRequest, String, &'static str),
    /// An address for another app.
    Leave(String),
}

/// Asked for http, being tried over https.
struct Upgrade {
    url: String,
    since: Instant,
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
    /// Put away to save memory. What its Back and Forward hold is in `kept`.
    asleep: bool,
    kept: Option<webkit::WebViewSessionState>,
    view: Option<webkit::WebView>,
    /// Which view this is, so news from one already gone is ignored. 0: none.
    number: u32,
    /// Where to go once the ad blocker is there.
    target: Option<String>,
    /// Between a navigation's start and its first content.
    starting: bool,
    /// The navigation went wrong, and what is shown is a page that says so.
    failed: bool,
    /// Drift asked for what is on its way, not the page.
    sent: bool,
    /// Drift's own page about that is on its way.
    excuse: bool,
    /// The page is the answer to a form, which can't be asked for again.
    posted: bool,
    /// Files still coming, which would stop if the view were closed.
    files: Rc<Cell<u32>>,
    seen: u64,
    order: u64,
    crashed: Option<Instant>,
    upgrade: Option<Upgrade>,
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
}

/// The bar that finds words in a page. WebKitGTK brings none.
struct Find {
    bar: gtk::Box,
    words: gtk::Entry,
    count: gtk::Label,
}

pub struct App {
    app: gtk::Application,
    window: gtk::ApplicationWindow,
    /// Covers the window, and says how large it is.
    ground: gtk::DrawingArea,
    /// Holds every tab's page, and shows one of them.
    card: gtk::Box,
    ui: UiView,
    find: Find,
    css: gtk::CssProvider,
    network: webkit::NetworkSession,

    folder: PathBuf,
    saver: Saver,
    prefs: Prefs,
    keys: Shortcuts,
    store: Store,
    /// What the desktop says of light and dark.
    desktop_dark: bool,
    portal: Option<gio::DBusProxy>,

    ui_ready: bool,
    ui_crashed: Option<Instant>,
    views: u32,

    tabs: Vec<Tab>,
    active: u32,
    ids: u32,
    order: u64,
    closed: Vec<(String, String)>,
    /// Views of closed tabs, kept until their files are down.
    parked: Vec<(webkit::WebView, Rc<Cell<u32>>)>,

    blocker: Option<webkit::UserContentFilter>,
    /// Pages wait for the ad blocker, so the first one is covered too.
    blocker_done: bool,
    /// Hosts that turned out to have no https, until Drift closes.
    http_only: HashSet<String>,
    /// What sites were allowed or refused, until Drift closes.
    allowed: HashMap<(String, &'static str), bool>,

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
    suggest: Suggest,

    size: (i32, i32),
    /// The last click or Enter in a page.
    press: Option<Instant>,
    /// The page Drift last ran a script in, and when. The engine takes that for a click of the user's.
    lent: Cell<Option<(u32, Instant)>>,
    /// A tab Drift asked a page to open: whose, and whether it opens behind.
    expected: Option<(u32, bool, Instant)>,
    page_full: bool,
    window_full: bool,
    /// The key being held, so a held shortcut fires once.
    held: Option<u32>,
    /// The column's width while its edge is pulled.
    side: Option<f64>,

    dirty: bool,
    waiting: bool,
    saving: bool,
    sent: Instant,
    title: String,
}

fn seconds_since(at: Option<Instant>) -> f64 {
    at.map_or(f64::MAX, |t| t.elapsed().as_secs_f64())
}

fn text(s: Option<glib::GString>) -> String {
    s.map(String::from).unwrap_or_default()
}

impl App {
    pub fn new(app: &gtk::Application, folder: PathBuf, cache: PathBuf, downloads: String) -> Self {
        let saver = Saver::default();
        let prefs = Prefs::load(folder.join("settings.json"), downloads, saver.clone());
        let network = webkit::NetworkSession::new(Some(&folder.join("web").to_string_lossy()), Some(&cache.to_string_lossy()));
        if let Some(cookies) = network.cookie_manager() {
            cookies.set_persistent_storage(&folder.join("cookies.sqlite").to_string_lossy(), webkit::CookiePersistentStorage::Sqlite);
        }
        if let Some(data) = network.website_data_manager() {
            data.set_favicons_enabled(true);
        }

        let content = webkit::UserContentManager::new();
        content.register_script_message_handler("drift", None);
        content.connect_script_message_received(Some("drift"), |_, message| {
            let message = message.to_str().to_string();
            later(move |a| match serde_json::from_str(&message) {
                Ok(cmd) => a.command(cmd),
                Err(e) => a.log("message", e),
            });
        });
        content.add_script(&webkit::UserScript::new(SHIM, webkit::UserContentInjectedFrames::TopFrame, webkit::UserScriptInjectionTime::Start, &[], &[]));
        let ui = UiView::new(&network, &content);

        let ground = gtk::DrawingArea::new();
        let card = gtk::Box::new(gtk::Orientation::Vertical, 0);
        card.add_css_class("card");
        card.set_overflow(gtk::Overflow::Hidden);
        let find = Find { bar: gtk::Box::new(gtk::Orientation::Horizontal, 4), words: gtk::Entry::new(), count: gtk::Label::new(None) };
        let layers = gtk::Overlay::new();
        layers.set_child(Some(&ground));
        layers.add_overlay(&card);
        layers.add_overlay(&ui);
        layers.add_overlay(&find.bar);
        let window = gtk::ApplicationWindow::builder().application(app).title("Drift").icon_name(super::NAME).child(&layers).build();
        window.set_size_request(420, 320);

        Self {
            app: app.clone(),
            window,
            ground,
            card,
            ui,
            find,
            css: gtk::CssProvider::new(),
            network,
            keys: Shortcuts::load(&prefs.shortcuts),
            store: Store::load(folder.clone(), saver.clone()),
            prefs,
            folder,
            saver,
            desktop_dark: false,
            portal: None,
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
            http_only: HashSet::new(),
            allowed: HashMap::new(),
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
            suggest: Suggest::new(),
            size: (0, 0),
            press: None,
            lent: Cell::new(None),
            expected: None,
            page_full: false,
            window_full: false,
            held: None,
            side: None,
            dirty: false,
            waiting: false,
            saving: false,
            sent: Instant::now(),
            title: String::new(),
        }
    }

    /// Brings back the last session and shows the window.
    pub fn start(&mut self) {
        let saved = self.store.session();
        self.folded = saved.folded || self.prefs.on("sidebar.hides");
        let fresh = self.prefs.on("start.fresh");
        let life = self.life();
        for t in saved.tabs {
            if !t.pinned && (fresh || !t.active && life.is_some_and(|l| t.seen + l < store::now())) {
                self.closed.push((t.url, t.title));
                continue;
            }
            let id = self.add_tab(&t.url, if t.pinned { self.pins() } else { self.tabs.len() });
            let tab = self.tab_mut(id);
            (tab.title, tab.pinned, tab.seen) = (t.title, t.pinned, t.seen);
            if t.active && !fresh {
                self.active = id;
            }
        }
        let first = if self.active == 0 { self.add_tab("", self.tabs.len()) } else { std::mem::take(&mut self.active) };
        let ([_, _, w, h], max) = saved.window.unwrap_or(([0, 0, 1200, 800], false));
        self.window.set_default_size(w, h);
        self.window.set_maximized(max);

        if let Some(display) = gdk::Display::default() {
            gtk::style_context_add_provider_for_display(&display, &self.css, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
        }
        self.watch_desktop();
        self.dress();
        self.engine_settings();
        self.set_up_window();
        self.set_up_ui();
        self.set_up_find();
        self.watch_downloads();
        self.load_blocker();
        self.activate(first);
        fn tick() {
            // The tests' fast clock makes half an hour pass in three seconds.
            after(if cfg!(feature = "fast-clock") { 1000 } else { 30_000 }, |a| {
                a.tick();
                tick();
            });
        }
        tick();
        #[cfg(feature = "test-door")]
        super::door::open(self.folder.clone());
    }

    pub fn present(&self) {
        self.window.present();
    }

    fn log(&self, what: &str, e: impl std::fmt::Display) {
        log(Some(&self.folder), &format!("{what}: {e}"));
    }

    // ---------- The window ----------

    fn set_up_window(&self) {
        self.ground.connect_resize(|_, w, h| {
            later(move |a| {
                a.size = (w, h);
                a.layout();
                a.save_soon();
            })
        });
        self.window.connect_close_request(|_| {
            later(|a| a.close_asked());
            glib::Propagation::Stop
        });
        self.window.connect_maximized_notify(|_| later(|a| a.save_soon()));
        self.window.connect_fullscreened_notify(|w| {
            let full = w.is_fullscreen();
            later(move |a| a.window_fullscreened(full));
        });
        self.window.connect_is_active_notify(|_| later(|a| a.held = None));

        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        keys.connect_key_pressed(|_, key, code, state| if now(|a| a.key(key, code, state)).unwrap_or(false) { glib::Propagation::Stop } else { glib::Propagation::Proceed });
        keys.connect_key_released(|_, _, code, _| _ = now(|a| _ = a.held.take_if(|h| *h == code)));
        self.window.add_controller(keys);

        let clicks = gtk::GestureClick::builder().button(0).propagation_phase(gtk::PropagationPhase::Capture).build();
        clicks.connect_pressed(|gesture, _, _, _| {
            _ = now(|a| a.press = Some(Instant::now()));
            // The side buttons.
            let by = match gesture.current_button() {
                8 => "tabs.back",
                9 => "tabs.forward",
                _ => return,
            };
            gesture.set_state(gtk::EventSequenceState::Claimed);
            later(|a| a.run(by));
        });
        self.card.add_controller(clicks);

        let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL | gtk::EventControllerScrollFlags::DISCRETE);
        wheel.set_propagation_phase(gtk::PropagationPhase::Capture);
        wheel.connect_scroll(|wheel, _, dy| {
            if !wheel.current_event_state().contains(gdk::ModifierType::CONTROL_MASK) {
                return glib::Propagation::Proceed;
            }
            if dy != 0.0 {
                later(move |a| a.zoom_by(if dy < 0.0 { 1.1 } else { 1.0 / 1.1 }));
            }
            glib::Propagation::Stop
        });
        self.card.add_controller(wheel);
    }

    fn set_up_ui(&self) {
        let ui = &self.ui;
        ui.set_background_color(&gdk::RGBA::TRANSPARENT);
        if let Some(s) = webkit::prelude::WebViewExt::settings(ui) {
            s.set_enable_developer_extras(cfg!(feature = "test-door"));
            s.set_enable_back_forward_navigation_gestures(false);
        }
        // It draws the one page it was given and can never leave it.
        ui.connect_decide_policy(|_, decision, kind| {
            let to = decision.downcast_ref::<webkit::NavigationPolicyDecision>().and_then(|d| d.navigation_action()).and_then(|a| a.request()).map(|r| text(r.uri()));
            let stays = kind == webkit::PolicyDecisionType::NavigationAction && to.is_none_or(|u| u == "about:blank");
            if stays { decision.use_() } else { decision.ignore() }
            true
        });
        ui.connect_create(|_, _| None);
        ui.connect_permission_request(|_, request| {
            request.deny();
            true
        });
        ui.connect_context_menu(|_, menu, hit| {
            for item in menu.items() {
                if item.stock_action() == webkit::ContextMenuAction::InspectElement {
                    menu.remove(&item);
                }
            }
            !hit.context_is_editable()
        });
        ui.connect_web_process_terminated(|_, _| {
            later(|a| {
                (a.ui_ready, a.question, a.menu) = (false, None, None);
                a.log("interface", "its process ended");
                // One that dies at once again gets some time in between.
                let wait = if seconds_since(a.ui_crashed.replace(Instant::now())) > 5.0 { 0 } else { 5000 };
                after(wait, |a| a.ui.load_html(&page(), None));
            })
        });
        ui.load_html(&page(), None);
    }

    /// Whether the desktop wants things dark, now and whenever that changes.
    fn watch_desktop(&mut self) {
        if let Some(gtk) = gtk::Settings::default() {
            self.desktop_dark = gtk.is_gtk_application_prefer_dark_theme() || text(gtk.gtk_theme_name()).to_lowercase().ends_with("dark");
        }
        fn scheme(v: &glib::Variant) -> Option<u32> {
            v.as_variant().map_or_else(|| v.get(), |inner| scheme(&inner))
        }
        fn heard(v: glib::Variant) {
            if let Some(n) = scheme(&v) {
                later(move |a| {
                    a.desktop_dark = n == 1;
                    a.dress();
                    a.dirty = true;
                });
            }
        }
        const SPACE: &str = "org.freedesktop.appearance";
        let flags = gio::DBusProxyFlags::DO_NOT_LOAD_PROPERTIES;
        gio::DBusProxy::for_bus(gio::BusType::Session, flags, None, "org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop", "org.freedesktop.portal.Settings", gio::Cancellable::NONE, |proxy| {
            let Ok(proxy) = proxy else { return };
            proxy.call("Read", Some(&(SPACE, "color-scheme").to_variant()), gio::DBusCallFlags::NONE, 2000, gio::Cancellable::NONE, |said| {
                _ = said.map(|v| heard(v.child_value(0)));
            });
            proxy.connect_local("g-signal", false, |args| {
                let (name, what) = (args[2].get::<String>().ok()?, args[3].get::<glib::Variant>().ok()?);
                if name == "SettingChanged" && what.n_children() == 3 && what.child_value(0).str() == Some(SPACE) && what.child_value(1).str() == Some("color-scheme") {
                    heard(what.child_value(2));
                }
                None
            });
            later(|a| a.portal = Some(proxy));
        });
    }

    /// Settings the engine keeps for every page at once.
    fn engine_settings(&self) {
        let strict = !self.prefs.on("sites.keep");
        // Its tracking prevention is always on; strict refuses every cookie of a site inside another.
        self.network.set_itp_enabled(true);
        if let Some(cookies) = self.network.cookie_manager() {
            cookies.set_accept_policy(if strict { webkit::CookieAcceptPolicy::NoThirdParty } else { webkit::CookieAcceptPolicy::Always });
        }
    }

    // ---------- Ad blocking ----------

    fn load_blocker(&self) {
        blocker::load(&self.folder.join("filters"), |made| {
            later(move |a| {
                match made {
                    Ok(filter) => a.blocker = Some(filter),
                    Err(e) => {
                        a.log("ad blocking", e);
                        a.toast("Ad blocking couldn't start");
                    }
                }
                a.blocker_ready();
            })
        });
        after(8000, |a| {
            if !a.blocker_done {
                a.log("ad blocking", "took too long to start");
                a.blocker_ready();
            }
        });
    }

    fn blocker_ready(&mut self) {
        self.blocker_done = true;
        self.dirty = true;
        for id in self.all() {
            self.page_filter(id);
            self.set_off(id);
        }
    }

    fn page_filter(&self, id: u32) {
        let Some(content) = self.tab(id).and_then(|t| t.view.as_ref()?.user_content_manager()) else { return };
        content.remove_all_filters();
        if let Some(filter) = self.blocker.as_ref().filter(|_| self.prefs.on("shield")) {
            content.add_filter(filter);
        }
    }

    fn shield_changed(&mut self) {
        self.toast(if self.prefs.on("shield") { "Ad blocking is on" } else { "Ad blocking is off" });
        for id in self.all() {
            self.page_filter(id);
        }
        self.reload();
    }

    // ---------- Tabs ----------

    fn all(&self) -> Vec<u32> {
        self.tabs.iter().map(|t| t.id).collect()
    }

    fn tab(&self, id: u32) -> Option<&Tab> {
        self.tabs.iter().find(|t| t.id == id)
    }

    // There is always at least one tab from `start` on.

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
    fn seen_in(&mut self, id: u32, number: u32) -> Option<&mut Tab> {
        self.tabs.iter_mut().find(|t| t.id == id && t.number == number)
    }

    fn pins(&self) -> usize {
        self.tabs.iter().filter(|t| t.pinned).count()
    }

    fn add_tab(&mut self, url: &str, at: usize) -> u32 {
        self.ids += 1;
        let icon = self.store.icon(&address::host(url));
        self.tabs.insert(at, Tab { id: self.ids, url: url.into(), icon, seen: store::now(), ..Default::default() });
        self.dirty = true;
        self.ids
    }

    /// Where a new tab goes: a link's beside its page, another where the settings say.
    fn place(&self, link_from: Option<u32>) -> usize {
        let after = |id| (self.at(id) + 1).max(self.pins());
        match self.prefs.text("tabs.newPlace").as_str() {
            "top" => self.pins(),
            "end" => self.tabs.len(),
            _ => match link_from {
                Some(id) => after(id),
                None if self.prefs.on("tabs.newAfterCurrent") && self.active != 0 => after(self.active),
                None => self.tabs.len(),
            },
        }
    }

    fn new_tab(&mut self) {
        let blank = self.tabs.iter().find(|t| t.blank()).map(|t| t.id).filter(|_| !self.prefs.on("tabs.newEveryTime"));
        let id = blank.unwrap_or_else(|| {
            let at = self.place(None);
            self.add_tab("", at)
        });
        self.activate(id);
    }

    /// Ctrl+T and the New tab row.
    fn new_tab_key(&mut self) {
        if self.prefs.on("newtab.floating") && !self.active().blank() { self.open_field(Mode::Address, true) } else { self.new_tab() }
    }

    /// An address given on the command line, as another app does with a link.
    pub fn open_from_outside(&mut self, text: &str) {
        let Some(url) = Some(text.to_string()).filter(|t| address::is_web(t)).or_else(|| address::to_url(text)) else { return };
        let blank = self.tabs.iter().find(|t| t.blank()).map(|t| t.id);
        let id = blank.unwrap_or_else(|| {
            let at = self.place(None);
            self.add_tab("", at)
        });
        self.open(id, &url);
        self.activate(id);
    }

    fn activate(&mut self, id: u32) {
        if self.tab(id).is_none() {
            return;
        }
        let last = std::mem::replace(&mut self.active, id);
        let time = store::now();
        if last != id {
            self.close_find();
            if self.page_full {
                self.eval(last, "document.exitFullscreen()", |_, _| {});
                self.page_full = false;
                self.update_full();
            }
            if self.tab(last).is_some() {
                self.tab_mut(last).seen = time;
            }
        }
        self.order += 1;
        let order = self.order;
        let t = self.tab_mut(id);
        (t.seen, t.order) = (time, order);
        let (blank, unloaded, url) = (t.blank(), t.view.is_none(), t.url.clone());
        self.settings = false;
        self.field = None;
        self.field_new = false;
        self.send(json!({"type": "field", "open": false, "mode": "address", "text": "", "select": false}));
        if unloaded && !blank {
            self.open(id, &url);
        }
        self.show();
        self.focus_now();
        self.save_soon();
    }

    fn close(&mut self, id: u32) {
        let Some(t) = self.tab(id) else { return };
        let (at, pinned, blank) = (self.at(id), t.pinned, t.blank());
        let page = (t.url.clone(), t.title.clone());
        let back = Some(()).filter(|_| self.prefs.on("tabs.closeGoesBack")).and_then(|_| self.tabs.iter().filter(|t| t.id != id && t.order > 0).max_by_key(|t| t.order)).map(|t| t.id);
        if pinned {
            // A pin stays in the column. Closing it only puts its page away.
            if id == self.active {
                match back.or_else(|| self.tabs.iter().find(|t| !t.pinned).map(|t| t.id)) {
                    Some(other) => self.activate(other),
                    None => self.new_tab(),
                }
            }
            let mut t = self.tabs.remove(at);
            self.park(&mut t);
            self.tabs.insert(at, t);
            self.dirty = true;
            return;
        }
        if blank && self.tabs.len() - self.pins() == 1 {
            // The last, empty tab.
            if !self.prefs.on("tabs.keepWindow") {
                self.close_asked();
            }
            return;
        }
        if address::is_web(&page.0) {
            self.closed.push(page);
        }
        let mut gone = self.tabs.remove(at);
        self.park(&mut gone);
        self.dirty = true;
        if id == self.active {
            if std::mem::take(&mut self.page_full) {
                self.update_full();
            }
            match back.or_else(|| self.tabs.get(at.min(self.tabs.len().saturating_sub(1))).filter(|t| !t.pinned).map(|t| t.id)) {
                Some(next) => self.activate(next),
                None => self.new_tab(),
            }
        }
        self.save_soon();
    }

    /// Puts a page away, but lets its files finish.
    fn park(&mut self, t: &mut Tab) {
        let files = std::mem::take(&mut t.files);
        if let Some(view) = self.unload(t).filter(|_| files.get() > 0) {
            self.parked.push((view, files));
        }
    }

    /// Puts a tab's page away and keeps the tab. Returns the view.
    fn unload(&self, t: &mut Tab) -> Option<webkit::WebView> {
        let view = t.view.take();
        if let Some(v) = &view {
            self.card.remove(v);
        }
        // Nothing is shown now, so the tab is where it was going.
        let to = t.going().to_string();
        if to != t.url {
            (t.url, t.icon) = (to, None);
            t.title.clear();
        }
        (t.pending, t.target, t.upgrade, t.kept) = (None, None, None, None);
        (t.number, t.painted, t.loading, t.asleep, t.starting, t.failed, t.excuse, t.posted) = (0, false, false, false, false, false, false, false);
        view
    }

    /// Closes the window, after a question if there is a reason to ask one.
    fn close_asked(&mut self) {
        let busy = self.parked.iter().map(|p| &p.1).chain(self.tabs.iter().map(|t| &t.files)).any(|f| f.get() > 0);
        // An interface that is down can't ask.
        if !self.ui_ready || !busy && !self.prefs.on("quit.confirm") {
            return close_window();
        }
        self.present();
        self.ask(Question::Quit, "Quit Drift?", if busy { "A file is still downloading, and would stop." } else { "Your tabs come back next time." }, "Quit");
    }

    fn ask(&mut self, about: Question, title: &str, detail: &str, yes: &str) {
        self.tokens += 1;
        if let Some((_, old)) = self.question.replace((self.tokens, about)) {
            refuse(old);
        }
        self.send(json!({"type": "ask", "token": self.tokens, "title": title, "detail": detail, "yes": yes}));
        self.focus_ui();
    }

    fn answered(&mut self, token: u32, yes: bool) {
        let Some((_, about)) = self.question.take_if(|q| q.0 == token) else { return };
        match about {
            Question::Quit if yes => return close_window(),
            Question::Clear(what) if yes => self.clear(what),
            Question::Allow(request, host, what) => {
                if yes { request.allow() } else { request.deny() }
                self.allowed.insert((host, what), yes);
            }
            Question::Leave(url) if yes => gtk::UriLauncher::new(&url).launch(Some(&self.window), gio::Cancellable::NONE, |done| {
                if done.is_err() {
                    later(|a| a.toast("No app here opens that link"));
                }
            }),
            _ => {}
        }
        self.focus_now();
    }

    fn reopen(&mut self) {
        let Some((url, title)) = self.closed.pop() else { return self.toast("No closed tab to bring back") };
        let at = self.tabs.len();
        let id = self.add_tab(&url, at);
        self.tab_mut(id).title = title;
        self.activate(id);
    }

    fn step(&mut self, by: usize) {
        let next = self.tabs[(self.at(self.active) + by) % self.tabs.len()].id;
        self.activate(next);
    }

    fn pin(&mut self, id: u32) {
        if self.tab(id).is_none_or(|t| t.blank()) {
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
        let (pinned, pins) = (t.pinned, self.pins());
        let (low, high) = if pinned { (0, pins - 1) } else { (pins, self.tabs.len() - 1) };
        let t = self.tabs.remove(self.at(id));
        self.tabs.insert(to.clamp(low, high), t);
        self.dirty = true;
        self.save_soon();
    }

    fn duplicate(&mut self, id: u32) {
        let Some(t) = self.tab(id).filter(|t| !t.blank()) else { return };
        let (url, title, at) = (t.url.clone(), t.title.clone(), (self.at(id) + 1).max(self.pins()));
        let copy = self.add_tab(&url, at);
        self.tab_mut(copy).title = title;
        self.activate(copy);
    }

    fn close_others(&mut self, id: u32) {
        for other in self.tabs.iter().filter(|t| t.id != id && !t.pinned).map(|t| t.id).collect::<Vec<_>>() {
            self.close(other);
        }
        self.activate(id);
    }

    fn copy_address(&mut self, id: u32) {
        let Some(t) = self.tab(id).filter(|t| !t.blank()) else { return };
        self.window.clipboard().set_text(&t.url);
        self.toast("Address copied");
    }

    fn tab_menu(&mut self, id: u32, x: f64, y: f64) {
        let Some(t) = self.tab(id) else { return };
        let mut items = vec![];
        if !t.blank() {
            items.extend([json!({"id": "pin", "label": if t.pinned { "Unpin" } else { "Pin" }}), json!({"id": "duplicate", "label": "Duplicate"}), json!({"id": "copy", "label": "Copy address"}), json!({"sep": true})]);
        }
        if self.tabs.iter().any(|o| o.id != id && !o.pinned) {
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
        match pick.as_deref() {
            Some("pin") => self.pin(id),
            Some("duplicate") => self.duplicate(id),
            Some("copy") => self.copy_address(id),
            Some("others") => self.close_others(id),
            Some("close") => self.close(id),
            _ => {}
        }
        self.focus_now();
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
        let kept = t.kept.take().filter(|_| t.asleep && t.url == url);
        (t.loading, t.target, t.pending, t.upgrade, t.asleep) = (true, Some(url.into()), Some(url.into()), None, false);
        self.dirty = true;
        if self.active == id {
            self.settings = false;
        }
        self.save_soon();
        if self.tab(id).is_some_and(|t| t.view.is_none()) {
            self.make_view(id, None);
        }
        if let Some((view, kept)) = self.tab(id).and_then(|t| t.view.clone()).zip(kept) {
            view.restore_session_state(&kept);
            if let Some(item) = view.back_forward_list().and_then(|l| l.current_item()) {
                self.tab_mut(id).target = None;
                return view.go_to_back_forward_list_item(&item);
            }
        }
        self.set_off(id);
    }

    /// Gives a tab a page. `opener`: the page whose window it is, which sign-in windows stay linked to.
    fn make_view(&mut self, id: u32, opener: Option<&webkit::WebView>) -> webkit::WebView {
        self.views += 1;
        let number = self.views;
        let content = webkit::UserContentManager::new();
        let s = webkit::Settings::new();
        s.set_enable_developer_extras(true);
        s.set_enable_back_forward_navigation_gestures(true);
        s.set_enable_webrtc(true);
        s.set_enable_media_stream(true);
        // So that Drift hears of them all, and can say when it refused one.
        s.set_javascript_can_open_windows_automatically(true);
        let builder = webkit::WebView::builder().user_content_manager(&content).settings(&s).hexpand(true).vexpand(true).visible(false);
        let view = match opener {
            Some(opener) => builder.related_view(opener).build(),
            None => builder.network_session(&self.network).build(),
        };
        self.set_up_page(&view, &content, id, number);
        self.card.append(&view);
        let t = self.tab_mut(id);
        (t.view, t.number) = (Some(view.clone()), number);
        self.page_scripts(id);
        self.page_filter(id);
        self.zoom_page(id);
        view
    }

    /// Goes where the tab was told to, once the ad blocker is there. Addresses Drift itself goes to lose their click ids
    /// and are tried over https first.
    fn set_off(&mut self, id: u32) {
        if !self.blocker_done {
            return;
        }
        let (clean, secure, signal) = (self.prefs.on("privacy.clickIDs"), self.prefs.on("privacy.httpsFirst"), self.prefs.on("privacy.gpc"));
        let Some(t) = self.tabs.iter_mut().find(|t| t.id == id && t.view.is_some()) else { return };
        let Some(mut url) = t.target.take() else { return };
        if let Some(c) = clean.then(|| address::without_click_ids(&url)).flatten() {
            url = c;
        }
        let host = address::host(&url);
        t.upgrade = None;
        if secure && address::split(&url).is_some_and(|s| s.0 == "http") && !address::is_local(&host) && !self.http_only.contains(&host) {
            t.upgrade = Some(Upgrade { url: url.clone(), since: Instant::now() });
            url = format!("https{}", &url[4..]);
            after(5100, move |a| {
                if a.tab(id).is_some_and(|t| t.upgrade.as_ref().is_some_and(|u| u.since.elapsed().as_secs() >= 5)) {
                    a.without_https(id);
                }
            });
        }
        (t.pending, t.sent) = (Some(url.clone()), true);
        let request = webkit::URIRequest::new(&url);
        if let Some(headers) = request.http_headers().filter(|_| signal) {
            headers.append("Sec-GPC", "1");
        }
        _ = t.view.as_ref().map(|v| v.load_request(&request));
    }

    fn set_up_page(&self, view: &webkit::WebView, content: &webkit::UserContentManager, id: u32, number: u32) {
        content.register_script_message_handler("driftKey", Some("drift"));
        content.connect_script_message_received(Some("driftKey"), move |_, key| {
            let key = key.to_str().to_string();
            later(move |a| {
                if a.active == id {
                    a.single_key(&key);
                }
            });
        });
        view.connect_decide_policy(move |_, decision, kind| now(|a| a.decide(id, decision, kind)).unwrap_or(false));
        view.connect_load_changed(move |view, event| {
            let url = text(view.uri());
            later(move |a| match event {
                webkit::LoadEvent::Started | webkit::LoadEvent::Redirected => a.starting(id, number, url),
                webkit::LoadEvent::Committed => a.content(id, number, url),
                webkit::LoadEvent::Finished => a.completed(id, number),
                _ => {}
            });
        });
        view.connect_load_failed(move |_, _, url, error| {
            let (url, why) = (url.to_string(), error.message().to_string());
            let stopped = error.matches(webkit::NetworkError::Cancelled) || error.matches(webkit::PolicyError::FrameLoadInterruptedByPolicyChange);
            later(move |a| a.load_failed(id, number, url, if stopped { None } else { Some(why) }));
            true
        });
        view.connect_load_failed_with_tls_errors(move |_, url, _, _| {
            // Not let through. Only an address Drift itself made https goes back to what was asked for.
            let url = url.to_string();
            later(move |a| a.load_failed(id, number, url, Some("The site couldn't prove that it is the one it says it is, so someone may be listening in. Drift doesn't open it.".into())));
            true
        });
        view.connect_uri_notify(move |_| later(move |a| a.moved(id, number)));
        view.connect_title_notify(move |_| later(move |a| a.titled(id, number)));
        view.connect_favicon_notify(move |_| later(move |a| a.load_icon(id, number)));
        view.connect_enter_fullscreen(move |_| {
            // The engine makes the window fill the screen; Drift clears everything else away.
            later(move |a| a.page_fullscreened(id, true));
            false
        });
        view.connect_leave_fullscreen(move |_| {
            later(move |a| a.page_fullscreened(id, false));
            false
        });
        if let Some(list) = view.back_forward_list() {
            list.connect_local("changed", false, |_| {
                later(|a| a.dirty = true);
                None
            });
        }
        view.connect_close(move |_| {
            later(move |a| {
                if a.seen_in(id, number).is_some() {
                    a.close(id);
                }
            })
        });
        view.connect_create(move |view, action| now(|a| a.popup(id, view, action)).flatten().map(|v| v.upcast()));
        view.connect_web_process_terminated(move |_, _| later(move |a| a.crashed(id, number)));
        view.connect_permission_request(move |_, request| {
            let request = request.clone();
            later(move |a| a.permission(id, request));
            true
        });
        view.connect_context_menu(move |_, menu, hit| {
            let link = hit.link_uri().map(String::from).filter(|u| address::is_web(u));
            use webkit::ContextMenuAction as Do;
            for (at, item) in menu.items().iter().enumerate() {
                match item.stock_action() {
                    Do::OpenLinkInNewWindow => {
                        menu.remove(item);
                        if let Some(url) = link.clone() {
                            let action = gio::SimpleAction::new("open-link", None);
                            action.connect_activate(move |_, _| {
                                let url = url.clone();
                                later(move |a| a.open_beside(id, url, true));
                            });
                            menu.insert(&webkit::ContextMenuItem::from_gaction(&action, "Open Link in New Tab", None), at as i32);
                        }
                    }
                    Do::OpenImageInNewWindow | Do::OpenFrameInNewWindow | Do::OpenVideoInNewWindow | Do::OpenAudioInNewWindow => menu.remove(item),
                    _ => {}
                }
            }
            false
        });
        if let Some(find) = view.find_controller() {
            find.connect_found_text(move |_, n| later(move |a| if a.active == id { a.find.count.set_text(&if n > 999 { "Many".into() } else { n.to_string() }) }));
            find.connect_failed_to_find_text(move |_| later(move |a| if a.active == id { a.find.count.set_text("None") }));
        }
    }

    /// Whether something a page asks for happens as asked (false), or was dealt with here (true).
    /// The engine doesn't say which frame it is about, so nothing here may assume it is the whole page.
    fn decide(&mut self, id: u32, decision: &webkit::PolicyDecision, kind: webkit::PolicyDecisionType) -> bool {
        if let Some(d) = decision.downcast_ref::<webkit::ResponsePolicyDecision>() {
            let Some(response) = d.response() else { return false };
            let sent = response.http_headers().and_then(|h| h.one("Content-Disposition")).is_some_and(|d| d.trim_start().to_lowercase().starts_with("attachment"));
            if sent || d.is_main_frame_main_resource() && !d.is_mime_type_supported() {
                decision.download();
                return true;
            }
            return false;
        }
        let Some(action) = decision.downcast_ref::<webkit::NavigationPolicyDecision>().and_then(|d| d.navigation_action()) else { return false };
        let Some(request) = action.request() else { return false };
        let url = text(request.uri());
        let scheme = address::split(&url).map(|s| s.0).unwrap_or_default();
        let clicked = action.is_user_gesture() && self.press.is_some_and(|p| p.elapsed().as_secs() < 3);
        match scheme.as_str() {
            "http" | "https" => {}
            "about" | "data" | "blob" => return false,
            // Never handed to other apps: they reach files, scripts or the engine itself.
            "" | "file" | "javascript" | "webkit" | "resource" | "ftp" | "ws" | "wss" | "view-source" | "inspector" => {
                decision.ignore();
                return true;
            }
            _ => {
                decision.ignore();
                if clicked && id == self.active {
                    later(move |a| {
                        let about = format!("This page wants to open a {scheme}: link in another app.");
                        a.ask(Question::Leave(url), "Open another app?", &about, "Open");
                    });
                }
                return true;
            }
        }
        if text(request.http_method()) == "POST" && kind == webkit::PolicyDecisionType::NavigationAction {
            self.tab_mut(id).posted = true;
        }
        let held = gdk::ModifierType::from_bits_truncate(action.modifiers());
        let (ctrl, shift) = (held.contains(gdk::ModifierType::CONTROL_MASK), held.contains(gdk::ModifierType::SHIFT_MASK));
        if clicked && action.navigation_type() == webkit::NavigationType::LinkClicked && (action.mouse_button() == 2 || ctrl) {
            decision.ignore();
            later(move |a| a.open_beside(id, url, !(ctrl && shift)));
            return true;
        }
        false
    }

    /// Opens a page's link in a tab beside it. The page is made to ask for it, so that the site sees where it came from.
    fn open_beside(&mut self, opener: u32, url: String, behind: bool) {
        let url = Some(url).filter(|u| address::is_web(u));
        let Some(mut url) = url.filter(|_| self.tab(opener).is_some()) else { return };
        if let Some(c) = self.prefs.on("privacy.clickIDs").then(|| address::without_click_ids(&url)).flatten() {
            url = c;
        }
        if behind && self.prefs.on("tabs.lazy") {
            let at = self.place(Some(opener));
            self.add_tab(&url, at);
            return self.save_soon();
        }
        self.expected = Some((opener, behind, Instant::now()));
        self.eval(opener, &format!("(window.open({},'_blank','noopener'),'')", json!(url)), |_, _| {});
    }

    fn popup(&mut self, opener: u32, view: &webkit::WebView, action: &webkit::NavigationAction) -> Option<webkit::WebView> {
        let ours = self.expected.take_if(|e| e.0 == opener && e.2.elapsed().as_secs() < 3).map(|e| e.1);
        let lent = self.lent.get().is_some_and(|(id, at)| id == opener && at.elapsed().as_secs() < 6 && self.press.is_none_or(|p| p < at));
        // Nobody clicks in a page that isn't on screen.
        if ours.is_none() && (opener != self.active || lent || !action.is_user_gesture() || self.press.is_none_or(|p| p.elapsed().as_secs() > 6)) {
            if opener == self.active {
                self.toast("Popup blocked");
            }
            return None;
        }
        let url = text(action.request().and_then(|r| r.uri()));
        let at = self.place(Some(opener));
        // Until the page is there, the one that asked for it can fill the window, so it bears no other name.
        let id = self.add_tab("about:blank", at);
        let t = self.tab_mut(id);
        (t.loading, t.pending) = (true, address::is_web(&url).then_some(url));
        let made = self.make_view(id, Some(view));
        self.save_soon();
        if ours != Some(true) {
            self.activate(id);
        }
        Some(made)
    }

    fn starting(&mut self, id: u32, number: u32, url: String) {
        let Some(t) = self.seen_in(id, number) else { return };
        t.failed = t.excuse;
        (t.loading, t.starting) = (true, true);
        if address::is_web(&url) {
            t.pending = Some(url);
        }
        self.dirty = true;
    }

    /// The new page is there: from here on the tab bears its address and its name, and no other.
    fn content(&mut self, id: u32, number: u32, url: String) {
        let Some(t) = self.seen_in(id, number) else { return };
        // An address the engine won't go to, like one with a mail server's port, turns into an empty page.
        if std::mem::take(&mut t.sent) && url == "about:blank" {
            let asked = t.pending.clone().unwrap_or_default();
            return self.load_failed(id, number, asked, Some("The engine refuses to open addresses like this one.".into()));
        }
        (t.painted, t.starting, t.pending, t.upgrade) = (true, false, None, None);
        t.failed = std::mem::take(&mut t.excuse);
        t.title.clear();
        if !url.is_empty() {
            self.arrived(id, url);
        }
        self.titled(id, number);
        self.zoom_page(id);
        if id == self.active {
            self.close_find();
            self.show();
            self.focus_now();
        }
        self.dirty = true;
    }

    fn completed(&mut self, id: u32, number: u32) {
        let Some(t) = self.seen_in(id, number) else { return };
        // The end of one that was replaced.
        if t.view.as_ref().is_some_and(|v| v.is_loading()) || t.target.is_some() {
            return;
        }
        let (failed, painted) = (t.failed, t.painted);
        (t.loading, t.starting, t.pending) = (false, false, None);
        self.dirty = true;
        if painted {
            self.moved(id, number);
            self.titled(id, number);
        }
        let Some(t) = self.tab(id).filter(|_| painted && !failed) else { return };
        let (url, title) = (t.url.clone(), t.title.clone());
        self.store.remember(&url, &title, true);
        self.save_soon();
    }

    /// A page didn't come. `why` is None when it was stopped, or turned out to be a file.
    fn load_failed(&mut self, id: u32, number: u32, url: String, why: Option<String>) {
        let Some(t) = self.seen_in(id, number) else { return };
        // News of one already replaced by another.
        if t.target.is_some() {
            return;
        }
        let Some(why) = why else {
            if t.view.as_ref().is_some_and(|v| !v.is_loading()) {
                self.stayed(id);
            }
            return;
        };
        if t.upgrade.is_some() {
            return self.without_https(id);
        }
        t.excuse = true;
        if let Some(v) = &t.view {
            v.load_alternate_html(&excuse(&url, &why), &url, None);
        }
    }

    /// The tab went nowhere after all, as when a link turns out to be a file: it shows the page it still has.
    fn stayed(&mut self, id: u32) {
        let Some(t) = self.tabs.iter_mut().find(|t| t.id == id) else { return };
        (t.loading, t.starting, t.pending, t.target, t.upgrade) = (false, false, None, None, None);
        self.dirty = true;
    }

    /// The site has no https after all: the page loads as asked.
    fn without_https(&mut self, id: u32) {
        let Some(t) = self.tabs.iter_mut().find(|t| t.id == id) else { return };
        let Some(u) = t.upgrade.take() else { return };
        (t.target, t.failed) = (Some(u.url.clone()), false);
        self.http_only.insert(address::host(&u.url));
        self.set_off(id);
    }

    /// The page changed its own address without loading another.
    fn moved(&mut self, id: u32, number: u32) {
        let Some(t) = self.seen_in(id, number).filter(|t| t.painted && !t.starting && t.target.is_none()) else { return };
        let Some(view) = t.view.clone().filter(|v| !v.is_loading()) else { return };
        let url = text(view.uri());
        if !url.is_empty() && url != t.url {
            self.arrived(id, url);
        }
    }

    fn titled(&mut self, id: u32, number: u32) {
        let Some(t) = self.seen_in(id, number).filter(|t| t.painted) else { return };
        let title = t.view.as_ref().map(|v| text(v.title())).unwrap_or_default();
        // A page without a title is not named after its address.
        t.title = if bare(&t.url) == bare(&title) { String::new() } else { title };
        let (url, title, failed) = (t.url.clone(), t.title.clone(), t.failed);
        if !failed {
            self.store.remember(&url, &title, false);
        }
        self.dirty = true;
        self.save_soon();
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

    fn crashed(&mut self, id: u32, number: u32) {
        let Some(t) = self.seen_in(id, number) else { return };
        let again = seconds_since(t.crashed) < 15.0;
        t.crashed = Some(Instant::now());
        (t.loading, t.starting, t.pending) = (false, false, None);
        self.dirty = true;
        if again {
            self.toast("This page keeps crashing. Press F5 to try again.");
        } else if let Some(v) = &self.tab_mut(id).view {
            v.reload();
        }
    }

    fn load_icon(&mut self, id: u32, number: u32) {
        let Some(t) = self.seen_in(id, number).filter(|t| t.painted && !t.starting) else { return };
        let host = t.host();
        let Some(icon) = t.view.as_ref().and_then(|v| v.favicon()).filter(|_| !host.is_empty()) else { return };
        let png = icon.save_to_png_bytes().to_vec();
        if let Some(url) = store::data_url(&png) {
            t.icon = Some(url);
            self.store.keep_icon(&host, png);
            self.dirty = true;
        }
    }

    // ---------- What pages may use ----------

    fn permission(&mut self, id: u32, request: webkit::PermissionRequest) {
        let what = if let Some(r) = request.downcast_ref::<webkit::UserMediaPermissionRequest>() {
            if r.is_for_video_device() { if r.is_for_audio_device() { "your camera and microphone" } else { "your camera" } } else { "your microphone" }
        } else if request.is::<webkit::GeolocationPermissionRequest>() {
            "your location"
        } else if request.is::<webkit::NotificationPermissionRequest>() {
            "notifications"
        } else if request.is::<webkit::ClipboardPermissionRequest>() {
            "what you have copied"
        } else if request.is::<webkit::MediaKeySystemPermissionRequest>() {
            "protected video"
        } else if request.is::<webkit::PointerLockPermissionRequest>() {
            return request.allow();
        } else {
            return request.deny();
        };
        let Some(host) = self.tab(id).map(|t| t.host()).filter(|h| !h.is_empty()) else { return request.deny() };
        match self.allowed.get(&(host.clone(), what)) {
            Some(true) => request.allow(),
            Some(false) => request.deny(),
            // A page that isn't in front, or that asks over another question, is refused for now.
            None if id != self.active || self.question.is_some() || !self.ui_ready => request.deny(),
            None => self.ask(Question::Allow(request, host.clone(), what), &format!("Let {host} use {what}?"), "Drift asks once, and forgets the answer when it closes.", "Allow"),
        }
    }

    // ---------- Files ----------

    fn download(&mut self, file: &webkit::Download) {
        let from = file.web_view().and_then(|v| self.tabs.iter().find(|t| t.view.as_ref() == Some(&v)).map(|t| t.id));
        let files = from.map(|id| self.tab_mut(id).files.clone()).unwrap_or_default();
        files.set(files.get() + 1);
        if let Some(id) = from {
            // A tab that was only opened for the file has nothing to show.
            later(move |a| if a.tab(id).is_some_and(|t| !t.painted && !t.pinned) { a.close(id) } else { a.stayed(id) });
        }
        file.connect_decide_destination(|file, name| {
            let (file, name) = (file.clone(), safe_name(name));
            later(move |a| a.put_file(file, &name));
            true
        });
        let failed = Rc::new(Cell::new(false));
        let bad = failed.clone();
        file.connect_failed(move |_, error| {
            bad.set(true);
            if !error.matches(webkit::DownloadError::CancelledByUser) {
                later(|a| a.toast("That file couldn't be saved"));
            }
        });
        file.connect_finished(move |file| {
            files.set(files.get().saturating_sub(1));
            let to = text(file.destination());
            let saved = !failed.get();
            later(move |a| {
                a.parked.retain(|p| p.1.get() > 0);
                if saved {
                    a.toast(&format!("Saved {}", Path::new(&to).file_name().unwrap_or_default().to_string_lossy()));
                }
            });
        });
    }

    fn put_file(&self, file: webkit::Download, name: &str) {
        let folder = PathBuf::from(self.prefs.text("downloads"));
        _ = std::fs::create_dir_all(&folder);
        if !self.prefs.on("downloads.ask") {
            return file.set_destination(&free_path(&folder, name).to_string_lossy());
        }
        let dialog = gtk::FileDialog::builder().title("Save file").initial_name(name).initial_folder(&gio::File::for_path(&folder)).build();
        dialog.save(Some(&self.window), gio::Cancellable::NONE, move |to| match to.ok().and_then(|f| f.path()) {
            Some(path) => {
                // The dialog has asked about a file already there.
                file.set_allow_overwrite(true);
                file.set_destination(&path.to_string_lossy());
            }
            None => file.cancel(),
        });
    }

    // ---------- Scripts ----------

    /// Runs a script in a page and hands on its text result. It runs in a world of its own, so the page can't change what
    /// it does. The engine takes it for a click, though, so popups from that page are refused for the next seconds.
    fn eval(&self, id: u32, script: &str, then: impl FnOnce(&mut App, Option<String>) + 'static) {
        let Some(view) = self.tab(id).and_then(|t| t.view.as_ref()) else { return later(|a| then(a, None)) };
        self.lent.set(Some((id, Instant::now())));
        view.call_async_javascript_function(&format!("return await ({script})"), None, Some("drift-tools"), None, gio::Cancellable::NONE, move |said| {
            let said = said.ok().filter(|v| v.is_string()).map(|v| v.to_str().to_string());
            later(move |a| then(a, said));
        });
    }

    /// What runs in every page before the page itself: the privacy signal, clean links, chosen keys, and hidden things.
    fn page_scripts(&self, id: u32) {
        let Some(content) = self.tab(id).and_then(|t| t.view.as_ref()?.user_content_manager()) else { return };
        use webkit::{UserContentInjectedFrames::AllFrames, UserScriptInjectionTime::Start};
        content.remove_all_scripts();
        content.remove_all_style_sheets();
        if self.prefs.on("privacy.gpc") {
            content.add_script(&webkit::UserScript::new(scripts::PRIVACY_SIGNAL, AllFrames, Start, &[], &[]));
        }
        let mut own = String::new();
        if self.prefs.on("privacy.clickIDs") {
            own += &scripts::clean_links();
        }
        let mut keys = vec![];
        if self.prefs.on("keys.singleNavigation") {
            keys.extend(["J", "K", "D", "/", "Space"]);
        }
        if self.prefs.on("keys.backspaceBack") {
            keys.extend(["Backspace", "Shift+Backspace"]);
        }
        if !keys.is_empty() {
            own += "globalThis.driftKey=k=>webkit.messageHandlers.driftKey.postMessage(k);";
            own += &scripts::single_keys(&json!(keys));
        }
        if !own.is_empty() {
            content.add_script(&webkit::UserScript::for_world(&own, AllFrames, Start, "drift", &[], &[]));
        }
        for (host, hidden) in &self.store.hidden {
            let css: String = hidden.iter().filter(|q| !q.contains(['{', '}'])).map(|q| format!("{q}{{display:none!important}}\n")).collect();
            let (plain, secure) = (format!("http://{host}/*"), format!("https://{host}/*"));
            content.add_style_sheet(&webkit::UserStyleSheet::new(&css, AllFrames, webkit::UserStyleLevel::User, &[&plain, &secure], &[]));
        }
    }

    fn all_scripts(&self) {
        self.tabs.iter().for_each(|t| self.page_scripts(t.id));
    }

    fn single_key(&mut self, key: &str) {
        let back = key.ends_with("Backspace");
        if !self.prefs.on(if back { "keys.backspaceBack" } else { "keys.singleNavigation" }) {
            return;
        }
        match key {
            "J" => self.step(1),
            "K" => self.step(self.tabs.len() - 1),
            "D" => self.close(self.active),
            "/" | "Space" => self.new_tab_key(),
            "Backspace" => self.run("tabs.back"),
            "Shift+Backspace" => self.run("tabs.forward"),
            _ => {}
        }
    }

    // ---------- Zoom ----------

    fn zoom_of(&self, host: &str) -> f64 {
        self.store.zoom.get(host).copied().unwrap_or_else(|| self.prefs.num("pageZoom"))
    }

    fn zoom_page(&self, id: u32) {
        let Some(t) = self.tab(id) else { return };
        let wants = self.zoom_of(&t.host());
        if let Some(v) = t.view.as_ref().filter(|v| (v.zoom_level() - wants).abs() > 0.005) {
            v.set_zoom_level(wants);
        }
    }

    fn zoom_by(&mut self, factor: f64) {
        let host = self.active().host();
        if host.is_empty() {
            return;
        }
        let first = self.prefs.num("pageZoom");
        let z = if factor == 1.0 { first } else { ((self.zoom_of(&host) * factor * 100.0).round() / 100.0).clamp(0.25, 5.0) };
        if (z - first).abs() < 0.005 { self.store.zoom.remove(&host) } else { self.store.zoom.insert(host.clone(), z) };
        self.store.save_zoom();
        for t in self.tabs.iter().filter(|t| t.host() == host) {
            self.zoom_page(t.id);
        }
        self.toast(&format!("{}%", (z * 100.0).round()));
    }

    // ---------- Page tools ----------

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
            a.store.hidden.entry(host).or_default().push(picked);
            a.store.save_hidden();
            a.all_scripts();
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
        self.all_scripts();
        self.toast("Everything is back on this site");
    }

    fn page(&self) -> Option<&webkit::WebView> {
        self.active().view.as_ref()
    }

    fn reload(&mut self) {
        let t = self.active();
        if t.blank() {
            return;
        }
        match &t.view {
            // Something on its way is left to arrive.
            Some(_) if t.painted && t.starting => {}
            Some(v) if t.painted => v.reload(),
            _ => {
                let (id, url) = (t.id, t.going().to_string());
                self.open(id, &url);
            }
        }
    }

    fn stop(&mut self) {
        if let Some(p) = self.page() {
            p.stop_loading();
        }
        self.stayed(self.active);
    }

    fn print(&self) {
        let (Some(page), window) = (self.page().cloned().filter(|_| self.active().painted), self.window.clone()) else { return };
        later_free(move || _ = webkit::PrintOperation::new(&page).run_dialog(Some(&window)));
    }

    /// WebKitGTK has no list of downloads; the folder they are in is the next best thing.
    fn downloads(&self) {
        let folder = PathBuf::from(self.prefs.text("downloads"));
        _ = std::fs::create_dir_all(&folder);
        gtk::FileLauncher::new(Some(&gio::File::for_path(folder))).launch(Some(&self.window), gio::Cancellable::NONE, |done| {
            if done.is_err() {
                later(|a| a.toast("The downloads folder couldn't be opened"));
            }
        });
    }

    // ---------- Finding words on a page ----------

    fn set_up_find(&self) {
        let Find { bar, words, count } = &self.find;
        bar.add_css_class("find");
        (bar.set_halign(gtk::Align::End), bar.set_valign(gtk::Align::Start));
        bar.set_visible(false);
        words.set_placeholder_text(Some("Find on page"));
        words.set_width_chars(22);
        count.set_width_chars(5);
        bar.append(words);
        bar.append(count);
        for (icon, label, act) in [("go-up-symbolic", "Previous", 0), ("go-down-symbolic", "Next", 1), ("window-close-symbolic", "Close", 2)] {
            let button = gtk::Button::builder().icon_name(icon).tooltip_text(label).has_frame(false).build();
            button.connect_clicked(move |_| {
                later(move |a| match act {
                    0 => a.find_step(false),
                    1 => a.find_step(true),
                    _ => {
                        a.close_find();
                        a.focus_now();
                    }
                })
            });
            bar.append(&button);
        }
        words.connect_changed(|_| later(|a| a.find_words()));
    }

    fn open_find(&mut self) {
        if !self.active().painted || self.settings || self.field.is_some() {
            return;
        }
        self.find.bar.set_visible(true);
        self.find.words.grab_focus();
        self.find.words.select_region(0, -1);
        self.find_words();
    }

    fn find_words(&self) {
        let Some(find) = self.page().and_then(|p| p.find_controller()).filter(|_| self.find.bar.is_visible()) else { return };
        let words = self.find.words.text();
        if words.is_empty() {
            self.find.count.set_text("");
            return find.search_finish();
        }
        let how = webkit::FindOptions::CASE_INSENSITIVE | webkit::FindOptions::WRAP_AROUND;
        find.search(&words, how.bits(), 1000);
    }

    fn find_step(&self, on: bool) {
        if let Some(find) = self.page().and_then(|p| p.find_controller()) {
            if on { find.search_next() } else { find.search_previous() }
        }
    }

    fn close_find(&self) {
        if self.find.bar.is_visible() {
            self.find.bar.set_visible(false);
            _ = self.page().and_then(|p| p.find_controller()).map(|f| f.search_finish());
        }
    }

    // ---------- Every half minute ----------

    fn life(&self) -> Option<u64> {
        Some(self.prefs.num("tabs.close.after") as u64 * 3600).filter(|s| *s > 0)
    }

    /// Puts tabs left alone to sleep, and closes those left alone much longer.
    fn tick(&mut self) {
        let (time, sleep, life) = (store::now(), self.prefs.sleep_after().map(|m| m * 60), self.life());
        let due = |t: &Tab, after: Option<u64>| after.is_some_and(|a| t.seen + a < time);
        let idle: Vec<(u32, bool, bool)> = self
            .tabs
            .iter()
            .filter(|t| t.id != self.active && !t.pinned && !t.blank() && t.files.get() == 0)
            .filter(|t| !t.view.as_ref().is_some_and(|v| v.is_playing_audio()))
            .map(|t| (t.id, due(t, life), due(t, sleep) && t.painted && !t.loading && !t.posted))
            .collect();
        for (id, over, tired) in idle {
            if over && self.tab(id).is_some_and(|t| t.view.is_none()) {
                self.close(id);
            } else if over || tired {
                self.eval(id, scripts::BUSY, move |a, said| {
                    if said.as_deref() != Some("idle") || a.active == id || a.tab(id).is_none() {
                    } else if over {
                        a.close(id);
                    } else {
                        a.sleep(id);
                    }
                });
            }
        }
    }

    /// The page is put away and its memory given back. It loads again, with its Back history, when the tab is next shown.
    fn sleep(&mut self, id: u32) {
        let at = self.at(id);
        let mut t = self.tabs.remove(at);
        let kept = t.view.as_ref().and_then(|v| v.session_state());
        // The engine stops with the last use of the view.
        drop(self.unload(&mut t));
        (t.kept, t.asleep) = (kept, true);
        self.tabs.insert(at, t);
        self.dirty = true;
    }

    // ---------- The field ----------

    fn open_field(&mut self, mode: Mode, new: bool) {
        self.close_find();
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
        let mut ask = None;
        self.rows = match mode {
            Mode::Tabs => self.tabs.iter().filter(|t| !t.blank() && matches(q, &t.title, &t.url)).take(8).map(|t| json!({"kind": "tab", "title": if t.title.is_empty() { bare(&t.url) } else { &t.title }, "sub": t.host(), "url": t.url, "tab": t.id})).collect(),
            Mode::History => self.store.recent(q, 8).into_iter().map(past).collect(),
            Mode::Address if q.is_empty() => vec![],
            Mode::Address => {
                let words = self.prefs.keywords();
                if let Some((k, rest)) = address::keyword(q, &words) {
                    let to = address::written(&k.template);
                    vec![json!({"kind": "keyword", "title": rest, "sub": format!("Search {}", bare(&address::host(&to))), "url": address::search(&to, rest), "tab": null})]
                } else {
                    if self.prefs.on("search.suggest") && address::sendable(q) {
                        ask = address::suggest_engine(&self.prefs.text("search.engine"), &self.prefs.text("search.customSuggest")).map(|t| address::search(&t, q));
                    }
                    self.store.places(q, 6).into_iter().map(past).collect()
                }
            }
        };
        let typed = address::to_url(q).is_some();
        self.send(json!({"type": "rows", "query": query, "rows": self.rows, "address": typed}));
        if let Some(url) = ask {
            let q = q.to_string();
            // Only the last of several quick questions is worth asking.
            after(120, move |a| {
                if a.asked.trim() == q {
                    a.suggest.ask(q, &url, |asked, words| later(move |a| a.suggested(asked, words)));
                }
            });
        }
        self.asked = query;
    }

    fn suggested(&mut self, asked: String, words: Vec<String>) {
        if asked != self.asked.trim() || words.is_empty() || !self.prefs.on("search.suggest") {
            return;
        }
        self.rows.retain(|r| r["kind"] != "suggest");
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
            let at = self.place(None);
            id = self.add_tab("", at);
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
        match cmd {
            Cmd::Ready => {
                self.ui_ready = true;
                self.ui.set_regions(vec![]);
                self.send(self.prefs.message());
                self.send(json!({"type": "shortcuts", "items": self.keys.list()}));
                self.dirty = true;
                self.sent = Instant::now() - FRAME;
                self.flush();
                self.focus_now();
            }
            Cmd::Regions { rects } => self.ui.set_regions(rects.iter().take(64).map(|r| Area { x: r.x, y: r.y, w: r.w, h: r.h }).collect()),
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
            Cmd::Suggest { query, mode } => self.offer(query, mode),
            Cmd::Go { text, shift } => self.go(self.meant(&text, shift.unwrap_or(false))),
            Cmd::GoUrl { url } => self.go(Some(url)),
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
        }
    }

    fn open_settings(&mut self, page: Option<String>) {
        if self.field.is_some() {
            self.close_field();
        }
        self.close_find();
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
            "app.quit" | "file.closeWindow" => self.close_asked(),
            "file.newTab" => self.new_tab_key(),
            "file.reopen" => self.reopen(),
            "file.openAddress" => self.open_field(Mode::Address, false),
            "file.closeTab" if self.settings => self.command(Cmd::SettingsClose),
            "file.closeTab" if self.field_new => self.close_field(),
            "file.closeTab" => self.close(active),
            "file.print" => self.print(),
            "edit.find" => self.open_find(),
            "view.fold" => {
                self.folded = !self.folded;
                self.layout();
                self.focus_now();
                self.save_soon();
            }
            "view.reload" => {
                if self.active().loading { self.stop() } else { self.reload() }
                self.focus_now();
            }
            "view.reloadOrigin" => _ = self.page().map(|p| p.reload_bypass_cache()),
            "view.reader" => {
                self.focus_now();
                self.read();
            }
            "view.hide" => self.hide(),
            "view.hidden" => self.unhide(),
            "view.blocking" => {
                self.set("shield", json!(!self.prefs.on("shield")));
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
            "view.inspector" => _ = self.page().and_then(|p| p.inspector()).map(|i| i.show()),
            "tabs.back" | "tabs.forward" => {
                if let Some(p) = self.page() {
                    if id == "tabs.back" { p.go_back() } else { p.go_forward() }
                }
                self.focus_now();
            }
            "tabs.next" => self.step(1),
            "tabs.previous" => self.step(self.tabs.len() - 1),
            "tabs.search" => self.open_field(Mode::Tabs, false),
            "tabs.pin" => self.pin(active),
            "tabs.duplicate" => self.duplicate(active),
            "tabs.copyAddress" => self.copy_address(active),
            "tabs.closeOthers" => self.close_others(active),
            "history.show" => self.open_field(Mode::History, false),
            "history.downloads" => self.downloads(),
            "history.clear" => self.action("clear.history"),
            _ => {}
        }
    }

    /// Whether the key is Drift's. What it does happens after the event it came in.
    fn key(&mut self, key: gdk::Key, code: u32, state: gdk::ModifierType) -> bool {
        let repeat = self.held.replace(code) == Some(code);
        let focused = gtk::prelude::GtkWindowExt::focus(&self.window);
        let on = |w: &gtk::Widget| focused.as_ref().is_some_and(|f| f == w || f.is_ancestor(w));
        let (in_page, in_find) = (on(self.card.upcast_ref()), on(self.find.bar.upcast_ref()));
        if self.recording && !in_page && !in_find {
            return false;
        }
        let Some(name) = name_of(key, code) else { return false };
        let combo = Combo::new(state.contains(gdk::ModifierType::CONTROL_MASK), state.contains(gdk::ModifierType::ALT_MASK), state.contains(gdk::ModifierType::SHIFT_MASK), &name);
        if in_page && name == "Enter" {
            self.press = Some(Instant::now());
        }
        if in_find && ["Escape", "Enter"].contains(&name.as_str()) {
            let (away, on) = (name == "Escape", !combo.shift);
            later(move |a| {
                if away {
                    a.close_find();
                    a.focus_now();
                } else {
                    a.find_step(on);
                }
            });
            return true;
        }
        if name == "Escape" && in_page && self.active().loading && self.prefs.on("keys.escapeStops") {
            later(|a| a.stop());
            return true;
        }
        if let Some(n) = combo.tab_number() {
            let id = if n == 9 { self.tabs.last() } else { self.tabs.get(n - 1) }.map(|t| t.id);
            later(move |a| id.into_iter().for_each(|id| a.activate(id)));
            return true;
        }
        let Some(id) = self.keys.find(&combo) else { return self.keys.given_up(&combo) };
        // Settings has a search of its own.
        if id == "edit.find" && self.settings {
            return false;
        }
        // A held key counts once, except where going on is the point.
        if !repeat || ["tabs.next", "tabs.previous", "view.zoomIn", "view.zoomOut"].contains(&id) {
            later(move |a| a.run(id));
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
            "look" => self.dress(),
            "sidebar.hides" => {
                self.folded = self.prefs.on(key);
                self.layout();
                self.save_soon();
            }
            "layout.cards" | "sidebar.position" | "sidebar.icons" | "sidebar.width" => {
                self.dress();
                self.layout();
            }
            "sites.keep" => self.engine_settings(),
            "privacy.gpc" | "privacy.clickIDs" | "keys.backspaceBack" | "keys.singleNavigation" => self.all_scripts(),
            "privacy.httpsFirst" => self.http_only.clear(),
            "shield" => self.shield_changed(),
            "pageZoom" => self.tabs.iter().for_each(|t| self.zoom_page(t.id)),
            "tabs.close.after" | "tabs.sleep.pace" | "tabs.sleep" => self.tick(),
            _ => {}
        }
        self.send(self.prefs.message());
    }

    fn action(&mut self, id: &str) {
        let (what, title, detail, yes) = match id {
            "downloads.folder" => {
                let now = gio::File::for_path(self.prefs.text("downloads"));
                let dialog = gtk::FileDialog::builder().title("Save files to").initial_folder(&now).build();
                return dialog.select_folder(Some(&self.window), gio::Cancellable::NONE, |folder| {
                    if let Some(path) = folder.ok().and_then(|f| f.path()) {
                        later(move |a| a.set("downloads", json!(path.to_string_lossy())));
                    }
                });
            }
            "clear.history" => (Clear::History, "Clear your history?", "Every address you have been to is forgotten. Zoom and hidden things you set for a site are kept. This can't be undone.", "Clear"),
            "clear.cookies" => (Clear::Cookies, "Clear cookies and sign-ins?", "This signs you out of every site and can't be undone.", "Sign out"),
            "clear.cache" => (Clear::Cache, "Clear the cache?", "Only the saved copies of pages' pictures and files go.", "Clear"),
            _ => return,
        };
        self.ask(Question::Clear(what), title, detail, yes);
    }

    fn clear(&mut self, what: Clear) {
        use webkit::WebsiteDataTypes as Data;
        let cache = Data::DISK_CACHE | Data::MEMORY_CACHE;
        let data = self.network.website_data_manager();
        if what == Clear::History {
            self.store.clear_history();
            self.closed.clear();
            self.save_soon();
            _ = data.and_then(|d| d.favicon_database()).map(|d| d.clear());
            return self.toast("Cleared");
        }
        let Some(data) = data else { return };
        let kinds = if what == Clear::Cache { cache } else { Data::ALL - cache };
        data.clear(kinds, glib::TimeSpan(0), gio::Cancellable::NONE, |done| {
            later(move |a| match done {
                Ok(()) => a.toast("Cleared"),
                Err(e) => {
                    a.log("clear", e);
                    a.toast("That couldn't be cleared. Try again.");
                }
            })
        });
    }

    // ---------- Look and layout ----------

    fn dark(&self) -> bool {
        match self.prefs.text("look").as_str() {
            "light" => false,
            "dark" => true,
            _ => self.desktop_dark,
        }
    }

    fn is_full(&self) -> bool {
        self.page_full || self.window_full
    }

    /// The colour of the frame, and of the title bar with it.
    fn frame(&self) -> u32 {
        match (self.prefs.on("layout.cards"), self.dark()) {
            (true, false) => 0xf4f4f4,
            (true, true) => 0x131313,
            (false, false) => 0xffffff,
            (false, true) => 0x1c1c1c,
        }
    }

    fn dress(&self) {
        let (ground, ink, line) = if self.dark() { ("#1c1c1c", "#ededed", "#333") } else { ("#fff", "#171717", "#e8e8e8") };
        let (frame, radius) = (self.frame(), self.radius());
        // Pages go by this too when they ask for light or dark.
        if let Some(gtk) = gtk::Settings::default() {
            gtk.set_gtk_application_prefer_dark_theme(self.dark());
        }
        self.css.load_from_string(&format!(
            "window, .titlebar {{ background: #{frame:06x}; color: {ink}; box-shadow: none; }}
             .card {{ background: {ground}; border-radius: {radius}px; }}
             .find {{ background: {ground}; color: {ink}; border: 1px solid {line}; border-radius: 10px; padding: 5px; box-shadow: 0 6px 20px rgba(0,0,0,.12); }}"
        ));
    }

    fn fold(&self) -> &'static str {
        if self.folded { "hidden" } else if self.prefs.on("sidebar.icons") { "icons" } else { "open" }
    }

    /// The card's corners.
    fn radius(&self) -> f64 {
        if self.is_full() || !self.prefs.on("layout.cards") { 0.0 } else { 10.0 }
    }

    /// The column's width, which always leaves the page some room.
    fn side_now(&self) -> f64 {
        self.side.unwrap_or_else(|| self.prefs.num("sidebar.width")).min(self.size.0 as f64 - 180.0).max(120.0)
    }

    /// The page's place in the window.
    fn card_now(&self) -> Area {
        let (w, h) = (self.size.0 as f64, self.size.1 as f64);
        if self.is_full() {
            return Area { x: 0.0, y: 0.0, w, h };
        }
        let gap = if self.prefs.on("layout.cards") { 8.0 } else { 0.0 };
        let column = match self.fold() {
            "open" => self.side_now().round(),
            "icons" => 52.0,
            _ => gap,
        };
        let (left, right) = if self.prefs.text("sidebar.position") == "right" { (gap, column) } else { (column, gap) };
        Area { x: left, y: 0.0, w: (w - left - right).max(1.0), h: (h - gap).max(1.0) }
    }

    /// Puts everything where it belongs for the window's size and the settings.
    fn layout(&mut self) {
        if self.size.0 == 0 {
            return;
        }
        let c = self.card_now();
        let (right, bottom) = (self.size.0 as f64 - c.x - c.w, self.size.1 as f64 - c.y - c.h);
        self.card.set_margin_start(c.x as i32);
        self.card.set_margin_end(right.max(0.0) as i32);
        self.card.set_margin_bottom(bottom.max(0.0) as i32);
        self.find.bar.set_margin_top(10);
        self.find.bar.set_margin_end(right.max(0.0) as i32 + 14);
        self.ui.set_card(c);
        self.dirty = true;
    }

    /// Puts the active tab's page in the card, and lets the others rest.
    fn show(&mut self) {
        for t in &self.tabs {
            if let Some(v) = &t.view {
                v.set_visible(t.id == self.active);
                // It has its size from the start, but nothing to show yet.
                v.set_opacity(if t.painted { 1.0 } else { 0.0 });
            }
        }
        self.dirty = true;
    }

    fn page_fullscreened(&mut self, id: u32, full: bool) {
        if self.active == id && self.page_full != full {
            self.page_full = full;
            self.update_full();
        }
    }

    /// The desktop's own keys and buttons can change it too.
    fn window_fullscreened(&mut self, full: bool) {
        if !full && !self.page_full && self.window_full {
            self.window_full = false;
        } else if full && !self.is_full() {
            self.window_full = true;
        }
        self.dress();
        self.layout();
    }

    fn update_full(&mut self) {
        let full = self.is_full();
        if full != self.window.is_fullscreen() {
            self.window.set_fullscreened(full);
        }
        self.dress();
        self.layout();
    }

    // ---------- Focus ----------

    /// The keyboard goes to the page, unless something of the interface is up.
    fn focus_now(&mut self) {
        if self.active().blank() || self.settings || self.field.is_some() || self.menu.is_some() || self.question.is_some() { self.focus_ui() } else { self.focus_page() }
    }

    fn focus_ui(&self) {
        self.ui.grab_focus();
    }

    fn focus_page(&self) {
        if !self.page().is_some_and(|p| p.grab_focus()) {
            self.focus_ui();
        }
    }

    // ---------- What the interface is told ----------

    fn send(&self, message: Value) {
        if self.ui_ready {
            self.ui.evaluate_javascript(&format!("driftHost({message})"), None, None, gio::Cancellable::NONE, |_| {});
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
        if !self.dirty || self.tabs.is_empty() || self.waiting {
            return;
        }
        if let Some(wait) = FRAME.checked_sub(self.sent.elapsed()) {
            self.waiting = true;
            return after(wait.as_millis().max(1) as u64, |a| a.waiting = false);
        }
        self.dirty = false;
        self.sent = Instant::now();
        let t = self.active();
        let title = address::window_title(&t.url, &t.title);
        if title != self.title {
            self.window.set_title(Some(&title));
            self.title = title;
        }
        self.send(self.state());
    }

    fn state(&self) -> Value {
        let (t, c) = (self.active(), self.card_now());
        let tabs: Vec<Value> = self
            .tabs
            .iter()
            .map(|t| json!({"id": t.id, "title": t.title, "url": t.url, "host": t.host(), "icon": t.icon, "pinned": t.pinned, "loading": t.loading, "asleep": t.asleep, "loaded": t.view.is_some()}))
            .collect();
        use webkit::functions::{major_version, micro_version, minor_version};
        json!({
            "type": "state", "tabs": tabs, "active": self.active,
            "canBack": self.page().is_some_and(|p| p.can_go_back()), "canForward": self.page().is_some_and(|p| p.can_go_forward()),
            "blocking": self.prefs.on("shield") && (self.blocker.is_some() || !self.blocker_done),
            "fold": self.fold(), "side": self.side_now(), "fullscreen": self.is_full(), "dark": self.dark(), "tint": format!("#{:06x}", self.frame()),
            "card": {"x": c.x, "y": c.y, "w": c.w, "h": c.h, "r": self.radius()},
            "blank": t.blank(), "settings": self.settings,
            "platform": {"version": env!("CARGO_PKG_VERSION"), "system": "The system", "engineName": "WebKitGTK", "engine": format!("{}.{}.{}", major_version(), minor_version(), micro_version()), "missing": ["float", "beside"]}
        })
    }

    // ---------- Saving ----------

    fn save_soon(&mut self) {
        if !std::mem::replace(&mut self.saving, true) {
            after(400, |a| a.save_all());
        }
    }

    fn session(&self) -> Session {
        // GTK remembers the size from before it filled the screen. Where the window is, only the desktop knows.
        let (w, h) = self.window.default_size();
        Session {
            window: (w > 200 && h > 150).then_some(([0, 0, w, h], self.window.is_maximized())),
            folded: self.folded,
            tabs: self.tabs.iter().map(|t| SavedTab { url: t.going().into(), title: if t.going() == t.url { t.title.clone() } else { String::new() }, pinned: t.pinned, active: t.id == self.active, seen: if t.id == self.active { store::now() } else { t.seen }, space: 1 }).collect(),
            tiles: vec![],
        }
    }

    fn save_all(&mut self) {
        self.saving = false;
        if !self.tabs.is_empty() {
            let session = self.session();
            self.store.save(&session);
        }
    }

    pub fn shut_down(mut self) {
        self.save_all();
        if let Some((_, about)) = self.question.take() {
            refuse(about);
        }
        // The pages go first, then everything still being written gets its time.
        self.tabs.clear();
        self.window.destroy();
        self.saver.finish();
        self.app.quit();
    }

    fn watch_downloads(&self) {
        self.network.connect_download_started(|_, file| {
            let file = file.clone();
            if now(|a| a.download(&file)).is_none() {
                later(move |a| a.download(&file));
            }
        });
    }

    #[cfg(feature = "test-door")]
    pub fn asked_by_test(&mut self, ask: &Value, done: impl FnOnce(String) + 'static) {
        let js = ask["js"].as_str().unwrap_or("").to_string();
        let view: Option<webkit::WebView> = match ask["in"].as_str() {
            Some("ui") => Some(self.ui.clone().upcast()),
            Some("page") => self.page().cloned(),
            _ => return done(self.state().to_string()),
        };
        let Some(view) = view else { return done("null".into()) };
        view.call_async_javascript_function(&format!("return JSON.stringify(await ({js}))"), None, None, None, gio::Cancellable::NONE, move |said| {
            done(match said {
                Ok(v) if v.is_string() => v.to_str().to_string(),
                Ok(_) => "null".into(),
                Err(e) => json!({"error": e.to_string()}).to_string(),
            })
        });
    }
}

/// The page shown in place of one that didn't come.
fn excuse(url: &str, why: &str) -> String {
    let plain = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
    format!(
        "<!doctype html><meta charset=utf-8><meta name=color-scheme content='light dark'><title></title><style>body{{font:15px/1.5 system-ui,sans-serif;max-width:480px;margin:22vh auto 0;padding:0 28px}}h1{{font-size:22px;margin:0 0 8px}}p{{margin:0 0 8px;opacity:.75;overflow-wrap:anywhere}}</style><h1>This page couldn't be opened</h1><p>{}</p><p>{}</p><p>Press F5 to try again.</p>",
        plain(bare(url)),
        plain(why)
    )
}

/// A question that goes unanswered is a no.
fn refuse(about: Question) {
    if let Question::Allow(request, ..) = about {
        request.deny();
    }
}

/// A file's name as the site gives it, without anything that could lead elsewhere or hide it.
fn safe_name(name: &str) -> String {
    let name: String = name.rsplit(['/', '\\']).next().unwrap_or("").chars().filter(|c| !c.is_control()).collect();
    let name = name.trim().trim_start_matches('.');
    // Most file systems stop at 255 bytes, and a number may be added.
    let mut end = name.len().min(200);
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    let (cut, rest) = name.split_at(end);
    let ending = rest.rsplit_once('.').map(|r| r.1).filter(|e| !e.is_empty() && e.len() <= 10).map(|e| format!(".{e}")).unwrap_or_default();
    if cut.is_empty() { "download".into() } else { format!("{cut}{ending}") }
}

/// A path nothing is at yet: "file.zip", then "file (1).zip".
fn free_path(folder: &Path, name: &str) -> PathBuf {
    let (stem, end) = match name.rfind('.').filter(|at| *at > 0) {
        Some(at) => name.split_at(at),
        None => (name, ""),
    };
    std::iter::once(folder.join(name)).chain((1..).map(|n| folder.join(format!("{stem} ({n}){end}")))).find(|p| p.symlink_metadata().is_err()).unwrap_or_else(|| folder.join(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_files_are_safe() {
        for (given, name) in [("a.zip", "a.zip"), ("../../.bashrc", "bashrc"), ("a\\b.txt", "b.txt"), ("", "download"), ("..", "download"), ("x\n.txt", "x.txt")] {
            assert_eq!(safe_name(given), name);
        }
        let long = safe_name(&("é".repeat(200) + ".pdf"));
        assert!(long.len() < 215 && long.ends_with(".pdf"));
    }

    #[test]
    fn files_are_not_written_over() {
        let dir = std::env::temp_dir().join(format!("drift-files-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(free_path(&dir, "a.zip"), dir.join("a.zip"));
        std::fs::write(dir.join("a.zip"), "").unwrap();
        assert_eq!(free_path(&dir, "a.zip"), dir.join("a (1).zip"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn words_for_linux_belong_to_settings() {
        let shared: Value = serde_json::from_str(include_str!("../../data/settings.json")).unwrap();
        let ours: Value = serde_json::from_str(include_str!("../../data/settings-linux.json")).unwrap();
        for word in ours["items"].as_array().unwrap() {
            assert!(shared["items"].as_array().unwrap().iter().any(|i| i["id"] == word["id"]), "{}", word["id"]);
        }
        assert!(!settings().to_string().contains("Windows is doing"));
    }

    #[test]
    fn an_excuse_can_not_be_written_by_the_site() {
        assert!(!excuse("http://a.com/<script>x</script>", "<b>").contains("<script") && !excuse("", "<b>").contains("<b>"));
    }

    #[test]
    fn the_page_is_whole() {
        let page = page();
        assert!(page.contains("font-src data:") && page.contains("Drift Icons") && !page.contains("/*UI_JS*/"));
    }
}
