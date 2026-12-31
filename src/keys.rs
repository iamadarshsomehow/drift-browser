//! Shortcuts and rebinding. Keys are written "Ctrl+Shift+T".

use serde_json::{json, Map, Value};
use std::{collections::HashMap, fmt};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Combo {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub key: String,
}

pub struct Command {
    pub id: &'static str,
    pub title: &'static str,
    pub group: &'static str,
    /// The first is the default shown in Settings. The others work too, until the command is given a key of its own.
    pub keys: &'static [&'static str],
}

const fn c(id: &'static str, title: &'static str, group: &'static str, keys: &'static [&'static str]) -> Command {
    Command { id, title, group, keys }
}

/// Many Linux desktops keep Ctrl+Alt and an arrow for themselves, so there is a second way there.
macro_rules! go {
    ($all:literal, $linux:literal) => {
        if cfg!(target_os = "linux") { &[$all, $linux] } else { &[$all] }
    };
}

pub const COMMANDS: &[Command] = &[
    c("app.settings", "Settings", "Drift", &["Ctrl+,"]),
    c("app.quit", "Quit", "Drift", &["Ctrl+Q"]),
    c("file.newTab", "New tab", "File", &["Ctrl+T"]),
    c("file.reopen", "Reopen closed tab", "File", &["Ctrl+Shift+T"]),
    c("file.openAddress", "Open address", "File", &["Ctrl+L", "Alt+D"]),
    c("file.closeTab", "Close tab", "File", &["Ctrl+W", "Ctrl+F4"]),
    c("file.closeWindow", "Close window", "File", &["Ctrl+Shift+W"]),
    c("file.print", "Print", "File", &["Ctrl+P"]),
    c("edit.find", "Find on page", "Edit", &["Ctrl+F"]),
    c("view.fold", "Hide or show the tabs", "View", &["Ctrl+S", "Ctrl+B"]),
    c("view.reload", "Reload page", "View", &["Ctrl+R", "F5"]),
    c("view.reloadOrigin", "Reload page without the cache", "View", &["Ctrl+F5"]),
    c("view.reader", "Reading mode", "View", &["Ctrl+Shift+R"]),
    c("view.float", "Float video", "View", &["Ctrl+Shift+P"]),
    c("view.hide", "Hide something on this site", "View", &["Ctrl+Shift+H"]),
    c("view.hidden", "Bring back everything hidden on this site", "View", &["Ctrl+Shift+U"]),
    c("view.blocking", "Turn ad blocking on or off", "View", &["Ctrl+Shift+B"]),
    c("view.scripts", "Allow or block this site's scripts", "View", &["Alt+S"]),
    c("view.look", "Switch between light and dark", "View", &[]),
    c("view.zoomIn", "Zoom in", "View", &["Ctrl++"]),
    c("view.zoomOut", "Zoom out", "View", &["Ctrl+-"]),
    c("view.actualSize", "Actual size", "View", &["Ctrl+0"]),
    c("view.fullscreen", "Full screen", "View", &["F11"]),
    c("view.inspector", "Developer tools", "View", &["Ctrl+Shift+I", "F12"]),
    c("tabs.back", "Back", "Tabs", &["Alt+Left"]),
    c("tabs.forward", "Forward", "Tabs", &["Alt+Right"]),
    c("tabs.next", "Next tab", "Tabs", &["Ctrl+Tab", "Ctrl+PageDown"]),
    c("tabs.previous", "Previous tab", "Tabs", &["Ctrl+Shift+Tab", "Ctrl+PageUp"]),
    c("tabs.search", "Search tabs", "Tabs", &["Ctrl+K"]),
    c("tabs.pin", "Pin tab", "Tabs", &[]),
    c("tabs.duplicate", "Duplicate tab", "Tabs", &["Ctrl+D"]),
    c("tabs.copyAddress", "Copy address", "Tabs", &["Ctrl+Shift+C"]),
    c("tabs.closeOthers", "Close other tabs", "Tabs", &[]),
    c("history.show", "Show history", "History", &["Ctrl+H"]),
    c("history.downloads", "Downloads", "History", &["Ctrl+J"]),
    c("history.clear", "Clear history", "History", &["Ctrl+Shift+Delete"]),
    c("app.commands", "Find a command", "Drift", &["F1"]),
    c("file.newPrivate", "New private tab", "File", &["Ctrl+Shift+N"]),
    c("page.picture", "Save the whole page as a picture", "File", &["Ctrl+Shift+S"]),
    c("tabs.mute", "Mute or unmute this tab", "Tabs", &["Ctrl+M"]),
    c("bookmarks.add", "Bookmark this page", "Bookmarks", &["Ctrl+Shift+D"]),
    c("bookmarks.show", "Show bookmarks", "Bookmarks", &["Ctrl+Shift+O"]),
    c("tiles.open", "Open a page beside this one", "Tiles", &["Alt+T", "Ctrl+\\"]),
    c("tiles.all", "Tile every tab here", "Tiles", &["Alt+A"]),
    c("tiles.leave", "Take this page out of the tiles", "Tiles", &["Alt+O"]),
    c("tiles.big", "Make this tile large, or small again", "Tiles", &["Alt+F"]),
    c("tiles.lift", "Float this tile, or put it back", "Tiles", &["Alt+V"]),
    c("tiles.turn", "Turn this split the other way", "Tiles", &["Alt+J"]),
    c("tiles.even", "Make the tiles even", "Tiles", &["Alt+E"]),
    c("tiles.style", "Next layout", "Tiles", &["Alt+Y"]),
    c("tiles.left", "Go to the tile on the left", "Tiles", go!("Ctrl+Alt+Left", "Alt+Shift+H")),
    c("tiles.right", "Go to the tile on the right", "Tiles", go!("Ctrl+Alt+Right", "Alt+Shift+L")),
    c("tiles.up", "Go to the tile above", "Tiles", go!("Ctrl+Alt+Up", "Alt+Shift+K")),
    c("tiles.down", "Go to the tile below", "Tiles", go!("Ctrl+Alt+Down", "Alt+Shift+J")),
    c("tiles.swapLeft", "Swap with the tile on the left", "Tiles", &["Ctrl+Alt+Shift+Left"]),
    c("tiles.swapRight", "Swap with the tile on the right", "Tiles", &["Ctrl+Alt+Shift+Right"]),
    c("tiles.swapUp", "Swap with the tile above", "Tiles", &["Ctrl+Alt+Shift+Up"]),
    c("tiles.swapDown", "Swap with the tile below", "Tiles", &["Ctrl+Alt+Shift+Down"]),
    c("tiles.pushLeft", "Move the border left", "Tiles", &["Alt+Shift+Left"]),
    c("tiles.pushRight", "Move the border right", "Tiles", &["Alt+Shift+Right"]),
    c("tiles.pushUp", "Move the border up", "Tiles", &["Alt+Shift+Up"]),
    c("tiles.pushDown", "Move the border down", "Tiles", &["Alt+Shift+Down"]),
    c("space.next", "Next workspace", "Workspaces", &["Alt+PageDown"]),
    c("space.previous", "Previous workspace", "Workspaces", &["Alt+PageUp"]),
    c("space.new", "New workspace", "Workspaces", &["Alt+N"]),
];

/// Commands this system doesn't have: WebKitGTK has no floating video.
const ABSENT: &[&str] = if cfg!(target_os = "linux") { &["view.float"] } else { &[] };

fn commands() -> impl Iterator<Item = &'static Command> {
    COMMANDS.iter().filter(|c| !ABSENT.contains(&c.id) && (c.id != "view.scripts" || crate::fortress::ON) && !(crate::fortress::ON && matches!(c.id, "file.newPrivate" | "view.blocking" | "view.inspector")))
}

