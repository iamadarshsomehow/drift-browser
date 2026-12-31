//! Settings, drawn from data/settings.json: only what the host has built, plus the rows needed to place it. The whole page
//! is made when it opens and gone when it closes.

mod controls;

use super::{
    parts::{Clamp, Icon},
    *,
};
use controls::{control, note, Made};
pub use controls::{PRESETS, SWATCHES};
use std::rc::Rc;

#[derive(Clone, Deserialize)]
struct Group {
    id: String,
    page: String,
    title: String,
}

#[derive(Clone, Deserialize)]
pub struct Setting {
    id: String,
    group: String,
    title: String,
    detail: String,
    more: String,
    keys: Vec<String>,
    within: String,
    adv: bool,
    find: bool,
    kind: String,
}

/// The pages in their three blocks: name, title and icon.
const PAGES: [&[(&str, &str, u32)]; 3] = [
    &[("general", "General", 0xE713), ("appearance", "Appearance", 0xE771), ("themes", "Themes", 0xE8B9), ("tabs", "Tabs", 0xE7C4), ("browsing", "Browsing", 0xE774), ("spaces", "Spaces & Pins", 0xE81E)],
    &[("passwords", "Passwords", 0xE8D7), ("privacy", "Privacy", 0xE72E), ("extensions", "Extensions", 0xEA86), ("keyboard", "Keyboard & Mouse", 0xE765)],
    &[("about", "About", 0xE946)],
];
fn page_info(name: &str) -> (&'static str, &'static str, u32) {
    *PAGES.iter().flat_map(|b| b.iter()).find(|p| p.0 == name).unwrap_or(&PAGES[0][0])
}

fn icon_of(id: &str) -> Option<u32> {
    Some(match id {
        // Groups
        "browser" | "links" => 0xE774, "downloads" => 0xE896, "theme" | "look" => 0xE793, "window" | "layout.cards" => 0xE737, "tablook" => 0xE8D2, "motion" | "motion.extras" => 0xE945, "themes" => 0xE8B9,
        "newtabs" => 0xE710, "closing" => 0xE711, "memory" | "tabs.sleep" => 0xE708, "tabbar" | "tabs.marks" => 0xE8FD, "search" => 0xE721, "video" => 0xE786, "pages" => 0xE8A1, "opening" | "field.top" => 0xE751,
        "tiles" | "glyph" => 0xE8A9, "marks" => 0xE728, "blocking" => 0xEA18, "clear" => 0xE74D, "shortcuts" => 0xE765, "mouse" => 0xE962, "updates" => 0xE72C,
        // Rows
        "quit.confirm" => 0xE7E8, "downloads.folder" => 0xE8B7, "tabs.layout" => 0xE90C, "sidebar.hides" => 0xE8A0,
        "fold.loadingLine" => 0xE8E3, "sidebar.roomy" => 0xE8E9, "tabs.highContrast" => 0xE8DD, "tabs.newPlace" => 0xE89F, "tabs.closeGoesBack" => 0xE7A7, "tabs.lazy" => 0xE823,
        "tabs.close.after" => 0xE916, "search.shift" => 0xE752, "search.suggest" | "pageZoom" => 0xE8A3, "search.keywords" | "field.extras" => 0xE8AC,
        "newtab.floating" => 0xE8A7, "start.fresh" => 0xE706, "sites.keep" => 0xED1A, "privacy.clickIDs" => 0xE8C6, "privacy.gpc" => 0xE7B3, "privacy.httpsFirst" => 0xE72E,
        "clear.history" => 0xE81C, "clear.cookies" => 0xE77B, "clear.cache" => 0xEDA2,
        _ => return None,
    })
}

fn built(id: &str) -> bool {
    facts(|f| f.built.contains(id))
}
/// Whether a dependent row counts just now.
fn applies(id: &str) -> bool {
    match id {
        "sidebar.roomy" => !pref_on("sidebar.icons"),
        "tabs.newAfterCurrent" => pref_text("tabs.newPlace") == "next",
        _ => true,
    }
}
fn same(a: &Option<String>, b: &Option<String>) -> bool {
    a.as_deref().unwrap_or("").eq_ignore_ascii_case(b.as_deref().unwrap_or(""))
}

