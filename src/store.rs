//! What Drift remembers: open tabs, history, site icons, hidden elements and zoom.
//! The files keep the first version's formats, so its tabs and history carry over.
// Linux has no bookmarks yet.
#![cfg_attr(target_os = "linux", allow(dead_code))]

use crate::address;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::mpsc::{channel, Sender},
    thread::JoinHandle,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

/// Seconds. Under the tests' fast clock ten minutes pass in one.
pub fn now() -> u64 {
    let real = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
    if cfg!(feature = "fast-clock") { real * 600 / 1000 } else { real / 1000 }
}

/// Writes beside the old file first, so a crash never leaves half a file.
fn write_atomic(file: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut temp = file.as_os_str().to_owned();
    temp.push(".new");
    let mut f = fs::File::create(&temp)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    drop(f);
    fs::rename(temp, file)
}

fn patiently<T>(act: impl Fn() -> io::Result<T>) -> io::Result<T> {
    for _ in 0..5 {
        match act() {
            Err(e) if e.kind() != io::ErrorKind::NotFound => std::thread::sleep(Duration::from_millis(100)),
            done => return done,
        }
    }
    act()
}

/// Puts a file that can't be used aside, so it isn't written over and nothing in it is lost for good.
fn set_aside(file: &Path, why: impl std::fmt::Display) {
    let mut aside = file.as_os_str().to_owned();
    aside.push(".unreadable");
    let kept = fs::rename(file, aside).is_ok();
    log(file.parent(), &format!("{} couldn't be read{}: {why}", file.display(), if kept { " and was put aside" } else { "" }));
}

/// A file of Drift's, or nothing if there is none yet.
pub fn read(file: &Path) -> Vec<u8> {
    match patiently(|| fs::read(file)) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => vec![],
        Err(e) => {
            set_aside(file, e);
            vec![]
        }
    }
}

/// Text with a damaged byte in it loses that byte, not the rest.
fn read_text(file: &Path) -> String {
    String::from_utf8_lossy(&read(file)).into_owned()
}

pub fn read_json<T: DeserializeOwned>(file: &Path) -> Option<T> {
    let bytes = read(file);
    if bytes.is_empty() {
        return None;
    }
    serde_json::from_slice(&bytes).map_err(|e| set_aside(file, e)).ok()
}

/// Writes files in order on its own thread, so a slow disk never holds up the window.
#[derive(Clone)]
pub struct Saver(std::rc::Rc<std::cell::RefCell<Option<(Sender<(PathBuf, Vec<u8>)>, JoinHandle<()>)>>>);

impl Default for Saver {
    fn default() -> Self {
        let (tx, rx) = channel::<(PathBuf, Vec<u8>)>();
        let thread = std::thread::spawn(move || {
            for (file, bytes) in rx {
                // A virus scanner or a backup may be holding the old file for a moment.
                if let Err(e) = patiently(|| write_atomic(&file, &bytes)) {
                    log(file.parent(), &format!("{}: {e}", file.display()));
                }
            }
        });
        Self(std::rc::Rc::new(std::cell::RefCell::new(Some((tx, thread)))))
    }
}

impl Saver {
    pub fn write(&self, file: PathBuf, bytes: Vec<u8>) {
        if let Some((tx, _)) = &*self.0.borrow() {
            _ = tx.send((file, bytes));
        }
    }

    /// Waits until everything is on disk.
    pub fn finish(&self) {
        if let Some((tx, thread)) = self.0.take() {
            drop(tx);
            _ = thread.join();
        }
    }
}

/// Adds a line to error.log. Never holds addresses of pages.
pub fn log(folder: Option<&Path>, text: &str) {
    let Some(folder) = folder else { return };
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(folder.join("error.log")) {
        _ = writeln!(f, "{} {text}", now());
    }
}

fn clean(s: &str) -> String {
    s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect()
}

// ---------- The session ----------

