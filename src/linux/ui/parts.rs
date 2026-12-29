//! Widgets GTK doesn't have: icons drawn from outlines, frames that are put in an exact place, the ring round a tile,
//! the list of tabs that makes way for the one being carried, and a middle column of limited width.

use crate::tiles::Rect;
use gtk::{gdk, glib, graphene, gsk, prelude::*, subclass::prelude::*};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    time::Instant,
};

macro_rules! widget {
    ($(#[$about:meta])* $name:ident) => {
        glib::wrapper! {
            $(#[$about])*
            pub struct $name(ObjectSubclass<imp::$name>)
                @extends gtk::Widget,
                @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
        }
    };
}
widget!(
    /// One icon in the colour of the text around it.
    Icon
);
widget!(
    /// Holds one thing, and cuts it to its place among the others.
    Frame
);
widget!(
    /// What lies on a tile: its border, the ring of the one you're on, the handle that moves it, and the face of an empty one.
    Pane
);
widget!(
    /// Tabs below each other, or pins in rows of squares.
    Lane
);
widget!(
    /// Keeps what it holds to a width, in the middle.
    Clamp
);

fn rect(r: Rect) -> graphene::Rect {
    graphene::Rect::new(r.x as f32, r.y as f32, r.w as f32, r.h as f32)
}
fn shift(x: f64, y: f64) -> Option<gsk::Transform> {
    Some(gsk::Transform::new().translate(&graphene::Point::new(x as f32, y as f32)))
}
fn drop_children(of: &gtk::Widget) {
    while let Some(child) = of.first_child() {
        child.unparent();
    }
}
/// A widget's children, first to last.
pub fn children(of: &impl IsA<gtk::Widget>) -> impl Iterator<Item = gtk::Widget> {
    std::iter::successors(of.as_ref().first_child(), |w| w.next_sibling())
}

const NEON: [(f32, f32, f32); 3] = [(0.0, 0.682, 1.0), (0.478, 0.361, 1.0), (0.0, 1.0, 0.835)];

mod imp {
    use super::*;

    macro_rules! class {
        ($name:ident, $known:literal) => {
            #[glib::object_subclass]
            impl ObjectSubclass for $name {
                const NAME: &'static str = $known;
                type Type = super::$name;
                type ParentType = gtk::Widget;
            }
        };
        ($name:ident, $known:literal, holds) => {
            class!($name, $known);
            impl ObjectImpl for $name {
                fn dispose(&self) {
                    drop_children(self.obj().upcast_ref());
                }
            }
        };
    }

    // ---------- Icon ----------

    #[derive(Default)]
    pub struct Icon {
        pub code: Cell<u32>,
        pub size: Cell<f64>,
    }
    class!(Icon, "DriftIcon");
    impl ObjectImpl for Icon {}
    impl WidgetImpl for Icon {
        fn measure(&self, _: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            let size = self.size.get().ceil() as i32;
            (size, size, -1, -1)
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let (me, size) = (self.obj(), self.size.get());
            let Some(path) = outline(self.code.get()) else { return };
            snapshot.save();
            snapshot.translate(&graphene::Point::new(((me.width() as f64 - size) / 2.0) as f32, ((me.height() as f64 - size) / 2.0) as f32));
            snapshot.scale((size / 500.0) as f32, (size / 500.0) as f32);
            snapshot.append_fill(&path, gsk::FillRule::Winding, &me.color());
            snapshot.restore();
        }
    }

    // ---------- Frame ----------

    #[derive(Default)]
    pub struct Frame {
        pub place: Cell<Rect>,
        pub size: Cell<(i32, i32)>,
    }
    class!(Frame, "DriftFrame", holds);
    impl WidgetImpl for Frame {
        /// It takes what it is given: a page never keeps the window from getting smaller.
        fn measure(&self, way: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            if let Some(child) = self.obj().first_child() {
                _ = child.measure(way, -1);
            }
            (0, 0, -1, -1)
        }

        /// What it holds has its new size at once, while the frame may still be on the way there.
        fn size_allocate(&self, _: i32, _: i32, _: i32) {
            if let Some(child) = self.obj().first_child() {
                let (w, h) = self.size.get();
                let w = w.max(child.measure(gtk::Orientation::Horizontal, -1).0);
                child.allocate(w, h.max(child.measure(gtk::Orientation::Vertical, w).0), -1, None);
            }
        }
    }

    // ---------- Pane ----------

    #[derive(Default)]
    pub struct Pane {
        pub place: Cell<Rect>,
        pub look: Cell<super::Look>,
        /// How far the glow has gone round, 0 to 1.
        pub turn: Cell<f32>,
    }
    class!(Pane, "DriftPane", holds);
    impl WidgetImpl for Pane {
        /// The pointer goes through to the page, but not through what is on the pane.
        fn contains(&self, _: f64, _: f64) -> bool {
            false
        }

        fn size_allocate(&self, w: i32, h: i32, _: i32) {
            let me = self.obj();
            let (Some(face), Some(grab)) = (me.first_child(), me.last_child()) else { return };
            for child in [&face, &grab] {
                _ = child.measure(gtk::Orientation::Horizontal, -1);
                _ = child.measure(gtk::Orientation::Vertical, -1);
            }
            face.allocate(w.max(1), h.max(1), -1, None);
            grab.allocate(56, 13, -1, shift((w as f64 / 2.0 - 28.0).round(), 0.0));
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let (me, look) = (self.obj(), self.look.get());
            let (w, h) = (me.width() as f64, me.height() as f64);
            let ink = me.color();
            let ink = |a: f32| gdk::RGBA::new(ink.red(), ink.green(), ink.blue(), a);
            if let Some(face) = me.first_child() {
                me.snapshot_child(&face, snapshot);
            }
            let edge = gsk::RoundedRect::from_rect(rect(Rect { x: 0.0, y: 0.0, w, h }), look.radius);
            if look.float {
                snapshot.append_outset_shadow(&edge, &gdk::RGBA::new(0.0, 0.0, 0.0, 0.3), 0.0, 8.0, 0.0, 24.0);
                snapshot.append_outset_shadow(&edge, &ink(0.16), 0.0, 0.0, 1.0, 0.0);
            } else {
                snapshot.append_border(&edge, &[1.0; 4], &[ink(0.1); 4]);
            }
            if look.ring != super::Ring::None {
                // Above the topmost tiles there is only the title bar.
                let (out, top) = (look.out as f64, if self.place.get().y < 2.0 { 0.0 } else { look.out as f64 });
                self.ring(snapshot, Rect { x: -out, y: -top, w: w + 2.0 * out, h: h + out + top }, look.radius + look.out, look.ring == super::Ring::Glow);
            }
            if let Some(grab) = me.last_child() {
                me.snapshot_child(&grab, snapshot);
            }
        }
    }
    impl Pane {
        /// The glow runs round in short pieces of one colour each, so that only the border is drawn anew and never the page in it.
        fn ring(&self, snapshot: &gtk::Snapshot, r: Rect, radius: f32, glow: bool) {
            let edge = gsk::RoundedRect::from_rect(rect(r), radius);
            let blue = gdk::RGBA::new(NEON[0].0, NEON[0].1, NEON[0].2, 1.0);
            if !glow {
                return snapshot.append_border(&edge, &[2.0; 4], &[blue; 4]);
            }
            let (cx, cy) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
            let colour = |x: f64, y: f64| {
                let round = ((x - cx).atan2(cy - y) / std::f64::consts::TAU) as f32 - self.turn.get();
                let at = round.rem_euclid(1.0) * 3.0;
                let (a, b, k) = (NEON[at as usize % 3], NEON[(at as usize + 1) % 3], at.fract());
                gdk::RGBA::new(a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k, a.2 + (b.2 - a.2) * k, 1.0)
            };
            let k = (radius as f64).max(2.0);
            for (x, y) in [(r.x, r.y), (r.x + r.w - k, r.y), (r.x, r.y + r.h - k), (r.x + r.w - k, r.y + r.h - k)] {
                snapshot.push_clip(&rect(Rect { x, y, w: k, h: k }));
                snapshot.append_border(&edge, &[2.0; 4], &[colour(x + k / 2.0, y + k / 2.0); 4]);
                snapshot.pop();
            }
            let piece = |from: f64, to: f64, draw: &dyn Fn(f64, f64)| {
                let mut at = from;
                while at < to {
                    let next = (at + 24.0).min(to);
                    draw(at, next - at);
                    at = next;
                }
            };
            piece(r.x + k, r.x + r.w - k, &|x, w| {
                for y in [r.y, r.y + r.h - 2.0] {
                    snapshot.append_color(&colour(x + w / 2.0, y), &rect(Rect { x, y, w, h: 2.0 }));
                }
            });
            piece(r.y + k, r.y + r.h - k, &|y, h| {
                for x in [r.x, r.x + r.w - 2.0] {
                    snapshot.append_color(&colour(x, y + h / 2.0), &rect(Rect { x, y, w: 2.0, h }));
                }
            });
        }
    }

    // ---------- Lane ----------

    pub struct Slide {
        pub from: (f64, f64),
        pub to: (f64, f64),
        pub since: Instant,
        pub time: f64,
    }
    impl Slide {
        pub fn now(&self) -> (f64, f64) {
            let k = 1.0 - (1.0 - (self.since.elapsed().as_secs_f64() / self.time.max(0.001)).min(1.0)).powi(3);
            (self.from.0 + (self.to.0 - self.from.0) * k, self.from.1 + (self.to.1 - self.from.1) * k)
        }
    }

    #[derive(Default)]
    pub struct Lane {
        /// Squares side by side, at most this large. 0: rows.
        pub square: Cell<f64>,
        /// One to a line.
        pub single: Cell<bool>,
        pub slides: RefCell<HashMap<gtk::Widget, Slide>>,
        pub held: RefCell<Option<gtk::Widget>>,
        pub ticking: Cell<bool>,
    }
    class!(Lane, "DriftLane", holds);
    impl WidgetImpl for Lane {
        fn request_mode(&self) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::HeightForWidth
        }

        fn measure(&self, way: gtk::Orientation, width: i32) -> (i32, i32, i32, i32) {
            if way == gtk::Orientation::Horizontal {
                for child in children(&*self.obj()) {
                    _ = child.measure(way, -1);
                }
                return (0, 0, -1, -1);
            }
            let tall = self.places(if width < 0 { 212 } else { width }).last().map_or(0.0, |p| p.1.y + p.1.h).ceil() as i32;
            (tall, tall, -1, -1)
        }

        fn size_allocate(&self, w: i32, _: i32, _: i32) {
            let slides = self.slides.borrow();
            for (child, r) in self.places(w) {
                let (dx, dy) = slides.get(&child).map_or((0.0, 0.0), |s| s.now());
                let least = child.measure(gtk::Orientation::Horizontal, -1).0;
                child.allocate((r.w as i32).max(least), r.h as i32, -1, shift(r.x + dx, r.y + dy));
            }
        }

        /// The one in the hand is drawn over the others.
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let (me, held) = (self.obj(), self.held.borrow());
            for child in children(&*me).filter(|c| Some(c) != held.as_ref()) {
                me.snapshot_child(&child, snapshot);
            }
            if let Some(held) = &*held {
                me.snapshot_child(held, snapshot);
            }
        }
    }
    impl Lane {
        pub fn places(&self, width: i32) -> Vec<(gtk::Widget, Rect)> {
            let (all, width, square) = (children(&*self.obj()).collect::<Vec<_>>(), width as f64, self.square.get());
            let mut y = 0.0;
            if square == 0.0 {
                let mut place = |child: gtk::Widget| {
                    let h = child.measure(gtk::Orientation::Vertical, -1).1 as f64;
                    let at = Rect { x: 0.0, y, w: width, h };
                    y += h + 2.0;
                    (child, at)
                };
                return all.into_iter().map(&mut place).collect();
            }
            super::squares(all.len(), width, square, self.single.get()).into_iter().zip(all).map(|(r, w)| (w, r)).collect()
        }
    }

    // ---------- Clamp ----------

    #[derive(Default)]
    pub struct Clamp {
        pub most: Cell<i32>,
    }
    class!(Clamp, "DriftClamp", holds);
    impl WidgetImpl for Clamp {
        fn request_mode(&self) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::HeightForWidth
        }

        fn measure(&self, way: gtk::Orientation, width: i32) -> (i32, i32, i32, i32) {
            let Some(child) = self.obj().first_child() else { return (0, 0, -1, -1) };
            let least = child.measure(gtk::Orientation::Horizontal, -1).0;
            if way == gtk::Orientation::Horizontal {
                return (0, least.max(self.most.get()), -1, -1);
            }
            let (low, tall, ..) = child.measure(way, if width < 0 { self.most.get() } else { width.min(self.most.get()) }.max(least));
            (low, tall, -1, -1)
        }

        fn size_allocate(&self, w: i32, h: i32, _: i32) {
            if let Some(child) = self.obj().first_child() {
                let wide = w.min(self.most.get()).max(child.measure(gtk::Orientation::Horizontal, -1).0);
                child.allocate(wide, h.max(child.measure(gtk::Orientation::Vertical, wide).0), -1, shift(((w - wide) / 2).max(0) as f64, 0.0));
            }
        }
    }
}

