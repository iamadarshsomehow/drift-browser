//! The interface on Linux, made of the system's own widgets, so that no web engine runs until a page needs one. It hears
//! the messages the web interface in `ui/` hears on Windows, and answers with the same commands.
//!
//! What a widget reports is always passed on through `later`: most of it happens while the app is changing that very widget.

mod column;
mod field;
pub mod parts;
mod settings;

use super::{
    browser::{App, Cmd},
    later,
};
use crate::tiles::Rect;
use column::Column;
use field::Field;
use gtk::{gdk, glib, prelude::*};
use parts::{children, Frame, Icon, Look, Pane, Ring};
use serde::Deserialize;
use serde_json::{json, Map, Value};
use settings::Panel;
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    time::{Duration, Instant},
};

#[derive(Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TabState {
    id: u32,
    title: String,
    url: String,
    host: String,
    icon: Option<String>,
    pinned: bool,
    loading: bool,
    asleep: bool,
    private: bool,
    audible: bool,
    muted: bool,
    tiled: Option<u32>,
}

#[derive(Clone, Deserialize)]
struct Tile {
    id: u32,
    #[serde(flatten)]
    at: Rect,
    float: bool,
    blank: bool,
}

#[derive(Clone, Default, Deserialize)]
#[serde(default)]
struct Card {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    r: f64,
}

#[derive(Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Platform {
    version: String,
    system: String,
    engine_name: String,
    engine: String,
    missing: Vec<String>,
}

#[derive(Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct State {
    tabs: Vec<TabState>,
    active: u32,
    can_back: bool,
    can_forward: bool,
    blocking: bool,
    scripts: bool,
    fold: String,
    side: f64,
    fullscreen: bool,
    dark: bool,
    card: Card,
    area: Rect,
    tiles: Vec<Tile>,
    space: u32,
    spaces: Vec<u32>,
    private: bool,
    blank: bool,
    settings: bool,
    platform: Platform,
}

impl State {
    fn front(&self) -> Option<&TabState> {
        self.tabs.iter().find(|t| t.id == self.active)
    }
    fn away(&self) -> bool {
        self.fold == "hidden" && !self.fullscreen
    }
}

#[derive(Clone, Default, Deserialize)]
#[serde(default)]
struct Key {
    id: String,
    title: String,
    group: String,
    keys: Option<String>,
    default: Option<String>,
}

/// A shortcut being typed in Settings.
struct Recording {
    id: String,
    note: String,
    /// The command that has the key now, which loses it if the key is pressed again.
    taking: Option<(String, String)>,
}

/// What the host said last, for everything that draws.
#[derive(Default)]
struct Facts {
    state: State,
    values: Map<String, Value>,
    built: HashSet<String>,
    keys: Vec<Key>,
    recording: Option<Recording>,
}

thread_local!(static FACTS: RefCell<Facts> = RefCell::default());

fn facts<R>(f: impl FnOnce(&Facts) -> R) -> R {
    FACTS.with_borrow(f)
}
fn pref(key: &str) -> Value {
    facts(|f| f.values.get(key).cloned().unwrap_or(Value::Null))
}
fn pref_on(key: &str) -> bool {
    pref(key) == json!(true)
}
fn pref_text(key: &str) -> String {
    pref(key).as_str().unwrap_or("").to_string()
}
fn still() -> bool {
    pref_on("motion.instant") || gtk::Settings::default().is_some_and(|s| !s.is_gtk_enable_animations())
}

fn post(cmd: Cmd) {
    later(|a| a.command(cmd));
}
fn run(id: &str) {
    post(Cmd::Run { id: id.into() });
}
/// Something to do with the interface, once the signal at hand is over.
fn soon(job: impl FnOnce(&Ui) + 'static) {
    later(|a| job(&a.ui));
}

/// "Reload (Ctrl+R)"
fn with_key(label: &str, command: &str) -> String {
    let held = facts(|f| f.keys.iter().find(|k| k.id == command).and_then(|k| k.keys.clone()));
    held.map_or(label.into(), |k| format!("{label} ({k})"))
}

// ---------- Small things to build with ----------