#[derive(Clone, Debug, PartialEq)]
pub struct SavedTab {
    pub url: String,
    pub title: String,
    pub pinned: bool,
    pub active: bool,
    /// When it was last looked at, in seconds.
    pub seen: u64,
    /// The workspace it is in, 1 to 9.
    pub space: u8,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Session {
    /// x, y, width, height, maximized.
    pub window: Option<([i32; 4], bool)>,
    pub folded: bool,
    pub tabs: Vec<SavedTab>,
    /// Pages shown together, as JSON. They name tabs by their place in `tabs`.
    pub tiles: Vec<String>,
}

impl Session {
    pub fn read(text: &str) -> Self {
        let mut s = Self::default();
        for line in text.lines() {
            let p: Vec<&str> = line.split('\t').collect();
            match p[0] {
                "window" if p.len() == 6 => {
                    let n: Vec<i32> = p[1..5].iter().filter_map(|v| v.parse().ok()).collect();
                    s.window = <[i32; 4]>::try_from(n).ok().filter(|r| r[2] > 200 && r[3] > 150).map(|r| (r, p[5] == "1"));
                }
                "folded" if p.len() == 2 => s.folded = p[1] == "1",
                "tiles" if p.len() == 2 => s.tiles.push(p[1].into()),
                "tab" | "active" if p.len() >= 3 && address::is_web(p[1]) => s.tabs.push(SavedTab {
                    url: p[1].into(),
                    title: p[2].into(),
                    pinned: p.get(3) == Some(&"pin"),
                    active: p[0] == "active",
                    seen: p.get(4).and_then(|v| v.parse().ok()).unwrap_or_else(now),
                    space: p.get(5).and_then(|v| v.parse().ok()).filter(|n| (1..=9).contains(n)).unwrap_or(1),
                }),
                _ => {}
            }
        }
        s
    }

    pub fn write(&self) -> String {
        let mut out = String::new();
        if let Some(([x, y, w, h], max)) = self.window {
            out += &format!("window\t{x}\t{y}\t{w}\t{h}\t{}\n", max as u8);
        }
        out += &format!("folded\t{}\n", self.folded as u8);
        for t in self.tabs.iter().filter(|t| address::is_web(&t.url)) {
            out += &format!("{}\t{}\t{}\t{}\t{}\t{}\n", if t.active { "active" } else { "tab" }, t.url, clean(&t.title), if t.pinned { "pin" } else { "" }, t.seen, t.space);
        }
        for t in &self.tiles {
            out += &format!("tiles\t{}\n", clean(t));
        }
        out
    }
}

// ---------- History ----------

#[derive(Clone, Debug, PartialEq)]
pub struct Visit {
    pub url: String,
    pub title: String,
    pub count: u32,
}

pub fn matches(query: &str, title: &str, url: &str) -> bool {
    let (title, url) = (title.to_lowercase(), url.to_lowercase());
    query.to_lowercase().split_whitespace().all(|w| title.contains(w) || url.contains(w))
}

/// An address as people say it.
pub fn bare(url: &str) -> &str {
    let u = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://")).unwrap_or(url);
    u.strip_prefix("www.").unwrap_or(u).trim_end_matches('/')
}

pub struct Store {
    folder: PathBuf,
    saver: Saver,
    /// Oldest first.
    history: Vec<Visit>,
    history_dirty: bool,
    pub hidden: HashMap<String, Vec<String>>,
    pub zoom: HashMap<String, f64>,
    pub bookmarks: Vec<Bookmark>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bookmark {
    pub url: String,
    pub title: String,
}

impl Store {
    pub fn load(folder: PathBuf, saver: Saver) -> Self {
        let history = read_history(&read_text(&folder.join("history.txt")));
        Self {
            hidden: read_json(&folder.join("hidden.json")).unwrap_or_default(),
            zoom: read_json::<HashMap<String, f64>>(&folder.join("zoom.json")).unwrap_or_default().into_iter().filter(|(_, z)| (0.25..=5.0).contains(z)).collect(),
            bookmarks: read_json::<Vec<Bookmark>>(&folder.join("bookmarks.json")).unwrap_or_default().into_iter().filter(|b| address::is_web(&b.url)).collect(),
            folder,
            saver,
            history,
            history_dirty: false,
        }
    }

    pub fn session(&self) -> Session {
        Session::read(&read_text(&self.folder.join("session.txt")))
    }

    pub fn save(&mut self, session: &Session) {
        self.saver.write(self.folder.join("session.txt"), session.write().into_bytes());
        if std::mem::take(&mut self.history_dirty) {
            let text: String = self.history.iter().map(|v| format!("{}\t{}\t{}\n", v.url, v.title, v.count)).collect();
            self.saver.write(self.folder.join("history.txt"), text.into_bytes());
        }
    }