/// Pinned squares: up to four a row, each row filling the width; one row of fewer than three keeps three places.
fn squares(count: usize, width: f64, square: f64, single: bool) -> Vec<Rect> {
    if count == 0 {
        return vec![];
    }
    let lines = count.div_ceil(if single { 1 } else { 4 });
    let rows: Vec<(usize, f64)> = (0..lines)
        .map(|line| {
            let n = count / lines + usize::from(line < count % lines);
            let places = if lines == 1 && !single { n.max(3) } else { n } as f64;
            (n, ((width - (places - 1.0) * 4.0) / places).floor())
        })
        .collect();
    let tall = rows.iter().map(|r| r.1).fold(square, f64::min).max(8.0);
    rows.iter().enumerate().flat_map(|(line, (n, w))| (0..*n).map(move |i| Rect { x: i as f64 * (w + 4.0), y: line as f64 * (tall + 4.0), w: *w, h: tall })).collect()
}

/// The outline of an icon, 500 units to a side.
fn outline(code: u32) -> Option<gsk::Path> {
    thread_local!(static KNOWN: RefCell<HashMap<u32, Option<gsk::Path>>> = RefCell::default());
    KNOWN.with_borrow_mut(|known| {
        known
            .entry(code)
            .or_insert_with(|| {
                let line = include_str!("../../../assets/icons-linux.txt").lines().find(|l| l.split(' ').next() == Some(&format!("{code:X}")))?;
                gsk::Path::parse(line.split_once(' ')?.1).ok()
            })
            .clone()
    })
}

