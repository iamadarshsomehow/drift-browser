//! Tiles and workspaces: pages side by side, the pointer that moves them, and sets of tabs of their own.

use super::*;
use crate::tiles::{Border, Group, Rect, Side, Style};
use std::collections::HashMap;

/// How long pages take to glide to a new place.
const GLIDE: f64 = 0.19;
/// The least a tile measures, in the interface's pixels.
const LEAST: (f64, f64) = (200.0, 140.0);

/// What the pointer is moving.
pub(super) struct Carry {
    what: Hold,
    last: (f64, f64),
    /// The interface has the press, and goes on hearing of the pointer.
    from_ui: bool,
}

enum Hold {
    /// A page on its way to another place among the tiles.
    Page { id: u32, drop: Option<(u32, Option<Side>)> },
    /// One that floats, moved or sized.
    Float { id: u32, size: bool },
    Size(u32),
    Pull(Border),
}

/// Where a page is drawn while it glides.
pub(super) struct Glide {
    id: u32,
    from: Rect,
    since: Instant,
}

impl From<RECT> for Rect {
    fn from(r: RECT) -> Self {
        Rect { x: r.left as f64, y: r.top as f64, w: (r.right - r.left) as f64, h: (r.bottom - r.top) as f64 }
    }
}

fn pixels(r: Rect) -> RECT {
    RECT { left: r.x.round() as i32, top: r.y.round() as i32, right: (r.x + r.w).round() as i32, bottom: (r.y + r.h).round() as i32 }
}

fn held(key: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(key.0 as i32) < 0 }
}

const STYLES: [(&str, Style, &str); 4] = [("dwindle", Style::Dwindle, "Dwindle"), ("master", Style::Master, "Main and stack"), ("columns", Style::Columns, "Columns"), ("grid", Style::Grid, "Grid")];

impl App {
    // ---------- Which pages are together ----------

    pub(super) fn group(&self, id: u32) -> Option<&Group> {
        self.groups.iter().find(|g| g.has(id))
    }

    fn group_mut(&mut self, id: u32) -> Option<&mut Group> {
        self.groups.iter_mut().find(|g| g.has(id))
    }

    /// The pages on screen, or that would be if Settings weren't over them.
    pub(super) fn visible(&self) -> Vec<u32> {
        match self.group(self.active) {
            Some(g) if !g.big && !self.page_full => g.pages(),
            _ => vec![self.active],
        }
    }

    /// The page you were on last among those together with this one.
    pub(super) fn mate(&self, id: u32) -> Option<u32> {
        self.group(id)?.pages().into_iter().filter(|p| *p != id).max_by_key(|p| self.tab(*p).map_or(0, |t| t.order))
    }

    fn style(&self) -> Style {
        let name = self.prefs.text("tiles.style");
        STYLES.iter().find(|s| s.0 == name).map_or(Style::Dwindle, |s| s.1)
    }

    fn gap(&self) -> f64 {
        (self.prefs.num("tiles.gap") * self.scale).round()
    }

    fn fits(&self, g: &Group) -> bool {
        let (w, h) = (LEAST.0 * self.scale, LEAST.1 * self.scale);
        g.places(self.area.into(), self.gap()).iter().all(|(id, r)| g.floating(*id) || r.w >= w && r.h >= h)
    }

    /// The tiles as they would be with a page beside another, if there is room for that.
    fn beside(&self, id: u32, beside: u32, side: Option<Side>) -> Option<Group> {
        let mut g = self.group(beside).cloned().unwrap_or_else(|| Group::of(beside));
        g.insert(id, beside, side, self.style(), self.area.into(), self.gap());
        g.big = false;
        (id != beside && self.fits(&g)).then_some(g)
    }

    /// Puts a page beside another. False: there is no room for it, and nothing changed.
    pub(super) fn tile(&mut self, id: u32, beside: u32, side: Option<Side>) -> bool {
        let Some(space) = self.tab(beside).map(|t| t.space).filter(|_| self.tab(id).is_some()) else { return false };
        let Some(g) = self.beside(id, beside, side) else { return false };
        self.ungroup(id);
        if self.tab(id).is_some_and(|t| t.space != space) {
            self.relocate(id, space);
        }
        self.groups.retain(|old| !old.has(beside));
        self.groups.push(g);
        self.dirty = true;
        self.save_soon();
        true
    }

