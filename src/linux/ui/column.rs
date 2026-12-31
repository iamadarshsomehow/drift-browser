//! The column: page buttons, pins, tabs that can be dragged, workspaces, and the edge that changes its width.

use super::{parts::Lane, *};
use gtk::pango::EllipsizeMode;
use std::rc::Rc;

/// A button of the column: its name, icon, words, what it does, the command whose key it shows, and what it stands on.
type DoorKind = (&'static str, u32, &'static str, fn(), &'static str);
const HELM: &[DoorKind] = &[
    ("fold", 0xE90C, "Hide sidebar", || post(Cmd::Fold), "view.fold"),
    ("back", 0xE72B, "Back", || post(Cmd::Back), "tabs.back"),
    ("forward", 0xE72A, "Forward", || post(Cmd::Forward), "tabs.forward"),
    ("reload", 0xE72C, "Reload", || post(Cmd::Reload), "view.reload"),
    ("search", 0xE721, "Search or enter address", || post(Cmd::FieldOpen { mode: super::super::browser::Mode::Address }), "file.openAddress"),
];
const FOOT: &[DoorKind] = &[
    ("blocking", 0xEA18, "Block ads and trackers", || post(Cmd::ToggleBlocking), "view.blocking"),
    ("scripts", 0xE943, "Scripts on this site", || run("view.scripts"), "view.scripts"),
    ("read", 0xE736, "Reading mode", || post(Cmd::Read), "view.reader"),
    ("hide", 0xED1A, "Hide something on this site", || post(Cmd::Hide), "view.hide"),
    ("beside", 0xE8A9, "Open a page beside this one", || run("tiles.open"), "tiles.open"),
    ("settings", 0xE713, "Settings", || post(if facts(|f| f.state.settings) { Cmd::SettingsClose } else { Cmd::SettingsOpen { page: None } }), "app.settings"),
];

struct Door {
    node: gtk::Button,
    icon: Icon,
    label: RefCell<String>,
    command: &'static str,
}

struct Row {
    root: gtk::Overlay,
    inner: gtk::Box,
    mark: gtk::Box,
    title: gtk::Label,
    ring: gtk::Spinner,
    sound: gtk::Button,
    speaker: Icon,
    cross: gtk::Button,
    /// Its name, and the site it shows in place of that while the pointer is elsewhere.
    words: Rc<RefCell<(String, String)>>,
    pointer: gtk::EventControllerMotion,
    look: RefCell<String>,
}

/// A tab in the hand.
struct Drag {
    id: u32,
    /// Where everyone in its list was when it was picked up. None: it hasn't moved enough to count.
    rects: Option<Vec<(gtk::Widget, Rect)>>,
    at: usize,
    to: usize,
}

pub struct Column {
    /// What is put in place, and slid out of sight.
    pub side: Frame,
    body: gtk::Box,
    helm: gtk::Box,
    foot: gtk::Box,
    doors: HashMap<&'static str, Door>,
    pins: Lane,
    lane: Lane,
    scroll: gtk::ScrolledWindow,
    newtab: gtk::Button,
    newtab_text: gtk::Label,
    spaces: gtk::Box,
    shown_spaces: RefCell<(Vec<u32>, u32)>,
    grip: gtk::Box,
    rows: RefCell<HashMap<u32, Row>>,
    seen: Cell<(u32, usize)>,
    drag: RefCell<Option<Drag>>,
    waiting: RefCell<Option<State>>,
    /// Where the pointer took the edge, and how wide the column was.
    pull: Cell<Option<(f64, f64)>>,
}

impl Column {
    pub fn new() -> Self {
        let body = stack(0, "column");
        let mut doors = HashMap::new();
        let mut bar = |kinds: &'static [DoorKind], name: &str| {
            let bar = row(2, name);
            for (i, (name, code, label, act, command)) in kinds.iter().enumerate() {
                if i + 1 == kinds.len() {
                    bar.append(&gtk::Box::builder().hexpand(true).build());
                }
                let icon = Icon::new(*code, 13.0);
                let node = button(&icon, "door", label);
                node.set_widget_name(name);
                node.set_focus_on_click(false);
                node.set_valign(gtk::Align::Center);
                class(&node, "set", *name == "settings");
                node.connect_clicked(move |_| act());
                bar.append(&node);
                doors.insert(*name, Door { node, icon, label: RefCell::new(label.to_string()), command });
            }
            bar
        };
        let (helm, foot) = (bar(HELM, "helm"), bar(FOOT, "foot"));
        let (pins, lane) = (Lane::new(), Lane::new());
        pins.add_css_class("pins");
        for lane in [&pins, &lane] {
            lane.set_accessible_role(gtk::AccessibleRole::TabList);
        }
        let scroll = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).propagate_natural_height(true).child(&lane).build();
        let inside = row(8, "");
        inside.append(&Icon::new(0xE710, 11.0));
        let newtab_text = label("New tab", "");
        inside.append(&newtab_text);
        let newtab = button(&inside, "newtab", "New tab");
        newtab.set_widget_name("newtab");
        newtab.set_focus_on_click(false);
        newtab.connect_clicked(|_| post(Cmd::Newtab));
        let spaces = row(2, "spaces");
        spaces.set_visible(false);
        let rest = gtk::Box::builder().vexpand(true).css_name("rest").build();
        for part in [helm.upcast_ref::<gtk::Widget>(), pins.upcast_ref(), scroll.upcast_ref(), newtab.upcast_ref(), rest.upcast_ref(), spaces.upcast_ref(), foot.upcast_ref()] {
            body.append(part);
        }
        let whole = gtk::Overlay::builder().child(&body).build();
        let grip = gtk::Box::builder().width_request(6).halign(gtk::Align::End).tooltip_text("Drag to change the width").build();
        grip.set_cursor_from_name(Some("ew-resize"));
        grip.set_widget_name("grip");
        whole.add_overlay(&grip);
        let side = Frame::around(&whole, "side");

        let edge = gtk::GestureDrag::new();
        edge.connect_drag_begin(|_, _, _| later(|a| a.ui.column.pull.set(Some((pointer(a).0, facts(|f| f.state.side))))));
        edge.connect_drag_update(|_, _, _| later(|a| pull(a, false)));
        edge.connect_drag_end(|_, _, _| later(|a| pull(a, true)));
        grip.add_controller(edge);
        let twice = gtk::GestureClick::new();
        twice.connect_pressed(|_, n, _, _| {
            if n == 2 {
                later(|a| {
                    a.ui.column.pull.set(None);
                    a.command(Cmd::Width { w: 232.0, done: true });
                });
            }
        });
        grip.add_controller(twice);

        // A click in the column leaves the keys where they were: in the field, on a blank tab.
        let drag = gtk::GestureDrag::new();
        drag.connect_drag_begin(|_, x, y| soon(move |ui| ui.column.pick_up(x, y)));
        drag.connect_drag_update(|gesture, dx, dy| {
            if dx.hypot(dy) >= 5.0 {
                gesture.set_state(gtk::EventSequenceState::Claimed);
                later(move |a| {
                    let at = pointer(a);
                    a.ui.carry_tab(dx, dy, at);
                });
            }
        });
        drag.connect_drag_end(|_, _, _| soon(|ui| ui.drop_tab(true)));
        body.add_controller(drag);
        let click = gtk::GestureClick::builder().button(0).build();
        click.connect_pressed(|click, n, x, y| {
            let which = click.current_button();
            soon(move |ui| ui.column_pressed(which, n, x, y));
        });
        click.connect_released(|click, _, x, y| {
            let which = click.current_button();
            soon(move |ui| {
                let Some(id) = ui.column.tab_at(x, y) else { return };
                match which {
                    1 if facts(|f| id == f.state.active && !f.state.settings && !f.state.blank) => post(Cmd::FieldOpen { mode: super::super::browser::Mode::Address }),
                    1 => post(Cmd::Activate { id }),
                    2 => post(Cmd::Close { id }),
                    _ => {}
                }
            });
        });
        body.add_controller(click);
        let keys = gtk::EventControllerKey::new();
        keys.connect_key_pressed(|_, key, _, state| {
            use gdk::{Key as K, ModifierType as M};
            let (ctrl, shift, alt) = (state.contains(M::CONTROL_MASK), state.contains(M::SHIFT_MASK), state.contains(M::ALT_MASK));
            let Some(id) = super::super::now(|a| a.ui.column.focused()).flatten() else { return glib::Propagation::Proceed };
            match key {
                K::Up | K::Down if ctrl && shift => soon(move |ui| ui.nudge_tab(id, if key == K::Up { -1 } else { 1 })),
                _ if ctrl || alt => return glib::Propagation::Proceed,
                K::Return | K::KP_Enter | K::space => post(Cmd::Activate { id }),
                K::Delete => post(Cmd::Close { id }),
                K::Menu | K::F10 if key == K::Menu || shift => soon(move |ui| ui.menu_for(id, None)),
                K::Down | K::Right => soon(|ui| ui.column.walk(1)),
                K::Up | K::Left => soon(|ui| ui.column.walk(-1)),
                K::Home => soon(|ui| ui.column.walk(isize::MIN)),
                K::End => soon(|ui| ui.column.walk(isize::MAX)),
                _ => return glib::Propagation::Proceed,
            }
            glib::Propagation::Stop
        });
        body.add_controller(keys);
        // Going there with the keyboard brings a hidden column out.
        let focus = gtk::EventControllerFocus::new();
        focus.connect_enter(|_| soon(|ui| if facts(|f| f.state.away()) { ui.slide(true) }));
        focus.connect_leave(|_| soon(|ui| ui.may_leave()));
        body.add_controller(focus);

        Self {
            side,
            body,
            helm,
            foot,
            doors,
            pins,
            lane,
            scroll,
            newtab,
            newtab_text,
            spaces,
            shown_spaces: RefCell::default(),
            grip,
            rows: RefCell::default(),
            seen: Cell::new((0, 0)),
            drag: RefCell::default(),
            waiting: RefCell::default(),
            pull: Cell::new(None),
        }
    }

    pub fn label_doors(&self) {
        for door in self.doors.values() {
            let label = door.label.borrow();
            named(&door.node, &label);
            door.node.set_tooltip_text(Some(&with_key(&label, door.command)));
        }
        self.newtab.set_tooltip_text(Some(&with_key("New tab", "file.newTab")));
    }

    fn relabel(&self, name: &str, text: &str) {
        let door = &self.doors[name];
        if *door.label.borrow() != text {
            door.label.replace(text.into());
            named(&door.node, text);
            door.node.set_tooltip_text(Some(&with_key(text, door.command)));
        }
    }

    pub fn draw(&self, state: &State, icons: bool, out: bool) {
        let right = pref_text("sidebar.position") == "right";
        let (away, tall) = (state.away(), self.side.parent().map_or(0, |p| p.height()) as f64);
        let wide = if icons { 52.0 } else { state.side.round() };
        let x = if right { self.side.parent().map_or(0, |p| p.width()) as f64 - wide } else { 0.0 };
        self.side.fill(Rect { x, y: 0.0, w: wide, h: tall });
        self.side.set_visible(!state.fullscreen);
        class(&self.side, "right", right);
        class(&self.side, "away", away);
        class(&self.side, "out", out);
        self.grip.set_halign(if right { gtk::Align::Start } else { gtk::Align::End });
        self.grip.set_visible(!icons);

        // With icons only everything stands in one line.
        let way = if icons { gtk::Orientation::Vertical } else { gtk::Orientation::Horizontal };
        for bar in [&self.helm, &self.foot, &self.spaces] {
            bar.set_orientation(way);
            bar.set_halign(if icons { gtk::Align::Center } else { gtk::Align::Fill });
            children(bar).filter(|c| c.is::<gtk::Box>()).for_each(|gap| gap.set_visible(!icons));
        }
        self.helm.set_margin_top(if icons { 8 } else { 0 });
        self.helm.set_margin_bottom(if icons { 8 } else { 0 });
        self.newtab_text.set_visible(!icons);
        _ = self.newtab.child().map(|c| c.set_halign(if icons { gtk::Align::Center } else { gtk::Align::Start }));

        let door = |name: &str| &self.doors[name].node;
        let loading = state.front().is_some_and(|t| t.loading);
        door("back").set_sensitive(state.can_back);
        door("forward").set_sensitive(state.can_forward);
        door("reload").set_sensitive(!state.blank);
        for name in ["read", "hide", "beside", "scripts"] {
            door(name).set_sensitive(!state.blank && !state.settings);
        }
        self.doors["reload"].icon.set(if loading { 0xE711 } else { 0xE72C });
        self.relabel("reload", if loading { "Stop" } else { "Reload" });
        self.relabel("fold", if state.fold == "open" { "Hide sidebar" } else { "Show sidebar" });
        self.relabel("blocking", if state.blocking { "Block ads and trackers: on" } else { "Block ads and trackers: off" });
        class(door("blocking"), "on", state.blocking);
        // Fortress always blocks ads, and has something of its own to turn on and off.
        door("blocking").set_visible(!crate::fortress::ON);
        door("scripts").set_visible(crate::fortress::ON);
        self.relabel("scripts", if state.scripts { "Scripts on this site: allowed" } else { "Scripts on this site: blocked" });
        class(door("scripts"), "on", state.scripts);
        class(door("settings"), "on", state.settings);

        self.draw_tabs(state, icons);
        self.draw_spaces(state);
        // The button is above the tabs when that is where they open.
        let top = pref_on("column.newTab.top") || pref_text("tabs.newPlace") == "top";
        let after: &gtk::Widget = if top { self.pins.upcast_ref() } else { self.scroll.upcast_ref() };
        if self.newtab.prev_sibling().as_ref() != Some(after) {
            self.body.reorder_child_after(&self.newtab, Some(after));
        }
        self.newtab.set_margin_top(if top { 0 } else { 2 });
        self.newtab.set_margin_bottom(if top { 2 } else { 0 });
    }

    // ---------- Tabs ----------

    fn draw_tabs(&self, state: &State, icons: bool) {
        let mut rows = self.rows.borrow_mut();
        let focused = rows.iter().find(|r| r.1.root.has_focus()).map(|r| *r.0);
        rows.retain(|id, _| state.tabs.iter().any(|t| t.id == *id));
        let group = state.front().and_then(|t| t.tiled);
        for tab in &state.tabs {
            let row = rows.entry(tab.id).or_insert_with(|| Row::new(tab.id));
            row.draw(tab, state, group, icons);
            row.root.set_focusable(tab.id == state.active || Some(tab.id) == focused);
        }
        let of = |pinned: bool| -> Vec<gtk::Widget> { state.tabs.iter().filter(|t| t.pinned == pinned).map(|t| rows[&t.id].root.clone().upcast()).collect() };
        self.pins.squares(if icons { 32.0 } else if pref_on("sidebar.roomy") { 44.0 } else { 34.0 }, icons);
        // Those that change lists leave the one before they join the other.
        let (pins, loose) = (of(true), of(false));
        for row in rows.values() {
            let home: &gtk::Widget = if pins.contains(row.root.upcast_ref()) { self.pins.upcast_ref() } else { self.lane.upcast_ref() };
            if row.root.parent().is_some_and(|p| &p != home) {
                row.root.unparent();
            }
        }
        self.pins.order(&pins);
        self.lane.order(&loose);
        self.pins.set_margin_bottom(if self.pins.is_empty() { 0 } else { 8 });
        self.lane.settle();
        self.pins.settle();
        let seen = (state.active, state.tabs.len());
        if self.seen.replace(seen) != seen {
            if let Some(row) = rows.get(&state.active) {
                let (row, scroll) = (row.root.clone(), self.scroll.clone());
                // Once it has its place.
                glib::idle_add_local_once(move || {
                    let Some(port) = scroll.child().and_downcast::<gtk::Viewport>() else { return };
                    if row.is_ancestor(&port) && row.is_mapped() {
                        port.scroll_to(&row, None);
                    }
                });
            }
        }
    }

    fn draw_spaces(&self, state: &State) {
        self.spaces.set_visible(state.spaces.len() > 1);
        let now = (state.spaces.clone(), state.space);
        if *self.shown_spaces.borrow() == now {
            return;
        }
        clear(&self.spaces);
        for n in state.spaces.iter().copied() {
            let node = button(&gtk::Label::new(Some(&n.to_string())), "space", &format!("Workspace {n}"));
            node.set_tooltip_text(Some(&format!("Workspace {n} (Alt+{n})")));
            node.set_widget_name(&format!("space-{n}"));
            node.set_focus_on_click(false);
            class(&node, "on", n == state.space);
            node.connect_clicked(move |_| post(Cmd::Space { n: n as u8 }));
            self.spaces.append(&node);
        }
        if state.spaces.len() < 9 {
            let node = button(&gtk::Label::new(Some("+")), "space", "New workspace");
            node.set_tooltip_text(Some(&with_key("New workspace", "space.new")));
            node.set_focus_on_click(false);
            node.connect_clicked(|_| run("space.new"));
            self.spaces.append(&node);
        }
        self.shown_spaces.replace(now);
    }

    fn tab_at(&self, x: f64, y: f64) -> Option<u32> {
        let under = self.body.pick(x, y, gtk::PickFlags::DEFAULT)?;
        std::iter::successors(Some(under), |w| w.parent()).find_map(|w| w.widget_name().strip_prefix("tab-")?.parse().ok())
    }

    fn focused(&self) -> Option<u32> {
        self.rows.borrow().iter().find(|r| r.1.root.has_focus()).map(|r| *r.0)
    }

    fn walk(&self, by: isize) {
        let all: Vec<u32> = facts(|f| f.state.tabs.iter().map(|t| t.id).collect());
        let Some(at) = self.focused().and_then(|id| all.iter().position(|t| *t == id)) else { return };
        let n = all.len() as isize;
        let to = match by {
            isize::MIN => 0,
            isize::MAX => n - 1,
            _ => (at as isize + by).rem_euclid(n),
        };
        if let Some(row) = self.rows.borrow().get(&all[to as usize]) {
            row.root.set_focusable(true);
            row.root.grab_focus();
        }
    }

    // ---------- Moving tabs ----------

    /// Whether something here is in the hand.
    pub fn busy(&self) -> bool {
        self.drag.borrow().as_ref().is_some_and(|d| d.rects.is_some()) || self.pull.get().is_some()
    }

    /// The state to draw now, unless a tab is being carried.
    pub fn wait_for_drag(&self, next: State) -> Option<State> {
        if self.drag.borrow().as_ref().is_some_and(|d| d.rects.is_some()) {
            self.waiting.replace(Some(next));
            return None;
        }
        Some(next)
    }

    fn pick_up(&self, x: f64, y: f64) {
        self.drag.replace(self.tab_at(x, y).map(|id| Drag { id, rects: None, at: 0, to: 0 }));
    }

    #[cfg(feature = "test-door")]
    pub fn told(&self) -> Value {
        let rows = self.rows.borrow();
        facts(|f| f.state.tabs.iter().filter_map(|t| Some(json!({"id": t.id, "shows": rows.get(&t.id)?.title.text().as_str(), "sound": rows.get(&t.id)?.sound.is_visible()}))).collect())
    }
}