impl Icon {
    pub fn new(code: u32, size: f64) -> Self {
        let icon: Self = glib::Object::builder().property("accessible-role", gtk::AccessibleRole::Presentation).property("can-target", false).property("halign", gtk::Align::Center).property("valign", gtk::Align::Center).build();
        icon.imp().code.set(code);
        icon.imp().size.set(size);
        icon
    }

    pub fn set(&self, code: u32) {
        if self.imp().code.replace(code) != code {
            self.queue_draw();
        }
    }
}

impl Frame {
    pub fn around(what: &impl IsA<gtk::Widget>, class: &str) -> Self {
        let frame: Self = glib::Object::builder().property("overflow", gtk::Overflow::Hidden).property("visible", false).build();
        frame.add_css_class(class);
        what.set_parent(&frame);
        frame
    }

    /// Lets go of the page, which may live on without it.
    pub fn empty(&self) {
        drop_children(self.upcast_ref());
    }

    /// The size of what it holds from now on.
    pub fn resize(&self, w: f64, h: f64) {
        let size = (w.round() as i32, h.round() as i32);
        if self.imp().size.replace(size) != size {
            self.queue_allocate();
        }
    }

    /// Where it is drawn at this moment.
    pub fn put(&self, place: Rect) {
        if self.imp().place.replace(place) != place {
            _ = self.parent().map(|p| p.queue_allocate());
        }
    }