    pub(super) fn ungroup(&mut self, id: u32) {
        let Some(at) = self.groups.iter().position(|g| g.has(id)) else { return };
        self.groups[at].remove(id);
        if self.groups[at].pages().len() < 2 {
            self.groups.remove(at);
        }
        self.dirty = true;
        self.save_soon();
    }

    /// A tab just made takes its place among the tiles, if that is how new ones open.
    pub(super) fn welcome(&mut self, id: u32, from: u32) {
        if self.prefs.on("tiles.auto") {
            self.tile(id, from, None);
        }
    }

    fn open_beside(&mut self) {
        let from = self.active;
        if self.active().blank() {
            return self.toast("Open a page here first");
        }
        let at = (self.at(from) + 1).max(self.pins());
        let id = self.add_tab("", at);
        self.tab_mut(id).private = self.active().private;
        if !self.tile(id, from, None) {
            self.tabs.retain(|t| t.id != id);
            return self.toast("There's no room for another tile here");
        }
        self.activate(id);
    }

    fn tile_all(&mut self) {
        let from = self.active;
        let rest: Vec<u32> = self.tabs.iter().filter(|t| t.space == self.space && !t.blank() && !t.pinned && t.id != from && self.group(from).is_none_or(|g| !g.has(t.id))).map(|t| t.id).collect();
        if rest.is_empty() || self.active().blank() {
            return self.toast("There are no other pages here to tile");
        }
        let (all, mut done, mut beside) = (rest.len(), 0, from);
        for id in rest {
            if !self.tile(id, beside, None) {
                break;
            }
            (beside, done) = (id, done + 1);
        }
        if done < all {
            self.toast(&format!("{} more {} fit here", all - done, if all - done == 1 { "page doesn't" } else { "pages don't" }));
        }
        self.activate(from);
    }

    pub(super) fn restyle(&mut self) {
        let style = self.style();
        if let Some(g) = self.group_mut(self.active) {
            g.arrange(style);
        }
        self.arrange(true);
        self.save_soon();
    }

    // ---------- Workspaces ----------

    /// Where a workspace's tabs lie in the row of all tabs: its first, the first after its pins, and the first after it.
    pub(super) fn span(&self, space: u8) -> (usize, usize, usize) {
        let count = |f: &dyn Fn(&Tab) -> bool| self.tabs.iter().filter(|t| f(t)).count();
        let start = count(&|t| t.space < space);
        let pins = start + count(&|t| t.space == space && t.pinned);
        (start, pins, start + count(&|t| t.space == space))
    }

    pub(super) fn spaces(&self) -> Vec<(u8, usize)> {
        (1..=9).map(|n| (n, self.tabs.iter().filter(|t| t.space == n).count())).filter(|s| s.1 > 0 || s.0 == self.space).collect()
    }

    /// The tab of a workspace you were on last.
    pub(super) fn latest(&self, wanted: impl Fn(&Tab) -> bool) -> Option<u32> {
        self.tabs.iter().filter(|t| wanted(t)).max_by_key(|t| (t.order, t.seen)).map(|t| t.id)
    }

    pub(super) fn latest_elsewhere(&self) -> Option<u32> {
        self.latest(|t| t.space != self.space)
    }

    pub(super) fn go_space(&mut self, n: u8) {
        if n == self.space || !(1..=9).contains(&n) {
            return;
        }
        let id = self.latest(|t| t.space == n).unwrap_or_else(|| {
            self.space = n;
            self.add_tab("", self.span(n).2)
        });
        self.activate(id);
    }

    fn new_space(&mut self) {
        match self.free_space() {
            Some(n) => self.go_space(n),
            None => self.toast("Nine workspaces is as many as there are"),
        }
    }

    pub(super) fn free_space(&self) -> Option<u8> {
        (1..=9).find(|n| *n != self.space && self.tabs.iter().all(|t| t.space != *n))
    }

    fn step_space(&mut self, by: usize) {
        let all: Vec<u8> = self.spaces().iter().map(|s| s.0).collect();
        let at = all.iter().position(|n| *n == self.space).unwrap_or(0);
        self.go_space(all[(at + by) % all.len()]);
    }

    /// Moves a tab's place in the row to another workspace's end.
    fn relocate(&mut self, id: u32, space: u8) {
        let mut t = self.tabs.remove(self.at(id));
        t.space = space;
        let (_, pins, end) = self.span(space);
        self.tabs.insert(if t.pinned { pins } else { end }, t);
    }

