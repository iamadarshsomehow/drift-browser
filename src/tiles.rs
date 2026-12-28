//! How pages share the window: a tree of splits, the way tiling window managers do it, and pages that float above it.
//! Pure: it knows ids and rectangles, nothing of the engine.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub fn has(&self, x: f64, y: f64) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }

    /// Somewhere between this and another, 0 to 1.
    pub fn toward(&self, to: &Rect, k: f64) -> Rect {
        let mix = |a: f64, b: f64| a + (b - a) * k;
        Rect { x: mix(self.x, to.x), y: mix(self.y, to.y), w: mix(self.w, to.w), h: mix(self.h, to.h) }
    }

    pub fn shrunk(&self, k: f64) -> Rect {
        Rect { x: self.x + self.w * (1.0 - k) / 2.0, y: self.y + self.h * (1.0 - k) / 2.0, w: self.w * k, h: self.h * k }
    }

    /// Cut in two with a gap between: side by side, or one above the other.
    fn cut(&self, across: bool, ratio: f64, gap: f64) -> (Rect, Rect) {
        let all = if across { self.w } else { self.h };
        // Each part counts with one gap, so that three equal columns come out equal however they are nested.
        let first = ((all + gap) * ratio - gap).max(0.0);
        let room = (all - gap).max(first);
        if across {
            (Rect { w: first, ..*self }, Rect { x: self.x + first + gap, w: room - first, ..*self })
        } else {
            (Rect { h: first, ..*self }, Rect { y: self.y + first + gap, h: room - first, ..*self })
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Left,
    Right,
    Up,
    Down,
}

impl Side {
    fn across(self) -> bool {
        matches!(self, Side::Left | Side::Right)
    }
    fn first(self) -> bool {
        matches!(self, Side::Left | Side::Up)
    }
}

/// How new pages find their place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Style {
    /// Each splits the one you're on along its longer side.
    Dwindle,
    /// One large page, the others stacked beside it.
    Master,
    Columns,
    Grid,
}

const LEAST: f64 = 0.1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Node {
    Page(u32),
    Split { across: bool, ratio: f64, parts: Box<(Node, Node)> },
}
use Node::*;

impl Node {
    fn split(across: bool, ratio: f64, a: Node, b: Node) -> Node {
        Split { across, ratio, parts: Box::new((a, b)) }
    }

    fn walk(&self, out: &mut Vec<u32>) {
        match self {
            Page(id) => out.push(*id),
            Split { parts, .. } => {
                parts.0.walk(out);
                parts.1.walk(out);
            }
        }
    }

    fn place(&self, r: Rect, gap: f64, out: &mut Vec<(u32, Rect)>) {
        match self {
            Page(id) => out.push((*id, r)),
            Split { across, ratio, parts } => {
                let (a, b) = r.cut(*across, *ratio, gap);
                parts.0.place(a, gap, out);
                parts.1.place(b, gap, out);
            }
        }
    }

    fn find(&mut self, id: u32) -> Option<&mut Node> {
        match self {
            Page(p) if *p == id => Some(self),
            Page(_) => None,
            Split { parts, .. } => {
                let (a, b) = &mut **parts;
                a.find(id).or_else(|| b.find(id))
            }
        }
    }

    /// The tree without what `keep` turns away. A split left with one part becomes that part.
    fn sifted(self, keep: &mut impl FnMut(u32) -> Option<u32>) -> Option<Node> {
        match self {
            Page(id) => keep(id).map(Page),
            Split { across, ratio, parts } => {
                let (a, b) = *parts;
                match (a.sifted(keep), b.sifted(keep)) {
                    (Some(a), Some(b)) => Some(Node::split(across, if ratio.is_finite() { ratio.clamp(LEAST, 1.0 - LEAST) } else { 0.5 }, a, b)),
                    (a, b) => a.or(b),
                }
            }
        }
    }

    /// How many pages lie in a row along one direction.
    fn along(&self, way: bool) -> f64 {
        match self {
            Split { across, parts, .. } if *across == way => parts.0.along(way) + parts.1.along(way),
            _ => 1.0,
        }
    }