    pub fn save_hidden(&self) {
        self.saver.write(self.folder.join("hidden.json"), serde_json::to_vec(&self.hidden).unwrap_or_default());
    }

    pub fn save_zoom(&self) {
        self.saver.write(self.folder.join("zoom.json"), serde_json::to_vec(&self.zoom).unwrap_or_default());
    }

    pub fn save_bookmarks(&self) {
        self.saver.write(self.folder.join("bookmarks.json"), serde_json::to_vec_pretty(&self.bookmarks).unwrap_or_default());
    }

    pub fn bookmarked(&self, url: &str) -> bool {
        self.bookmarks.iter().any(|b| b.url == url)
    }

    /// Keeps an address, or lets it go again. Returns whether it is kept now.
    pub fn bookmark(&mut self, url: &str, title: &str) -> bool {
        let had = self.bookmarked(url);
        self.bookmarks.retain(|b| b.url != url);
        if !had && address::is_web(url) {
            self.bookmarks.push(Bookmark { url: url.into(), title: clean(title) });
        }
        self.save_bookmarks();
        !had
    }

    /// The newest first.
    pub fn marks(&self, query: &str, most: usize) -> Vec<&Bookmark> {
        self.bookmarks.iter().rev().filter(|b| matches(query, &b.title, &b.url)).take(most).collect()
    }

    /// Takes in a bookmarks file any browser writes. Returns how many were new.
    pub fn import(&mut self, html: &str) -> usize {
        let before = self.bookmarks.len();
        let mut known: std::collections::HashSet<String> = self.bookmarks.iter().map(|b| b.url.clone()).collect();
        for (url, title) in links(html) {
            if address::is_web(&url) && url.len() < 4000 && self.bookmarks.len() < 20_000 && known.insert(url.clone()) {
                self.bookmarks.push(Bookmark { url, title: clean(&title) });
            }
        }
        self.save_bookmarks();
        self.bookmarks.len() - before
    }

    /// The bookmarks as a file any browser takes in.
    pub fn export(&self) -> String {
        let safe = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
        let rows: String = self.bookmarks.iter().map(|b| format!("    <DT><A HREF=\"{}\">{}</A>\n", safe(&b.url), safe(&b.title))).collect();
        format!("<!DOCTYPE NETSCAPE-Bookmark-file-1>\n<META HTTP-EQUIV=\"Content-Type\" CONTENT=\"text/html; charset=UTF-8\">\n<TITLE>Bookmarks</TITLE>\n<H1>Bookmarks</H1>\n<DL><p>\n{rows}</DL><p>\n")
    }

    /// Counts a visit, or only gives a page already known its new title.
    pub fn remember(&mut self, url: &str, title: &str, visit: bool) {
        if !address::is_web(url) {
            return;
        }
        let at = self.history.iter().rposition(|v| v.url == url);
        if at.is_none() && !visit {
            return;
        }
        self.history_dirty = true;
        let Some(at) = at else {
            if self.history.len() >= 5000 {
                self.history.remove(0);
            }
            return self.history.push(Visit { url: url.into(), title: clean(title), count: 1 });
        };
        if !title.is_empty() {
            self.history[at].title = clean(title);
        }
        if visit {
            let mut v = self.history.remove(at);
            v.count += 1;
            self.history.push(v);
        }
    }

    pub fn recent(&self, query: &str, most: usize) -> Vec<&Visit> {
        self.history.iter().rev().filter(|v| matches(query, &v.title, &v.url)).take(most).collect()
    }

    /// Pages for something half typed: addresses that begin with it, then those visited most.
    pub fn places(&self, query: &str, most: usize) -> Vec<&Visit> {
        let q = query.trim().to_lowercase();
        let mut found = self.recent(&q, usize::MAX);
        found.sort_by_key(|v| std::cmp::Reverse(v.count.min(100) + if bare(&v.url).to_lowercase().starts_with(&q) { 1000 } else { 0 }));
        found.truncate(most);
        found
    }

    pub fn clear_history(&mut self) {
        self.history.clear();
        self.history_dirty = true;
        _ = fs::remove_dir_all(self.folder.join("icons"));
    }

    // ---------- Site icons ----------

    fn icon_file(&self, host: &str) -> PathBuf {
        let name: String = host.chars().map(|c| if c.is_alphanumeric() || "_.-".contains(c) { c } else { '_' }).collect();
        self.folder.join("icons").join(name + ".png")
    }