    /// Both at once.
    pub fn fill(&self, place: Rect) {
        self.resize(place.w, place.h);
        self.put(place);
    }
}

/// Where a frame or a pane wants to be in an overlay.
pub fn placed(child: &gtk::Widget) -> Option<gdk::Rectangle> {
    let r = child.downcast_ref::<Frame>().map(|f| f.imp().place.get()).or_else(|| child.downcast_ref::<Pane>().map(|p| p.imp().place.get()))?;
    Some(gdk::Rectangle::new(r.x.round() as i32, r.y.round() as i32, r.w.round().max(1.0) as i32, r.h.round().max(1.0) as i32))
}

#[derive(Clone, Copy, Default, PartialEq)]
pub enum Ring {
    #[default]
    None,
    Line,
    Glow,
}

#[derive(Clone, Copy, Default, PartialEq)]
pub struct Look {
    pub ring: Ring,
    pub float: bool,
    pub radius: f32,
    /// How far outside the page the ring lies.
    pub out: f32,
}

impl Pane {
    pub fn new(face: &impl IsA<gtk::Widget>, grab: &impl IsA<gtk::Widget>) -> Self {
        let pane: Self = glib::Object::builder().build();
        pane.add_css_class("pane");
        face.set_parent(&pane);
        grab.set_parent(&pane);
        pane
    }