/// Words that name a shortcut name the one it has now.
fn rekeyed(text: &str) -> String {
    let moved: Vec<(String, String)> = facts(|f| {
        f.keys.iter().filter(|k| k.default.is_some() && k.keys != k.default).map(|k| (k.default.clone().unwrap_or_default(), k.keys.clone().unwrap_or(format!("“{}”", k.title)))).collect()
    });
    let part = |c: char| c.is_alphanumeric() || c == '+';
    let (mut out, mut rest) = (String::new(), text);
    while let Some(at) = rest.find("Ctrl+").into_iter().chain(rest.find("Alt+")).min() {
        let end = rest[at..].find(|c| !part(c)).map_or(rest.len(), |n| at + n);
        let key = &rest[at..end];
        out += &rest[..at];
        out += moved.iter().find(|m| m.0 == key).map_or(key, |m| &m.1);
        rest = &rest[end..];
    }
    out + rest
}

/// Brings one part of the page up to date.
type Update = Box<dyn Fn()>;

pub struct Panel {
    pub root: gtk::Box,
    rail: gtk::Box,
    head: gtk::Label,
    find: gtk::Text,
    hint: gtk::Label,
    list: gtk::Box,
    rows: Vec<(&'static str, gtk::Button, gtk::Label)>,
    lines: Vec<gtk::Separator>,
    title: gtk::Box,
    body: gtk::Box,
    scroll: gtk::ScrolledWindow,
    groups: Vec<Group>,
    items: Vec<Setting>,
    live: RefCell<Vec<Update>>,
    page: RefCell<String>,
    query: RefCell<String>,
    opened: RefCell<HashSet<String>>,
    scrolls: RefCell<HashMap<String, f64>>,
    /// The commands there were when the page was drawn.
    commands: Cell<usize>,
    across: Cell<bool>,
    typed: Cell<u32>,
}

/// A small field with a picture before it.
fn seek(hint: &str, class: &str) -> (gtk::Box, gtk::Text) {
    let whole = row(7, class);
    whole.add_css_class("seek");
    whole.append(&Icon::new(0xE721, 11.0));
    let text = gtk::Text::builder().hexpand(true).placeholder_text(hint).build();
    named(&text, hint);
    whole.append(&text);
    let click = gtk::GestureClick::new();
    let to = text.clone();
    click.connect_pressed(move |_, _, _, _| if !to.has_focus() { _ = to.grab_focus() });
    whole.add_controller(click);
    (whole, text)
}
fn heading(text: &str, code: u32) -> gtk::Box {
    let all = row(6, "above");
    all.append(&Icon::new(code, 11.0));
    all.append(&label(&text.to_uppercase(), ""));
    all
}
fn section(parts: &[&gtk::Widget]) -> gtk::Widget {
    let all = stack(8, "");
    parts.iter().for_each(|p| all.append(*p));
    all.upcast()
}
fn card(rows: impl IntoIterator<Item = gtk::Widget>) -> gtk::Box {
    let all = stack(0, "group");
    all.set_overflow(gtk::Overflow::Hidden);
    rows.into_iter().for_each(|r| all.append(&r));
    all
}

impl Panel {
    pub fn new() -> Self {
        let all = super::super::browser::settings();
        let groups: Vec<Group> = serde_json::from_value(all["groups"].clone()).unwrap_or_default();
        let items: Vec<Setting> = serde_json::from_value(all["items"].clone()).unwrap_or_default();

        let root = row(0, "settings");
        root.set_accessible_role(gtk::AccessibleRole::Region);
        named(&root, "Settings");
        let rail = stack(0, "rail");
        let head = label("Settings", "head");
        rail.append(&head);
        let (seek, find) = seek("Find a setting", "");
        find.set_widget_name("find-setting");
        let hint = label("Ctrl+F", "key");
        seek.append(&hint);
        seek.set_margin_bottom(10);
        rail.append(&seek);
        let list = stack(2, "pages");
        let (mut rows, mut lines) = (vec![], vec![]);
        for (i, block) in PAGES.iter().enumerate() {
            if i > 0 {
                let line = gtk::Separator::new(gtk::Orientation::Horizontal);
                list.append(&line);
                lines.push(line);
            }
            for (name, title, code) in block.iter() {
                let inside = row(9, "");
                let icon = Icon::new(*code, 13.0);
                icon.set_size_request(16, -1);
                inside.append(&icon);
                let text = label(title, "");
                text.set_hexpand(true);
                inside.append(&text);
                let count = label("", "count");
                count.set_valign(gtk::Align::Center);
                inside.append(&count);
                let node = button(&inside, "pagerow", title);
                node.set_widget_name(&format!("page-{name}"));
                node.connect_clicked(move |_| soon(move |ui| ui.with_panel(|p| p.go(name))));
                list.append(&node);
                rows.push((*name, node, count));
            }
        }
        let pages = gtk::ScrolledWindow::builder().child(&list).propagate_natural_height(true).build();
        rail.append(&pages);
        root.append(&rail);

        let main = stack(0, "main");
        main.set_hexpand(true);
        let title = row(10, "");
        title.set_hexpand(true);
        let top = row(10, "headline");
        top.append(&title);
        let done = button(&Icon::new(0xE711, 13.0), "door", "Close Settings");
        done.set_tooltip_text(Some("Done (Esc)"));
        done.set_valign(gtk::Align::Center);
        done.connect_clicked(|_| post(Cmd::SettingsClose));
        top.append(&done);
        main.append(&Clamp::new(648, &top));
        let body = stack(22, "body");
        let scroll = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).child(&Clamp::new(648, &body)).build();
        if let Some(port) = scroll.child().and_downcast::<gtk::Viewport>() {
            port.set_scroll_to_focus(true);
        }
        main.append(&scroll);
        root.append(&main);

