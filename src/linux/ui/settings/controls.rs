//! The controls a setting can have.

use super::*;
use crate::address;

pub const PRESETS: [(&str, &str, &str, f64); 5] = [("Dusk", "#E9B8A0", "#8E86B8", 150.0), ("Sea", "#BFE0DC", "#5E8FA8", 160.0), ("Peach", "#FBE0C8", "#F0A58F", 135.0), ("Mint", "#DDF0DC", "#8FC7AA", 140.0), ("Mono", "#F1EFEB", "#B9B5AE", 90.0)];
pub const SWATCHES: [&str; 6] = ["#E8DFD0", "#F3D9CF", "#D9E4D3", "#D3DFEA", "#E4D8EC", "#2B2B2E"];
const ENGINES: [(&str, &str); 9] = [("google", "Google"), ("duckduckgo", "DuckDuckGo"), ("bing", "Bing"), ("ecosia", "Ecosia"), ("startpage", "Startpage"), ("kagi", "Kagi"), ("brave", "Brave Search"), ("qwant", "Qwant"), ("custom", "Custom")];
const TEMPLATE: &str = "https://example.com/search?q=%s";

/// A control, what comes below its row, and what the row says now if that isn't its usual detail.
pub struct Made {
    pub node: Option<gtk::Widget>,
    pub after: Vec<gtk::Widget>,
    pub detail: Box<dyn Fn() -> Option<String>>,
    pub update: Update,
}

impl Made {
    pub fn none() -> Self {
        Self { node: None, after: vec![], detail: Box::new(|| None), update: Box::new(|| {}) }
    }
    fn of(node: &impl IsA<gtk::Widget>, update: impl Fn() + 'static) -> Self {
        Self { node: Some(node.clone().upcast()), update: Box::new(update), ..Self::none() }
    }
    fn says(self, detail: impl Fn() -> Option<String> + 'static) -> Self {
        Self { detail: Box::new(detail), ..self }
    }
    /// Another part of the same row, below it.
    fn with(mut self, part: gtk::Widget, more: impl Fn() + 'static) -> Self {
        self.after.push(part);
        let first = self.update;
        self.update = Box::new(move || {
            first();
            more();
        });
        self
    }
}

/// A line that is only there while it says something.
pub fn note(label: &gtk::Label, text: String) {
    label.set_visible(!text.is_empty());
    label.set_text(&text);
}

fn set(key: &str, value: Value) {
    post(Cmd::Set { key: key.into(), value });
}
fn pill(title: &str, act: impl Fn() + 'static) -> gtk::Button {
    let node = button(&label(title, ""), "pill", title);
    node.connect_clicked(move |_| act());
    node
}
fn action(title: &str, id: &'static str) -> Made {
    let node = pill(title, move || post(Cmd::Action { id: id.into() }));
    node.set_widget_name(id);
    Made::of(&node, || {})
}

fn toggle(key: &str, name: &str, flipped: bool) -> Made {
    let node = gtk::Switch::new();
    named(&node, name);
    node.set_widget_name(&format!("switch-{key}"));
    let own = key.to_string();
    let get = move || pref_on(&own) != flipped;
    let (now, key) = (get.clone(), key.to_string());
    node.connect_state_set(move |_, on| {
        if on != now() {
            set(&key, json!(on != flipped));
        }
        glib::Propagation::Proceed
    });
    let me = node.clone();
    Made::of(&node, move || {
        let on = get();
        if me.is_active() != on {
            me.set_active(on);
        }
    })
}