    pub(super) fn send_to_space(&mut self, id: u32, n: u8) {
        if self.tab(id).is_none_or(|t| t.blank() || t.space == n) || !(1..=9).contains(&n) {
            return;
        }
        self.ungroup(id);
        self.relocate(id, n);
        self.dirty = true;
        self.save_soon();
        if id == self.active {
            self.space = n;
            self.activate(id);
        } else {
            self.arrange(true);
        }
        self.toast(&format!("Moved to workspace {n}"));
    }

    /// A workspace left with nothing in it goes.
    pub(super) fn tidy_spaces(&mut self) {
        let here = self.space;
        for n in (1..=9).filter(|n| *n != here) {
            if self.tabs.iter().filter(|t| t.space == n).all(|t| t.blank() && t.view == 0) {
                let gone: Vec<u32> = self.tabs.iter().filter(|t| t.space == n).map(|t| t.id).collect();
                gone.iter().for_each(|id| self.ungroup(*id));
                self.tabs.retain(|t| t.space != n);
            }
        }
    }

    // ---------- Commands ----------

    pub(super) fn run_tiles(&mut self, what: &str) {
        let (id, area, gap, style) = (self.active, Rect::from(self.area), self.gap(), self.style());
        match what {
            "tiles.open" => return self.open_beside(),
            "tiles.all" => return self.tile_all(),
            "space.next" => return self.step_space(1),
            "space.previous" => return self.step_space(self.spaces().len() - 1),
            "space.new" => return self.new_space(),
            "tiles.style" => {
                let now = self.prefs.text("tiles.style");
                let next = STYLES[(STYLES.iter().position(|s| s.0 == now).unwrap_or(0) + 1) % STYLES.len()];
                self.set("tiles.style", json!(next.0));
                return self.toast(&format!("Layout: {}", next.2));
            }
            _ => {}
        }
        let Some(g) = self.group_mut(id) else {
            return self.toast(&match self.keys.held("tiles.open") {
                Some(key) => format!("There's only one page here. {key} opens one beside it."),
                None => "There's only one page here".into(),
            });
        };
        let side = |s: &str| match s {
            "Left" | "left" => Side::Left,
            "Right" | "right" => Side::Right,
            "Up" | "up" => Side::Up,
            _ => Side::Down,
        };
        match what {
            "tiles.leave" => {
                self.ungroup(id);
                return self.activate(id);
            }
            "tiles.big" => g.big = !g.big,
            "tiles.lift" => {
                if !g.lift(id, style, area, gap) {
                    return self.toast("One tile has to stay under those that float");
                }
            }
            "tiles.turn" => g.turn(id),
            "tiles.even" => g.even(),
            "tiles.left" | "tiles.right" | "tiles.up" | "tiles.down" => {
                if let Some(next) = g.neighbour(id, side(&what[6..]), area, gap) {
                    self.activate(next);
                }
                return;
            }
            _ => {
                if let Some(to) = what.strip_prefix("tiles.swap") {
                    if let Some(other) = g.neighbour(id, side(to), area, gap) {
                        g.swap(id, other);
                    }
                } else if let Some(to) = what.strip_prefix("tiles.push") {
                    g.nudge(id, side(to), 0.04);
                }
            }
        }
        self.open_visible();
        self.arrange(true);
        self.focus_now();
        self.save_soon();
    }

    // ---------- Places on screen ----------

    fn placed(&self) -> Vec<(u32, RECT)> {
        match self.group(self.active) {
            Some(g) if !g.big && !self.page_full => g.places(self.area.into(), self.gap()).into_iter().map(|(id, r)| (id, pixels(r))).collect(),
            _ => vec![(self.active, self.area)],
        }
    }

    /// The place of the page you're on. Settings take all of it.
    pub(super) fn card(&self) -> RECT {
        self.places.iter().find(|p| p.0 == self.active && !self.settings).map_or(self.area, |p| p.1)
    }