        find.connect_changed(|_| {
            soon(|ui| {
                ui.with_panel(|p| {
                    let n = p.typed.get() + 1;
                    p.typed.set(n);
                    let wait = if p.find.text().trim().is_empty() { 0 } else { 120 };
                    super::super::after(wait, move |a| a.ui.with_panel(|p| if p.typed.get() == n { p.search() }));
                })
            })
        });
        let keys = gtk::EventControllerKey::new();
        keys.connect_key_pressed(|_, key, _, _| {
            if key != gdk::Key::Escape {
                return glib::Propagation::Proceed;
            }
            soon(|ui| ui.with_panel(|p| if p.find.text().is_empty() { post(Cmd::SettingsClose) } else { p.find.set_text("") }));
            glib::Propagation::Stop
        });
        root.add_controller(keys);
        let panel = Self {
            root,
            rail,
            head,
            find,
            hint,
            list,
            rows,
            lines,
            title,
            body,
            scroll,
            groups,
            items,
            live: RefCell::default(),
            page: RefCell::new("general".into()),
            query: RefCell::default(),
            opened: RefCell::default(),
            scrolls: RefCell::default(),
            commands: Cell::new(0),
            across: Cell::new(false),
            typed: Cell::new(0),
        };
        panel.render(None);
        panel
    }

    /// In a narrow window the list of pages lies across the top.
    pub fn fit(&self, width: f64) {
        let across = width < 600.0;
        if self.across.replace(across) != across {
            self.root.set_orientation(if across { gtk::Orientation::Vertical } else { gtk::Orientation::Horizontal });
            self.list.set_orientation(if across { gtk::Orientation::Horizontal } else { gtk::Orientation::Vertical });
            self.head.set_visible(!across);
            class(&self.rail, "across", across);
            self.render(None);
        }
        self.rail.set_size_request(if across { -1 } else { 196 }, -1);
        _ = self.scroll.parent().map(|m| m.set_margin_top(if across { 10 } else { 18 }));
    }

    pub fn focus(&self) {
        if !has_focus(&self.root) {
            self.find.grab_focus();
        }
    }

    pub fn find(&self) {
        self.find.grab_focus();
        self.find.select_region(0, -1);
    }

    fn search(&self) {
        let now = self.find.text().trim().to_string();
        if *self.query.borrow() != now {
            self.query.replace(now);
            self.render(None);
        }
    }

    pub fn go(&self, name: &str) {
        self.go_to(name, None);
    }

    fn go_to(&self, name: &str, lit: Option<&str>) {
        self.keep_place();
        self.page.replace(page_info(name).0.into());
        self.query.replace(String::new());
        self.find.set_text("");
        self.render(lit);
    }

    fn keep_place(&self) {
        if self.query.borrow().is_empty() {
            self.scrolls.borrow_mut().insert(self.page.borrow().clone(), self.scroll.vadjustment().value());
        }
    }

    pub fn changed(&self) {
        if facts(|f| f.keys.len()) != self.commands.get() {
            return self.render(None);
        }
        self.live.borrow().iter().for_each(|update| update());
    }

    // ---------- What is there ----------