/// Choices side by side. `now` gives the one in use.
fn choices(name: &str, class_name: &str, faces: Vec<(gtk::Widget, &str)>, now: impl Fn() -> Option<usize> + 'static, put: impl Fn(usize) + 'static) -> Made {
    let all = row(2, class_name);
    all.set_accessible_role(gtk::AccessibleRole::RadioGroup);
    named(&all, name);
    let put = Rc::new(put);
    let buttons: Vec<gtk::Button> = faces
        .into_iter()
        .enumerate()
        .map(|(i, (face, title))| {
            let node = gtk::Button::builder().child(&face).accessible_role(gtk::AccessibleRole::Radio).build();
            named(&node, title);
            let put = put.clone();
            node.connect_clicked(move |_| put(i));
            all.append(&node);
            node
        })
        .collect();
    Made::of(&all, move || {
        let at = now();
        for (i, node) in buttons.iter().enumerate() {
            class(node, "on", at == Some(i));
            node.update_state(&[gtk::accessible::State::Checked(if at == Some(i) { gtk::AccessibleTristate::True } else { gtk::AccessibleTristate::False })]);
        }
    })
}
fn segments(name: &str, wide: bool, options: &[(&'static str, &'static str)], now: impl Fn() -> String + 'static, put: impl Fn(&str) + 'static) -> Made {
    let faces = options.iter().map(|o| (gtk::Label::new(Some(o.1)).upcast(), o.1)).collect();
    let ids: Vec<&str> = options.iter().map(|o| o.0).collect();
    let find = ids.clone();
    let made = choices(name, if wide { "seg wide" } else { "seg" }, faces, move || find.iter().position(|id| *id == now()), move |i| put(ids[i]));
    if let Some(all) = made.node.clone().and_downcast::<gtk::Box>() {
        all.set_homogeneous(wide);
        all.set_halign(gtk::Align::Start);
        if wide {
            all.set_size_request(320, -1);
        }
    }
    made
}