    /// Puts the pages on screen in their places, and lets the others rest. `glide`: they move there rather than jump.
    pub(super) fn arrange(&mut self, glide: bool) {
        if self.tabs.is_empty() {
            return;
        }
        let next = self.placed();
        let before: Vec<(u32, Rect)> = self.places.iter().map(|(id, r)| (*id, self.drawn(*id, (*r).into()))).collect();
        let glide = glide && next.len().max(before.len()) > 1 && !self.minimized && !self.prefs.on("motion.instant") && next.iter().any(|p| before.iter().any(|b| b.0 == p.0));
        let since = Instant::now();
        self.gliding = if glide {
            next.iter()
                .map(|(id, r)| (*id, before.iter().find(|b| b.0 == *id).map_or_else(|| Rect::from(*r).shrunk(0.88), |b| b.1), Rect::from(*r)))
                .filter(|(_, from, to)| from != to)
                .map(|(id, from, _)| Glide { id, from, since })
                .collect()
        } else {
            vec![]
        };
        self.places = next;
        for t in &mut self.tabs {
            let Some(l) = &t.layer else { continue };
            let place = self.places.iter().find(|p| p.0 == t.id).filter(|_| !self.minimized);
            unsafe {
                if let Some((_, r)) = place {
                    _ = l.ctl.SetBounds(*r);
                    t.asleep = false;
                }
                if flag(|p| l.ctl.IsVisible(p)) != place.is_some() {
                    if place.is_some() {
                        l.lean(false);
                    }
                    _ = l.ctl.SetIsVisible(place.is_some());
                }
            }
        }
        let shown: Vec<&Layer> = self.places.iter().filter_map(|p| self.tab(p.0)?.shown()).collect();
        if let Err(e) = self.stage.show(&shown) {
            self.log("show", e);
        }
        if self.gliding.is_empty() { self.stop_timer(TIMER_GLIDE) } else { self.timer(TIMER_GLIDE, 10) }
        self.draw();
        self.dirty = true;
    }

    fn drawn(&self, id: u32, to: Rect) -> Rect {
        self.gliding.iter().find(|g| g.id == id).map_or(to, |g| {
            let k = (g.since.elapsed().as_secs_f64() / GLIDE).min(1.0);
            g.from.toward(&to, 1.0 - (1.0 - k).powi(3))
        })
    }

    /// Draws every page where it is at this moment.
    pub(super) fn draw(&mut self) {
        let radius = (self.radius() * self.scale) as f32;
        for (id, r) in &self.places {
            if let Some(l) = self.tab(*id).and_then(|t| t.layer.as_ref()) {
                _ = l.place(&self.drawn(*id, (*r).into()), radius);
            }
        }
        if let Err(e) = self.stage.commit() {
            self.log("draw", e);
        }
        if self.gliding.iter().all(|g| g.since.elapsed().as_secs_f64() >= GLIDE) {
            self.gliding.clear();
            self.stop_timer(TIMER_GLIDE);
        }
        _ = unsafe { InvalidateRect(Some(self.hwnd), None, false) };
    }

    /// The places as the interface draws round them. Nothing while one page has it all.
    pub(super) fn tiles_state(&self) -> Value {
        let s = self.scale;
        let Some(g) = self.group(self.active).filter(|_| !self.page_full) else { return json!([]) };
        let all = self.places.iter().map(|(id, r)| {
            let blank = self.tab(*id).is_none_or(|t| t.blank());
            json!({"id": id, "x": r.left as f64 / s, "y": r.top as f64 / s, "w": (r.right - r.left) as f64 / s, "h": (r.bottom - r.top) as f64 / s, "float": g.floating(*id), "blank": blank})
        });
        Value::Array(all.collect())
    }

    // ---------- The pointer ----------

    /// The interface hands over a page: by its handle, or a tab pulled out of the column.
    pub(super) fn grab(&mut self, id: u32) {
        // The word of it comes a little later than the pull. A finger moves no pages.
        if self.tab(id).is_none() || self.settings || self.page_full || !self.input.is_pressed() {
            return;
        }
        let what = if self.group(id).is_some_and(|g| g.floating(id) && !g.big) { Hold::Float { id, size: false } } else { Hold::Page { id, drop: None } };
        self.carry = Some(Carry { what, last: self.pointer, from_ui: true });
    }

    /// Lets go without doing anything.
    pub(super) fn let_go(&mut self) {
        if let Some(carry) = self.carry.take() {
            self.hint(None);
            if !carry.from_ui {
                _ = unsafe { ReleaseCapture() };
            }
        }
    }

    fn hint(&self, at: Option<Rect>) {
        let s = self.scale;
        self.send(json!({"type": "hint", "at": at.map(|r| json!({"x": r.x / s, "y": r.y / s, "w": r.w / s, "h": r.h / s}))}));
    }

