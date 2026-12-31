//! The browser itself on Linux: tabs, commands, what WebKitGTK reports, and what the settings do.
//! It says and hears the same messages as the Windows host, though the interface that answers is another one.

mod tiling;

use super::{
    after, blocker, close_window, later, later_free, now,
    keynames::name_of,
    suggest::Suggest,
    ui::{
        parts::{placed, Frame},
        Ui,
    },
};
use crate::{
    address, fortress,
    keys::{Combo, Shortcuts},
    prefs::Prefs,
    scripts,
    store::{self, bare, log, matches, SavedTab, Saver, Session, Store},
    tiles::{self, Rect},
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
/// How many seconds the engine stays after the last page.
const REST: f64 = 12.0;

/// The shared settings with the words that differ here.
pub fn settings() -> Value {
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

/// What the interface may ask for. Anything else is dropped.
#[derive(Deserialize)]
#[serde(tag = "cmd", rename_all = "kebab-case")]
pub enum Cmd {
    Activate { id: u32 },
    Close { id: u32 },
    Newtab,
    Move { id: u32, to: usize },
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
    Action { id: String },
    Bind { id: String, keys: Option<String> },
    SettingsOpen { #[serde(default)] page: Option<String> },
    SettingsClose,
    /// A command by its name, from the list of them.
    Run { id: String },
    Mute { id: u32 },
    Space { n: u8 },
    TileGrab { id: u32 },
    TileFocus { id: u32 },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Address,
    Tabs,
    History,
    Bookmarks,
    Commands,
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
    /// What the view is in.
    frame: Option<Frame>,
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
    /// The workspace it is in, 1 to 9. The tabs of one lie together in the row, in the order of the workspaces.
    space: u8,
    /// Its page was stopped only to be asked for again, by `wrong_rule`.
    again: bool,
    /// The address an empty page takes first, before the site there may run scripts: see `wrong_rule`.
    clearing: Option<String>,
    /// Where a step back or forward leads, so that it can be asked for again as one.
    step: Option<webkit::BackForwardListItem>,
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
}

/// The bar that finds words in a page. WebKitGTK brings none.
struct Find {
    bar: gtk::Box,
    words: gtk::Text,
    count: gtk::Label,
}

pub struct App {
    app: gtk::Application,
    window: gtk::ApplicationWindow,
    /// Covers the window, and says how large it is.
    ground: gtk::DrawingArea,
    /// Holds every tab's page in a frame, and shows those that belong on screen.
    pages: gtk::Overlay,
    /// The ground of the page's place until the page is there.
    card: gtk::Box,
    /// Over everything, but only there for the pointer while that is on a border between tiles.
    veil: gtk::Box,
    pub ui: Ui,
    find: Find,
    css: gtk::CssProvider,
    /// What pages load through. There is none, and no web engine, until a page needs one.
    network: Option<webkit::NetworkSession>,
    cache: PathBuf,
    /// Since when nothing has needed the engine.
    idle: Option<Instant>,
    /// The processes of pages just put away are about to be ended.
    tidying: Cell<bool>,
    /// What private tabs share, kept in memory and gone with the last of them.
    private: Option<webkit::NetworkSession>,

    folder: PathBuf,
    saver: Saver,
    prefs: Prefs,
    keys: Shortcuts,
    store: Store,
    /// What the desktop says of light and dark.
    desktop_dark: bool,
    portal: Option<gio::DBusProxy>,

    views: u32,

    tabs: Vec<Tab>,
    active: u32,
    ids: u32,
    order: u64,
    closed: Vec<(String, String)>,
    /// Views of closed tabs, kept until their files are down.
    parked: Vec<(webkit::WebView, Rc<Cell<u32>>)>,

    blocker: Option<webkit::UserContentFilter>,
    blocker_asked: bool,
    /// Pages wait for the ad blocker, so the first one is covered too.
    blocker_done: bool,
    /// Hosts that turned out to have no https, until Drift closes.
    http_only: HashSet<String>,
    /// Sites that may run scripts in Drift Fortress, until it closes. Never written down.
    trusted: HashSet<String>,
    /// What sites were allowed or refused, until Drift closes.
    allowed: HashMap<(String, &'static str), bool>,

    folded: bool,
    settings: bool,
    field: Option<Mode>,
    /// The open field makes a new tab instead of moving this one.
    field_new: bool,
    menu: Option<(u32, u32)>,
    question: Option<(u32, Question)>,
    tokens: u32,
    asked: String,
    rows: Vec<Value>,
    suggest: Suggest,

    size: (i32, i32),
    /// What the pages have to share.
    area: Rect,
    /// The pages on screen, bottom to top, and where each belongs.
    places: Vec<(u32, Rect)>,
    gliding: Vec<tiling::Glide>,
    ticking: bool,
    groups: Vec<tiles::Group>,
    space: u8,
    carry: Option<tiling::Carry>,
    /// Where the pointer was last, whether a button was down, and which page it was over.
    pub pointer: (f64, f64),
    pressed: bool,
    hovering: Option<u32>,
    border_press: Option<Instant>,
    /// The corners the style sheet has.
    dressed: f64,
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
        let ground = gtk::DrawingArea::new();
        let card = gtk::Box::new(gtk::Orientation::Vertical, 0);
        card.add_css_class("card");
        let pages = gtk::Overlay::new();
        pages.connect_get_child_position(|_, child| placed(child));
        let veil = gtk::Box::builder().can_target(false).build();
        let find = Find { bar: gtk::Box::new(gtk::Orientation::Horizontal, 4), words: gtk::Text::new(), count: gtk::Label::new(None) };
        let layers = gtk::Overlay::new();
        layers.set_child(Some(&ground));
        layers.add_overlay(&card);
        layers.add_overlay(&pages);
        layers.connect_get_child_position(|_, child| placed(child));
        let ui = Ui::new(&layers, &pages);
        layers.add_overlay(&find.bar);
        layers.add_overlay(&veil);
        // Before anyone else: pages are moved, and borders pulled, over the heads of the views.
        let pointer = gtk::EventControllerLegacy::builder().propagation_phase(gtk::PropagationPhase::Capture).build();
        pointer.connect_event(|pointer, event| {
            use tiling::Did;
            let state = event.modifier_state();
            let held = state.intersects(gdk::ModifierType::BUTTON1_MASK | gdk::ModifierType::BUTTON2_MASK | gdk::ModifierType::BUTTON3_MASK);
            let (did, down) = match event.event_type() {
                gdk::EventType::ButtonPress => (event.downcast_ref::<gdk::ButtonEvent>().map_or(Did::Move, |b| Did::Press(b.button())), true),
                gdk::EventType::ButtonRelease => (Did::Release, false),
                gdk::EventType::MotionNotify => (Did::Move, held),
                gdk::EventType::Scroll => (Did::Wheel, held),
                _ => return glib::Propagation::Proceed,
            };
            let Some((widget, root)) = pointer.widget().and_then(|w| Some((w.clone(), w.native()?))) else { return glib::Propagation::Proceed };
            let ((x, y), (dx, dy)) = (event.position().unwrap_or_default(), root.surface_transform());
            let Some(at) = root.compute_point(&widget, &gtk::graphene::Point::new((x - dx) as f32, (y - dy) as f32)) else { return glib::Propagation::Proceed };
            let alt = state.contains(gdk::ModifierType::ALT_MASK);
            if now(|a| a.pointed(did, down, alt, at.x() as f64, at.y() as f64)).unwrap_or(false) { glib::Propagation::Stop } else { glib::Propagation::Proceed }
        });
        layers.add_controller(pointer);
        let window = gtk::ApplicationWindow::builder().application(app).title(fortress::NAME).icon_name(super::NAME).child(&layers).build();
        window.set_size_request(420, 320);

        Self {
            app: app.clone(),
            window,
            ground,
            pages,
            card,
            veil,
            ui,
            find,
            css: gtk::CssProvider::new(),
            network: None,
            cache,
            idle: None,
            tidying: Cell::new(false),
            private: None,
            keys: Shortcuts::load(&prefs.shortcuts),
            store: Store::load(folder.clone(), saver.clone()),
            prefs,
            folder,
            saver,
            desktop_dark: false,
            portal: None,
            views: 0,
            tabs: vec![],
            active: 0,
            ids: 0,
            order: 0,
            closed: vec![],
            parked: vec![],
            blocker: None,
            blocker_asked: false,
            blocker_done: false,
            http_only: HashSet::new(),
            trusted: HashSet::new(),
            allowed: HashMap::new(),
            folded: false,
            settings: false,
            field: None,
            field_new: false,
            menu: None,
            question: None,
            tokens: 0,
            asked: String::new(),
            rows: vec![],
            suggest: Suggest::new(),
            size: (0, 0),
            area: Rect::default(),
            places: vec![],
            gliding: vec![],
            ticking: false,
            groups: vec![],
            space: 1,
            carry: None,
            pointer: (0.0, 0.0),
            pressed: false,
            hovering: None,
            border_press: None,
            dressed: -1.0,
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
        let ([_, _, w, h], max) = saved.window.unwrap_or(([0, 0, 1200, 800], false));
        self.window.set_default_size(w, h);
        self.window.set_maximized(max);

        if let Some(display) = gdk::Display::default() {
            gtk::style_context_add_provider_for_display(&display, &self.css, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
        }
        self.watch_desktop();
        self.dress();
        self.set_up_window();
        self.set_up_find();
        self.send(self.prefs.message());
        self.send(json!({"type": "shortcuts", "items": self.keys.list()}));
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
        clicks.connect_pressed(|gesture, _, x, y| {
            _ = now(|a| if a.over(x, y).is_some() { a.press = Some(Instant::now()) });
            // The side buttons.
            let by = match gesture.current_button() {
                8 => "tabs.back",
                9 => "tabs.forward",
                _ => return,
            };
            gesture.set_state(gtk::EventSequenceState::Claimed);
            later(|a| a.run(by));
        });
        self.pages.add_controller(clicks);

        let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL | gtk::EventControllerScrollFlags::DISCRETE);
        wheel.set_propagation_phase(gtk::PropagationPhase::Capture);
        wheel.connect_scroll(|wheel, _, dy| {
            if !wheel.current_event_state().contains(gdk::ModifierType::CONTROL_MASK) {
                return glib::Propagation::Proceed;
            }
            if dy != 0.0 {
                // The page under the pointer, which needn't be the one with the keys.
                later(move |a| a.zoom_on(a.under(), if dy < 0.0 { 1.1 } else { 1.0 / 1.1 }));
            }
            glib::Propagation::Stop
        });
        self.pages.add_controller(wheel);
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

    /// What ordinary pages load through. The first one brings the engine up.
    fn network(&mut self) -> webkit::NetworkSession {
        self.idle = None;
        if let Some(network) = &self.network {
            return network.clone();
        }
        let network = webkit::NetworkSession::new(Some(&self.folder.join("web").to_string_lossy()), Some(&self.cache.to_string_lossy()));
        if let Some(cookies) = network.cookie_manager() {
            cookies.set_persistent_storage(&self.folder.join("cookies.sqlite").to_string_lossy(), webkit::CookiePersistentStorage::Sqlite);
        }
        if let Some(data) = network.website_data_manager() {
            data.set_favicons_enabled(true);
        }
        hear_downloads(&network);
        self.network = Some(network.clone());
        self.engine_settings();
        network
    }

    /// With no page left for a while, the engine goes and gives its memory back.
    fn rest(&mut self) {
        if self.network.is_none() || self.private.is_some() || !self.parked.is_empty() || self.tabs.iter().any(|t| t.view.is_some()) {
            self.idle = None;
            return;
        }
        if self.idle.is_none() {
            self.idle = Some(Instant::now());
            after((REST * 1000.0) as u64 + 100, |a| a.rest());
        } else if seconds_since(self.idle) >= REST {
            // The last page's process would keep the rest.
            self.end_spares(|a| {
                // Unless a page has come up meanwhile.
                if a.idle.take().is_some() && a.tabs.iter().all(|t| t.view.is_none()) {
                    a.network = None;
                }
            });
        }
    }

    /// WebKit keeps the processes of pages that are gone, in case their sites come back: up to 500 MB for one.
    /// Clearing what is in memory is the one way to end them. Pages that are open stay as they are.
    fn end_spares(&self, then: fn(&mut App)) {
        let Some(data) = self.network.as_ref().or(self.private.as_ref()).and_then(|n| n.website_data_manager()) else { return };
        data.clear(webkit::WebsiteDataTypes::MEMORY_CACHE, glib::TimeSpan(0), gio::Cancellable::NONE, move |_| later(then));
    }

    /// Settings the engine keeps for every page at once.
    fn engine_settings(&self) {
        let strict = !self.prefs.on("sites.keep");
        for (network, strict) in [(self.network.as_ref(), strict), (self.private.as_ref(), true)] {
            let Some(network) = network else { continue };
            // Its tracking prevention is always on; strict refuses every cookie of a site inside another.
            network.set_itp_enabled(true);
            if let Some(cookies) = network.cookie_manager() {
                cookies.set_accept_policy(if strict { webkit::CookieAcceptPolicy::NoThirdParty } else { webkit::CookieAcceptPolicy::Always });
            }
        }
    }

    /// What private pages load through. It starts empty, and writes nothing down.
    fn private_network(&mut self) -> webkit::NetworkSession {
        if let Some(network) = &self.private {
            return network.clone();
        }
        let network = webkit::NetworkSession::new_ephemeral();
        network.set_persistent_credential_storage_enabled(!fortress::ON);
        if let Some(data) = network.website_data_manager() {
            data.set_favicons_enabled(true);
        }
        hear_downloads(&network);
        self.private = Some(network.clone());
        self.engine_settings();
        network
    }

    // ---------- Ad blocking ----------

    fn load_blocker(&mut self) {
        if std::mem::replace(&mut self.blocker_asked, true) {
            return;
        }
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

    /// An address given on the command line, as another app does with a link.
    pub fn open_from_outside(&mut self, text: &str) {
        let Some(url) = Some(text.to_string()).filter(|t| address::is_web(t)).or_else(|| address::to_url(text)) else { return };
        let from = self.active;
        let blank = self.tabs.iter().find(|t| t.blank() && t.space == self.space && t.private == fortress::ON).map(|t| t.id);
        let id = blank.unwrap_or_else(|| {
            let at = self.place(None);
            let id = self.add_tab("", at);
            self.welcome(id, from);
            id
        });
        self.open(id, &url);
        self.activate(id);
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
            self.close_find_in(last);
            if self.page_full {
                self.eval(last, "document.exitFullscreen()", |_, _| {});
                self.page_full = false;
                self.update_full();
            }
            if self.tab(last).is_some() {
                self.tab_mut(last).seen = time;
            }
            self.tidy_spaces();
        }
        self.order += 1;
        let order = self.order;
        let t = self.tab_mut(id);
        (t.seen, t.order) = (time, order);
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
            if let Some(url) = self.tab(id).filter(|t| t.view.is_none() && !t.blank()).map(|t| t.url.clone()) {
                self.open(id, &url);
            }
        }
    }

    fn close(&mut self, id: u32) {
        let Some(t) = self.tab(id) else { return };
        let (at, pinned, blank) = (self.at(id), t.pinned, t.blank());
        let (page, private) = ((t.url.clone(), t.title.clone()), t.private);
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
                self.close_asked();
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
        if private && self.tabs.iter().all(|t| !t.private || t.blank()) {
            self.private = None;
        }
        if id == self.active {
            if std::mem::take(&mut self.page_full) {
                self.update_full();
            }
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
        if let Some(view) = self.unload(t).filter(|_| files.get() > 0) {
            self.parked.push((view, files));
        }
    }

    /// Puts a tab's page away and keeps the tab. Returns the view.
    fn unload(&self, t: &mut Tab) -> Option<webkit::WebView> {
        let view = t.view.take();
        if let Some(frame) = t.frame.take() {
            frame.empty();
            self.pages.remove_overlay(&frame);
        }
        // Nothing is shown now, so the tab is where it was going.
        let to = t.going().to_string();
        if to != t.url {
            (t.url, t.icon) = (to, None);
            t.title.clear();
        }
        (t.pending, t.target, t.upgrade, t.kept) = (None, None, None, None);
        (t.number, t.painted, t.loading, t.asleep, t.starting, t.failed, t.excuse, t.posted) = (0, false, false, false, false, false, false, false);
        (t.audible, t.muted) = (false, false);
        // A moment later, so that several tabs closed together are one job.
        if view.is_some() && !self.tidying.replace(true) {
            after(2000, |a| {
                a.tidying.set(false);
                a.end_spares(|_| ());
            });
        }
        view
    }

    /// Closes the window, after a question if there is a reason to ask one.
    fn close_asked(&mut self) {
        let busy = self.parked.iter().map(|p| &p.1).chain(self.tabs.iter().map(|t| &t.files)).any(|f| f.get() > 0);
        if !busy && !self.prefs.on("quit.confirm") {
            return close_window();
        }
        self.present();
        self.ask(Question::Quit, if fortress::ON { "Quit and forget everything?" } else { "Quit Drift?" }, if busy { "A file is still downloading, and would stop." } else if fortress::ON { "Your tabs, cookies and history are gone after this." } else { "Your tabs come back next time." }, "Quit");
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
                // Private tabs ask each time.
                if self.active().private {
                    return self.focus_now();
                }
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
        self.window.clipboard().set_text(&t.url);
        self.toast("Address copied");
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
            if t.view.is_some() {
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
        if let Some(v) = self.tab(id).and_then(|t| t.view.as_ref()) {
            v.set_is_muted(!v.is_muted());
        }
    }

    /// The whole page, not only what is on screen, as a PNG in the downloads folder.
    fn picture(&mut self) {
        let t = self.active();
        let name = format!("{}.png", t.host().replace([':', '[', ']'], "_"));
        let Some(view) = t.view.clone().filter(|_| t.painted && !t.failed) else { return };
        view.snapshot(webkit::SnapshotRegion::FullDocument, webkit::SnapshotOptions::NONE, gio::Cancellable::NONE, move |taken| {
            later(move |a| {
                let folder = PathBuf::from(a.prefs.text("downloads"));
                let Ok(picture) = taken else { return a.toast("This page couldn't be saved as a picture") };
                // A long page takes a while to pack, and Drift goes on meanwhile.
                std::thread::spawn(move || {
                    _ = std::fs::create_dir_all(&folder);
                    let path = free_path(&folder, &name);
                    let saved = picture.save_to_png(&path).is_ok();
                    glib::MainContext::default().invoke(move || {
                        later(move |a| a.toast(&if saved { format!("Saved {}", path.file_name().unwrap_or_default().to_string_lossy()) } else { "The picture couldn't be saved in your downloads folder".into() }))
                    });
                });
            })
        });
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
        self.load_blocker();
        let content = webkit::UserContentManager::new();
        let s = webkit::Settings::new();
        s.set_enable_developer_extras(true);
        s.set_enable_back_forward_navigation_gestures(true);
        s.set_enable_webrtc(true);
        s.set_enable_media_stream(true);
        // So that Drift hears of them all, and can say when it refused one.
        s.set_javascript_can_open_windows_automatically(true);
        if fortress::ON {
            harden(&s);
        }
        let builder = webkit::WebView::builder().user_content_manager(&content).settings(&s).hexpand(true).vexpand(true);
        let view = match opener {
            Some(opener) => builder.related_view(opener).build(),
            None => {
                let private = self.tab(id).is_some_and(|t| t.private);
                builder.web_context(&context()).network_session(&if private { self.private_network() } else { self.network() }).build()
            }
        };
        self.set_up_page(&view, &content, id, number);
        let frame = Frame::around(&view, "card");
        self.pages.add_overlay(&frame);
        let t = self.tab_mut(id);
        (t.view, t.frame, t.number) = (Some(view.clone()), Some(frame), number);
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
                if !fortress::ON && a.tab(id).is_some_and(|t| t.upgrade.as_ref().is_some_and(|u| u.since.elapsed().as_secs() >= 5)) {
                    a.without_https(id);
                }
            });
        }
        if fortress::ON && address::split(&url).is_some_and(|s| s.0 == "http") && !address::is_loopback(&host) {
            t.excuse = true;
            if let Some(v) = &t.view {
                v.load_alternate_html(&excuse(&url, &fortress::no_https(&host)), &url, None);
            }
            return;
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
        view.connect_decide_policy(move |_, decision, kind| {
            now(|a| a.decide(id, decision, kind)).unwrap_or_else(|| {
                // Nobody to ask: Fortress would rather not.
                if fortress::ON {
                    decision.ignore();
                }
                fortress::ON
            })
        });
        view.connect_load_changed(move |view, event| {
            let url = text(view.uri());
            later(move |a| match event {
                webkit::LoadEvent::Started | webkit::LoadEvent::Redirected => a.starting(id, number, url),
                webkit::LoadEvent::Committed => a.content(id, number, url),
                webkit::LoadEvent::Finished => a.completed(id, number),
                _ => {}
            });
        });
        view.connect_load_failed(move |view, _, url, error| {
            if fortress::ON {
                // The page that stays goes by its own rule again, unless this was only `wrong_rule`.
                let host = address::host(&text(view.uri()));
                let may = now(|a| if a.tabs.iter_mut().find(|t| t.id == id).is_some_and(|t| std::mem::take(&mut t.again)) { None } else { Some(a.trusts(&host)) });
                if let Some(may) = may.unwrap_or(Some(false)) {
                    _ = WebViewExt::settings(view).map(|s| s.set_enable_javascript_markup(may));
                }
            }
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
        view.connect_is_playing_audio_notify(move |_| later(move |a| a.heard(id, number)));
        view.connect_is_muted_notify(move |_| later(move |a| a.heard(id, number)));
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
            if fortress::ON && d.is_main_frame_main_resource() {
                return self.wrong_rule(id, decision, &text(response.uri()), d.request().map(|r| text(r.http_method())).unwrap_or_default());
            }
            return false;
        }
        let Some(action) = decision.downcast_ref::<webkit::NavigationPolicyDecision>().and_then(|d| d.navigation_action()) else { return false };
        let Some(request) = action.request() else { return false };
        let url = text(request.uri());
        let scheme = address::split(&url).map(|s| s.0).unwrap_or_default();
        if fortress::ON {
            let step = (action.navigation_type() == webkit::NavigationType::BackForward).then(|| {
                let list = self.tab(id)?.view.as_ref()?.back_forward_list()?;
                // The engine counts itself there as soon as it sets off.
                list.current_item().into_iter().chain(list.back_list()).chain(list.forward_list()).find(|i| text(i.uri()) == url)
            });
            if let Some(t) = self.tabs.iter_mut().find(|t| t.id == id) {
                t.step = step.flatten();
            }
        }
        let clicked = action.is_user_gesture() && self.press.is_some_and(|p| p.elapsed().as_secs() < 3);
        match scheme.as_str() {
            "http" if fortress::ON && !address::is_loopback(&address::host(&url)) => {
                decision.ignore();
                later(move |a| if clicked && id == a.active { a.open(id, &format!("https{}", &url[4..])) } else { a.toast(&fortress::no_https(&address::host(&url))) });
                return true;
            }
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
        if behind && self.prefs.on("tabs.lazy") && !self.tab(opener).is_some_and(|t| t.private) {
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
        let private = self.tab(opener).is_some_and(|t| t.private);
        let id = self.add_tab("about:blank", at);
        let t = self.tab_mut(id);
        (t.loading, t.pending, t.private) = (true, address::is_web(&url).then_some(url), private);
        let made = self.make_view(id, Some(view));
        self.save_soon();
        if ours != Some(true) {
            self.welcome(id, opener);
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
        if t.clearing.take().is_some_and(|c| c == url) {
            _ = t.view.as_ref().and_then(WebViewExt::settings).map(|s| s.set_enable_javascript_markup(true));
            // The empty page took a place among those to go back to. The real one takes that same place.
            let place = t.view.as_ref().and_then(|v| t.step.take().or_else(|| v.back_forward_list()?.current_item()));
            match (place, &t.view) {
                (Some(item), Some(view)) => view.go_to_back_forward_list_item(&item),
                _ => self.open(id, &url),
            }
            return;
        }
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
        if self.visible().contains(&id) {
            self.show();
        }
        if id == self.active {
            self.close_find();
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
        let Some(t) = self.tab(id).filter(|t| painted && !failed && !t.private) else { return };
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
        let why = if fortress::ON && t.upgrade.take().is_some() { format!("{} ({why})", fortress::no_https(&address::host(&url))) } else { why };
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
        let (url, title, unkept) = (t.url.clone(), t.title.clone(), t.failed || t.private);
        if !unkept {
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
            if !t.private {
                self.store.keep_icon(&host, png);
            }
            self.dirty = true;
        }
    }

    fn heard(&mut self, id: u32, number: u32) {
        let Some(t) = self.seen_in(id, number) else { return };
        let Some((audible, muted)) = t.view.as_ref().map(|v| (v.is_playing_audio(), v.is_muted())) else { return };
        (t.audible, t.muted) = (audible, muted);
        self.dirty = true;
    }

    // ---------- What pages may use ----------

    /// Stops a page that came while the view was set for one with, or without, scripts, and asks for it again. Each site has a process of
    /// its own, which goes by what was set when it was started, so changing it now would come too late for this one.
    ///
    /// The switch is the view's, not the page's. If it were turned on for a page to come, the one still there could run its scripts until
    /// then. So an empty page takes the place first: `content` goes on from there.
    fn wrong_rule(&mut self, id: u32, decision: &webkit::PolicyDecision, url: &str, method: String) -> bool {
        let may = self.trusts(&address::host(url));
        let Some(t) = self.tabs.iter_mut().find(|t| t.id == id) else { return false };
        let Some(view) = t.view.clone() else { return false };
        if t.clearing.as_deref() == Some(url) {
            return false;
        }
        let Some(s) = WebViewExt::settings(&view).filter(|s| s.enables_javascript_markup() != may) else { return false };
        // What a form sent can't be asked for twice, so its answer comes without scripts, and the page after it has them.
        if may && method == "POST" {
            return false;
        }
        if !may {
            s.set_enable_javascript_markup(false);
        }
        t.again = true;
        decision.ignore();
        let url = url.to_string();
        later(move |a| {
            if method == "POST" {
                a.toast("That page needs its form sent again");
                a.stayed(id);
            } else if let Some(t) = a.tabs.iter_mut().find(|t| t.id == id && t.view.as_ref() == Some(&view)) {
                if !may {
                    match t.step.take() {
                        Some(item) => view.go_to_back_forward_list_item(&item),
                        None => a.open(id, &url),
                    }
                    return;
                }
                t.clearing = Some(url.clone());
                view.load_alternate_html("", &url, None);
            }
        });
        true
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
        for t in self.tabs.iter().filter(|t| t.painted && fortress::site(&t.host()) == site) {
            _ = t.view.as_ref().map(|v| v.reload());
        }
    }

    fn permission(&mut self, id: u32, request: webkit::PermissionRequest) {
        if fortress::ON {
            return request.deny();
        }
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
        let private = self.tab(id).is_some_and(|t| t.private);
        match self.allowed.get(&(host.clone(), what)).filter(|_| !private) {
            Some(true) => request.allow(),
            Some(false) => request.deny(),
            // A page that isn't in front, or that asks over another question, is refused for now.
            None if id != self.active || self.question.is_some() => request.deny(),
            None => self.ask(Question::Allow(request, host.clone(), what), &format!("Let {host} use {what}?"), if private { "A private tab asks each time." } else { "Drift asks once, and forgets the answer when it closes." }, "Allow"),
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
            later(move |a| a.put_file(file, &name, false));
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

    fn put_file(&self, file: webkit::Download, name: &str, sure: bool) {
        let folder = PathBuf::from(self.prefs.text("downloads"));
        _ = std::fs::create_dir_all(&folder);
        if !self.prefs.on("downloads.ask") {
            return file.set_destination(&free_path(&folder, name).to_string_lossy());
        }
        if fortress::ON && fortress::risky(name) && !sure {
            let detail = format!("{name} can run on this computer when it is opened, and could do harm. Nobody has checked it.");
            let ask = gtk::AlertDialog::builder().modal(true).message("Save a file that can run?").detail(detail).buttons(["Don't save", "Save anyway"]).cancel_button(0).default_button(0).build();
            let name = name.to_string();
            return ask.choose(Some(&self.window), gio::Cancellable::NONE, move |said| if said == Ok(1) { later(move |a| a.put_file(file, &name, true)) } else { file.cancel() });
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
        if fortress::ON {
            content.add_script(&webkit::UserScript::new(&fortress::shield(), AllFrames, Start, &[], &[]));
        }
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
            "K" => self.step_back(),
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
        self.zoom_on(self.active, factor);
    }

    fn zoom_on(&mut self, id: u32, factor: f64) {
        let Some((host, private)) = self.tab(id).map(|t| (t.host(), t.private)).filter(|t| !t.0.is_empty()) else { return };
        if private {
            // How large a private page was is nobody's business later.
            let Some(v) = self.tab(id).and_then(|t| t.view.as_ref()) else { return };
            let z = if factor == 1.0 { self.prefs.num("pageZoom") } else { ((v.zoom_level() * factor * 100.0).round() / 100.0).clamp(0.25, 5.0) };
            v.set_zoom_level(z);
            return self.toast(&format!("{}%", (z * 100.0).round()));
        }
        let first = self.prefs.num("pageZoom");
        let z = if factor == 1.0 { first } else { ((self.zoom_of(&host) * factor * 100.0).round() / 100.0).clamp(0.25, 5.0) };
        if (z - first).abs() < 0.005 { self.store.zoom.remove(&host) } else { self.store.zoom.insert(host.clone(), z) };
        self.store.save_zoom();
        for t in self.tabs.iter().filter(|t| t.host() == host && !t.private) {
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
            if a.tab(id).is_some_and(|t| t.private) {
                // Until the page is left: nothing of a private tab is written down.
                return a.eval(id, &scripts::hide(&json!({&host: [picked]}).to_string()), |_, _| {});
            }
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
        self.close_find_in(self.active);
    }

    fn close_find_in(&self, id: u32) {
        if self.find.bar.is_visible() {
            self.find.bar.set_visible(false);
            _ = self.tab(id).and_then(|t| t.view.as_ref()?.find_controller()).map(|f| f.search_finish());
        }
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
        let due = |t: &Tab, after: Option<u64>| after.is_some_and(|a| t.seen + a < time);
        let idle: Vec<(u32, bool, bool)> = self
            .tabs
            .iter()
            .filter(|t| !visible.contains(&t.id) && !t.pinned && !t.blank() && t.files.get() == 0)
            .filter(|t| !t.view.as_ref().is_some_and(|v| v.is_playing_audio()))
            .map(|t| (t.id, due(t, life), due(t, sleep) && t.painted && !t.loading && !t.posted))
            .collect();
        for (id, over, tired) in idle {
            if over && self.tab(id).is_some_and(|t| t.view.is_none()) {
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
        if asked != self.asked.trim() || words.is_empty() || !self.prefs.on("search.suggest") || self.active().private {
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
            let (at, private, from) = (self.place(None), self.active().private, id);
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

    pub fn command(&mut self, cmd: Cmd) {
        if self.tabs.is_empty() {
            return;
        }
        match cmd {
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
            Cmd::SettingsOpen { page } => self.open_settings(page),
            Cmd::SettingsClose => {
                self.settings = false;
                self.dirty = true;
                self.focus_now();
            }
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
            "view.inspector" => _ = self.page().and_then(|p| p.inspector()).map(|i| i.show()),
            "tabs.back" | "tabs.forward" => {
                if let Some(p) = self.page() {
                    if id == "tabs.back" { p.go_back() } else { p.go_forward() }
                }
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
            "history.downloads" => self.downloads(),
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
    fn key(&mut self, key: gdk::Key, code: u32, state: gdk::ModifierType) -> bool {
        let repeat = self.held.replace(code) == Some(code);
        let focused = gtk::prelude::GtkWindowExt::focus(&self.window);
        let on = |w: &gtk::Widget| focused.as_ref().is_some_and(|f| f == w || f.is_ancestor(w));
        let in_page = self.tabs.iter().filter_map(|t| t.frame.as_ref()).any(|f| on(f.upcast_ref()));
        let in_find = on(self.find.bar.upcast_ref());
        let Some(name) = name_of(key, code) else { return false };
        if self.ui.recording() {
            later(move |a| if !repeat { a.ui.record(&name, state) });
            return true;
        }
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
        if name == "Escape" && self.ui.let_go() {
            return true;
        }
        if name == "Escape" && self.carry.is_some() {
            later(|a| a.let_go());
            return true;
        }
        if name == "Escape" && in_page && self.active().loading && self.prefs.on("keys.escapeStops") {
            later(|a| a.stop());
            return true;
        }
        if let Some(n) = combo.tab_number() {
            let (start, _, end) = self.span(self.space);
            let here = &self.tabs[start..end];
            let id = if n == 9 { here.last() } else { here.get(n - 1) }.map(|t| t.id);
            later(move |a| id.into_iter().for_each(|id| a.activate(id)));
            return true;
        }
        if let Some(n) = combo.space_number() {
            if !repeat {
                later(move |a| if combo.shift { a.send_to_space(a.active, n) } else { a.go_space(n) });
            }
            return true;
        }
        let Some(id) = self.keys.find(&combo) else { return self.keys.given_up(&combo) };
        // Settings has a search of its own.
        if id == "edit.find" && self.settings {
            later(|a| a.ui.find_setting());
            return true;
        }
        // A held key counts once, except where going on is the point.
        if !repeat || ["tabs.next", "tabs.previous", "view.zoomIn", "view.zoomOut"].contains(&id) || id.starts_with("tiles.push") {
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
            "tiles.style" => self.restyle(),
            "tiles.gap" => self.layout(),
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
            "bookmarks.import" => {
                let kinds = gtk::FileFilter::new();
                kinds.set_name(Some("Bookmarks file"));
                ["html", "htm"].iter().for_each(|k| kinds.add_suffix(k));
                let folder = gio::File::for_path(self.prefs.text("downloads"));
                let dialog = gtk::FileDialog::builder().title("Bring bookmarks in").default_filter(&kinds).initial_folder(&folder).build();
                return dialog.open(Some(&self.window), gio::Cancellable::NONE, |file| {
                    if let Some(path) = file.ok().and_then(|f| f.path()) {
                        later(move |a| a.import(&path));
                    }
                });
            }
            "bookmarks.export" => {
                let folder = gio::File::for_path(self.prefs.text("downloads"));
                let dialog = gtk::FileDialog::builder().title("Save bookmarks").initial_name("Drift bookmarks.html").initial_folder(&folder).build();
                let text = self.store.export();
                return dialog.save(Some(&self.window), gio::Cancellable::NONE, move |to| {
                    if let Some(path) = to.ok().and_then(|f| f.path()) {
                        let done = std::fs::write(path, text).is_ok();
                        later(move |a| a.toast(if done { "Bookmarks saved" } else { "They couldn't be saved there" }));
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

    fn import(&mut self, file: &Path) {
        let said = match std::fs::read(file) {
            Ok(text) => match self.store.import(&String::from_utf8_lossy(&text)) {
                0 => "No new bookmarks in that file".into(),
                1 => "Added 1 bookmark".into(),
                n => format!("Added {n} bookmarks"),
            },
            Err(e) => {
                self.log("bookmarks", e);
                "That file couldn't be read".into()
            }
        };
        self.dirty = true;
        self.toast(&said);
    }

    fn clear(&mut self, what: Clear) {
        use webkit::WebsiteDataTypes as Data;
        let cache = Data::DISK_CACHE | Data::MEMORY_CACHE;
        let data = self.network().website_data_manager();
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

    fn dress(&mut self) {
        let (frame, radius) = (self.frame(), self.radius());
        self.dressed = radius;
        // Pages go by this too when they ask for light or dark.
        if let Some(gtk) = gtk::Settings::default() {
            gtk.set_gtk_application_prefer_dark_theme(self.dark());
        }
        // Greys come in pairs, light and dark. Those on the column are black or white let through, so they also sit well on a tint.
        let dark = self.dark();
        let two = |light: &'static str, night: &'static str| if dark { night } else { light };
        let through = |light: f64, night: f64| if dark { format!("rgba(255,255,255,{night})") } else { format!("rgba(0,0,0,{light})") };
        let colours = [
            ("ground", two("#ffffff", "#1c1c1c").to_string()),
            ("ink", two("#171717", "#ededed").into()),
            ("muted", two("#707070", "#949494").into()),
            ("faint", two("#d4d4d4", "#525252").into()),
            ("hairline", two("#e8e8e8", "#333333").into()),
            ("wash", two("#efefef", "#2d2d2d").into()),
            ("hover", two("#f6f6f6", "#262626").into()),
            ("lifted", two("#ffffff", "#3a3a3a").into()),
            ("thumb", two("#ffffff", "#484848").into()),
            ("accent", two("#2b6ae0", "#6b9dff").into()),
            ("neon", "#00aeff".into()),
            ("frame", format!("#{frame:06x}")),
            ("c-wash", through(0.063, 0.087)),
            ("c-hover", through(0.042, 0.06)),
            ("c-tile", through(0.031, 0.043)),
            ("c-pin", through(0.1, 0.124)),
            ("c-muted", through(0.56, 0.546)),
            ("c-faint", through(0.5, 0.45)),
        ];
        let colours: String = colours.iter().map(|(name, colour)| format!("@define-color {name} {colour};\n")).collect();
        self.css.load_from_string(&format!(
            "{colours} window, .titlebar {{ background: @frame; color: @ink; box-shadow: none; }}
             .card, .front.solid {{ background-color: @ground; }}
             .card, .front, .face, .hint {{ border-radius: {radius}px; }}"
        ));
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
        self.side.unwrap_or_else(|| self.prefs.num("sidebar.width")).min(self.size.0 as f64 - 180.0).max(120.0)
    }

    /// What the pages have of the window.
    fn area_now(&self) -> Rect {
        let (w, h) = (self.size.0 as f64, self.size.1 as f64);
        if self.is_full() {
            return Rect { x: 0.0, y: 0.0, w, h };
        }
        let gap = if self.prefs.on("layout.cards") { 8.0 } else { 0.0 };
        let column = match self.fold() {
            "open" => self.side_now().round(),
            "icons" => 52.0,
            _ => gap,
        };
        let (left, right) = if self.prefs.text("sidebar.position") == "right" { (gap, column) } else { (column, gap) };
        Rect { x: left, y: 0.0, w: (w - left - right).max(1.0), h: (h - gap).max(1.0) }
    }

    /// Puts everything where it belongs for the window's size and the settings.
    fn layout(&mut self) {
        if self.size.0 == 0 {
            return;
        }
        self.area = self.area_now();
        let c = self.area;
        let (right, bottom) = (self.size.0 as f64 - c.x - c.w, self.size.1 as f64 - c.y - c.h);
        self.card.set_margin_start(c.x as i32);
        self.card.set_margin_end(right.max(0.0) as i32);
        self.card.set_margin_bottom(bottom.max(0.0) as i32);
        self.arrange(false);
    }

    /// Puts the pages that belong on screen there, and lets the others rest.
    fn show(&mut self) {
        self.arrange(true);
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

    /// Only what is on screen can have the keys, so the interface is brought up to date first.
    fn focus_ui(&mut self) {
        self.tell_state();
        if !self.ui.focus() {
            gtk::prelude::GtkWindowExt::set_focus(&self.window, gtk::Widget::NONE);
        }
    }

    fn focus_page(&self) {
        if !self.page().is_some_and(|p| p.grab_focus()) {
            gtk::prelude::GtkWindowExt::set_focus(&self.window, gtk::Widget::NONE);
        }
    }

    // ---------- What the interface is told ----------

    fn send(&self, message: Value) {
        self.ui.hear(message);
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
        self.tell_state();
    }

    fn tell_state(&mut self) {
        self.dirty = false;
        self.sent = Instant::now();
        let t = self.active();
        let title = format!("{}{}", address::window_title(&t.url, &t.title), if fortress::ON && !t.blank() { " \u{b7} Fortress" } else if t.private && !fortress::ON { " (private)" } else { "" });
        if title != self.title {
            self.window.set_title(Some(&title));
            self.title = title;
        }
        self.send(self.state());
        self.pile();
        self.rest();
    }

    fn state(&self) -> Value {
        let (t, c) = (self.active(), self.card());
        let tabs: Vec<Value> = self
            .tabs
            .iter()
            .filter(|t| t.space == self.space)
            .map(|t| json!({"id": t.id, "private": t.private && !fortress::ON, "audible": t.audible, "muted": t.muted, "tiled": self.group(t.id).map(|g| g.pages()[0]), "title": t.title, "url": t.url, "host": t.host(), "icon": t.icon, "pinned": t.pinned, "loading": t.loading, "asleep": t.asleep, "loaded": t.view.is_some()}))
            .collect();
        use webkit::functions::{major_version, micro_version, minor_version};
        json!({
            "type": "state", "tabs": tabs, "active": self.active,
            "canBack": self.page().is_some_and(|p| p.can_go_back()), "canForward": self.page().is_some_and(|p| p.can_go_forward()),
            "blocking": self.prefs.on("shield") && (self.blocker.is_some() || !self.blocker_done),
            "scripts": self.trusts(&t.host()), "tiles": self.tiles_state(), "glide": !self.gliding.is_empty(), "space": self.space, "spaces": self.spaces().iter().map(|s| s.0).collect::<Vec<_>>(), "marked": self.store.bookmarked(&t.url), "private": t.private && !fortress::ON, "area": self.area,
            "fold": self.fold(), "side": self.side_now(), "fullscreen": self.is_full(), "dark": self.dark(), "tint": format!("#{:06x}", self.frame()),
            "card": {"x": c.x, "y": c.y, "w": c.w, "h": c.h, "r": self.radius()},
            "blank": t.blank(), "settings": self.settings,
            "platform": {"name": fortress::NAME, "version": env!("DRIFT_VERSION"), "system": "The system", "engineName": "WebKitGTK", "engine": format!("{}.{}.{}", major_version(), minor_version(), micro_version()), "missing": ["float"]}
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
        let visible = self.visible();
        // What is written is what can be read back, so that tiles name the right ones.
        let kept: Vec<&Tab> = self.tabs.iter().filter(|t| !t.private && address::is_web(t.going())).collect();
        // A private tab isn't there next time: the one before it is in front then.
        let front = if self.active().private { self.latest(|t| !t.private && !t.blank()).unwrap_or(0) } else { self.active };
        let places: HashMap<u32, u32> = kept.iter().map(|t| t.id).zip(0..).collect();
        Session {
            tiles: self.save_tiles(&places),
            window: (w > 200 && h > 150).then_some(([0, 0, w, h], self.window.is_maximized())),
            folded: self.folded,
            tabs: kept.into_iter().map(|t| SavedTab { url: t.going().into(), title: if t.going() == t.url { t.title.clone() } else { String::new() }, pinned: t.pinned, active: t.id == front, seen: if visible.contains(&t.id) { store::now() } else { t.seen }, space: t.space }).collect(),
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

    #[cfg(feature = "test-door")]
    pub fn asked_by_test(&mut self, ask: &Value, done: impl FnOnce(String) + 'static) {
        let js = ask["js"].as_str().unwrap_or("").to_string();
        let view = match ask["in"].as_str() {
            Some("page") => match ask["of"].as_str() {
                Some(end) => self.tabs.iter().find(|t| t.url.ends_with(end)).and_then(|t| t.view.clone()),
                None => self.page().cloned(),
            },
            Some("ui") => return done(self.ui.told().to_string()),
            Some("find") => return done(self.ui.find(&js).to_string()),
            Some("tell") => {
                match serde_json::from_value(ask["say"].clone()) {
                    Ok(cmd) => self.command(cmd),
                    Err(e) => return done(json!({"error": e.to_string()}).to_string()),
                }
                return done("true".into());
            }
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

fn hear_downloads(network: &webkit::NetworkSession) {
    network.connect_download_started(|_, file| {
        let file = file.clone();
        if now(|a| a.download(&file)).is_none() {
            later(move |a| a.download(&file));
        }
    });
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

/// What all pages share. A page that has grown past 120 MB gives back what it can do without, and past 200 MB more of it.
/// What a page may do in Drift Fortress. Its scripts are turned on, if at all, as each page sets off.
fn harden(s: &webkit::Settings) {
    s.set_enable_javascript_markup(false);
    s.set_enable_developer_extras(false);
    // A page brought back from memory would go by the rule it left with.
    s.set_enable_page_cache(false);
    s.set_enable_webrtc(false);
    s.set_enable_media_stream(false);
    s.set_enable_webgl(false);
    s.set_enable_hyperlink_auditing(false);
    s.set_enable_encrypted_media(false);
    s.set_javascript_can_access_clipboard(false);
    let Some(all) = webkit::Settings::all_features() else { return };
    for part in (0..all.length()).filter_map(|n| all.get(n)) {
        let name = text(part.identifier());
        if fortress::WITHOUT.contains(&name.as_str()) || fortress::WITH.contains(&name.as_str()) {
            s.set_feature_enabled(&part, fortress::WITH.contains(&name.as_str()));
        }
    }
}

fn context() -> webkit::WebContext {
    thread_local!(static CONTEXT: webkit::WebContext = {
        let mut limits = webkit::MemoryPressureSettings::new();
        limits.set_memory_limit(400);
        // Strict first: each has to stay above the one before it.
        limits.set_strict_threshold(0.5);
        limits.set_conservative_threshold(0.3);
        limits.set_poll_interval(10.0);
        let context = webkit::WebContext::builder().memory_pressure_settings(&limits).build();
        if fortress::ON {
            context.set_preferred_languages(&["en-US"]);
        }
        context
    });
    CONTEXT.with(Clone::clone)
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
}