fn pictures(name: &str, options: Vec<(&'static str, Look)>, now: impl Fn() -> usize + 'static, put: impl Fn(usize) + 'static) -> Made {
    let faces = options
        .into_iter()
        .map(|(title, look)| {
            let face = stack(4, "");
            let shape = row(0, "shape");
            let drawing = gtk::DrawingArea::builder().content_width(76).content_height(50).css_classes(["swatch"]).build();
            drawing.set_overflow(gtk::Overflow::Hidden);
            drawing.set_draw_func(move |area, c, w, h| look.draw(area, c, w as f64, h as f64));
            shape.append(&drawing);
            face.append(&shape);
            face.append(&gtk::Label::new(Some(title)));
            (face.upcast(), title)
        })
        .collect();
    let made = choices(name, "pictures", faces, move || Some(now()), put);
    _ = made.node.clone().and_downcast::<gtk::Box>().map(|b| b.set_spacing(10));
    made
}

/// A small picture of a window, or of its colours.
#[derive(Clone, Copy)]
enum Look {
    Light,
    Dark,
    Both,
    Left,
    Right,
    Icons,
    Card,
    Edge,
}
impl Look {
    fn draw(self, area: &gtk::DrawingArea, c: &gtk::cairo::Context, w: f64, h: f64) {
        let shade = |v: f64, a: f64| (v / 255.0, a);
        let paint = |(v, a): (f64, f64), x: f64, y: f64, w: f64, h: f64, r: f64| {
            use std::f64::consts::{FRAC_PI_2, PI};
            let r = r.min(w / 2.0).min(h / 2.0);
            c.set_source_rgba(v, v, v, a);
            c.new_path();
            c.arc(x + w - r, y + r, r, -FRAC_PI_2, 0.0);
            c.arc(x + w - r, y + h - r, r, 0.0, FRAC_PI_2);
            c.arc(x + r, y + h - r, r, FRAC_PI_2, PI);
            c.arc(x + r, y + r, r, PI, PI + FRAC_PI_2);
            _ = c.fill();
        };
        let window = |dark: bool, look: Look| {
            let (wash, ground, ink) = if dark { (0x2b, 0x1c, 0xed) } else { (0xed, 0xff, 0x17) };
            let (ground, ink) = (ground as f64, ink as f64);
            let edge = matches!(look, Look::Edge);
            paint(shade(if edge { ground } else { wash as f64 }, 1.0), 0.0, 0.0, w, h, 0.0);
            let side = if matches!(look, Look::Icons) { 8.0 } else { 18.0 };
            let (px, bx) = if matches!(look, Look::Right) { (5.0, w - side - 5.0) } else { (side + 9.0, 5.0) };
            let bars: &[(f64, f64)] = if matches!(look, Look::Icons) { &[(6.0, 0.55), (6.0, 0.22), (6.0, 0.22)] } else { &[(16.0, 0.55), (16.0, 0.22), (12.0, 0.22)] };
            for (i, (wide, a)) in bars.iter().enumerate() {
                let tall = if matches!(look, Look::Icons) { 6.0 } else { 3.5 };
                paint(shade(ink, *a), bx, 11.0 + i as f64 * (tall + 3.0), *wide, tall, 2.0);
            }
            if edge {
                return paint(shade(ink, 0.12), 25.0, 0.0, 1.0, h, 0.0);
            }
            paint(shade(ground, 1.0), px, 5.0, w - side - 14.0, h - 10.0, 3.0);
            for (i, (wide, a)) in [(22.0, 0.35), (30.0, 0.17), (26.0, 0.17)].iter().enumerate() {
                paint(shade(ink, *a), px + 5.0, 10.0 + i as f64 * 5.5, *wide, 3.0, 1.5);
            }
        };
        // The colours in use, unless the picture is of colours.
        let now = area.color().red() > 0.5;
        match self {
            Look::Light => window(false, self),
            Look::Dark => window(true, self),
            Look::Both => {
                window(false, self);
                c.rectangle(w / 2.0, 0.0, w / 2.0, h);
                c.clip();
                window(true, self);
            }
            _ => window(now, self),
        }
    }
}

fn choice(name: &str, options: Vec<(Value, &'static str)>, now: impl Fn() -> Value + 'static, put: impl Fn(Value) + 'static) -> Made {
    let inside = row(7, "");
    let shown = label("", "");
    inside.append(&shown);
    inside.append(&Icon::new(0xE70D, 9.0));
    let node = button(&inside, "pill choice", name);
    let (options, now, put) = (Rc::new(options), Rc::new(now), Rc::new(put));
    let (o, n) = (options.clone(), now.clone());
    node.connect_clicked(move |node| {
        let (node, options, now, put) = (node.clone(), o.clone(), n(), put.clone());
        soon(move |ui| {
            let r = place_in(&node, &ui.root);
            let items = options.iter().enumerate().map(|(i, (value, title))| Item { id: i.to_string(), label: title.to_string(), danger: false, on: Some(*value == now), line: false }).collect();
            let pick = move |id: Option<String>| {
                if let Some((value, _)) = id.and_then(|i| options.get(i.parse::<usize>().ok()?).cloned()) {
                    put(value);
                }
            };
            ui.open_menu(r.x, r.y + r.h + 4.0, r.w as i32, items, Box::new(pick));
        });
    });
    let (me, name) = (node.clone(), name.to_string());
    Made::of(&node, move || {
        let now = now();
        let title = options.iter().find(|o| o.0 == now).map_or("", |o| o.1);
        shown.set_text(title);
        named(&me, &format!("{name}: {title}"));
    })
}
fn pick(key: &str, name: &str, options: &[(&str, &'static str)]) -> Made {
    let (get, put) = (key.to_string(), key.to_string());
    choice(name, options.iter().map(|o| (json!(o.0), o.1)).collect(), move || pref(&get), move |v| set(&put, v))
}

/// Between two whole numbers. What is chosen counts once the pointer rests.
fn slider(name: &str, most: f64, unit: &'static str, get: impl Fn() -> f64 + 'static, put: impl Fn(f64) + 'static) -> Made {
    let all = row(8, "");
    let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, most, 1.0);
    scale.set_draw_value(false);
    scale.set_size_request(160, -1);
    scale.set_valign(gtk::Align::Center);
    named(&scale, name);
    let said = gtk::Label::builder().css_classes(["detail"]).xalign(1.0).width_chars(5).build();
    all.append(&scale);
    all.append(&said);
    let (moves, put, get) = (Rc::new(Cell::new(0u32)), Rc::new(put), Rc::new(get));
    let (m, s, g) = (moves.clone(), said.clone(), get.clone());
    scale.connect_value_changed(move |scale| {
        let value = scale.value().round();
        s.set_text(&format!("{value}{unit}"));
        if value == g().round() {
            return;
        }
        let n = m.get() + 1;
        m.set(n);
        let (m, put) = (m.clone(), put.clone());
        glib::timeout_add_local_once(Duration::from_millis(150), move || {
            if m.get() == n {
                put(value);
                m.set(0);
            }
        });
    });
    Made::of(&all, move || {
        if moves.get() == 0 {
            let value = get().round();
            scale.set_value(value);
            said.set_text(&format!("{value}{unit}"));
        }
    })
}

fn zoom_steps(key: &str, name: &str) -> Made {
    let all = row(0, "steps");
    named(&all, name);
    let key = key.to_string();
    let now = { let key = key.clone(); move || (pref(&key).as_f64().unwrap_or(1.0) * 100.0).round() };
    let step = |code: u32, by: f64, title: &str| {
        let node = button(&Icon::new(code, 9.0), "step", title);
        let (key, now) = (key.clone(), now.clone());
        node.connect_clicked(move |_| {
            let to = if by < 0.0 { ((now() - 0.1) / 5.0).floor() } else { ((now() + 0.1) / 5.0).ceil() } * 5.0;
            set(&key, json!(to.clamp(50.0, 300.0) / 100.0));
        });
        node
    };
    let (less, more) = (step(0xE738, -1.0, "Less"), step(0xE710, 1.0, "More"));
    let text = gtk::Label::new(None);
    let value = button(&text, "value", "Back to 100%");
    value.set_tooltip_text(Some("Back to 100%"));
    let home = key.clone();
    value.connect_clicked(move |_| set(&home, json!(1.0)));
    [&less, &value, &more].iter().for_each(|b| all.append(*b));
    Made::of(&all, move || {
        let now = now();
        text.set_text(&format!("{now}%"));
        less.set_sensitive(now > 50.0);
        more.set_sensitive(now < 300.0);
    })
}

/// A line to type in. It counts once the keyboard leaves it.
fn typed(name: &str, hint: &str, key: &'static str) -> (gtk::Text, impl Fn() + 'static) {
    let node = gtk::Text::builder().css_classes(["words"]).placeholder_text(hint).hexpand(true).build();
    named(&node, name);
    let keep = move |node: &gtk::Text| {
        let text = node.text().trim().to_string();
        if text != pref_text(key) {
            set(key, json!(text));
        }
    };
    node.connect_activate(keep);
    let focus = gtk::EventControllerFocus::new();
    let me = node.clone();
    focus.connect_leave(move |_| keep(&me));
    node.add_controller(focus);
    let me = node.clone();
    (node, move || {
        let now = pref_text(key);
        if !me.has_focus() && me.text() != now {
            me.set_text(&now);
        }
    })
}

// ---------- Themes ----------

fn tune(change: Value, family: &str) {
    let mut all: Map<String, Value> = serde_json::from_str(&pref_text("home.tuning")).unwrap_or_default();
    all.extend(change.as_object().cloned().unwrap_or_default());
    set("home.tuning", json!(Value::Object(all).to_string()));
    if !family.is_empty() && pref_text("home.theme") != family {
        set("home.theme", json!(family));
    }
}

fn themes(name: &str) -> Made {
    let whole = stack(16, "themes");
    let updates: Rc<RefCell<Vec<Update>>> = Rc::default();
    let add = |to: &gtk::Box, made: Made| {
        if let Some(node) = &made.node {
            to.append(node);
        }
        updates.borrow_mut().push(made.update);
    };
    let knob = |title: &str| {
        let all = row(10, "knob");
        let text = label(title, "");
        text.set_width_chars(9);
        all.append(&text);
        all
    };
    let well = |title: &'static str, key: &'static str, family: &'static str, get: fn() -> String| {
        let all = row(6, "knob");
        let dialog = gtk::ColorDialog::builder().title(title).with_alpha(false).build();
        let node = gtk::ColorDialogButton::new(Some(dialog));
        named(&node, title);
        node.connect_rgba_notify(move |node| {
            let c = node.rgba();
            let hex = [c.red(), c.green(), c.blue()].iter().fold("#".to_string(), |s, v| s + &format!("{:02X}", (v * 255.0).round() as u8));
            if hex != get().to_uppercase() {
                tune(json!({ key: hex }), family);
            }
        });
        all.append(&node);
        all.append(&label(title, ""));
        Made::of(&all, move || {
            if let Ok(c) = gdk::RGBA::parse(get()) {
                if node.rgba() != c {
                    node.set_rgba(&c);
                }
            }
        })
    };

    let mock = gtk::Overlay::builder().css_classes(["mock"]).halign(gtk::Align::Start).overflow(gtk::Overflow::Hidden).build();
    mock.set_size_request(400, 220);
    let paint = row(0, "");
    mock.set_child(Some(&paint));
    let side = stack(6, "side-look");
    (0..4).for_each(|_| side.append(&row(0, "")));
    side.set_halign(gtk::Align::Start);
    mock.add_overlay(&side);
    let small = gtk::Label::builder().label("Search or enter address").css_classes(["smallfield"]).halign(gtk::Align::Center).valign(gtk::Align::Center).build();
    mock.add_overlay(&small);
    whole.append(&mock);
    add(&whole, segments(name, true, &[("off", "Off"), ("solid", "Solid colour"), ("gradient", "Gradient")], || pref_text("home.theme"), |v| set("home.theme", json!(v))));
    let plain = label("The blank tab stays plain.", "quiet");
    whole.append(&plain);

    let solid = row(10, "");
    let dots: Vec<gtk::Button> = SWATCHES
        .iter()
        .enumerate()
        .map(|(i, hex)| {
            let dot = button(&row(0, ""), &format!("dot dot{i}"), &format!("Colour {hex}"));
            dot.set_valign(gtk::Align::Center);
            dot.connect_clicked(move |_| tune(json!({"solid": hex}), "solid"));
            solid.append(&dot);
            dot
        })
        .collect();
    add(&solid, well("Colour", "solid", "solid", || tuning().solid));
    whole.append(&solid);

    let mixed = stack(12, "");
    let faces = PRESETS
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let face = stack(4, "");
            let shape = row(0, "shape");
            let swatch = row(0, &format!("swatch preset{i}"));
            swatch.set_size_request(84, 54);
            shape.append(&swatch);
            face.append(&shape);
            face.append(&gtk::Label::new(Some(p.0)));
            (face.upcast(), p.0)
        })
        .collect();
    let presets = choices("Gradients", "presets", faces, || { let t = tuning(); PRESETS.iter().position(|p| p.1 == t.from && p.2 == t.to) }, |i| {
        let (_, a, b, angle) = PRESETS[i];
        tune(json!({"gradientA": a, "gradientB": b, "angle": angle}), "gradient");
    });
    add(&mixed, presets);
    let wells = row(16, "");
    add(&wells, well("From", "gradientA", "gradient", || tuning().from));
    add(&wells, well("To", "gradientB", "gradient", || tuning().to));
    mixed.append(&wells);
    let angle = knob("Angle");
    add(&angle, slider("Angle", 360.0, "°", || tuning().angle, |v| tune(json!({"angle": v}), "gradient")));
    mixed.append(&angle);
    whole.append(&mixed);

    let common = stack(12, "");
    let line = knob("Intensity");
    add(&line, slider("Intensity", 100.0, "%", || tuning().intensity * 100.0, |v| tune(json!({"intensity": v / 100.0}), "")));
    common.append(&line);
    let line = knob("Field");
    add(&line, segments("Field position", false, &[("centre", "Centre"), ("upper", "Upper")], || if tuning().upper { "upper" } else { "centre" }.into(), |v| tune(json!({"fieldPosition": v}), "")));
    add(&line, segments("Field size", false, &[("small", "S"), ("medium", "M"), ("large", "L")], || tuning().size, |v| tune(json!({"fieldSize": v}), "")));
    common.append(&line);
    let line = knob("Clearness");
    add(&line, slider("Clearness", 100.0, "%", || tuning().clear * 100.0, |v| tune(json!({"fieldClarity": v / 100.0}), "")));
    common.append(&line);
    whole.append(&common);

    Made::of(&whole, move || {
        let (t, now) = (tuning(), pref_text("home.theme"));
        let on = now == "solid" || now == "gradient";
        class(&paint, "wall", on);
        paint.set_opacity(if on { t.intensity } else { 1.0 });
        side.set_halign(if pref_text("sidebar.position") == "right" { gtk::Align::End } else { gtk::Align::Start });
        let upper = on && t.upper;
        small.set_valign(if upper { gtk::Align::Start } else { gtk::Align::Center });
        small.set_margin_top(if upper { 52 } else { 0 });
        plain.set_visible(!on);
        solid.set_visible(now == "solid");
        mixed.set_visible(now == "gradient");
        common.set_visible(on);
        dots.iter().zip(SWATCHES).for_each(|(dot, hex)| class(dot, "on", t.solid.eq_ignore_ascii_case(hex)));
        updates.borrow().iter().for_each(|u| u());
    })
}