    fn even(&mut self) {
        if let Split { across, ratio, parts } = self {
            let (a, b) = (parts.0.along(*across), parts.1.along(*across));
            *ratio = (a / (a + b)).clamp(LEAST, 1.0 - LEAST);
            parts.0.even();
            parts.1.even();
        }
    }

    /// Even parts in one direction.
    fn line(across: bool, mut parts: Vec<Node>) -> Option<Node> {
        let last = parts.pop()?;
        let mut done = 1.0;
        Some(parts.into_iter().rev().fold(last, |rest, one| {
            done += 1.0;
            Node::split(across, 1.0 / done, one, rest)
        }))
    }

    /// The splits from the root down to a page, as turns: false for the first part.
    fn path(&self, id: u32) -> Option<Vec<bool>> {
        match self {
            Page(p) => (*p == id).then(Vec::new),
            Split { parts, .. } => [(&parts.0, false), (&parts.1, true)].into_iter().find_map(|(part, turn)| {
                let mut rest = part.path(id)?;
                rest.insert(0, turn);
                Some(rest)
            }),
        }
    }

    fn at(&mut self, path: &[bool]) -> Option<&mut Node> {
        let Some((turn, rest)) = path.split_first() else { return Some(self) };
        match self {
            Split { parts, .. } => if *turn { &mut parts.1 } else { &mut parts.0 }.at(rest),
            Page(_) => None,
        }
    }
}

/// Pages shown together.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Group {
    pub tree: Node,
    /// Above the others, bottom to top. Their places are parts of the whole, 0 to 1.
    #[serde(default)]
    pub floats: Vec<(u32, Rect)>,
    /// Only the page you're on shows, as large as all of them.
    #[serde(default)]
    pub big: bool,
}

/// A border between two parts, which can be pulled.
#[derive(Clone, Debug, PartialEq)]
pub struct Border {
    path: Vec<bool>,
    pub across: bool,
}

impl Group {
    pub fn of(id: u32) -> Self {
        Self { tree: Page(id), floats: vec![], big: false }
    }

    /// The tiled ones in order, then those that float.
    pub fn pages(&self) -> Vec<u32> {
        let mut all = self.tiled();
        all.extend(self.floats.iter().map(|f| f.0));
        all
    }

    pub fn tiled(&self) -> Vec<u32> {
        let mut all = vec![];
        self.tree.walk(&mut all);
        all
    }

    pub fn has(&self, id: u32) -> bool {
        self.pages().contains(&id)
    }

    pub fn floating(&self, id: u32) -> bool {
        self.floats.iter().any(|f| f.0 == id)
    }

    /// Where each page goes, bottom to top.
    pub fn places(&self, area: Rect, gap: f64) -> Vec<(u32, Rect)> {
        let mut out = vec![];
        self.tree.place(area, gap, &mut out);
        out.extend(self.floats.iter().map(|(id, f)| (*id, Rect { x: area.x + f.x * area.w, y: area.y + f.y * area.h, w: f.w * area.w, h: f.h * area.h })));
        out
    }

    /// Puts a page beside another: on the side asked for, or where the style would.
    pub fn insert(&mut self, id: u32, beside: u32, side: Option<Side>, style: Style, area: Rect, gap: f64) {
        self.remove(id);
        let beside = if self.tiled().contains(&beside) { beside } else { self.tiled().last().copied().unwrap_or(beside) };
        let at = self.places(area, gap).into_iter().find(|p| p.0 == beside).map(|p| p.1).unwrap_or_default();
        let (across, first) = side.map_or((at.w >= at.h, false), |s| (s.across(), s.first()));
        if let Some(node) = self.tree.find(beside) {
            *node = if first { Node::split(across, 0.5, Page(id), Page(beside)) } else { Node::split(across, 0.5, Page(beside), Page(id)) };
        }
        if side.is_none() && style != Style::Dwindle {
            self.arrange(style);
        }
    }