impl Combo {
    /// Zoom's plus is Shift+= on some keyboards and a key of its own on others, so Shift is dropped from it.
    pub fn new(ctrl: bool, alt: bool, shift: bool, key: &str) -> Self {
        let plus = key == "+" || key == "=";
        Self { ctrl, alt, shift: shift && !plus, key: if plus { "+".into() } else { key.into() } }
    }

    pub fn parse(text: &str) -> Option<Self> {
        let (mut ctrl, mut alt, mut shift) = (false, false, false);
        let mut rest = text.trim();
        while let Some((word, after)) = rest.split_once('+').filter(|(w, a)| !w.is_empty() && !a.is_empty()) {
            match word.trim().to_ascii_lowercase().as_str() {
                "ctrl" | "control" => ctrl = true,
                "alt" => alt = true,
                "shift" => shift = true,
                _ => return None,
            }
            rest = after.trim_start();
        }
        Some(Self::new(ctrl, alt, shift, &named(rest.trim())?))
    }

    /// Ctrl or Alt with something, or a function key. A key alone is typing.
    fn usable(&self) -> bool {
        self.ctrl || self.alt || self.is_function()
    }

    fn is_function(&self) -> bool {
        self.key.strip_prefix('F').is_some_and(|n| n.parse::<u8>().is_ok())
    }