    fn page_of(&self, item: &Setting) -> &str {
        self.groups.iter().find(|g| g.id == item.group).map_or("", |g| &g.page)
    }
    fn lines_of(&self, item: &Setting) -> Vec<Setting> {
        self.items.iter().filter(|i| i.within == item.id && built(&i.id)).cloned().collect()
    }
    fn drawn(&self, item: &Setting) -> bool {
        item.within.is_empty() && !item.find && (built(&item.id) || !self.lines_of(item).is_empty())
    }
    fn has(&self, page: &str) -> bool {
        page == "keyboard" && facts(|f| !f.keys.is_empty()) || self.items.iter().any(|i| self.page_of(i) == page && self.drawn(i))
    }

    /// The settings that fit every word typed. One letter has to start a word.
    fn hits(&self, query: &str) -> Vec<Setting> {
        let query = query.to_lowercase();
        let mut found: Vec<Setting> = vec![];
        for item in self.items.iter().filter(|i| built(&i.id)) {
            let group = self.groups.iter().find(|g| g.id == item.group);
            let hay = [item.title.as_str(), &item.detail, &item.more, group.map_or("", |g| &g.title), page_info(self.page_of(item)).1].join(" ").to_lowercase();
            let fits = |w: &str| if w.chars().count() == 1 { hay.split(|c: char| !c.is_alphanumeric()).any(|h| h.starts_with(w)) } else { hay.contains(w) };
            if !query.split_whitespace().all(fits) {
                continue;
            }
            // A line whose row was found too is drawn there already; found alone, its row stands for it.
            let row = self.items.iter().find(|i| i.id == item.within).unwrap_or(item);
            if !found.iter().any(|f| f.id == row.id) && applies(&row.id) {
                found.push(row.clone());
            }
        }
        found
    }

    fn render(&self, lit: Option<&str>) {
        self.live.borrow_mut().clear();
        self.commands.set(facts(|f| f.keys.len()));
        let query = self.query.borrow().clone();
        let found = if query.is_empty() { vec![] } else { self.hits(&query) };
        if !self.has(&self.page.borrow()) {
            self.page.replace(self.rows.iter().map(|r| r.0).find(|n| self.has(n)).unwrap_or("general").into());
        }
        let page = self.page.borrow().clone();
        for (name, node, count) in &self.rows {
            let n = found.iter().filter(|i| self.page_of(i) == *name).count();
            node.set_visible(self.has(name));
            class(node, "on", query.is_empty() && *name == page);
            class(node, "none", !query.is_empty() && n == 0);
            count.set_text(&n.to_string());
            count.set_visible(n > 0);
        }
        for (line, block) in self.lines.iter().zip(&PAGES[1..]) {
            line.set_visible(!self.across.get() && block.iter().any(|p| self.has(p.0)));
        }
        self.hint.set_visible(self.find.text().is_empty());

        clear(&self.title);
        clear(&self.body);
        if query.is_empty() {
            let (_, title, code) = page_info(&page);
            self.title.append(&Icon::new(code, 16.0));
            self.title.append(&label(title, ""));
            self.page_body(&page, lit).iter().for_each(|p| self.body.append(p));
        } else {
            let said = label(&format!("Settings matching “{query}”"), "");
            said.set_ellipsize(gtk::pango::EllipsizeMode::End);
            self.title.append(&said);
            self.results(&found).iter().for_each(|p| self.body.append(p));
        }
        self.live.borrow().iter().for_each(|update| update());

        let to = if query.is_empty() { self.scrolls.borrow().get(&page).copied().unwrap_or(0.0) } else { 0.0 };
        let (scroll, lit) = (self.scroll.clone(), lit.map(|l| format!("setting-{l}")));
        glib::idle_add_local_once(move || {
            scroll.vadjustment().set_value(to);
            let Some(name) = lit else { return };
            fn look(w: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
                if w.widget_name() == name { Some(w.clone()) } else { children(w).find_map(|c| look(&c, name)) }
            }
            if let Some(row) = look(scroll.upcast_ref(), &name) {
                if let Some(port) = scroll.child().and_downcast::<gtk::Viewport>() {
                    port.scroll_to(&row, None);
                }
                glib::timeout_add_local_once(Duration::from_millis(1400), move || row.remove_css_class("lit"));
            }
        });
    }

    fn on_change(&self, update: impl Fn() + 'static) {
        self.live.borrow_mut().push(Box::new(update));
    }