    /// Takes a page out. False: it was the last one, and is still there.
    pub fn remove(&mut self, id: u32) -> bool {
        self.floats.retain(|f| f.0 != id);
        match self.tree.clone().sifted(&mut |p| (p != id).then_some(p)) {
            Some(rest) => {
                self.tree = rest;
                true
            }
            // The lowest that floats comes down in its place.
            None if !self.floats.is_empty() => {
                self.tree = Page(self.floats.remove(0).0);
                true
            }
            None => false,
        }
    }

    pub fn swap(&mut self, a: u32, b: u32) {
        let other = |p: u32| if p == a { b } else if p == b { a } else { p };
        if let Some(tree) = self.tree.clone().sifted(&mut |p| Some(other(p))) {
            self.tree = tree;
        }
        self.floats.iter_mut().for_each(|f| f.0 = other(f.0));
    }

    /// The nearest page on one side.
    pub fn neighbour(&self, id: u32, side: Side, area: Rect, gap: f64) -> Option<u32> {
        let all = self.places(area, gap);
        let own = all.iter().find(|p| p.0 == id)?.1;
        let middle = |r: &Rect| (r.x + r.w / 2.0, r.y + r.h / 2.0);
        let (x, y) = middle(&own);
        all.iter()
            .filter(|p| p.0 != id)
            .filter_map(|(other, r)| {
                let (ox, oy) = middle(r);
                let (ahead, aside, shared) = if side.across() {
                    (if side.first() { x - ox } else { ox - x }, (oy - y).abs(), (own.y + own.h).min(r.y + r.h) - own.y.max(r.y))
                } else {
                    (if side.first() { y - oy } else { oy - y }, (ox - x).abs(), (own.x + own.w).min(r.x + r.w) - own.x.max(r.x))
                };
                // Those level with it come first, then the nearest.
                (ahead > 1.0).then_some((shared <= 0.0, ahead + aside, *other))
            })
            .min_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)))
            .map(|n| n.2)
    }

    /// Moves the page's nearest border that way, by a part of the split. False: it has none.
    pub fn nudge(&mut self, id: u32, side: Side, by: f64) -> bool {
        let by = if side.first() { -by } else { by };
        if let Some((_, r)) = self.floats.iter_mut().find(|f| f.0 == id) {
            if side.across() { r.w = (r.w + by).clamp(0.2, 1.0) } else { r.h = (r.h + by).clamp(0.2, 1.0) }
            *r = kept_in(*r);
            return true;
        }
        let Some(mut path) = self.tree.path(id) else { return false };
        while path.pop().is_some() {
            if let Some(Split { across, ratio, .. }) = self.tree.at(&path) {
                if *across == side.across() {
                    *ratio = (*ratio + by).clamp(LEAST, 1.0 - LEAST);
                    return true;
                }
            }
        }
        false
    }

    /// Turns the split a page is in: beside becomes above.
    pub fn turn(&mut self, id: u32) {
        let Some(mut path) = self.tree.path(id) else { return };
        path.pop();
        if let Some(Split { across, .. }) = self.tree.at(&path) {
            *across = !*across;
        }
    }

    pub fn even(&mut self) {
        self.tree.even();
    }

    /// Lays all tiled pages out anew.
    pub fn arrange(&mut self, style: Style) {
        let mut pages: Vec<Node> = self.tiled().into_iter().map(Page).collect();
        let n = pages.len();
        let made = match style {
            Style::Columns => Node::line(true, pages),
            Style::Master if n > 1 => {
                let rest = Node::line(false, pages.split_off(1));
                pages.pop().zip(rest).map(|(first, rest)| Node::split(true, 0.55, first, rest))
            }
            Style::Grid => {
                let wide = (n as f64).sqrt().ceil() as usize;
                let rows: Vec<Node> = pages.chunks(wide.max(1)).filter_map(|row| Node::line(true, row.to_vec())).collect();
                Node::line(false, rows)
            }
            _ => {
                // A spiral: each half as large as the one before.
                let mut across = n % 2 == 0;
                pages.pop().map(|last| {
                    pages.into_iter().rev().fold(last, |rest, one| {
                        let made = Node::split(across, 0.5, one, rest);
                        across = !across;
                        made
                    })
                })
            }
        };
        if let Some(tree) = made {
            self.tree = tree;
        }
    }

    /// The border under a point.
    pub fn border(&self, x: f64, y: f64, area: Rect, gap: f64) -> Option<Border> {
        let reach = (6.0 - gap).max(0.0) / 2.0;
        let (mut node, mut r, mut path) = (&self.tree, area, vec![]);
        loop {
            let Split { across, ratio, parts } = node else { return None };
            let (a, b) = r.cut(*across, *ratio, gap);
            let between = if *across { x >= a.x + a.w - reach && x < b.x + reach && y >= r.y && y < r.y + r.h } else { y >= a.y + a.h - reach && y < b.y + reach && x >= r.x && x < r.x + r.w };
            if between {
                return Some(Border { path, across: *across });
            }
            let second = !a.has(x, y);
            if second && !b.has(x, y) {
                return None;
            }
            path.push(second);
            (node, r) = if second { (&parts.1, b) } else { (&parts.0, a) };
        }
    }

    /// Pulls a border to a point. None of the pages gets thinner than `least`.
    pub fn pull(&mut self, border: &Border, x: f64, y: f64, area: Rect, gap: f64, least: f64) {
        let mut r = area;
        for i in 0..border.path.len() {
            let Some(Split { across, ratio, .. }) = self.tree.at(&border.path[..i]) else { return };
            let (a, b) = r.cut(*across, *ratio, gap);
            r = if border.path[i] { b } else { a };
        }
        let Some(Split { across, ratio, parts }) = self.tree.at(&border.path) else { return };
        let (room, at) = if *across { (r.w + gap, x - r.x) } else { (r.h + gap, y - r.y) };
        let (low, high) = ((least + gap) * parts.0.along(*across) / room, 1.0 - (least + gap) * parts.1.along(*across) / room);
        if low < high {
            *ratio = ((at + gap / 2.0) / room).clamp(low.max(LEAST), high.min(1.0 - LEAST).max(low.max(LEAST)));
        }
    }

    /// Lifts a page above the others, or puts it back among them. False: the last tiled page stays.
    pub fn lift(&mut self, id: u32, style: Style, area: Rect, gap: f64) -> bool {
        if self.floating(id) {
            let beside = self.tiled().last().copied().unwrap_or(id);
            self.insert(id, beside, None, style, area, gap);
            return true;
        }
        if self.tiled().len() < 2 {
            return false;
        }
        self.remove(id);
        let shift = 0.03 * (self.floats.len() % 5) as f64;
        self.floats.push((id, Rect { x: 0.22 + shift, y: 0.16 + shift, w: 0.5, h: 0.6 }));
        true
    }

    pub fn move_float(&mut self, id: u32, to: Rect) {
        if let Some(f) = self.floats.iter_mut().find(|f| f.0 == id) {
            f.1 = kept_in(to);
        }
    }

    pub fn raise(&mut self, id: u32) {
        if let Some(at) = self.floats.iter().position(|f| f.0 == id) {
            let f = self.floats.remove(at);
            self.floats.push(f);
        }
    }

    /// The same with other ids, without the pages that have none. None: fewer than two are left.
    pub fn renamed(&self, ids: &HashMap<u32, u32>) -> Option<Group> {
        let mut seen = std::collections::HashSet::new();
        let mut keep = |p: u32| ids.get(&p).copied().filter(|id| seen.insert(*id));
        let tree = self.tree.clone().sifted(&mut keep);
        let mut floats: Vec<(u32, Rect)> = self.floats.iter().filter_map(|(p, r)| Some((keep(*p)?, kept_in(*r)))).collect();
        let tree = match tree {
            Some(tree) => tree,
            None if !floats.is_empty() => Page(floats.remove(0).0),
            None => return None,
        };
        let group = Group { tree, floats, big: self.big };
        (group.pages().len() > 1).then_some(group)
    }
}