// ---------- Searching ----------

fn engine_name(id: &str) -> &'static str {
    ENGINES.iter().find(|e| e.0 == id).map_or("Google", |e| e.1)
}
/// The site a template searches, or none when it isn't one.
fn site_of(template: &str) -> Option<String> {
    let template = address::written(template);
    address::accepts(&template).then(|| address::host(&template.replace("%s", "a"))).map(|h| h.strip_prefix("www.").unwrap_or(&h).to_string())
}
fn custom_note(key: &str, said: &str) -> String {
    site_of(&pref_text(key)).map_or("An http or https address with %s where the words go. Until then, Google".into(), |site| format!("{said}{site}"))
}

fn search_engine(key: &str, name: &str) -> Made {
    let (address, a) = typed("Custom search address", TEMPLATE, "search.custom");
    let (suggest, s) = typed("Suggestions address", "https://example.com/suggest?q=%s", "search.customSuggest");
    let under = stack(6, "");
    under.append(&address);
    under.append(&label("Suggestions address (optional)", "quiet"));
    under.append(&suggest);
    let (own, now) = (under.clone(), key.to_string());
    let says = key.to_string();
    pick(key, name, &ENGINES)
        .with(under.upcast(), move || {
            a();
            s();
            own.set_visible(pref_text(&now) == "custom");
        })
        .says(move || (pref_text(&says) == "custom").then(|| custom_note("search.custom", "Words go to ")))
}