    /// Keys every text field and Windows itself rely on, and the ones that pick a tab by its place.
    fn reserved(&self) -> bool {
        let plain_ctrl = self.ctrl && !self.alt && !self.shift;
        matches!(self.key.as_str(), "Escape" | "Enter")
            || plain_ctrl && (["A", "C", "V", "X", "Z", "Y"].contains(&self.key.as_str()) || self.tab_number().is_some())
            || self.space_number().is_some()
            || self.alt && ["F4", "Tab", "Space"].contains(&self.key.as_str())
            // Ctrl+Alt is AltGr, which types characters on many keyboards.
            || self.ctrl && self.alt && self.key.chars().count() == 1
    }

    pub fn tab_number(&self) -> Option<usize> {
        let n = self.key.parse::<usize>().ok()?;
        (self.ctrl && !self.alt && !self.shift && (1..=9).contains(&n)).then_some(n)
    }

    /// Alt and a number is a workspace; with Shift the tab goes along.
    pub fn space_number(&self) -> Option<u8> {
        let n = self.key.parse::<u8>().ok()?;
        (self.alt && !self.ctrl && (1..=9).contains(&n)).then_some(n)
    }
}

impl fmt::Display for Combo {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}{}{}{}", if self.ctrl { "Ctrl+" } else { "" }, if self.alt { "Alt+" } else { "" }, if self.shift { "Shift+" } else { "" }, self.key)
    }
}

/// The one spelling of a key's name, from ours or a web page's.
fn named(key: &str) -> Option<String> {
    let mut chars = key.chars();
    if let (Some(one), None) = (chars.next(), chars.next()) {
        return (!one.is_control() && !one.is_whitespace()).then(|| one.to_uppercase().collect());
    }
    let lower = key.to_ascii_lowercase();
    if lower.strip_prefix('f').and_then(|n| n.parse::<u8>().ok()).is_some_and(|n| (1..=24).contains(&n)) {
        return Some(lower.to_ascii_uppercase());
    }
    Some(
        match lower.strip_prefix("arrow").unwrap_or(&lower) {
            "left" => "Left",
            "right" => "Right",
            "up" => "Up",
            "down" => "Down",
            "tab" => "Tab",
            "space" => "Space",
            "enter" | "return" => "Enter",
            "esc" | "escape" => "Escape",
            "backspace" => "Backspace",
            "delete" | "del" => "Delete",
            "insert" => "Insert",
            "home" => "Home",
            "end" => "End",
            "pageup" => "PageUp",
            "pagedown" => "PageDown",
            _ => return None,
        }
        .into(),
    )
}