    fn border_at(&self, x: f64, y: f64) -> Option<Border> {
        if self.places.len() < 2 || self.settings || self.field.is_some() || self.menu.is_some() || self.question.is_some() {
            return None;
        }
        let p = POINT { x: x as i32, y: y as i32 };
        let g = self.group(self.active)?;
        let covered = self.regions.iter().any(|r| layers::inside(r, p)) || self.places.iter().any(|(id, r)| g.floating(*id) && layers::inside(r, p));
        if covered { None } else { g.border(x, y, self.area.into(), self.gap()) }
    }

    /// The cursor over a border that can be pulled.
    pub(super) fn border_cursor(&self) -> Option<PCWSTR> {
        let across = match &self.carry {
            Some(Carry { what: Hold::Pull(b), .. }) => b.across,
            Some(_) => return None,
            None if self.input.is_held() => return None,
            None => self.border_at(self.pointer.0, self.pointer.1)?.across,
        };
        Some(if across { IDC_SIZEWE } else { IDC_SIZENS })
    }

    /// The pointer moving pages and borders. True: nobody else should hear of this.
    pub(super) fn carried(&mut self, msg: u32, l: LPARAM) -> bool {
        if msg == WM_MOUSEWHEEL || msg == WM_MOUSEHWHEEL {
            return self.carry.as_ref().is_some_and(|c| !c.from_ui);
        }
        let p = layers::point(l);
        let (x, y) = (p.x as f64, p.y as f64);
        self.pointer = (x, y);
        if self.carry.is_none() {
            return self.take_hold(msg, p);
        }
        let ours = self.carry.as_ref().is_some_and(|c| !c.from_ui);
        match msg {
            WM_MOUSEMOVE if !ours && !self.input.is_pressed() => self.let_go(),
            WM_MOUSEMOVE => self.carry_to(x, y),
            WM_LBUTTONUP | WM_RBUTTONUP => {
                self.carry_to(x, y);
                self.put_down();
                if ours {
                    _ = unsafe { ReleaseCapture() };
                }
            }
            _ => {}
        }
        ours
    }

    fn take_hold(&mut self, msg: u32, p: POINT) -> bool {
        let left = msg == WM_LBUTTONDOWN;
        if self.places.len() < 2 || self.settings || self.input.is_held() || ![WM_LBUTTONDOWN, WM_LBUTTONDBLCLK, WM_RBUTTONDOWN].contains(&msg) {
            return false;
        }
        let (x, y) = (p.x as f64, p.y as f64);
        let what = if msg == WM_LBUTTONDBLCLK {
            if self.border_at(x, y).is_none() {
                return false;
            }
            self.run_tiles("tiles.even");
            return true;
        } else if held(VK_MENU) {
            let Which::Page(id) = self.scene().at(p) else { return false };
            if id != self.active {
                self.activate(id);
            }
            match (self.group(id).is_some_and(|g| g.floating(id)), left) {
                (true, _) => Hold::Float { id, size: !left },
                (_, true) => Hold::Page { id, drop: None },
                _ => Hold::Size(id),
            }
        } else if let Some(b) = self.border_at(x, y).filter(|_| left) {
            Hold::Pull(b)
        } else {
            return false;
        };
        self.carry = Some(Carry { what, last: (x, y), from_ui: false });
        unsafe { SetCapture(self.hwnd) };
        true
    }