/// The column's inner edge changes its width. Two clicks bring the first one back.
fn pull(a: &mut App, done: bool) {
    let Some((x, w)) = a.ui.column.pull.get() else { return };
    let by = pointer(a).0 - x;
    if done {
        a.ui.column.pull.set(None);
    }
    if by != 0.0 {
        a.command(Cmd::Width { w: w + if pref_text("sidebar.position") == "right" { -by } else { by }, done });
    }
}

impl Ui {
    fn column_pressed(&self, which: u32, n: i32, x: f64, y: f64) {
        let tab = self.column.tab_at(x, y);
        match (which, tab) {
            (3, Some(id)) => self.menu_for(id, Some((x, y))),
            (1, None) if n == 2 => {
                // On nothing but the column itself.
                let under = self.column.body.pick(x, y, gtk::PickFlags::DEFAULT);
                if under.is_some_and(|w| w == self.column.body || w.css_name() == "rest" || w == self.column.lane) {
                    post(Cmd::Newtab);
                }
            }
            _ => {}
        }
    }

    /// From the keyboard the menu opens beside the tab, not at the pointer.
    fn menu_for(&self, id: u32, at: Option<(f64, f64)>) {
        let (x, y) = match at {
            Some((x, y)) => {
                let body = place_in(&self.column.body, &self.root);
                (body.x + x, body.y + y)
            }
            None => {
                let r = self.column.rows.borrow().get(&id).map_or(Rect::default(), |r| place_in(&r.root, &self.root));
                (r.x + 12.0, r.y + r.h)
            }
        };
        post(Cmd::Tabmenu { id, x, y });
    }