fn row(space: i32, class: &str) -> gtk::Box {
    let all = gtk::Box::new(gtk::Orientation::Horizontal, space);
    class.split_whitespace().for_each(|c| all.add_css_class(c));
    all
}
fn stack(space: i32, class: &str) -> gtk::Box {
    let all = row(space, class);
    all.set_orientation(gtk::Orientation::Vertical);
    all
}
fn label(text: &str, class: &str) -> gtk::Label {
    let label = gtk::Label::builder().label(text).xalign(0.0).build();
    class.split_whitespace().for_each(|c| label.add_css_class(c));
    label
}
/// Text that may take several lines.
fn words(text: &str, class: &str) -> gtk::Label {
    let label = label(text, class);
    label.set_wrap(true);
    label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    label
}
fn button(what: &impl IsA<gtk::Widget>, class: &str, name: &str) -> gtk::Button {
    let button = gtk::Button::builder().child(what).build();
    class.split_whitespace().for_each(|c| button.add_css_class(c));
    named(&button, name);
    button
}
/// What a screen reader says.
fn named(widget: &impl IsA<gtk::Accessible>, name: &str) {
    widget.update_property(&[gtk::accessible::Property::Label(name)]);
}
fn class(widget: &impl IsA<gtk::Widget>, name: &str, on: bool) {
    if on { widget.add_css_class(name) } else { widget.remove_css_class(name) }
}
fn clear(of: &gtk::Box) {
    while let Some(child) = of.first_child() {
        of.remove(&child);
    }
}
/// Whether the keyboard is in a widget, or in something in it.
fn has_focus(widget: &impl IsA<gtk::Widget>) -> bool {
    let me = widget.as_ref();
    me.root().and_then(|r| r.focus()).is_some_and(|f| &f == me || f.is_ancestor(me))
}
/// Where a widget is in another.
fn place_in(widget: &impl IsA<gtk::Widget>, of: &impl IsA<gtk::Widget>) -> Rect {
    widget.as_ref().compute_bounds(of).map_or(Rect::default(), |b| Rect { x: b.x() as f64, y: b.y() as f64, w: b.width() as f64, h: b.height() as f64 })
}

fn picture_of(src: &str) -> Option<gdk::Texture> {
    let data = glib::base64_decode(src.strip_prefix("data:image/")?.split_once(";base64,")?.1);
    gdk::Texture::from_bytes(&glib::Bytes::from_owned(data)).ok()
}
/// A site's icon, or the first letter of its name.
fn mark_of(src: Option<&str>, host: &str, size: i32) -> gtk::Widget {
    if let Some(picture) = src.filter(|_| pref_text("glyph") != "letters").and_then(picture_of) {
        let image = gtk::Image::from_paintable(Some(&picture));
        image.set_pixel_size(size);
        image.add_css_class("mark");
        return image.upcast();
    }
    let letter = host.strip_prefix("www.").unwrap_or(host).chars().next().map_or("•".into(), |c| c.to_uppercase().to_string());
    let mark = gtk::Label::builder().label(letter).css_classes(["mark", "letter"]).halign(gtk::Align::Center).valign(gtk::Align::Center).build();
    mark.set_size_request(size, size);
    mark.upcast()
}

// ---------- The blank tab's background ----------

/// The knobs of the background. They are kept as one line of JSON, so a new one never needs a new key.
struct Tuning {
    intensity: f64,
    solid: String,
    from: String,
    to: String,
    angle: f64,
    upper: bool,
    size: String,
    clear: f64,
}
fn tuning() -> Tuning {
    let all: Value = serde_json::from_str(&pref_text("home.tuning")).unwrap_or_default();
    let num = |key: &str, or: f64| all[key].as_f64().unwrap_or(or);
    let hex = |key: &str, or: &str| all[key].as_str().filter(|c| c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|c| c.is_ascii_hexdigit())).unwrap_or(or).to_string();
    Tuning {
        intensity: num("intensity", 1.0).clamp(0.0, 1.0),
        solid: hex("solid", "#E8DFD0"),
        from: hex("gradientA", "#E9B8A0"),
        to: hex("gradientB", "#8E86B8"),
        angle: num("angle", 150.0),
        upper: all["fieldPosition"] == "upper",
        size: all["fieldSize"].as_str().unwrap_or("medium").into(),
        clear: num("fieldClarity", 0.0).clamp(0.0, 1.0),
    }
}
/// A colour as it is painted: a dark window takes it down.
fn pen(hex: &str, dark: bool) -> String {
    let part = |i: usize| (u8::from_str_radix(&hex[i..i + 2], 16).unwrap_or(136) as f64 * if dark { 0.42 } else { 1.0 }).round();
    format!("rgb({},{},{})", part(1), part(3), part(5))
}
/// The angle is measured clockwise from the right; CSS measures from the top.
fn gradient(from: &str, to: &str, angle: f64, dark: bool) -> String {
    format!("background-image: linear-gradient({}deg, {}, {});", angle + 90.0, pen(from, dark), pen(to, dark))
}

// ---------- Menus ----------

struct Item {
    id: String,
    label: String,
    danger: bool,
    /// One of several choices, and whether it is the one in use.
    on: Option<bool>,
    line: bool,
}
type Pick = Box<dyn FnOnce(Option<String>)>;
struct Menu {
    pick: Pick,
    /// What had the keyboard before.
    back: Option<gtk::Widget>,
}

pub struct Ui {
    root: gtk::Overlay,
    /// What lies on the page's card, and in it: a blank tab, the field, Settings.
    front: Frame,
    stage: gtk::Overlay,
    home: gtk::Box,
    cover: gtk::Box,
    wall: gtk::CssProvider,
    painted: RefCell<String>,
    field: Field,
    column: Column,
    panel: RefCell<Option<Panel>>,
    /// A page or words Settings is to open with.
    wanted: RefCell<Option<String>>,
    panes: RefCell<HashMap<u32, Pane>>,
    pages: gtk::Overlay,
    glowing: Cell<bool>,
    hint: Frame,
    line: Frame,
    /// The tab the line is for, and since when. None once it is done.
    loads: Cell<Option<(u32, Instant)>>,
    toast: gtk::Label,
    toasts: Cell<u32>,
    menus: gtk::Overlay,
    menu_box: gtk::Box,
    menu: RefCell<Option<Menu>>,
    question: gtk::Overlay,
    ask: gtk::Box,
    asking: Cell<Option<u32>>,
    out: Cell<bool>,
    leaving: Cell<u32>,
}