    fn page_body(&self, page: &str, lit: Option<&str>) -> Vec<gtk::Widget> {
        let mine: Vec<&Setting> = self.items.iter().filter(|i| self.page_of(i) == page).collect();
        let mut parts = vec![];
        if page == "about" {
            parts.push(about());
        }
        let draw = |rows: Vec<&&Setting>| card(rows.into_iter().map(|i| self.row(i, lit)).collect::<Vec<_>>());
        for group in self.groups.iter().filter(|g| g.page == page) {
            let rows: Vec<_> = mine.iter().filter(|i| i.group == group.id && !i.adv && self.drawn(i)).collect();
            if !rows.is_empty() {
                parts.push(section(&[heading(&group.title, icon_of(&group.id).unwrap_or(0xE713)).upcast_ref(), draw(rows).upcast_ref()]));
            }
        }
        if page == "keyboard" {
            let single: Vec<_> = mine.iter().filter(|i| i.find && built(&i.id)).collect();
            let (top, shortcuts) = (heading("Shortcuts", 0xE765), self.shortcuts());
            if single.is_empty() {
                parts.push(section(&[top.upcast_ref(), &shortcuts]));
            } else {
                parts.push(section(&[top.upcast_ref(), draw(single).upcast_ref(), &shortcuts]));
            }
        }
        let rare: Vec<_> = self.groups.iter().filter(|g| g.page == page).flat_map(|g| mine.iter().filter(|i| i.group == g.id && i.adv && self.drawn(i))).collect();
        if !rare.is_empty() {
            let ids: Vec<String> = rare.iter().map(|i| i.id.clone()).collect();
            let body = draw(rare);
            let open = self.opened.borrow().contains(page);
            body.set_visible(open);
            let inside = heading("Advanced", 0xE76C);
            inside.remove_css_class("above");
            let count = label("", "quiet");
            inside.append(&count);
            let fold = button(&inside, "above", "Advanced");
            fold.set_halign(gtk::Align::Start);
            fold.set_widget_name("advanced");
            fold.update_state(&[gtk::accessible::State::Expanded(Some(open))]);
            let turn = |fold: &gtk::Button, open: bool| {
                if let Some(arrow) = fold.child().and_then(|c| c.first_child()).and_downcast::<Icon>() {
                    arrow.set(if open { 0xE70D } else { 0xE76C });
                }
            };
            turn(&fold, open);
            let (what, page) = (body.clone(), page.to_string());
            fold.connect_clicked(move |fold| {
                let open = !what.get_visible();
                what.set_visible(open);
                turn(fold, open);
                fold.update_state(&[gtk::accessible::State::Expanded(Some(open))]);
                let page = page.clone();
                soon(move |ui| ui.with_panel(|p| _ = if open { p.opened.borrow_mut().insert(page) } else { p.opened.borrow_mut().remove(&page) }));
            });
            self.on_change(move || count.set_text(&ids.iter().filter(|i| applies(i)).count().to_string()));
            parts.push(section(&[fold.upcast_ref(), body.upcast_ref()]));
        }
        parts
    }

    fn results(&self, found: &[Setting]) -> Vec<gtk::Widget> {
        if found.is_empty() {
            return vec![card([words("No setting called that. Try other words, like dark, tabs or video", "quiet").upcast()]).upcast()];
        }
        let mut parts = vec![];
        for group in &self.groups {
            let rows: Vec<&Setting> = found.iter().filter(|i| i.group == group.id).collect();
            let Some(first) = rows.first() else { continue };
            let (page, title, _) = page_info(&group.page);
            let top = heading(&format!("{title}  ›  {}", group.title), icon_of(&group.id).unwrap_or(0xE713));
            top.remove_css_class("above");
            top.append(&Icon::new(0xE72A, 9.0));
            let goto = button(&top, "above", &format!("Open {title} at {}", group.title));
            goto.set_halign(gtk::Align::Start);
            let (id, rare) = (first.id.clone(), first.adv);
            goto.connect_clicked(move |_| {
                let id = id.clone();
                soon(move |ui| {
                    ui.with_panel(|p| {
                        if rare {
                            p.opened.borrow_mut().insert(page.into());
                        }
                        p.go_to(page, Some(&id));
                    })
                });
            });
            parts.push(section(&[goto.upcast_ref(), card(rows.into_iter().map(|i| self.row(i, None)).collect::<Vec<_>>()).upcast_ref()]));
        }
        parts
    }

    // ---------- Rows ----------