    fn carry_tab(&self, dx: f64, dy: f64, at: (f64, f64)) {
        let Some(mut drag) = self.column.drag.take() else { return };
        let Some((tab, active, settings, page)) = facts(|f| Some((f.state.tabs.iter().find(|t| t.id == drag.id)?.clone(), f.state.active, f.state.settings, f.state.area))) else { return };
        // Pulled out over the page, the tab becomes a tile there. The host follows the pointer from here.
        let inside = Rect { x: page.x + 6.0, w: page.w - 12.0, ..page }.has(at.0, at.1);
        if inside && !self.out.get() && !settings && !tab.url.is_empty() && tab.id != active {
            self.column.drag.replace(Some(drag));
            self.drop_tab(false);
            return post(Cmd::TileGrab { id: tab.id });
        }
        let lane = if tab.pinned { &self.column.pins } else { &self.column.lane };
        let Some(own) = self.column.rows.borrow().get(&drag.id).map(|r| r.root.clone().upcast::<gtk::Widget>()) else { return };
        let rects = drag.rects.get_or_insert_with(|| {
            lane.hold(Some(&own));
            let all: Vec<_> = children(lane).map(|c| { let r = place_in(&c, lane); (c, r) }).collect();
            drag.at = all.iter().position(|(c, _)| *c == own).unwrap_or(0);
            all
        });
        let (first, last, me) = (rects[0].1, rects[rects.len() - 1].1, rects[drag.at].1);
        let (x, y) = (if tab.pinned { dx } else { 0.0 }, dy.clamp(first.y - me.y, last.y - me.y));
        let far = |r: &Rect| (r.x + r.w / 2.0 - (me.x + me.w / 2.0 + x)).hypot(r.y - (me.y + y));
        drag.to = (0..rects.len()).min_by(|a, b| far(&rects[*a].1).total_cmp(&far(&rects[*b].1))).unwrap_or(drag.at);
        let (from, to, time) = (drag.at, drag.to, if still() { 0.0 } else { 0.25 });
        lane.slide(&own, (x, y), 0.0);
        for (i, (other, r)) in rects.iter().enumerate().filter(|(i, _)| *i != from) {
            let j = if i > from && i <= to { i - 1 } else if i < from && i >= to { i + 1 } else { i };
            lane.slide(other, (rects[j].1.x - r.x, rects[j].1.y - r.y), time);
        }
        self.column.drag.replace(Some(drag));
    }