fn search_shift(key: &str, name: &str) -> Made {
    let (address, a) = typed("Custom search address", TEMPLATE, "search.shiftCustom");
    let own = address.clone();
    let mut options = vec![(Value::Null, "Off")];
    options.extend(ENGINES.iter().map(|e| (json!(e.0), e.1)));
    let (get, put, now, says) = (key.to_string(), key.to_string(), key.to_string(), key.to_string());
    choice(name, options, move || pref(&get), move |v| set(&put, v))
        .with(address.upcast(), move || {
            a();
            own.set_visible(pref_text(&now) == "custom");
        })
        .says(move || match pref_text(&says).as_str() {
            "" => None,
            "custom" => Some(custom_note("search.shiftCustom", "Shift+Enter sends what you typed to ")),
            id => Some(format!("Shift+Enter sends what you typed to {}", engine_name(id))),
        })
}

fn suggest_note() -> String {
    let (engine, own) = (pref_text("search.engine"), address::written(&pref_text("search.customSuggest")));
    if engine != "custom" {
        format!("What you type is sent to {} as you type", engine_name(&engine))
    } else if site_of(&own).is_none() {
        "A custom engine has no suggestions until you give it an address, so nothing is sent".into()
    } else if own.to_ascii_lowercase().starts_with("https:") {
        "What you type is sent to the suggestions address as you type".into()
    } else {
        "A custom engine's suggestions need an https address, so nothing is sent".into()
    }
}