    fn row(&self, item: &Setting, lit: Option<&str>) -> gtk::Widget {
        let own = built(&item.id);
        let title = rekeyed(&item.title);
        let (detail, more) = (rekeyed(&item.detail), rekeyed(&item.more));
        let Made { node, after, detail: says_now, update } = if own { control(item, &title) } else { Made::none() };
        let wide = own && item.kind == "wide";
        let whole = stack(0, "setting");
        whole.set_widget_name(&format!("setting-{}", item.id));
        whole.set_accessible_role(gtk::AccessibleRole::Group);
        named(&whole, &title);
        class(&whole, "lit", lit == Some(&item.id));
        let top = row(12, "");
        let tile = row(0, "tile");
        tile.set_valign(gtk::Align::Center);
        let icon = Icon::new(icon_of(&item.id).or_else(|| icon_of(&item.group)).unwrap_or(0xE713), 13.0);
        icon.set_hexpand(true);
        tile.append(&icon);
        // Its child's wish for room isn't its own.
        tile.set_hexpand(false);
        top.append(&tile);
        let text = stack(2, "");
        text.set_hexpand(true);
        text.set_valign(gtk::Align::Center);
        let name = row(5, "");
        let named_label = words(&title, "");
        name.append(&named_label);
        let says = words("", "detail");
        text.append(&name);
        text.append(&says);
        // A row that only holds others says nothing of its own: its words cover lines that aren't here.
        if own && !more.is_empty() {
            let extra = words(&more, "detail");
            extra.set_visible(false);
            let info = button(&Icon::new(0xE946, 12.0), "info", &format!("More about {title}"));
            info.set_valign(gtk::Align::Center);
            info.set_tooltip_text(Some(&more));
            let shown = extra.clone();
            info.connect_clicked(move |info| {
                shown.set_visible(!shown.get_visible());
                class(info, "on", shown.get_visible());
            });
            name.append(&info);
            text.append(&extra);
        }
        top.append(&text);
        whole.append(&top);
        let under = |node: &gtk::Widget| {
            node.set_margin_top(10);
            node.set_margin_start(38);
            whole.append(node);
        };
        match node {
            Some(node) if wide => under(&node),
            Some(node) => {
                node.set_valign(gtk::Align::Center);
                top.append(&node);
            }
            None => {}
        }
        after.iter().for_each(under);
        let lines: Vec<_> = self
            .lines_of(item)
            .into_iter()
            .map(|line| {
                let made = control(&line, &line.title);
                let node = row(10, "lesser");
                node.set_tooltip_text(Some(&line.detail));
                let text = words(&line.title, "");
                text.set_hexpand(true);
                node.append(&text);
                if let Some(control) = &made.node {
                    control.set_valign(gtk::Align::Center);
                    node.append(control);
                }
                under(node.upcast_ref());
                (line.id, node, made.update)
            })
            .collect();
        let (id, me) = (item.id.clone(), whole.clone());
        self.on_change(move || {
            me.set_visible(applies(&id));
            update();
            note(&says, if own { says_now().unwrap_or_else(|| detail.clone()) } else { String::new() });
            for (id, node, update) in &lines {
                node.set_visible(applies(id));
                update();
            }
        });
        whole.upcast()
    }

    // ---------- Shortcuts ----------