    pub(super) fn drop_tab(&self, keep: bool) {
        let Some(drag) = self.column.drag.take() else { return };
        let Some(rects) = drag.rects else { return };
        self.column.lane.settle();
        self.column.pins.settle();
        let place = rects.get(drag.to).and_then(|(w, _)| w.widget_name().strip_prefix("tab-")?.parse::<u32>().ok());
        if let Some(next) = self.column.waiting.take() {
            self.take(next);
        }
        if let Some(place) = place.filter(|_| keep && drag.to != drag.at) {
            self.move_tab(drag.id, place);
        }
    }

    /// Moves a tab to the place another has now. Shown at once; the host's state follows.
    fn move_tab(&self, id: u32, place: u32) {
        let to = FACTS.with_borrow_mut(|f| {
            let tabs = &mut f.state.tabs;
            let (from, to) = (tabs.iter().position(|t| t.id == id)?, tabs.iter().position(|t| t.id == place)?);
            let tab = tabs.remove(from);
            tabs.insert(to, tab);
            Some(to)
        });
        if let Some(to) = to {
            self.draw();
            post(Cmd::Move { id, to });
        }
    }

    fn nudge_tab(&self, id: u32, by: isize) {
        let other = facts(|f| {
            let at = f.state.tabs.iter().position(|t| t.id == id)?;
            let other = f.state.tabs.get(at.checked_add_signed(by)?)?;
            (other.pinned == f.state.tabs[at].pinned).then_some(other.id)
        });
        if let Some(other) = other {
            self.move_tab(id, other);
        }
    }
}