/// A key's name from its Windows code. The Linux host turns its own codes into these. `letter` is what the layout types for it with nothing held.
pub fn key_name(vk: u32, letter: Option<char>) -> Option<String> {
    let name = match vk {
        0x08 => "Backspace",
        0x09 => "Tab",
        0x0D => "Enter",
        0x1B => "Escape",
        0x20 => "Space",
        0x21 => "PageUp",
        0x22 => "PageDown",
        0x23 => "End",
        0x24 => "Home",
        0x25 => "Left",
        0x26 => "Up",
        0x27 => "Right",
        0x28 => "Down",
        0x2D => "Insert",
        0x2E => "Delete",
        0x6B => "+",
        0x6D => "-",
        // The digit row by where it sits, whatever the layout types there.
        0x30..=0x39 => return Some(((b'0' + (vk - 0x30) as u8) as char).to_string()),
        0x60..=0x69 => return Some(((b'0' + (vk - 0x60) as u8) as char).to_string()),
        0x41..=0x5A => return Some((vk as u8 as char).to_string()),
        0x70..=0x87 => return Some(format!("F{}", vk - 0x6F)),
        _ => return letter.and_then(|c| named(&c.to_string())),
    };
    Some(name.into())
}

/// What was changed, on top of the defaults: a new key, or none.
#[derive(Default)]
pub struct Shortcuts {
    changed: HashMap<&'static str, Option<Combo>>,
}

fn command(id: &str) -> Option<&'static Command> {
    commands().find(|c| c.id == id)
}

impl Shortcuts {
    /// Reads saved keys with the same rules `bind` keeps, whatever the file says.
    pub fn load(saved: &Map<String, Value>) -> Self {
        let mut s = Self::default();
        for (id, value) in saved {
            let Some(command) = command(id) else { continue };
            match value {
                Value::Null => _ = s.changed.insert(command.id, None),
                Value::String(text) => {
                    if let Some(combo) = Combo::parse(text).filter(|c| c.usable() && !c.reserved()) {
                        s.changed.insert(command.id, Some(combo));
                    }
                }
                _ => {}
            }
        }
        s
    }

    pub fn save(&self) -> Map<String, Value> {
        self.changed.iter().map(|(id, key)| (id.to_string(), key.as_ref().map_or(Value::Null, |k| json!(k.to_string())))).collect()
    }

    fn key(&self, c: &Command) -> Option<Combo> {
        match self.changed.get(c.id) {
            Some(key) => key.clone(),
            None => c.keys.first().and_then(|k| Combo::parse(k)),
        }
    }

    /// The key a command has now, as Settings shows it.
    pub fn held(&self, id: &str) -> Option<String> {
        self.key(command(id)?).map(|k| k.to_string())
    }