    pub fn icon(&self, host: &str) -> Option<String> {
        (!host.is_empty()).then(|| fs::read(self.icon_file(host)).ok()).flatten().and_then(|b| data_url(&b))
    }

    pub fn keep_icon(&self, host: &str, png: Vec<u8>) {
        _ = fs::create_dir_all(self.folder.join("icons"));
        self.saver.write(self.icon_file(host), png);
    }
}

/// The links of a bookmarks file: every `<A HREF="...">name</A>`.
fn links(html: &str) -> Vec<(String, String)> {
    let plain = |s: &str| s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&amp;", "&");
    let lower = html.to_ascii_lowercase();
    let (mut found, mut at) = (vec![], 0);
    while let Some(start) = lower[at..].find("<a ").map(|i| at + i) {
        let Some(open) = lower[start..].find('>').map(|i| start + i) else { break };
        let end = lower[open..].find("</a>").map_or(html.len(), |i| open + i);
        if let Some(from) = lower[start..open].find("href=\"").map(|i| start + i + 6) {
            if let Some(to) = lower[from..open].find('"').map(|i| from + i) {
                found.push((plain(&html[from..to]), plain(html[open + 1..end].trim())));
            }
        }
        at = end;
    }
    found
}

/// Bytes from their base64 text, as the engine hands over pictures.
#[cfg(windows)]
pub fn from_base64(text: &str) -> Vec<u8> {
    let (mut out, mut held, mut bits) = (Vec::with_capacity(text.len() * 3 / 4), 0u32, 0);
    for c in text.bytes() {
        let n = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => continue,
        };
        held = held << 6 | n as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((held >> bits) as u8);
        }
    }
    out
}

fn read_history(text: &str) -> Vec<Visit> {
    let mut all: Vec<Visit> = vec![];
    for line in text.lines() {
        let p: Vec<&str> = line.split('\t').collect();
        if let ([url, title, count], true) = (&p[..], address::is_web(p[0])) {
            if let Ok(count) = count.parse() {
                all.push(Visit { url: url.to_string(), title: title.to_string(), count });
            }
        }
    }
    all
}