/// A floating place that can't be lost over the edge.
fn kept_in(r: Rect) -> Rect {
    let sane = |v: f64, other: f64| if v.is_finite() { v } else { other };
    let (w, h) = (sane(r.w, 0.5).clamp(0.2, 1.0), sane(r.h, 0.6).clamp(0.2, 1.0));
    Rect { x: sane(r.x, 0.2).clamp(0.0, 1.0 - w), y: sane(r.y, 0.2).clamp(0.0, 1.0 - h), w, h }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Rect = Rect { x: 0.0, y: 0.0, w: 1010.0, h: 610.0 };

    fn grown(style: Style, n: u32) -> Group {
        let mut g = Group::of(1);
        for id in 2..=n {
            g.insert(id, id - 1, None, style, AREA, 10.0);
        }
        g
    }

    fn at(g: &Group, id: u32) -> Rect {
        g.places(AREA, 10.0).into_iter().find(|p| p.0 == id).unwrap().1
    }

    /// Nothing overlaps, nothing is lost.
    fn sound(g: &Group) {
        let all: Vec<_> = g.places(AREA, 10.0).into_iter().filter(|p| !g.floating(p.0)).collect();
        for (i, (_, a)) in all.iter().enumerate() {
            assert!(a.w > 0.0 && a.h > 0.0 && a.x >= 0.0 && a.y >= 0.0 && a.x + a.w <= AREA.w + 0.01 && a.y + a.h <= AREA.h + 0.01, "{a:?}");
            for (_, b) in &all[i + 1..] {
                assert!(a.x + a.w <= b.x + 0.01 || b.x + b.w <= a.x + 0.01 || a.y + a.h <= b.y + 0.01 || b.y + b.h <= a.y + 0.01, "{a:?} {b:?}");
            }
        }
    }

    #[test]
    fn dwindles_along_the_longer_side() {
        let g = grown(Style::Dwindle, 3);
        assert_eq!(at(&g, 1), Rect { x: 0.0, y: 0.0, w: 500.0, h: 610.0 });
        assert_eq!(at(&g, 2), Rect { x: 510.0, y: 0.0, w: 500.0, h: 300.0 });
        assert_eq!(at(&g, 3), Rect { x: 510.0, y: 310.0, w: 500.0, h: 300.0 });
        for style in [Style::Dwindle, Style::Master, Style::Columns, Style::Grid] {
            for n in 1..9 {
                let mut g = grown(style, n);
                sound(&g);
                assert_eq!(g.pages().len(), n as usize);
                g.arrange(style);
                sound(&g);
                g.even();
                sound(&g);
            }
        }
    }

    #[test]
    fn styles() {
        let g = grown(Style::Columns, 4);
        assert!((1..=4).all(|id| (at(&g, id).w - 245.0).abs() < 0.01 && at(&g, id).h == 610.0));
        let g = grown(Style::Master, 4);
        assert_eq!((at(&g, 1).h, at(&g, 1).w.round()), (610.0, 551.0));
        assert!((2..=4).all(|id| at(&g, id).x > 550.0));
        let g = grown(Style::Grid, 4);
        assert!((1..=4).all(|id| (at(&g, id).w - 500.0).abs() < 0.01 && (at(&g, id).h - 300.0).abs() < 0.01));
    }

    #[test]
    fn sides_and_neighbours() {
        let mut g = Group::of(1);
        g.insert(2, 1, Some(Side::Left), Style::Dwindle, AREA, 10.0);
        g.insert(3, 2, Some(Side::Up), Style::Dwindle, AREA, 10.0);
        assert_eq!(g.tiled(), [3, 2, 1]);
        let next = |id, side| g.neighbour(id, side, AREA, 10.0);
        assert_eq!((next(3, Side::Down), next(3, Side::Right), next(2, Side::Right)), (Some(2), Some(1), Some(1)));
        assert_eq!((next(3, Side::Left), next(3, Side::Up), next(1, Side::Right)), (None, None, None));
        assert!(next(1, Side::Left).is_some());
    }

    #[test]
    fn taking_out_and_swapping() {
        let mut g = grown(Style::Dwindle, 3);
        g.swap(1, 3);
        assert_eq!(g.tiled(), [3, 2, 1]);
        assert!(g.remove(3) && g.remove(2));
        assert_eq!(at(&g, 1), AREA);
        assert!(!g.remove(1));
        assert_eq!(g.tiled(), [1]);
    }

    #[test]
    fn sizes() {
        let mut g = grown(Style::Dwindle, 3);
        assert!(g.nudge(3, Side::Right, 0.1) && g.nudge(3, Side::Up, 0.1));
        assert_eq!((at(&g, 1).w.round(), at(&g, 2).h.round()), (602.0, 238.0));
        let border = g.border(607.0, 100.0, AREA, 10.0).unwrap();
        assert!(border.across);
        g.pull(&border, 305.0, 0.0, AREA, 10.0, 100.0);
        assert_eq!(at(&g, 1).w.round(), 300.0);
        g.pull(&border, -500.0, 0.0, AREA, 10.0, 100.0);
        assert_eq!(at(&g, 1).w.round(), 100.0);
        assert_eq!(g.border(50.0, 50.0, AREA, 10.0), None);
        assert!(g.border(800.0, 243.0, AREA, 10.0).is_some_and(|b| !b.across));
        g.even();
        assert_eq!((at(&g, 1).w, at(&g, 2).h), (500.0, 300.0));
        g.turn(3);
        assert_eq!(at(&g, 2).h, 610.0);
        assert!(!Group::of(1).nudge(1, Side::Left, 0.1));
    }

    #[test]
    fn floating() {
        let mut g = grown(Style::Dwindle, 3);
        assert!(g.lift(2, Style::Dwindle, AREA, 10.0));
        assert_eq!((g.tiled(), g.pages()), (vec![1, 3], vec![1, 3, 2]));
        g.move_float(2, Rect { x: 5.0, y: f64::NAN, w: 0.0, h: 9.0 });
        let r = at(&g, 2);
        assert!(r.x + r.w <= AREA.w + 0.01 && r.y + r.h <= AREA.h + 0.01 && r.w > 0.0);
        assert!(g.lift(3, Style::Dwindle, AREA, 10.0) && !g.lift(1, Style::Dwindle, AREA, 10.0));
        g.raise(2);
        assert_eq!(g.pages(), [1, 3, 2]);
        assert!(g.remove(1));
        assert_eq!((g.tiled(), g.pages().len()), (vec![3], 2));
        assert!(g.lift(2, Style::Dwindle, AREA, 10.0));
        assert_eq!(g.tiled(), [3, 2]);
    }

    #[test]
    fn kept_and_brought_back() {
        let mut g = grown(Style::Dwindle, 4);
        g.lift(4, Style::Dwindle, AREA, 10.0);
        let back: Group = serde_json::from_str(&serde_json::to_string(&g).unwrap()).unwrap();
        assert_eq!(back, g);
        let ids = HashMap::from([(1, 11), (3, 13), (4, 14)]);
        assert_eq!(back.renamed(&ids).unwrap().pages(), [11, 13, 14]);
        assert_eq!(back.renamed(&HashMap::from([(1, 11)])), None);
        // Two pages that claim one id, and sizes that make no sense.
        let odd: Group = serde_json::from_str(r#"{"tree":{"across":true,"ratio":77,"parts":[1,{"across":false,"ratio":-3,"parts":[1,2]}]},"floats":[[3,{"x":-9,"y":9,"w":0,"h":99}]]}"#).unwrap();
        let odd = odd.renamed(&HashMap::from([(1, 1), (2, 2), (3, 3)])).unwrap();
        assert_eq!(odd.pages(), [1, 2, 3]);
        sound(&odd);
    }
}