/// What the tab you're on says in place of its title, which the page chooses: its site. Plain http, and names that may
/// pass for another, say so always.
fn site_line(tab: &TabState) -> String {
    if tab.host.is_empty() {
        return String::new();
    }
    let open = tab.url.to_ascii_lowercase().starts_with("http:") && !crate::address::is_loopback(&tab.host);
    let odd = tab.host.split('.').any(|part| part.starts_with("xn--"));
    if pref("tabs.address") == json!(false) && !open && !odd { String::new() } else { format!("{}{}", if open { "Not secure: " } else { "" }, tab.host) }
}

impl Row {
    fn new(id: u32) -> Self {
        let mark = gtk::Box::builder().valign(gtk::Align::Center).halign(gtk::Align::Center).build();
        let title = label("", "title");
        title.set_ellipsize(EllipsizeMode::End);
        title.set_hexpand(true);
        let ring = gtk::Spinner::builder().valign(gtk::Align::Center).visible(false).build();
        let speaker = Icon::new(0xE767, 11.0);
        let sound = button(&speaker, "sound", "Mute");
        sound.set_valign(gtk::Align::Center);
        sound.connect_clicked(move |_| post(Cmd::Mute { id }));
        let inner = row(8, "");
        for part in [mark.upcast_ref::<gtk::Widget>(), title.upcast_ref(), ring.upcast_ref(), sound.upcast_ref()] {
            inner.append(part);
        }
        let cross = button(&Icon::new(0xE8BB, 8.0), "cross", "Close");
        cross.set_tooltip_text(Some("Close"));
        cross.set_widget_name(&format!("close-{id}"));
        (cross.set_halign(gtk::Align::End), cross.set_valign(gtk::Align::Center));
        cross.connect_clicked(move |_| post(Cmd::Close { id }));
        for small in [&sound, &cross] {
            // For the pointer: with the keyboard, Delete closes the tab that has focus.
            small.set_focus_on_click(false);
            small.set_focusable(false);
        }
        let root = gtk::Overlay::builder().child(&inner).css_classes(["tab"]).accessible_role(gtk::AccessibleRole::Tab).build();
        root.add_overlay(&cross);
        root.set_widget_name(&format!("tab-{id}"));
        let words: Rc<RefCell<(String, String)>> = Rc::default();
        let pointer = gtk::EventControllerMotion::new();
        let (t, w) = (title.clone(), words.clone());
        let (t2, w2, s2) = (title.clone(), words.clone(), ring.clone());
        pointer.connect_enter(move |_, _, _| {
            // Room for the cross.
            t.set_margin_end(20);
            t.set_text(&w.borrow().0);
        });
        pointer.connect_leave(move |_| {
            _ = &s2;
            t2.set_margin_end(0);
            let words = w2.borrow();
            t2.set_text(if words.1.is_empty() { &words.0 } else { &words.1 });
        });
        root.add_controller(pointer.clone());
        Self { root, inner, mark, title, ring, sound, speaker, cross, words, pointer, look: RefCell::default() }
    }