    fn shortcuts(&self) -> gtk::Widget {
        let whole = stack(18, "shortcuts");
        let (seek, hunt) = seek("Search commands or keys", "hunt");
        whole.append(&seek);
        let none = card([label("No command called that, or on that key", "quiet").upcast()]);
        none.set_visible(false);
        whole.append(&none);
        let commands: Vec<(String, String, String, Option<String>)> = facts(|f| f.keys.iter().map(|k| (k.id.clone(), k.title.clone(), k.group.clone(), k.default.clone())).collect());
        let mut kinds: Vec<(gtk::Box, Vec<(String, String, gtk::Box)>)> = vec![];
        let mut last = String::new();
        for (id, title, group, default) in commands {
            if group != last || kinds.is_empty() {
                let kind = stack(6, "");
                kind.append(&label(&group, "kindname"));
                kind.append(&card([]));
                whole.append(&kind);
                kinds.push((kind, vec![]));
                last = group.clone();
            }
            let line = row(16, "command");
            let text = words(&title, "");
            text.set_hexpand(true);
            line.append(&text);
            line.append(&self.key_box(&id, &title, default));
            let (kind, rows) = kinds.last_mut().expect("one was just added");
            _ = kind.last_child().and_downcast::<gtk::Box>().map(|c| c.append(&line));
            rows.push((id, format!("{title} {group}").to_lowercase(), line));
        }
        let all = button(&label("Reset All to Defaults", ""), "pill", "Reset All to Defaults");
        all.set_halign(gtk::Align::Start);
        all.connect_clicked(|_| {
            for id in facts(|f| f.keys.iter().filter(|k| !same(&k.keys, &k.default)).map(|k| k.id.clone()).collect::<Vec<_>>()) {
                post(Cmd::Bind { id, keys: None });
            }
        });
        whole.append(&all);
        let words = hunt.clone();
        self.on_change(move || all.set_visible(words.text().is_empty() && facts(|f| f.keys.iter().any(|k| !same(&k.keys, &k.default)))));
        hunt.connect_changed(move |hunt| {
            let typed = hunt.text().trim().to_lowercase();
            let key = typed.replace(' ', "");
            let mut any = false;
            for (kind, rows) in &kinds {
                let mut some = false;
                for (id, words, line) in rows {
                    let held = facts(|f| f.keys.iter().find(|k| k.id == *id).and_then(|k| k.keys.clone()).unwrap_or_default().to_lowercase());
                    let fits = words.contains(&typed) || !key.is_empty() && held.contains(&key);
                    line.set_visible(fits);
                    some |= fits;
                }
                kind.set_visible(some);
                any |= some;
            }
            none.set_visible(!any);
            soon(|ui| ui.refresh());
        });
        whole.upcast()
    }

    fn key_box(&self, id: &str, title: &str, default: Option<String>) -> gtk::Box {
        let all = row(4, "");
        let reset = button(&Icon::new(0xE7A7, 10.0), "remove", &format!("Reset {title}"));
        reset.set_valign(gtk::Align::Center);
        reset.set_tooltip_text(Some(&format!("Back to {}", default.unwrap_or("none".into()))));
        let which = id.to_string();
        reset.connect_clicked(move |_| post(Cmd::Bind { id: which.clone(), keys: None }));
        let text = gtk::Label::new(None);
        let node = button(&text, "keybox", title);
        node.set_tooltip_text(Some("Click, then press the new shortcut. Escape stops"));
        node.set_widget_name(&format!("key-{id}"));
        let which = id.to_string();
        node.connect_clicked(move |_| {
            let id = which.clone();
            FACTS.with_borrow_mut(|f| {
                let stops = f.recording.as_ref().is_some_and(|r| r.id == id);
                f.recording = (!stops).then(|| Recording { id, note: String::new(), taking: None });
            });
            soon(|ui| ui.refresh());
        });
        let which = id.to_string();
        let focus = gtk::EventControllerFocus::new();
        focus.connect_leave(move |_| {
            let id = which.clone();
            soon(move |ui| {
                if FACTS.with_borrow_mut(|f| f.recording.take_if(|r| r.id == id).is_some()) {
                    ui.refresh();
                }
            });
        });
        node.add_controller(focus);
        all.append(&reset);
        all.append(&node);
        let (id, title) = (id.to_string(), title.to_string());
        self.on_change(move || {
            let (held, default, listens) = facts(|f| {
                let key = f.keys.iter().find(|k| k.id == id);
                let listens = f.recording.as_ref().filter(|r| r.id == id).map(|r| match &r.taking {
                    Some((_, by)) => format!("Used by {by}: press again"),
                    None if !r.note.is_empty() => r.note.clone(),
                    None => "Type a shortcut".into(),
                });
                (key.and_then(|k| k.keys.clone()), key.and_then(|k| k.default.clone()), listens)
            });
            let own = !same(&held, &default);
            class(&node, "on", listens.is_some());
            class(&node, "own", own);
            reset.set_opacity(if own { 1.0 } else { 0.0 });
            reset.set_sensitive(own);
            let says = listens.unwrap_or_else(|| held.unwrap_or("None".into()));
            named(&node, &format!("{title}: {says}"));
            text.set_text(&says);
        });
        all
    }