/// One of the user's own search words.
#[derive(Clone, Default, PartialEq, Deserialize, serde::Serialize)]
struct Word {
    id: String,
    keyword: String,
    template: String,
}
fn keywords() -> Made {
    fn all() -> Vec<Word> {
        serde_json::from_value(pref("search.keywords")).unwrap_or_default()
    }
    let draft: Rc<RefCell<Option<String>>> = Rc::default();
    let word = gtk::Text::builder().css_classes(["words"]).placeholder_text("word").width_chars(8).max_width_chars(8).build();
    named(&word, "Word");
    let address = gtk::Text::builder().css_classes(["words"]).placeholder_text("e.g. https://youtube.com/results?search_query=%s").hexpand(true).build();
    named(&address, "Search address");
    let editor = row(6, "");
    editor.append(&word);
    editor.append(&label("→", "quiet"));
    editor.append(&address);
    let others = { let draft = draft.clone(); move || all().into_iter().filter(|k| Some(&k.id) != draft.borrow().as_ref()).collect::<Vec<_>>() };
    let problem = {
        let (word, address, others) = (word.clone(), address.clone(), others.clone());
        move || -> Option<String> {
            let (typed, to) = (word.text().trim().to_string(), address.text().trim().to_string());
            if typed.is_empty() && to.is_empty() {
                return Some("Type a word, like yt, then the site's search address with %s where the words you type go".into());
            }
            if typed.is_empty() {
                return Some("A word to type first, like yt".into());
            }
            if typed.contains(char::is_whitespace) {
                return Some("One word, with no spaces in it".into());
            }
            if let Some(taken) = others().iter().find(|k| k.keyword.to_lowercase() == typed.to_lowercase()) {
                return Some(format!("{} already goes to {}", taken.keyword, site_of(&taken.template).unwrap_or(taken.template.clone())));
            }
            let whole = address::written(&to);
            (site_of(&whole).is_none() || whole.matches("%s").count() != 1).then(|| "An http or https address with %s once, where the words go".into())
        }
    };
    let edit = {
        let (draft, word, address) = (draft.clone(), word.clone(), address.clone());
        move |entry: Option<Word>| {
            draft.replace(entry.as_ref().map(|e| e.id.clone()));
            let entry = entry.unwrap_or_default();
            word.set_text(&entry.keyword);
            address.set_text(&entry.template);
            let word = word.clone();
            soon(move |ui| {
                ui.refresh();
                word.grab_focus();
            });
        }
    };
    let keep = {
        let (draft, word, address, problem, edit) = (draft.clone(), word.clone(), address.clone(), problem.clone(), edit.clone());
        move || {
            let Some(id) = draft.borrow().clone().filter(|_| problem().is_none()) else { return };
            let entry = Word { id: if id.is_empty() { format!("k{}", glib::real_time() / 1000) } else { id.clone() }, keyword: word.text().trim().into(), template: address::written(&address.text()) };
            let mut next = all();
            match next.iter_mut().find(|k| k.id == id) {
                Some(old) => *old = entry,
                None => next.push(entry),
            }
            edit(None);
            set("search.keywords", json!(next));
        }
    };
    for text in [&word, &address] {
        text.connect_changed(|_| soon(|ui| ui.refresh()));
        let keep = keep.clone();
        text.connect_activate(move |_| keep());
    }
    let keys = gtk::EventControllerKey::new();
    let stop = edit.clone();
    keys.connect_key_pressed(move |_, key, _, _| {
        if key != gdk::Key::Escape {
            return glib::Propagation::Proceed;
        }
        stop(None);
        glib::Propagation::Stop
    });
    editor.add_controller(keys);

    let pills = row(6, "");
    let (e, c) = (edit.clone(), edit.clone());
    let (add, cancel, save) = (pill("Add", move || e(Some(Word::default()))), pill("Cancel", move || c(None)), pill("Save", keep));
    save.add_css_class("filled");
    add.set_widget_name("word-add");
    [&add, &cancel, &save].iter().for_each(|b| pills.append(*b));
    let saved = stack(6, "");
    let list = saved.clone();
    let seen: RefCell<Option<Vec<Word>>> = RefCell::default();
    let (d, bad, line) = (draft.clone(), problem.clone(), editor.clone());
    let (w, a) = (word, address);
    Made::of(&pills, || {})
        .with(editor.upcast(), move || {
            let on = d.borrow().is_some();
            add.set_visible(!on);
            [cancel.upcast_ref::<gtk::Widget>(), save.upcast_ref(), line.upcast_ref()].iter().for_each(|x| x.set_visible(on));
            save.set_sensitive(on && bad().is_none());
        })
        .with(saved.upcast(), move || {
            let now = others();
            list.set_visible(!now.is_empty());
            if seen.borrow().as_ref() == Some(&now) {
                return;
            }
            clear(&list);
            for entry in &now {
                let line = row(0, "saved");
                let inside = row(8, "");
                inside.append(&label(&entry.keyword, "strong"));
                inside.append(&label("→", ""));
                let to = label(&entry.template, "strong");
                to.set_ellipsize(gtk::pango::EllipsizeMode::End);
                inside.append(&to);
                let change = button(&inside, "entry", &format!("Change {}", entry.keyword));
                change.set_hexpand(true);
                let (edit, own) = (edit.clone(), entry.clone());
                change.connect_clicked(move |_| edit(Some(own.clone())));
                let gone = button(&Icon::new(0xE711, 10.0), "remove", &format!("Remove {}", entry.keyword));
                gone.set_valign(gtk::Align::Center);
                let id = entry.id.clone();
                gone.connect_clicked(move |_| set("search.keywords", json!(all().into_iter().filter(|k| k.id != id).collect::<Vec<_>>())));
                line.append(&change);
                line.append(&gone);
                list.append(&line);
            }
            seen.replace(Some(now));
        })
        .says(move || {
            draft.borrow().as_ref()?;
            Some(problem().unwrap_or_else(|| format!("{} will search {}", w.text().trim(), site_of(&a.text()).unwrap_or_default())))
        })
}