    fn draw(&self, tab: &TabState, state: &State, group: Option<u32>, icons: bool) {
        let live = tab.id == state.active && !state.settings;
        let set = |name: &str, on: bool| class(&self.root, name, on);
        set("live", live);
        set("asleep", tab.asleep);
        set("private", tab.private);
        set("tiled", tab.tiled.is_some());
        set("near", tab.tiled.is_some() && tab.tiled == group);
        self.root.update_state(&[gtk::accessible::State::Selected(Some(live))]);
        let title = [tab.title.as_str(), tab.host.strip_prefix("www.").unwrap_or(&tab.host), &tab.url, "New tab"].into_iter().find(|t| !t.is_empty()).unwrap_or("").to_string();
        let site = if live { site_line(tab) } else { String::new() };
        let mut spoken = title.clone();
        for (word, on) in [(site.as_str(), !site.is_empty()), ("pinned", tab.pinned), ("private", tab.private), ("tiled", tab.tiled.is_some()), ("muted", tab.muted), ("playing sound", tab.audible && !tab.muted), ("loading", tab.loading), ("asleep", tab.asleep)] {
            if on {
                spoken += &format!(", {word}");
            }
        }
        named(&self.root, &spoken);
        self.root.set_tooltip_text(Some(&if tab.host.is_empty() { title.clone() } else { format!("{title}\n{}", tab.host) }));
        self.title.set_text(if site.is_empty() || self.pointer.contains_pointer() { &title } else { &site });
        self.words.replace((title, site));

        let small = icons || tab.pinned;
        self.title.set_visible(!small);
        self.cross.set_visible(!small);
        self.inner.set_halign(if small { gtk::Align::Center } else { gtk::Align::Fill });
        self.ring.set_visible(tab.loading);
        self.ring.set_spinning(tab.loading);
        self.mark.set_visible(!(small && tab.loading));
        self.sound.set_visible(!small && (tab.audible || tab.muted));
        self.speaker.set(if tab.muted { 0xE74F } else { 0xE767 });
        self.sound.set_tooltip_text(Some(if tab.muted { "Unmute" } else { "Mute" }));

        let size = if tab.pinned || icons { 16 } else if pref_on("sidebar.roomy") { 17 } else { 15 };
        let look = format!("{size} {} {} {} {}", tab.private, tab.host, pref_text("glyph"), tab.icon.as_deref().unwrap_or(""));
        if *self.look.borrow() != look {
            clear(&self.mark);
            let mark = if tab.private {
                Icon::new(0xE727, 12.0).upcast()
            } else if tab.url.is_empty() {
                Icon::new(0xE721, 12.0).upcast()
            } else {
                mark_of(tab.icon.as_deref(), &tab.host, size)
            };
            mark.set_size_request(size, size);
            mark.add_css_class("mark");
            self.mark.append(&mark);
            self.look.replace(look);
        }
    }
}
