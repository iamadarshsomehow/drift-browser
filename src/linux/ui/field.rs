//! The address field and what it offers.

use super::*;
use gtk::pango::EllipsizeMode;
use std::rc::Rc;

/// How the field lies on its card, which only the layout knows the size of.
#[derive(Clone, Copy)]
struct Shape {
    k: f64,
    high: bool,
    over: bool,
}

#[derive(Default)]
struct Asked {
    open: bool,
    mode: Mode,
    /// It opens a new tab.
    new: bool,
    rows: Vec<Value>,
    picked: Option<usize>,
    /// The words the rows on screen are for.
    query: Option<String>,
    /// The arrows chose what is picked, so later suggestions leave it.
    walked: bool,
}

use super::super::browser::Mode;

pub struct Field {
    whole: gtk::Box,
    frame: gtk::Box,
    input: gtk::Text,
    list: gtk::ScrolledWindow,
    rows: gtk::Box,
    shape: Rc<Cell<Shape>>,
    asked: RefCell<Asked>,
    /// Set while Drift itself changes the words.
    quiet: Rc<Cell<bool>>,
}

impl Field {
    pub fn new(stage: &gtk::Overlay) -> Self {
        let input = gtk::Text::builder().hexpand(true).accessible_role(gtk::AccessibleRole::SearchBox).build();
        input.set_widget_name("input");
        let frame = row(0, "box");
        frame.append(&input);
        let rows = stack(0, "");
        rows.set_accessible_role(gtk::AccessibleRole::ListBox);
        let list = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).propagate_natural_height(true).child(&rows).css_classes(["offers"]).visible(false).build();
        let whole = stack(8, "field");
        whole.append(&frame);
        whole.append(&list);
        stage.add_overlay(&whole);

        let shape = Rc::new(Cell::new(Shape { k: 1.0, high: false, over: false }));
        let (s, l, r, f) = (shape.clone(), list.clone(), rows.clone(), frame.clone());
        stage.connect_get_child_position(move |stage, child| {
            if !child.has_css_class("field") {
                return None;
            }
            let Shape { k, high, over } = s.get();
            let (w, h, own) = (stage.width() as f64, stage.height() as f64, 50.0 * k);
            let wide = (560.0 * k).min(w - 28.0).max(60.0);
            let (high, low) = (high && !over, h <= 560.0);
            // A low tile has no room under a field in its middle.
            let most = if low { (h - own - 36.0).max(80.0) } else if high { h * 0.76 - own - 22.0 } else { h / 2.0 - own + 33.0 };
            let top = if low && l.is_visible() { 14.0 } else if high { h * 0.24 } else { (h / 2.0 - 55.0).max(12.0) };
            f.set_size_request(-1, own as i32);
            _ = child.measure(gtk::Orientation::Horizontal, -1);
            let list = if l.is_visible() { 8.0 + (r.measure(gtk::Orientation::Vertical, wide as i32).1 as f64 + 14.0).min(most) } else { 0.0 };
            Some(gdk::Rectangle::new(((w - wide) / 2.0) as i32, top as i32, wide as i32, (own + list) as i32))
        });