// ---------- Which control a row has ----------

const PACES: [(&str, &str, &str); 4] = [
    ("never", "Never", "Every tab keeps its page, however long you leave it."),
    ("later", "Later", "After two hours away, a tab rests and wakes when you go back to it."),
    ("normal", "Normal", "After half an hour away, a tab rests and wakes when you go back to it."),
    ("sooner", "Sooner", "After ten minutes away, a tab rests and wakes when you go back to it."),
];

pub fn control(item: &Setting, name: &str) -> Made {
    let key = item.keys.first().unwrap_or(&item.id).as_str();
    let own = key.to_string();
    match item.id.as_str() {
        "look" => {
            const LOOKS: [&str; 3] = ["light", "dark", "system"];
            pictures(name, vec![("Light", Look::Light), ("Dark", Look::Dark), ("Auto", Look::Both)], || LOOKS.iter().position(|l| *l == pref_text("look")).unwrap_or(2), |i| set("look", json!(LOOKS[i])))
        }
        "tabs.layout" => pictures(name, vec![("Left", Look::Left), ("Right", Look::Right), ("Icons only", Look::Icons)], || if pref_on("sidebar.icons") { 2 } else { (pref_text("sidebar.position") == "right").into() }, |i| {
            if i < 2 {
                set("sidebar.position", json!(["left", "right"][i]));
            }
            set("sidebar.icons", json!(i == 2));
        }),
        "layout.cards" => pictures(name, vec![("As a card", Look::Card), ("Edge to edge", Look::Edge)], || (pref("layout.cards") == json!(false)).into(), |i| set("layout.cards", json!(i == 0))),
        "glyph" => segments(name, false, &[("letters", "Letters"), ("icons", "Site icons")], || pref_text("glyph"), |v| set("glyph", json!(v))),
        "home.theme" => themes(name),
        "tabs.newPlace" => pick(key, name, &[("next", "After current"), ("top", "Top"), ("end", "Bottom")]),
        "tabs.sleep" => {
            let says = words("", "quiet");
            let now = || if pref("tabs.sleep") == json!(false) { "never".to_string() } else { pref_text("tabs.sleep.pace") };
            let seg = segments(name, true, &PACES.map(|p| (p.0, p.1)), now, |v| {
                if v != "never" {
                    set("tabs.sleep.pace", json!(v));
                }
                set("tabs.sleep", json!(v != "never"));
            });
            let all = stack(7, "");
            _ = seg.node.as_ref().map(|n| all.append(n));
            all.append(&says);
            Made::of(&all, move || {
                (seg.update)();
                note(&says, PACES.iter().find(|p| p.0 == now()).map_or("", |p| p.2).into());
            })
        }
        "tabs.close.after" => choice(name, [(0, "Never"), (12, "After 12 hours"), (24, "After a day"), (168, "After a week"), (720, "After a month")].map(|(n, t)| (json!(n), t)).to_vec(), || pref("tabs.close.after"), |v| set("tabs.close.after", v)),
        "search.engine" => search_engine(key, name),
        "search.shift" => search_shift(key, name),
        "search.suggest" => toggle(key, name, false).says(|| Some(suggest_note())),
        "search.keywords" => keywords(),
        "tiles.style" => pick(key, name, &[("dwindle", "Dwindle"), ("master", "Main and stack"), ("columns", "Columns"), ("grid", "Grid")]),
        "tiles.border" => segments(name, false, &[("off", "Off"), ("line", "Line"), ("glow", "Glow")], || pref_text("tiles.border"), |v| set("tiles.border", json!(v))),
        "tiles.gap" => slider(name, 32.0, " px", || pref("tiles.gap").as_f64().unwrap_or(8.0), |v| set("tiles.gap", json!(v))),
        "bookmarks.import" => action("Choose a file…", "bookmarks.import"),
        "bookmarks.export" => action("Save…", "bookmarks.export"),
        "pageZoom" => zoom_steps(key, name),
        "start.fresh" => choice(name, vec![(json!(false), "Continue where you left off"), (json!(true), "Open a New Tab page")], || json!(pref_on("start.fresh")), |v| set("start.fresh", v)),
        // Kept as "sites keep their sign-ins", which is the other way round.
        "sites.keep" => toggle(key, name, true),
        "downloads.folder" => action("Change…", "downloads.folder").says(move || Some(pref_text(&own)).filter(|f| !f.is_empty()).or(Some("Your Downloads folder".into()))),
        "clear.history" => action("Clear…", "clear.history"),
        "clear.cookies" => action("Sign out of everything", "clear.cookies"),
        "clear.cache" => action("Clear", "clear.cache"),
        "updates.version" => {
            let (version, engine) = facts(|f| (f.state.platform.version.clone(), format!("{} {}", f.state.platform.engine_name, f.state.platform.engine)));
            Made::of(&label(&version, "quiet"), || {}).says(move || Some(engine.clone()))
        }
        _ => toggle(key, name, false),
    }
}