impl Ui {
    /// Puts its layers over the pages: the front goes among them, where the page you're on would be.
    pub fn new(root: &gtk::Overlay, pages: &gtk::Overlay) -> Self {
        root.add_css_class("drift");
        let stage = gtk::Overlay::new();
        let home = stack(0, "home");
        let click = gtk::GestureClick::new();
        click.connect_pressed(|_, _, _, _| soon(|ui| ui.field.focus()));
        home.add_controller(click);
        stage.set_child(Some(&home));
        let cover = stack(0, "cover");
        let click = gtk::GestureClick::new();
        click.connect_released(|_, _, _, _| post(Cmd::FieldClose));
        cover.add_controller(click);
        stage.add_overlay(&cover);
        let field = Field::new(&stage);
        let front = Frame::around(&stage, "front");
        pages.add_overlay(&front);

        let hint = Frame::around(&stack(0, ""), "hint");
        let line = Frame::around(&stack(0, ""), "line");
        let toast = gtk::Label::builder().css_classes(["toast"]).halign(gtk::Align::Center).valign(gtk::Align::End).ellipsize(gtk::pango::EllipsizeMode::End).visible(false).accessible_role(gtk::AccessibleRole::Status).build();
        let column = Column::new();
        let menus = gtk::Overlay::builder().visible(false).child(&stack(0, "")).build();
        let menu_box = gtk::Box::builder().orientation(gtk::Orientation::Vertical).focusable(true).accessible_role(gtk::AccessibleRole::Menu).build();
        let question = gtk::Overlay::builder().visible(false).css_classes(["dim-all"]).child(&stack(0, "")).build();
        let ask = gtk::Box::builder().orientation(gtk::Orientation::Vertical).css_classes(["ask"]).halign(gtk::Align::Center).valign(gtk::Align::Center).accessible_role(gtk::AccessibleRole::AlertDialog).build();
        ask.set_size_request(284, -1);
        question.add_overlay(&ask);
        for (layer, through) in [(hint.upcast_ref::<gtk::Widget>(), true), (line.upcast_ref(), true), (column.side.upcast_ref(), false), (toast.upcast_ref(), true), (menus.upcast_ref(), false), (question.upcast_ref(), false)] {
            layer.set_can_target(!through);
            root.add_overlay(layer);
        }
        let ui = Self {
            root: root.clone(),
            front,
            stage,
            home,
            cover,
            wall: gtk::CssProvider::new(),
            painted: RefCell::default(),
            field,
            column,
            panel: RefCell::default(),
            wanted: RefCell::default(),
            panes: RefCell::default(),
            pages: pages.clone(),
            glowing: Cell::new(false),
            hint,
            line,
            loads: Cell::new(None),
            toast,
            toasts: Cell::new(0),
            menus,
            menu_box,
            menu: RefCell::default(),
            question,
            ask,
            asking: Cell::new(None),
            out: Cell::new(false),
            leaving: Cell::new(0),
        };
        ui.set_up_menus();
        if let Some(display) = gdk::Display::default() {
            let looks = gtk::CssProvider::new();
            looks.load_from_string(include_str!("ui.css"));
            gtk::style_context_add_provider_for_display(&display, &looks, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
            gtk::style_context_add_provider_for_display(&display, &ui.wall, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
        }
        ui
    }

    // ---------- What the host says ----------

    pub fn hear(&self, message: Value) {
        match message["type"].as_str().unwrap_or("") {
            "state" => {
                if let Ok(next) = serde_json::from_value(message) {
                    self.take(next);
                }
            }
            "prefs" => {
                FACTS.with_borrow_mut(|f| {
                    f.values = message["values"].as_object().cloned().unwrap_or_default();
                    f.built = message["implemented"].as_array().into_iter().flatten().filter_map(|i| i.as_str()).map(String::from).collect();
                });
                self.draw();
            }
            "shortcuts" => {
                FACTS.with_borrow_mut(|f| f.keys = serde_json::from_value(message["items"].clone()).unwrap_or_default());
                self.column.label_doors();
                self.refresh();
            }
            "field" => self.take_field(&message),
            "rows" => self.field.take_rows(&message),
            "hint" => {
                let at: Option<Rect> = serde_json::from_value(message["at"].clone()).ok();
                self.hint.set_visible(at.is_some());
                _ = at.map(|r| self.hint.fill(r));
            }
            "toast" => self.say(message["text"].as_str().unwrap_or("")),
            "ask" => self.put_question(&message),
            "open-settings" => {
                self.wanted.replace(message["page"].as_str().map(String::from));
                if let (Some(panel), Some(page)) = (&*self.panel.borrow(), self.wanted.take()) {
                    panel.go(&page);
                }
            }
            "menu" => {
                let token = message["token"].as_u64().unwrap_or(0) as u32;
                let items = message["items"].as_array().into_iter().flatten().map(|i| Item {
                    id: i["id"].as_str().unwrap_or("").into(),
                    label: i["label"].as_str().unwrap_or("").into(),
                    danger: i["danger"] == true,
                    on: None,
                    line: i["sep"] == true,
                });
                self.open_menu(message["x"].as_f64().unwrap_or(0.0), message["y"].as_f64().unwrap_or(0.0), 160, items.collect(), Box::new(move |id| post(Cmd::MenuPick { token, id })));
            }
            _ => {}
        }
    }

    fn take(&self, next: State) {
        // A tab being carried keeps its place in the hand; the news is drawn when it is let go.
        let Some(next) = self.column.wait_for_drag(next) else { return };
        let (moved, emptied) = facts(|f| {
            let was = &f.state;
            (was.fold != next.fold || was.space != next.space, next.blank && !next.settings && (was.active != next.active || was.settings || !was.blank))
        });
        FACTS.with_borrow_mut(|f| f.state = next);
        if moved && !self.root.has_css_class("fresh") {
            // The tab a menu came from is out of sight now.
            self.close_menu(None);
        }
        self.root.remove_css_class("fresh");
        if emptied && !self.field.is_open() {
            self.field.start_over();
        }
        self.draw();
    }

    fn draw(&self) {
        let (state, away) = facts(|f| (f.state.clone(), f.state.away()));
        if state.tabs.is_empty() {
            return;
        }
        let set = |name: &str, on: bool| class(&self.root, name, on);
        set("dark", state.dark);
        set("flat", pref("layout.cards") == json!(false));
        set("roomy", pref_on("sidebar.roomy"));
        set("contrast", pref_on("tabs.highContrast"));
        set("dim", pref_on("tabs.sleep.dim"));
        set("still", still());
        let icons = state.fold == "icons" || state.fold == "hidden" && pref_on("sidebar.icons");
        set("icons", icons);
        if !away {
            self.out.set(false);
        }
        self.column.draw(&state, icons, self.out.get());

        let card = Rect { x: state.card.x, y: state.card.y, w: state.card.w, h: state.card.h };
        let over = self.field.is_open() && !state.blank;
        self.show_settings(state.settings, card.w);
        self.front.set_visible(state.blank || state.settings || self.field.is_open());
        class(&self.front, "solid", state.blank || state.settings);
        self.front.fill(card);
        self.home.set_opacity(if state.blank && !state.settings { 1.0 } else { 0.0 });
        self.home.set_can_target(state.blank && !state.settings);
        self.cover.set_visible(over);
        self.paint(&state);
        self.field.draw(over, self.field.is_open() || state.blank && !state.settings);

        let (w, h) = (self.root.width() as f64, self.root.height() as f64);
        self.toast.set_margin_start(card.x as i32 + 14);
        self.toast.set_margin_end((w - card.x - card.w).max(0.0) as i32 + 14);
        self.toast.set_margin_bottom((h - card.y - card.h).max(0.0) as i32 + 26);
        self.draw_panes(&state);
        self.draw_line(&state);
        self.refresh();
    }

    /// The colours that go with the settings of the blank tab.
    fn paint(&self, state: &State) {
        let (t, theme) = (tuning(), pref_text("home.theme"));
        let dark = state.dark;
        let wall = match theme.as_str() {
            "solid" => format!("background-image: linear-gradient({0}, {0});", pen(&t.solid, dark)),
            "gradient" => gradient(&t.from, &t.to, t.angle, dark),
            _ => String::new(),
        };
        let themed = theme != "off" && !theme.is_empty();
        let clear = if themed { 1.0 - t.clear * 0.7 } else { 1.0 };
        let mut css = format!(".wall {{ {wall} }} @define-color field alpha(@ground, {clear:.3});");
        for (i, (_, a, b, angle)) in settings::PRESETS.iter().enumerate() {
            css += &format!(".preset{i} {{ {} }}", gradient(a, b, *angle, dark));
        }
        for (i, hex) in settings::SWATCHES.iter().enumerate() {
            css += &format!(".dot{i} {{ background-color: {hex}; }}");
        }
        if *self.painted.borrow() != css {
            self.wall.load_from_string(&css);
            self.painted.replace(css);
        }
        class(&self.home, "wall", themed);
        if themed && self.home.opacity() > 0.0 {
            self.home.set_opacity(t.intensity);
        }
        let here = themed && state.blank;
        self.field.shape(if here { &t.size } else { "medium" }, pref_on("newtab.high") || here && t.upper);
    }

    // ---------- The field ----------

    fn take_field(&self, message: &Value) {
        self.field.take(message);
        self.draw();
        if self.field.is_open() {
            self.field.focus();
        }
    }

    // ---------- Settings ----------

    fn show_settings(&self, on: bool, width: f64) {
        if !on {
            if let Some(panel) = self.panel.take() {
                FACTS.with_borrow_mut(|f| f.recording = None);
                self.stage.remove_overlay(&panel.root);
            }
            return;
        }
        if self.panel.borrow().is_none() {
            let panel = Panel::new();
            self.stage.add_overlay(&panel.root);
            // Under the field, which opens over it.
            panel.root.insert_after(&self.stage, Some(&self.home));
            if let Some(page) = self.wanted.take() {
                panel.go(&page);
            }
            self.panel.replace(Some(panel));
        }
        if let Some(panel) = &*self.panel.borrow() {
            panel.fit(width);
            panel.root.set_sensitive(!self.field.is_open());
        }
    }

    /// What Settings says follows what the host said last.
    fn refresh(&self) {
        if let Some(panel) = &*self.panel.borrow() {
            panel.changed();
        }
    }

    fn with_panel(&self, f: impl FnOnce(&Panel)) {
        if let Some(panel) = &*self.panel.borrow() {
            f(panel);
        }
    }

    /// Ctrl+F while Settings is open.
    pub fn find_setting(&self) {
        self.with_panel(|p| p.find());
    }

    /// Whether a shortcut is being typed in Settings.
    pub fn recording(&self) -> bool {
        facts(|f| f.recording.is_some())
    }

    /// The key for it.
    pub fn record(&self, name: &str, held: gdk::ModifierType) {
        self.with_panel(|p| p.record(name, held));
    }

    // ---------- The loading line ----------

    fn draw_line(&self, state: &State) {
        let front = state.front().filter(|t| t.loading && !state.blank && !state.settings && pref("fold.loadingLine") != json!(false));
        match (front.map(|t| t.id), self.loads.get()) {
            (Some(id), Some((was, _))) if id == was => {}
            (Some(id), was) => {
                self.loads.set(Some((id, Instant::now())));
                self.run_line();
                if was.is_none() {
                    glib::timeout_add_local(Duration::from_millis(50), || {
                        let more = super::now(|a| a.ui.run_line());
                        if more == Some(false) { glib::ControlFlow::Break } else { glib::ControlFlow::Continue }
                    });
                }
            }
            (None, Some(_)) => {
                self.loads.set(None);
                self.line.set_visible(false);
            }
            _ => {}
        }
    }

    fn run_line(&self) -> bool {
        let Some((_, since)) = self.loads.get() else { return false };
        let (x, y, w, r) = facts(|f| (f.state.card.x, f.state.card.y, f.state.card.w, f.state.card.r));
        let k = if still() { 0.4 } else { 0.08 + 0.8 * (1.0 - (1.0 - (since.elapsed().as_secs_f64() / 15.0).min(1.0)).powi(5)) };
        // It begins where the corner ends.
        self.line.fill(Rect { x: x + r * 0.6, y, w: ((w - r * 1.2) * k).max(1.0), h: 2.0 });
        self.line.set_visible(true);
        true
    }

    // ---------- What is said ----------

    fn say(&self, text: &str) {
        let n = self.toasts.get() + 1;
        self.toasts.set(n);
        self.toast.set_text(text);
        self.toast.set_visible(true);
        self.toast.add_css_class("on");
        super::after(2400, move |a| {
            if a.ui.toasts.get() == n {
                a.ui.toast.remove_css_class("on");
                super::after(250, move |a| a.ui.toast.set_visible(a.ui.toasts.get() != n));
            }
        });
    }

    // ---------- Menus ----------

    fn set_up_menus(&self) {
        let scroll = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).propagate_natural_height(true).propagate_natural_width(true).halign(gtk::Align::Start).valign(gtk::Align::Start).css_classes(["menu"]).child(&self.menu_box).build();
        self.menus.add_overlay(&scroll);
        let away = gtk::GestureClick::builder().button(0).build();
        away.connect_pressed(|gesture, _, x, y| {
            // On the menu itself its buttons see to it.
            let on_menu = gesture.widget().and_then(|w| w.pick(x, y, gtk::PickFlags::DEFAULT)).is_some_and(|w| w.is::<gtk::ScrolledWindow>() || w.ancestor(gtk::ScrolledWindow::static_type()).is_some());
            if !on_menu {
                soon(|ui| ui.close_menu(None));
            }
        });
        self.menus.add_controller(away);
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        keys.connect_key_pressed(|_, key, _, _| {
            use gdk::Key as K;
            match key {
                K::Escape | K::Tab | K::ISO_Left_Tab => soon(|ui| ui.close_menu(None)),
                K::Down | K::KP_Down | K::Right => soon(|ui| ui.walk_menu(1)),
                K::Up | K::KP_Up | K::Left => soon(|ui| ui.walk_menu(-1)),
                K::Home => soon(|ui| ui.walk_menu(isize::MIN)),
                K::End => soon(|ui| ui.walk_menu(isize::MAX)),
                K::Return | K::KP_Enter | K::space => return glib::Propagation::Proceed,
                _ => _ = key.to_unicode().map(|c| soon(move |ui| ui.seek_in_menu(c))),
            }
            glib::Propagation::Stop
        });
        self.menu_box.add_controller(keys);

        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        keys.connect_key_pressed(|_, key, _, _| {
            if key != gdk::Key::Escape {
                return glib::Propagation::Proceed;
            }
            soon(|ui| ui.answer(false));
            glib::Propagation::Stop
        });
        self.question.add_controller(keys);
    }

    pub fn menu_open(&self) -> bool {
        self.menu.borrow().is_some()
    }

    fn open_menu(&self, x: f64, y: f64, width: i32, items: Vec<Item>, pick: Pick) {
        self.close_menu(None);
        clear(&self.menu_box);
        let choices = items.iter().any(|i| i.on.is_some());
        for item in &items {
            if item.line {
                self.menu_box.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
                continue;
            }
            let line = row(8, "");
            if choices {
                let tick = Icon::new(0xE73E, 11.0);
                tick.set_opacity(if item.on == Some(true) { 1.0 } else { 0.0 });
                line.append(&tick);
            }
            let text = label(&item.label, "");
            text.set_ellipsize(gtk::pango::EllipsizeMode::End);
            text.set_max_width_chars(44);
            line.append(&text);
            let entry = gtk::Button::builder().child(&line).accessible_role(gtk::AccessibleRole::MenuItem).build();
            named(&entry, &item.label);
            class(&entry, "danger", item.danger);
            class(&entry, "chosen", item.on == Some(true));
            entry.set_widget_name(&format!("menu-{}", item.id));
            let id = item.id.clone();
            entry.connect_clicked(move |_| {
                let id = id.clone();
                soon(move |ui| ui.close_menu(Some(id)));
            });
            let motion = gtk::EventControllerMotion::new();
            motion.connect_motion(|m, _, _| _ = m.widget().filter(|w| !w.has_focus()).map(|w| w.grab_focus()));
            entry.add_controller(motion);
            self.menu_box.append(&entry);
        }
        self.menu_box.set_size_request(width.max(160), -1);
        let back = self.root.root().and_then(|r| r.focus());
        self.menu.replace(Some(Menu { pick, back }));
        self.menus.set_visible(true);
        // As much of it as fits, where it fits.
        if let Some(scroll) = self.menu_box.ancestor(gtk::ScrolledWindow::static_type()).and_downcast::<gtk::ScrolledWindow>() {
            let (w, h) = (self.root.width(), self.root.height());
            scroll.set_max_content_height((h - 14).max(60));
            let (wide, tall) = (self.menu_box.measure(gtk::Orientation::Horizontal, -1).1 + 12, (self.menu_box.measure(gtk::Orientation::Vertical, -1).1 + 12).min(h - 12));
            scroll.set_margin_start((x as i32).min(w - wide - 6).max(6));
            scroll.set_margin_top((y as i32).min(h - tall - 6).max(6));
        }
        let first = children(&self.menu_box).find(|c| c.has_css_class("chosen"));
        first.unwrap_or_else(|| self.menu_box.clone().upcast()).grab_focus();
    }

    fn close_menu(&self, id: Option<String>) {
        let Some(menu) = self.menu.take() else { return };
        self.menus.set_visible(false);
        if let Some(back) = menu.back.filter(|b| b.is_mapped()) {
            back.grab_focus();
        }
        (menu.pick)(id);
        self.may_leave();
    }

    fn entries(&self) -> (Vec<gtk::Widget>, Option<usize>) {
        let all: Vec<_> = children(&self.menu_box).filter(|c| c.is::<gtk::Button>()).collect();
        let at = all.iter().position(|b| b.has_focus());
        (all, at)
    }

    fn walk_menu(&self, by: isize) {
        let (all, at) = self.entries();
        if all.is_empty() {
            return;
        }
        let n = all.len() as isize;
        let to = match (by, at) {
            (isize::MIN, _) => 0,
            (isize::MAX, _) => n - 1,
            (_, None) => if by > 0 { 0 } else { n - 1 },
            (_, Some(at)) => (at as isize + by).rem_euclid(n),
        };
        all[to as usize].grab_focus();
    }

    /// A letter goes to the next entry that starts with it.
    fn seek_in_menu(&self, letter: char) {
        let (all, at) = self.entries();
        let from = at.map_or(0, |a| a + 1);
        let starts = |b: &&gtk::Widget| texts(*b).first().and_then(|t| t.chars().next()).is_some_and(|c| c.to_lowercase().eq(letter.to_lowercase()));
        if let Some(next) = all[from..].iter().chain(&all[..from]).find(starts) {
            next.grab_focus();
        }
    }

    // ---------- Questions ----------

    /// Asks before something that can't be undone. Escape is no.
    fn put_question(&self, message: &Value) {
        self.close_menu(None);
        let text = |key: &str| message[key].as_str().unwrap_or("").to_string();
        clear(&self.ask);
        let (title, detail) = (words(&text("title"), "name"), words(&text("detail"), "quiet"));
        title.set_widget_name("ask-title");
        for (l, gap) in [(&title, 6), (&detail, 16)] {
            l.set_max_width_chars(42);
            l.set_margin_bottom(gap);
            self.ask.append(l);
        }
        let ends = row(6, "");
        ends.set_halign(gtk::Align::End);
        for (name, yes, look, id) in [("Cancel".to_string(), false, "pill", "ask-no"), (text("yes"), true, "pill filled", "ask-yes")] {
            let end = button(&label(&name, ""), look, &name);
            end.set_widget_name(id);
            end.connect_clicked(move |_| soon(move |ui| ui.answer(yes)));
            ends.append(&end);
        }
        self.ask.append(&ends);
        named(&self.ask, &text("title"));
        self.asking.set(message["token"].as_u64().map(|t| t as u32));
        self.question.set_visible(true);
        _ = ends.last_child().map(|yes| yes.grab_focus());
    }

    fn answer(&self, yes: bool) {
        if let Some(token) = self.asking.take() {
            self.question.set_visible(false);
            post(Cmd::Answer { token, yes });
        }
    }

    // ---------- Tiles ----------

    fn draw_panes(&self, state: &State) {
        let mut panes = self.panes.borrow_mut();
        let tiles: &[Tile] = if state.settings { &[] } else { &state.tiles };
        panes.retain(|id, pane| {
            let stays = tiles.iter().any(|t| t.id == *id);
            if !stays {
                self.pages.remove_overlay(pane);
            }
            stays
        });
        let border = pref_text("tiles.border");
        let handles = pref("tiles.handles") != json!(false);
        for tile in tiles {
            let pane = panes.entry(tile.id).or_insert_with(|| {
                let pane = make_pane(tile.id);
                pane.put(tile.at);
                self.pages.add_overlay(&pane);
                pane
            });
            let on = tile.id == state.active;
            pane.dress(Look {
                ring: if !on || tiles.len() < 2 || border == "off" { Ring::None } else if border == "glow" && !still() { Ring::Glow } else { Ring::Line },
                float: tile.float,
                radius: state.card.r as f32,
                // With no room between the tiles the ring lies on the page's edge.
                out: if pref("tiles.gap").as_f64().unwrap_or(8.0) >= 4.0 { 2.0 } else { 0.0 },
            });
            _ = pane.first_child().map(|face| face.set_visible(tile.blank && !on));
            _ = pane.last_child().map(|grab| grab.set_visible(handles));
        }
        if panes.values().any(|p| p.glows()) && !self.glowing.replace(true) {
            let start = Instant::now();
            glib::timeout_add_local(Duration::from_millis(40), move || {
                let more = super::now(|a| {
                    let panes = a.ui.panes.borrow();
                    let mut glowing = panes.values().filter(|p| p.glows()).peekable();
                    a.ui.glowing.set(glowing.peek().is_some());
                    glowing.for_each(|p| p.turn((start.elapsed().as_secs_f64() / 6.0).fract() as f32));
                    a.ui.glowing.get()
                });
                if more == Some(false) { glib::ControlFlow::Break } else { glib::ControlFlow::Continue }
            });
        }
    }

    /// The pane follows its page while that moves.
    pub fn follow(&self, id: u32, at: Rect) {
        if let Some(pane) = self.panes.borrow().get(&id) {
            pane.put(at);
        }
    }

    /// Everything that lies among the pages, bottom to top, given the pages with what holds them.
    pub fn pile(&self, pages: Vec<(u32, Option<gtk::Widget>)>) -> Vec<gtk::Widget> {
        let (active, blank, settings) = facts(|f| (f.state.active, f.state.blank, f.state.settings));
        let above = settings || !blank;
        let panes = self.panes.borrow();
        let mut all = vec![];
        for (id, page) in pages {
            all.extend(page);
            if id == active && !above {
                all.push(self.front.clone().upcast());
            }
            all.extend(panes.get(&id).map(|p| p.clone().upcast()));
        }
        if above {
            all.push(self.front.clone().upcast());
        }
        all
    }

    // ---------- The pointer ----------

    /// Whether something of the interface is at this point, rather than a page or the room between two.
    pub fn claims(&self, x: f64, y: f64) -> bool {
        if self.menu_open() || self.asking.get().is_some() {
            return true;
        }
        if facts(|f| f.state.away()) && self.out.get() && place_in(&self.column.side, &self.root).has(x, y) {
            return true;
        }
        self.pages.pick(x, y, gtk::PickFlags::DEFAULT).is_some_and(|w| {
            let mine = |w: &gtk::Widget| w.is::<Pane>() || w == self.front.upcast_ref::<gtk::Widget>();
            std::iter::successors(Some(w), |w| w.parent()).any(|w| mine(&w))
        })
    }

    /// The hidden column: the window's edge brings it out over the page, leaving it sends it back.
    pub fn pointed(&self, x: f64, _: f64) {
        if !facts(|f| f.state.away()) {
            return;
        }
        let (wide, right) = (self.root.width() as f64, pref_text("sidebar.position") == "right");
        let from_edge = if right { wide - x } else { x };
        if (0.0..8.0).contains(&from_edge) {
            self.leaving.set(self.leaving.get() + 1);
            self.slide(true);
        } else if self.out.get() {
            if from_edge < self.column.side.width() as f64 { self.leaving.set(self.leaving.get() + 1) } else { self.may_leave() }
        }
    }

    pub fn may_leave(&self) {
        if !self.out.get() {
            return;
        }
        let n = self.leaving.get();
        super::after(180, move |a| {
            let ui = &a.ui;
            // Someone going through the tabs with the keyboard keeps it, too.
            if ui.leaving.get() == n && !ui.menu_open() && !ui.column.busy() && !has_focus(&ui.column.side) {
                ui.slide(false);
            }
        });
    }

    fn slide(&self, on: bool) {
        if self.out.replace(on) != on {
            class(&self.column.side, "out", on);
        }
    }

    /// Escape lets go of a tab being carried.
    pub fn let_go(&self) -> bool {
        self.column.busy() && {
            self.drop_tab(false);
            true
        }
    }

    // ---------- The keyboard ----------

    /// The keys go to whatever is up, unless they are in it already. False: nothing here wants them.
    pub fn focus(&self) -> bool {
        let (blank, settings) = facts(|f| (f.state.blank, f.state.settings));
        if self.asking.get().is_some() {
            if !has_focus(&self.ask) {
                _ = self.ask.last_child().and_then(|ends| ends.last_child()).map(|yes| yes.grab_focus());
            }
        } else if self.menu_open() {
            if !has_focus(&self.menu_box) {
                self.menu_box.grab_focus();
            }
        } else if self.field.is_open() || blank && !settings {
            self.field.focus();
        } else if settings {
            self.with_panel(|p| p.focus());
        } else {
            return false;
        }
        true
    }

    // ---------- For the tests ----------

    #[cfg(feature = "test-door")]
    pub fn told(&self) -> Value {
        let menu: Vec<String> = if self.menu_open() { texts(&self.menu_box) } else { vec![] };
        let ask = if self.asking.get().is_some() { texts(&self.ask) } else { vec![] };
        let settings = self.panel.borrow().as_ref().map(|p| texts(&p.root).join("\n"));
        let toast = if self.toast.has_css_class("on") { self.toast.text().to_string() } else { String::new() };
        let mut all = self.field.told();
        all.as_object_mut().unwrap().extend(
            json!({"menu": menu, "ask": ask.first(), "toast": toast, "hint": self.hint.is_visible(), "out": self.out.get(), "settings": settings,
                "tabs": self.column.told(), "built": facts(|f| f.built.iter().cloned().collect::<Vec<_>>()), "line": self.line.is_visible()})
            .as_object()
            .unwrap()
            .clone(),
        );
        all
    }

    /// Where the widget of that name is in the window, if it can be seen.
    #[cfg(feature = "test-door")]
    pub fn find(&self, name: &str) -> Value {
        fn look(w: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
            if !w.is_mapped() { None } else if w.widget_name() == name { Some(w.clone()) } else { children(w).find_map(|c| look(&c, name)) }
        }
        look(self.root.upcast_ref(), name).map_or(Value::Null, |w| {
            let r = place_in(&w, &self.root);
            json!([r.x, r.y, r.w, r.h])
        })
    }
}

/// Every word shown in a widget.
fn texts(of: &impl IsA<gtk::Widget>) -> Vec<String> {
    let me = of.as_ref();
    if !me.get_visible() {
        return vec![];
    }
    match me.downcast_ref::<gtk::Label>() {
        Some(l) => vec![l.text().into()],
        None => children(me).flat_map(|c| texts(&c)).collect(),
    }
}

fn make_pane(id: u32) -> Pane {
    let face = gtk::Label::builder().label("New page").css_classes(["face"]).build();
    let click = gtk::GestureClick::new();
    click.connect_released(move |_, _, _, _| post(Cmd::TileFocus { id }));
    face.add_controller(click);
    let bar = gtk::Box::builder().halign(gtk::Align::Center).valign(gtk::Align::Center).hexpand(true).build();
    let grab = row(0, "grab");
    grab.append(&bar);
    grab.set_tooltip_text(Some("Drag to move, click for more"));
    grab.set_cursor_from_name(Some("grab"));
    grab.set_widget_name(&format!("grab-{id}"));
    let drag = gtk::GestureDrag::new();
    let carried = std::rc::Rc::new(Cell::new(false));
    let done = carried.clone();
    drag.connect_drag_begin({
        let carried = carried.clone();
        move |_, _, _| carried.set(false)
    });
    drag.connect_drag_update(move |_, dx, dy| {
        if dx.hypot(dy) >= 5.0 && !carried.replace(true) {
            post(Cmd::TileGrab { id });
        }
    });
    drag.connect_drag_end(move |_, _, _| {
        if !done.get() {
            soon(move |ui| {
                let at = ui.panes.borrow().get(&id).and_then(|p| p.last_child()).map(|g| place_in(&g, &ui.root));
                post(Cmd::TileFocus { id });
                _ = at.map(|r| post(Cmd::Tabmenu { id, x: r.x, y: r.y + r.h + 2.0 }));
            });
        }
    });
    grab.add_controller(drag);
    Pane::new(&face, &grab)
}

/// Used by the column, which has to know where the pointer is in the window.
fn pointer(a: &App) -> (f64, f64) {
    a.pointer
}