    fn carry_to(&mut self, x: f64, y: f64) {
        let Some(mut carry) = self.carry.take() else { return };
        let (dx, dy) = (x - carry.last.0, y - carry.last.1);
        carry.last = (x, y);
        let (area, gap, least) = (Rect::from(self.area), self.gap(), LEAST.1 * self.scale);
        match &mut carry.what {
            Hold::Page { id, drop } => {
                let now = self.drop_at(*id, x, y);
                if now.as_ref().map(|n| n.0) != *drop {
                    // Nothing is promised where there is no room.
                    let fits = now.as_ref().is_some_and(|((target, side), _)| side.is_none() || self.beside(*id, *target, *side).is_some());
                    self.hint(now.as_ref().filter(|_| fits).map(|n| n.1));
                    *drop = now.map(|n| n.0);
                }
            }
            Hold::Float { id, size } => {
                let (id, size) = (*id, *size);
                if let Some(g) = self.group_mut(id) {
                    if let Some((_, r)) = g.floats.iter().find(|f| f.0 == id).copied() {
                        let (dx, dy) = (dx / area.w.max(1.0), dy / area.h.max(1.0));
                        g.move_float(id, if size { Rect { w: r.w + dx, h: r.h + dy, ..r } } else { Rect { x: r.x + dx, y: r.y + dy, ..r } });
                    }
                }
                self.arrange(false);
            }
            Hold::Size(id) => {
                let id = *id;
                if let Some(g) = self.group_mut(id) {
                    g.nudge(id, Side::Right, dx / area.w.max(1.0));
                    g.nudge(id, Side::Down, dy / area.h.max(1.0));
                }
                self.arrange(false);
            }
            Hold::Pull(b) => {
                if let Some(g) = self.group_mut(self.active) {
                    g.pull(b, x, y, area, gap, least);
                }
                self.arrange(false);
            }
        }
        self.carry = Some(carry);
    }

    /// Where a page would land if it were let go here: beside which, on what side (none: they change places), and the place it would take.
    fn drop_at(&self, id: u32, x: f64, y: f64) -> Option<((u32, Option<Side>), Rect)> {
        let (target, r) = self.places.iter().rev().map(|(t, r)| (*t, Rect::from(*r))).find(|(_, r)| r.has(x, y)).filter(|t| t.0 != id)?;
        if self.tab(target)?.blank() && self.places.len() == 1 {
            return None;
        }
        let g = self.group(target);
        let together = g.is_some_and(|g| g.has(id));
        let (u, v) = ((x - r.x) / r.w, (y - r.y) / r.h);
        if together && (0.3..0.7).contains(&u) && (0.3..0.7).contains(&v) || g.is_some_and(|g| g.floating(target)) {
            return together.then_some(((target, None), r));
        }
        let (side, half) = [(u, Side::Left), (1.0 - u, Side::Right), (v, Side::Up), (1.0 - v, Side::Down)].into_iter().min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, s)| {
            let (w, h) = (r.w / 2.0, r.h / 2.0);
            (s, match s {
                Side::Left => Rect { w, ..r },
                Side::Right => Rect { x: r.x + w, w, ..r },
                Side::Up => Rect { h, ..r },
                Side::Down => Rect { y: r.y + h, h, ..r },
            })
        })?;
        Some(((target, Some(side)), half))
    }

    fn put_down(&mut self) {
        let Some(carry) = self.carry.take() else { return };
        if let Hold::Page { id, drop } = carry.what {
            self.hint(None);
            match drop {
                Some((target, Some(side))) => {
                    if self.tile(id, target, Some(side)) { self.activate(id) } else { self.toast("There's no room for another tile here") }
                }
                Some((target, None)) => {
                    if let Some(g) = self.group_mut(id) {
                        g.swap(id, target);
                    }
                    self.arrange(true);
                }
                None => {}
            }
        }
        self.save_soon();
        self.focus_now();
    }

    /// The page under the pointer gets the keys, for those who like it so.
    pub(super) fn hovered(&mut self) {
        if self.places.len() < 2 || self.carry.is_some() || self.input.is_held() || !self.prefs.on("tiles.hover") {
            return;
        }
        let over = self.input.over();
        if over == self.hovering {
            return;
        }
        self.hovering = over;
        if let Some(Which::Page(id)) = over.filter(|_| self.field.is_none() && self.menu.is_none() && self.question.is_none() && !self.settings) {
            if id != self.active && unsafe { GetForegroundWindow() } == self.hwnd {
                self.activate(id);
            }
        }
    }

    // ---------- Kept between runs ----------

    pub(super) fn save_tiles(&self, places: &HashMap<u32, u32>) -> Vec<String> {
        self.groups.iter().filter_map(|g| serde_json::to_string(&g.renamed(places)?).ok()).collect()
    }

    pub(super) fn load_tiles(&mut self, lines: &[String], ids: &HashMap<u32, u32>) {
        for g in lines.iter().take(500).filter_map(|l| serde_json::from_str::<Group>(l).ok()?.renamed(ids)) {
            let pages = g.pages();
            let space = self.tab(pages[0]).map(|t| t.space);
            if pages.iter().all(|p| self.tab(*p).map(|t| t.space) == space && self.group(*p).is_none()) {
                self.groups.push(g);
            }
        }
    }
}