/// A PNG as a data URL. Anything else, or a very large one, is no icon.
pub fn data_url(png: &[u8]) -> Option<String> {
    if !png.starts_with(b"\x89PNG\r\n\x1a\n") || png.len() > 200_000 {
        return None;
    }
    const SET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::from("data:image/png;base64,");
    for c in png.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            out.push(if i <= c.len() { SET[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store(name: &str) -> Store {
        let dir = std::env::temp_dir().join(format!("drift-store-{name}-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        Store::load(dir, Saver::default())
    }

    #[test]
    fn session_round_trip() {
        let tab = |url: &str, title: &str, pinned, active| SavedTab { url: url.into(), title: title.into(), pinned, active, seen: 5, space: 2 };
        let s = Session { window: Some(([1, -2, 900, 700], true)), folded: true, tabs: vec![tab("https://a.com/", "A", true, false), tab("https://b.com/", "B", false, true)], tiles: vec!["{\"tree\":1}".into()] };
        assert_eq!(Session::read(&s.write()), s);
        let mut odd = s.clone();
        odd.tabs[0].title = "a\tb\nactive\thttps://evil.com\tx".into();
        odd.tabs.push(tab("file:///c:/x", "", false, false));
        let back = Session::read(&odd.write());
        assert_eq!((back.tabs.len(), back.tabs[0].pinned), (2, true));
    }

    #[test]
    fn first_version_and_broken_sessions() {
        let s = Session::read("window\t150\t100\t1500\t1000\t0\r\nblocking\t1\r\nfolded\t1\r\ntint\t2\r\nactive\thttps://a.com/\tA\tpin\r\ntab\tjavascript:x\tB\t\r\nwindow\tx\r\n\t\t\r\n");
        assert_eq!((s.window, s.folded, s.tabs.len(), s.tabs[0].pinned), (Some(([150, 100, 1500, 1000], false)), true, 1, true));
        assert_eq!(Session::read("window\t1\t1\t5\t5\t0").window, None);
        assert_eq!(Session::read("\0\u{fffd}").tabs.len(), 0);
    }

    #[test]
    fn history() {
        let mut s = store("history");
        s.remember("https://a.com/x", "Cats", true);
        s.remember("https://b.com/", "Dogs and a.com", true);
        s.remember("https://b.com/", "Dogs and a.com", true);
        s.remember("https://a.com/x", "Cats\tagain", false);
        s.remember("https://c.com/", "never visited", false);
        s.remember("file:///c:/x", "x", true);
        assert_eq!(s.recent("", 9).iter().map(|v| v.count).collect::<Vec<_>>(), [2, 1]);
        assert_eq!(s.places("a.com", 9)[0].title, "Cats again");
        assert_eq!(s.recent("CATS a.com", 9).len(), 1);
        s.save(&Session::default());
        s.saver.finish();
        assert_eq!(Store::load(s.folder.clone(), Saver::default()).history, s.history);
        assert!(!s.folder.join("history.txt.new").exists());
        s.clear_history();
        assert!(s.recent("", 9).is_empty());
        fs::remove_dir_all(&s.folder).unwrap();
    }

    #[test]
    fn damaged_files_are_not_lost() {
        let s = store("damaged");
        let file = |name: &str| s.folder.join(name);
        fs::write(file("session.txt"), b"tab\thttps://a.com/\tA\xff\t\t5\nactive\thttps://b.com/\tB\t\t5\n").unwrap();
        assert_eq!(s.session().tabs.len(), 2);
        fs::write(file("zoom.json"), b"{oops").unwrap();
        assert!(Store::load(s.folder.clone(), Saver::default()).zoom.is_empty());
        assert_eq!(fs::read(file("zoom.json.unreadable")).unwrap(), b"{oops");
        fs::remove_dir_all(&s.folder).unwrap();
    }

    /// Only Windows lets another program keep a file to itself.
    #[cfg(windows)]
    #[test]
    fn files_held_by_others() {
        let s = store("held");
        let file = |name: &str| s.folder.join(name);
        fs::write(file("session.txt"), b"tab\thttps://a.com/\tA\t\t5\nactive\thttps://b.com/\tB\t\t5\n").unwrap();
        // Held by someone else for a moment, then for good.
        use std::os::windows::fs::OpenOptionsExt;
        let hold = || fs::OpenOptions::new().read(true).share_mode(4).open(file("session.txt")).unwrap();
        let held = hold();
        let wait = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(150));
            drop(held);
        });
        assert_eq!(s.session().tabs.len(), 2);
        wait.join().unwrap();
        let held = hold();
        assert_eq!(s.session().tabs.len(), 0);
        drop(held);
        assert!(file("session.txt.unreadable").exists());
        fs::remove_dir_all(&s.folder).unwrap();
    }

    #[test]
    fn icons() {
        let s = store("icons");
        assert!(s.icon_file("../../x").parent().unwrap().ends_with("icons"));
        assert_eq!(data_url(b"<svg>"), None);
        assert_eq!(data_url(b"\x89PNG\r\n\x1a\n").as_deref(), Some("data:image/png;base64,iVBORw0KGgo="));
        fs::remove_dir_all(&s.folder).unwrap();
    }

    #[test]
    fn bookmarks() {
        let mut s = store("marks");
        assert!(s.bookmark("https://a.com/", "A & <b>") && s.bookmark("https://b.com/", "B") && !s.bookmark("https://b.com/", "B"));
        let file = s.export();
        assert!(file.contains("A &amp; &lt;b&gt;"));
        s.bookmarks.clear();
        assert_eq!(s.import(&file), 1);
        assert_eq!(s.import("<DT><a add_date=1 href=\"https://c.com/?a=1&amp;b=2\" ICON=\"data:x\">C é</a><A HREF=\"javascript:x\">J</A><A HREF=\"https://a.com/\">again</A><a href=\"https://d.com/"), 1);
        assert_eq!(s.marks("", 9).iter().map(|b| (b.url.as_str(), b.title.as_str())).collect::<Vec<_>>(), [("https://c.com/?a=1&b=2", "C é"), ("https://a.com/", "A & <b>")]);
        s.saver.finish();
        assert_eq!(Store::load(s.folder.clone(), Saver::default()).bookmarks, s.bookmarks);
        fs::remove_dir_all(&s.folder).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn pictures() {
        assert_eq!(from_base64("iVBORw0KGgo="), b"\x89PNG\r\n\x1a\n");
        assert_eq!(from_base64("YWI="), b"ab");
    }

    #[test]
    fn bare_addresses() {
        assert_eq!(bare("https://www.a.com/"), "a.com");
    }
}