    pub fn put(&self, place: Rect) {
        if self.imp().place.replace(place) != place {
            _ = self.parent().map(|p| p.queue_allocate());
        }
    }

    pub fn dress(&self, look: Look) {
        if self.imp().look.replace(look) != look {
            self.queue_draw();
        }
    }

    pub fn glows(&self) -> bool {
        self.imp().look.get().ring == Ring::Glow
    }

    pub fn turn(&self, to: f32) {
        self.imp().turn.set(to);
        self.queue_draw();
    }
}

impl Lane {
    pub fn new() -> Self {
        glib::Object::builder().build()
    }

    pub fn squares(&self, most: f64, single: bool) {
        if (self.imp().square.replace(most), self.imp().single.replace(single)) != (most, single) {
            self.queue_resize();
        }
    }

    pub fn is_empty(&self) -> bool {
        self.first_child().is_none()
    }

    /// Puts its children in this order, touching only what is out of place.
    pub fn order(&self, wanted: &[gtk::Widget]) {
        for (i, child) in wanted.iter().enumerate() {
            if children(self).nth(i).as_ref() != Some(child) {
                if child.parent().is_some_and(|p| &p != self.upcast_ref::<gtk::Widget>()) {
                    child.unparent();
                }
                child.insert_before(self, children(self).nth(i).as_ref());
            }
        }
        for extra in children(self).skip(wanted.len()).collect::<Vec<_>>() {
            self.imp().slides.borrow_mut().remove(&extra);
            extra.unparent();
        }
    }

    pub fn hold(&self, child: Option<&gtk::Widget>) {
        self.imp().held.replace(child.cloned());
        self.queue_draw();
    }

    /// Moves a child away from its place, in so many seconds.
    pub fn slide(&self, child: &gtk::Widget, to: (f64, f64), time: f64) {
        let mut slides = self.imp().slides.borrow_mut();
        let from = slides.get(child).map_or((0.0, 0.0), |s| if s.to == to && time > 0.0 { (f64::NAN, 0.0) } else { s.now() });
        if from.0.is_nan() || from == to && !slides.contains_key(child) {
            return;
        }
        slides.insert(child.clone(), imp::Slide { from: if time > 0.0 { from } else { to }, to, since: Instant::now(), time });
        drop(slides);
        self.queue_allocate();
        if time > 0.0 && !self.imp().ticking.replace(true) {
            self.add_tick_callback(|lane, _| {
                lane.queue_allocate();
                let moving = lane.imp().slides.borrow().values().any(|s| s.since.elapsed().as_secs_f64() < s.time);
                lane.imp().ticking.set(moving);
                if moving { glib::ControlFlow::Continue } else { glib::ControlFlow::Break }
            });
        }
    }

    /// Everything where it belongs, at once.
    pub fn settle(&self) {
        self.imp().slides.borrow_mut().clear();
        self.hold(None);
        self.queue_allocate();
    }
}

impl Clamp {
    pub fn new(most: i32, child: &impl IsA<gtk::Widget>) -> Self {
        let clamp: Self = glib::Object::builder().build();
        clamp.imp().most.set(most);
        child.set_parent(&clamp);
        clamp
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pins_fill_their_rows() {
        let two = squares(2, 212.0, 34.0, false);
        assert!(two.len() == 2 && two[0].w == 68.0 && two[0].h == 34.0 && two[1].x == 72.0);
        let five = squares(5, 212.0, 34.0, false);
        assert_eq!(five.iter().filter(|r| r.y == 0.0).count(), 3);
        assert!(five.iter().all(|r| r.x + r.w <= 212.0) && five[3].y == 38.0);
        assert!(squares(3, 32.0, 32.0, true).iter().enumerate().all(|(i, r)| r.x == 0.0 && r.w == 32.0 && r.y == i as f64 * 36.0));
        assert!(squares(0, 212.0, 34.0, false).is_empty());
    }

    #[test]
    fn every_icon_has_an_outline() {
        let all: Vec<&str> = include_str!("../../../assets/icons-linux.txt").lines().collect();
        assert!(all.len() >= 65 && all.iter().all(|l| l.split_once(' ').is_some_and(|(c, p)| u32::from_str_radix(c, 16).is_ok() && p.starts_with('M'))));
    }
}
