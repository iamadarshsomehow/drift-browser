//! The interface's web view, which lets the pointer through to the pages wherever it is clear, the frames the pages are in,
//! and the names of keys.

use crate::{keys::key_name, tiles::Rect};
use gtk::{gdk, glib, prelude::*, subclass::prelude::*};
use std::cell::{Cell, RefCell};

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct UiView {
        /// Where pages are, and what the interface claims of that.
        pub pages: RefCell<Vec<Rect>>,
        pub regions: RefCell<Vec<Rect>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for UiView {
        const NAME: &'static str = "DriftUiView";
        type Type = super::UiView;
        type ParentType = webkit::WebView;
    }
    impl ObjectImpl for UiView {}
    impl WidgetImpl for UiView {
        /// GTK asks this to find what is under the pointer: where it says no, the page below gets the event.
        fn contains(&self, x: f64, y: f64) -> bool {
            !self.pages.borrow().iter().any(|r| r.has(x, y)) || self.regions.borrow().iter().any(|r| r.has(x, y))
        }
    }
}

glib::wrapper! {
    pub struct UiView(ObjectSubclass<imp::UiView>)
        @extends webkit::WebView, webkit::WebViewBase, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

/// The bindings don't open WebKit's classes to subclasses. Nothing of theirs is overridden here, only the widget's.
macro_rules! open {
    ($($class:ty),*) => {$(
        unsafe impl IsSubclassable<imp::UiView> for $class {
            fn class_init(class: &mut glib::Class<Self>) {
                <gtk::Widget as IsSubclassable<imp::UiView>>::class_init(class.upcast_ref_mut());
            }
            fn instance_init(instance: &mut glib::subclass::InitializingObject<imp::UiView>) {
                <gtk::Widget as IsSubclassable<imp::UiView>>::instance_init(instance);
            }
        }
    )*};
}
open!(webkit::WebView, webkit::WebViewBase);

impl UiView {
    pub fn new(session: &webkit::NetworkSession, content: &webkit::UserContentManager) -> Self {
        glib::Object::builder().property("network-session", session).property("user-content-manager", content).build()
    }

    pub fn set_pages(&self, pages: Vec<Rect>) {
        self.imp().pages.replace(pages);
    }

    pub fn set_regions(&self, regions: Vec<Rect>) {
        self.imp().regions.replace(regions);
    }

    /// Whether the interface has claimed this point.
    pub fn claims(&self, x: f64, y: f64) -> bool {
        self.imp().regions.borrow().iter().any(|r| r.has(x, y))
    }
}

mod frame {
    use super::*;

    #[derive(Default)]
    pub struct Frame {
        pub place: Cell<Rect>,
        pub size: Cell<(i32, i32)>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Frame {
        const NAME: &'static str = "DriftFrame";
        type Type = super::Frame;
        type ParentType = gtk::Widget;
    }
    impl ObjectImpl for Frame {
        fn dispose(&self) {
            while let Some(child) = self.obj().first_child() {
                child.unparent();
            }
        }
    }
    impl WidgetImpl for Frame {
        /// It takes what it is given: a page never keeps the window from getting smaller.
        fn measure(&self, way: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            if let Some(child) = self.obj().first_child() {
                _ = child.measure(way, -1);
            }
            (0, 0, -1, -1)
        }

        /// The page has its new size at once, while its frame may still be on the way there.
        fn size_allocate(&self, _: i32, _: i32, _: i32) {
            if let Some(child) = self.obj().first_child() {
                let (w, h) = self.size.get();
                let least = |way| child.measure(way, -1).0;
                child.allocate(w.max(least(gtk::Orientation::Horizontal)), h.max(least(gtk::Orientation::Vertical)), -1, None);
            }
        }
    }
}

glib::wrapper! {
    /// Holds one page, and cuts it to its place among the others.
    pub struct Frame(ObjectSubclass<frame::Frame>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Frame {
    pub fn around(page: &impl IsA<gtk::Widget>) -> Self {
        let frame: Self = glib::Object::builder().property("overflow", gtk::Overflow::Hidden).property("visible", false).build();
        frame.add_css_class("card");
        page.set_parent(&frame);
        frame
    }

    /// Lets go of the page, which may live on without it.
    pub fn empty(&self) {
        if let Some(page) = self.first_child() {
            page.unparent();
        }
    }

    /// The size the page has from now on.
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

    pub fn place(&self) -> gdk::Rectangle {
        let r = self.imp().place.get();
        gdk::Rectangle::new(r.x.round() as i32, r.y.round() as i32, r.w.round().max(1.0) as i32, r.h.round().max(1.0) as i32)
    }
}

/// A key's name as `keys.rs` writes it, whatever is held with it.
pub fn name_of(key: gdk::Key, code: u32) -> Option<String> {
    use gdk::Key as K;
    let vk = match key {
        K::BackSpace => 0x08,
        K::Tab | K::ISO_Left_Tab | K::KP_Tab => 0x09,
        K::Return | K::KP_Enter => 0x0D,
        K::Escape => 0x1B,
        K::space | K::KP_Space => 0x20,
        K::Page_Up | K::KP_Page_Up => 0x21,
        K::Page_Down | K::KP_Page_Down => 0x22,
        K::End | K::KP_End => 0x23,
        K::Home | K::KP_Home => 0x24,
        K::Left | K::KP_Left => 0x25,
        K::Up | K::KP_Up => 0x26,
        K::Right | K::KP_Right => 0x27,
        K::Down | K::KP_Down => 0x28,
        K::Insert | K::KP_Insert => 0x2D,
        K::Delete | K::KP_Delete => 0x2E,
        K::KP_Add => 0x6B,
        K::KP_Subtract => 0x6D,
        // The digit row by where it sits, whatever the layout types there: 1 to 9, then 0.
        _ if (10..=19).contains(&code) => 0x30 + (code - 9) % 10,
        _ => match key.name().as_deref().and_then(|n| n.strip_prefix('F')?.parse::<u32>().ok()) {
            Some(n) if (1..=24).contains(&n) => 0x6F + n,
            _ => return letter(key, code).and_then(|c| key_name(if c.is_ascii_alphabetic() { c.to_ascii_uppercase() as u32 } else { 0 }, Some(c))),
        },
    };
    key_name(vk, None)
}

/// What the key types with nothing held: in the layout in use, or in another that has Latin letters.
fn letter(key: gdk::Key, code: u32) -> Option<char> {
    let own = key.to_lower().to_unicode();
    let display = gdk::Display::default()?;
    let all = display.map_keycode(code).unwrap_or_default();
    let plain = |k: &gdk::Key| k.to_unicode().filter(|c| c.is_ascii() && !c.is_control());
    if own.is_some_and(|c| c.is_ascii_alphabetic()) {
        return own;
    }
    // Shifted signs, like the plus that sits on `=`, count as the key they are on.
    let here = all.iter().find(|(_, k)| *k == key).map(|(m, _)| m.group());
    let mut found: Vec<_> = all.iter().filter(|(m, _)| m.level() == 0).collect();
    found.sort_by_key(|(m, _)| (Some(m.group()) != here, m.group()));
    found.iter().find_map(|(_, k)| plain(k)).or(own).filter(|c| !c.is_control())
}