    pub fn find(&self, combo: &Combo) -> Option<&'static str> {
        commands()
            .find(|c| self.key(c).as_ref() == Some(combo))
            .or_else(|| commands().find(|c| !self.changed.contains_key(c.id) && c.keys.iter().skip(1).any(|k| Combo::parse(k).as_ref() == Some(combo))))
            .map(|c| c.id)
    }

    /// A key taken off its command. The engine must not act on it either.
    pub fn given_up(&self, combo: &Combo) -> bool {
        commands().any(|c| self.changed.contains_key(c.id) && c.keys.iter().any(|k| Combo::parse(k).as_ref() == Some(combo)))
    }

    /// Gives a command a key, or its default back. Returns the command that had the key until now.
    pub fn bind(&mut self, id: &str, keys: Option<&str>) -> Result<Option<&'static str>, String> {
        let this = command(id).ok_or("There is no such command")?;
        let combo = match keys {
            Some(text) => {
                let combo = Combo::parse(text).ok_or("That key can't be used")?;
                if !combo.usable() {
                    return Err("Hold Ctrl or Alt with it".into());
                }
                if combo.reserved() {
                    return Err(format!("{combo} is kept for {} and text fields", if cfg!(windows) { "Windows" } else { "the system" }));
                }
                Some(combo)
            }
            None => this.keys.first().and_then(|k| Combo::parse(k)),
        };
        self.changed.remove(this.id);
        let taken = combo.as_ref().and_then(|c| self.find(c)).filter(|t| *t != this.id);
        if let Some(t) = taken {
            self.changed.insert(t, None);
        }
        if keys.is_some() && combo != this.keys.first().and_then(|k| Combo::parse(k)) {
            self.changed.insert(this.id, combo);
        }
        Ok(taken)
    }

    pub fn list(&self) -> Value {
        commands().map(|c| json!({"id": c.id, "title": c.title, "group": c.group, "keys": self.key(c).map(|k| k.to_string()), "default": c.keys.first()})).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn k(s: &str) -> Combo {
        Combo::parse(s).unwrap()
    }

    #[test]
    fn spelling() {
        for (a, b) in [("shift+ctrl+t", "Ctrl+Shift+T"), ("Ctrl++", "Ctrl++"), ("Ctrl+Shift+=", "Ctrl++"), ("alt+ArrowLeft", "Alt+Left"), ("f5", "F5"), ("Control+del", "Ctrl+Delete"), ("Ctrl+,", "Ctrl+,")] {
            assert_eq!(k(a).to_string(), b);
        }
        for bad in ["", "Ctrl", "Ctrl+", "Meta+T", "Ctrl+Nope", "F99"] {
            assert!(Combo::parse(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn defaults_are_valid_and_unique() {
        let mut seen = vec![];
        for c in COMMANDS {
            for key in c.keys {
                let combo = k(key);
                assert!(combo.usable() && !combo.reserved(), "{key}");
                assert_eq!(&combo.to_string(), key);
                assert!(!seen.contains(&combo), "{key} twice");
                seen.push(combo);
            }
        }
    }

    #[test]
    fn rebinding() {
        let mut s = Shortcuts::default();
        assert_eq!(s.find(&k("F5")), Some("view.reload"));
        assert_eq!(s.bind("view.reload", Some("Ctrl+K")), Ok(Some("tabs.search")));
        assert_eq!(s.find(&k("Ctrl+K")), Some("view.reload"));
        assert_eq!((s.find(&k("Ctrl+R")), s.find(&k("F5"))), (None, None));
        assert_eq!((s.held("view.reload").as_deref(), s.held("tabs.search")), (Some("Ctrl+K"), None));
        assert!(s.given_up(&k("Ctrl+R")) && !s.given_up(&k("Ctrl+T")));
        let again = Shortcuts::load(&s.save());
        assert_eq!(again.find(&k("Ctrl+K")), Some("view.reload"));
        assert_eq!(s.bind("tabs.search", None), Ok(Some("view.reload")));
        assert_eq!(s.find(&k("Ctrl+K")), Some("tabs.search"));
        assert_eq!(s.bind("view.reload", None), Ok(None));
        assert_eq!(s.find(&k("Ctrl+R")), Some("view.reload"));
    }

    #[test]
    fn refused() {
        let mut s = Shortcuts::default();
        for bad in ["T", "Shift+T", "Ctrl+C", "Ctrl+1", "Alt+F4", "Escape", "Ctrl+Alt+E", "?"] {
            assert!(s.bind("view.look", Some(bad)).is_err(), "{bad}");
        }
        assert!(s.bind("nope", Some("Ctrl+G")).is_err());
        let saved = serde_json::from_str(r#"{"view.look":"Ctrl+C","nope":"Ctrl+G","tabs.pin":7}"#).unwrap();
        assert!(Shortcuts::load(&saved).save().is_empty());
    }

    #[test]
    fn from_windows() {
        assert_eq!(key_name(0x54, None).as_deref(), Some("T"));
        assert_eq!(key_name(0xBB, Some('=')).map(|n| Combo::new(true, false, true, &n)), Some(k("Ctrl++")));
        assert_eq!(key_name(0x74, None).as_deref(), Some("F5"));
        assert_eq!(key_name(0x69, None).as_deref(), Some("9"));
        assert_eq!(k("Ctrl+9").tab_number(), Some(9));
        assert_eq!(key_name(0x10, None), None);
    }
}