    /// A key pressed while a shortcut is being typed.
    pub fn record(&self, name: &str, held: gdk::ModifierType) {
        use gdk::ModifierType as M;
        let (ctrl, alt, shift, meta) = (held.contains(M::CONTROL_MASK), held.contains(M::ALT_MASK), held.contains(M::SHIFT_MASK), held.intersects(M::SUPER_MASK | M::META_MASK));
        let combo = crate::keys::Combo::new(ctrl, alt, shift, name).to_string();
        let mut bound = None;
        FACTS.with_borrow_mut(|f| {
            let Some(r) = &mut f.recording else { return };
            let id = r.id.clone();
            let owner = f.keys.iter().find(|k| k.id != id && k.keys.as_deref().is_some_and(|h| h.eq_ignore_ascii_case(&combo))).map(|k| (k.id.clone(), k.title.clone()));
            if ["Escape", "Tab"].contains(&name) && !ctrl && !alt && !meta {
                f.recording = None;
            } else if let Some(no) = refusal(name, &combo, ctrl, alt, meta) {
                (r.note, r.taking) = (no.into(), None);
            } else if owner.is_some() && r.taking.as_ref().map(|t| &t.0) != owner.as_ref().map(|o| &o.0) {
                (r.note, r.taking) = (String::new(), owner);
            } else {
                bound = Some(Cmd::Bind { id, keys: Some(combo) });
                f.recording = None;
            }
        });
        _ = bound.map(post);
        self.changed();
        // What it said about the last key goes after a while.
        super::super::after(1400, |a| {
            FACTS.with_borrow_mut(|f| _ = f.recording.as_mut().map(|r| r.note.clear()));
            a.ui.refresh();
        });
    }
}

/// Why a key can't be a shortcut.
fn refusal(name: &str, combo: &str, ctrl: bool, alt: bool, meta: bool) -> Option<&'static str> {
    let function = name.len() > 1 && name.starts_with('F') && name[1..].parse::<u8>().is_ok();
    let plain = combo.strip_prefix("Ctrl+").filter(|k| k.chars().count() == 1);
    if meta {
        Some("The system keeps that one")
    } else if !ctrl && !alt && !function {
        Some("Add Ctrl or Alt")
    } else if ctrl && alt && name.chars().count() == 1 {
        Some("Types a character")
    } else if plain.is_some_and(|k| ("1"..="9").contains(&k)) {
        Some("Picks a tab")
    } else if plain.is_some_and(|k| "ACVXYZ".contains(k)) || alt && ["F4", "Space", "Tab"].contains(&name) || ["Escape", "Enter"].contains(&name) {
        Some("Can't be changed")
    } else {
        None
    }
}

fn about() -> gtk::Widget {
    let all = stack(4, "about");
    all.append(&label(crate::fortress::NAME, "name"));
    all.append(&label(&format!("version {}", facts(|f| f.state.platform.version.clone())), "detail"));
    for text in [
        "Drift is free software, under the GNU General Public License, version 3 or later. It comes without any warranty. The source is at github.com/iamadarshsomehow/drift-browser.",
        "Adapted in part from Search by Office Commun, copyright © 2026, under the MIT licence. Drift is a separate project and is not made or endorsed by them.",
        "The full notices are in THIRD-PARTY-NOTICES.md, beside the program.",
    ] {
        let line = words(text, "detail");
        line.set_selectable(true);
        line.set_focusable(false);
        all.append(&line);
    }
    all.upcast()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_that_can_not_be_shortcuts() {
        let no = |name: &str, ctrl, alt| refusal(name, &crate::keys::Combo::new(ctrl, alt, false, name).to_string(), ctrl, alt, false).is_some();
        assert!(no("G", false, false) && no("C", true, false) && no("5", true, false) && no("F4", false, true) && no("E", true, true) && no("Enter", true, false));
        assert!(!no("G", true, false) && !no("F6", false, false) && !no("Left", true, true) && !no("0", true, false));
    }

    #[test]
    fn words_name_the_key_in_use() {
        FACTS.with_borrow_mut(|f| f.keys = vec![Key { title: "Find".into(), keys: Some("Ctrl+G".into()), default: Some("Ctrl+F".into()), ..Default::default() }]);
        assert_eq!(rekeyed("Press Ctrl+F, not Ctrl+Shift+F or Alt+F."), "Press Ctrl+G, not Ctrl+Shift+F or Alt+F.");
    }

    #[test]
    fn settings_can_be_read() {
        let all = super::super::super::browser::settings();
        assert!(serde_json::from_value::<Vec<Setting>>(all["items"].clone()).unwrap().len() > 200);
        assert!(serde_json::from_value::<Vec<Group>>(all["groups"].clone()).is_ok());
    }
}