        let quiet = Rc::new(Cell::new(false));
        let silent = quiet.clone();
        input.connect_changed(move |_| {
            if !silent.get() {
                soon(|ui| ui.field.ask());
            }
        });
        // While a word is being put together, as Japanese is, the keys belong to that.
        let composing = Rc::new(Cell::new(false));
        let c = composing.clone();
        input.connect_preedit_changed(move |_, text| c.set(!text.is_empty()));
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        keys.connect_key_pressed(move |_, key, _, state| {
            use gdk::Key as K;
            if composing.get() {
                return glib::Propagation::Proceed;
            }
            let shift = state.contains(gdk::ModifierType::SHIFT_MASK);
            match key {
                K::Return | K::KP_Enter => soon(move |ui| ui.field.enter(shift)),
                K::Escape => soon(|ui| ui.field.escape()),
                K::Down | K::KP_Down => soon(|ui| ui.field.walk(1)),
                K::Up | K::KP_Up => soon(|ui| ui.field.walk(-1)),
                _ => return glib::Propagation::Proceed,
            }
            glib::Propagation::Stop
        });
        input.add_controller(keys);
        let click = gtk::GestureClick::new();
        click.connect_pressed(|_, _, _, _| soon(|ui| ui.field.focus()));
        frame.add_controller(click);
        Self { whole, frame, input, list, rows, shape, asked: RefCell::default(), quiet }
    }

    pub fn is_open(&self) -> bool {
        self.asked.borrow().open
    }

    pub fn focus(&self) {
        if !has_focus(&self.input) {
            self.input.grab_focus_without_selecting();
        }
    }

    fn write(&self, text: &str) {
        self.quiet.set(true);
        self.input.set_text(text);
        self.input.set_position(-1);
        self.quiet.set(false);
    }

    pub fn take(&self, message: &Value) {
        let open = message["open"] == true;
        let mode = serde_json::from_value(message["mode"].clone()).unwrap_or_default();
        self.asked.replace(Asked { open, mode, new: message["new"] == true, ..Default::default() });
        self.frame.remove_css_class("refused");
        self.offer(vec![], None);
        if open || facts(|f| f.state.blank) {
            self.write(message["text"].as_str().unwrap_or(""));
        }
        if open {
            if message["select"] == true {
                self.input.select_region(0, -1);
            }
            if mode != Mode::Address {
                self.ask();
            }
        }
    }

    /// An empty tab came up: whatever was typed belongs to another.
    pub fn start_over(&self) {
        self.write("");
        self.asked.borrow_mut().query = None;
        self.offer(vec![], None);
    }

    pub fn shape(&self, size: &str, high: bool) {
        let k = match size {
            "small" => 0.85,
            "large" => 1.25,
            _ => 1.0,
        };
        class(&self.whole, "small", size == "small");
        class(&self.whole, "large", size == "large");
        self.shape.set(Shape { k, high, ..self.shape.get() });
        self.whole.queue_resize();
    }

    pub fn draw(&self, over: bool, shown: bool) {
        self.shape.set(Shape { over, ..self.shape.get() });
        self.whole.set_visible(shown);
        let (blank, private, wide) = facts(|f| (f.state.blank, f.state.private, f.state.card.w));
        class(&self.frame, "narrow", wide <= 280.0);
        let asked = self.asked.borrow();
        let place = if private && !asked.new { "Private: " } else if asked.open && !blank { if asked.new { "New tab: " } else { "This tab: " } } else { "" };
        let prompt = match asked.mode {
            Mode::Address if !place.is_empty() => format!("{place}search or enter address"),
            Mode::Address => "Search or enter address".into(),
            Mode::Tabs => "Find an open tab".into(),
            Mode::History => "Search your history".into(),
            Mode::Bookmarks => "Search your bookmarks".into(),
            Mode::Commands => "What do you want to do?".into(),
        };
        if self.input.placeholder_text().as_deref() != Some(&prompt) {
            self.input.set_placeholder_text(Some(&prompt));
            named(&self.input, &prompt);
        }
    }

    fn ask(&self) {
        let query = self.input.text().trim().to_string();
        self.frame.remove_css_class("refused");
        let mode = {
            let mut asked = self.asked.borrow_mut();
            (asked.query, asked.walked) = (Some(query.clone()), false);
            asked.mode
        };
        if query.is_empty() && mode == Mode::Address { self.offer(vec![], None) } else { post(Cmd::Suggest { query, mode }) }
    }

    pub fn take_rows(&self, message: &Value) {
        let rows = message["rows"].as_array().cloned().unwrap_or_default();
        let pick = {
            let asked = self.asked.borrow();
            if asked.query.as_deref() != Some(message["query"].as_str().unwrap_or("").trim()) {
                return;
            }
            // The engine's suggestions come after the rest: what the arrows picked meanwhile stays picked.
            if asked.walked && asked.picked.is_none_or(|p| p < rows.len()) {
                asked.picked
            } else if asked.mode != Mode::Address {
                (!rows.is_empty()).then_some(0)
            } else if pref_on("field.top") && message["address"] != true {
                rows.iter().position(|r| r["kind"] == "history" || r["kind"] == "tab" || r["kind"] == "bookmark")
            } else {
                None
            }
        };
        self.offer(rows, pick);
    }

    fn offer(&self, rows: Vec<Value>, pick: Option<usize>) {
        clear(&self.rows);
        let address = self.asked.borrow().mode == Mode::Address;
        for (i, r) in rows.iter().enumerate() {
            let text = |key: &str| r[key].as_str().unwrap_or("");
            let line = row(10, "offer");
            line.set_accessible_role(gtk::AccessibleRole::Option);
            line.set_widget_name(&format!("offer-{i}"));
            let lead: gtk::Widget = match text("kind") {
                "history" | "bookmark" | "tab" => mark_of(r["icon"].as_str(), &crate::address::host(text("url")), 14),
                "command" => Icon::new(0xE751, 12.0).upcast(),
                _ => Icon::new(0xE721, 12.0).upcast(),
            };
            lead.set_size_request(14, 14);
            line.append(&lead);
            let title = ["title", "sub", "url"].iter().map(|k| text(k)).find(|t| !t.is_empty()).unwrap_or("");
            let name = label(title, "");
            name.set_ellipsize(EllipsizeMode::End);
            line.append(&name);
            let sub = label(if text("title").is_empty() { "" } else { text("sub") }, "sub");
            sub.set_ellipsize(EllipsizeMode::End);
            sub.set_hexpand(true);
            line.append(&sub);
            if text("kind") == "bookmark" && address {
                line.append(&label("Bookmark", "kind"));
            }
            let click = gtk::GestureClick::new();
            click.connect_released(move |click, _, _, _| {
                let shift = click.current_event_state().contains(gdk::ModifierType::SHIFT_MASK);
                soon(move |ui| ui.field.choose(i, shift));
            });
            line.add_controller(click);
            self.rows.append(&line);
        }
        self.list.set_visible(!rows.is_empty());
        self.asked.borrow_mut().rows = rows;
        self.pick(pick);
        self.whole.queue_resize();
    }

    fn pick(&self, to: Option<usize>) {
        self.asked.borrow_mut().picked = to;
        for (i, line) in children(&self.rows).enumerate() {
            class(&line, "picked", Some(i) == to);
        }
        let Some(line) = to.and_then(|to| children(&self.rows).nth(to)) else { return };
        let bounds = place_in(&line, &self.rows);
        let bar = self.list.vadjustment();
        if bounds.h > 0.0 {
            bar.clamp_page(bounds.y - 6.0, bounds.y + bounds.h + 6.0);
        }
    }

    fn walk(&self, by: isize) {
        let (n, now) = {
            let mut asked = self.asked.borrow_mut();
            if asked.rows.is_empty() {
                return;
            }
            asked.walked = true;
            (asked.rows.len() as isize + 1, asked.picked)
        };
        // One place more than there are rows: none of them.
        let to = (now.map_or(0, |p| p as isize + 1) + by).rem_euclid(n);
        self.pick((to > 0).then(|| to as usize - 1));
    }

    fn choose(&self, i: usize, shift: bool) {
        let Some(r) = self.asked.borrow().rows.get(i).cloned() else { return };
        let text = |key: &str| r[key].as_str().unwrap_or("").to_string();
        match r["kind"].as_str() {
            Some("command") => post(Cmd::Run { id: text("id") }),
            Some("tab") => {
                post(Cmd::FieldClose);
                post(Cmd::Activate { id: r["tab"].as_u64().unwrap_or(0) as u32 });
            }
            _ if r["url"].is_string() => post(Cmd::GoUrl { url: text("url") }),
            _ => post(Cmd::Go { text: text("title"), shift: Some(shift) }),
        }
    }

    fn enter(&self, shift: bool) {
        let (picked, mode) = (self.asked.borrow().picked, self.asked.borrow().mode);
        let text = self.input.text().trim().to_string();
        if let Some(i) = picked {
            self.choose(i, shift);
        } else if !text.is_empty() && mode == Mode::Address {
            post(Cmd::Go { text, shift: Some(shift) });
        } else if !text.is_empty() {
            // Starts the shiver again, once the first has been taken off.
            self.frame.remove_css_class("refused");
            super::super::after(20, |a| a.ui.field.frame.add_css_class("refused"));
        }
    }

    fn escape(&self) {
        if facts(|f| f.state.blank) {
            self.write("");
            self.ask();
        }
        post(Cmd::FieldClose);
    }

    #[cfg(feature = "test-door")]
    pub fn told(&self) -> Value {
        let asked = self.asked.borrow();
        json!({"open": asked.open, "mode": asked.mode, "text": self.input.text().as_str(), "prompt": self.input.placeholder_text().as_deref(), "focus": self.input.has_focus(), "offers": asked.rows, "picked": asked.picked})
    }
}
