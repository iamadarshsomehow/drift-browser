//! Settings: typed access, defaults, and checks on every value that comes in.

use crate::{
    address, fortress,
    store::{self, Saver},
};
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

enum Kind {
    Bool,
    Num(f64, f64),
    Int(&'static [i64]),
    One(&'static [&'static str]),
    /// One of these, or null for off.
    Maybe(&'static [&'static str]),
    Text,
    Folder,
    Keywords,
    /// The home background's knobs as one line of JSON, read leniently by the interface.
    Tuning,
}
use Kind::*;

/// Every setting, what it may be, and its default as JSON.
const TABLE: &[(&str, Kind, &str)] = &[
    ("downloads", Folder, "null"),
    ("downloads.ask", Bool, "false"),
    ("quit.confirm", Bool, "false"),
    ("look", One(&["light", "dark", "system"]), "\"system\""),
    ("sidebar.position", One(&["left", "right"]), "\"left\""),
    ("sidebar.icons", Bool, "false"),
    ("sidebar.width", Num(120.0, 440.0), "232"),
    ("sidebar.hides", Bool, "false"),
    ("sidebar.roomy", Bool, "false"),
    ("layout.cards", Bool, "true"),
    ("fold.loadingLine", Bool, "false"),
    ("window.glass", Bool, "false"),
    ("window.glass.dark", Num(0.0, 1.0), "0"),
    ("tabs.highContrast", Bool, "false"),
    ("tabs.address", Bool, "true"),
    ("glyph", One(&["letters", "icons"]), "\"icons\""),
    ("motion.instant", Bool, "false"),
    ("home.theme", One(&["off", "solid", "gradient"]), "\"off\""),
    ("home.tuning", Tuning, r#""{}""#),
    ("tabs.newPlace", One(&["next", "top", "end"]), "\"next\""),
    ("column.newTab.top", Bool, "false"),
    ("tabs.newEveryTime", Bool, "false"),
    ("tabs.newAfterCurrent", Bool, "false"),
    ("tabs.keepWindow", Bool, "false"),
    ("tabs.closeGoesBack", Bool, "false"),
    ("tabs.sleep", Bool, "true"),
    ("tabs.sleep.pace", One(&["later", "normal", "sooner"]), "\"normal\""),
    ("tabs.sleep.dim", Bool, "false"),
    ("tabs.close.after", Int(&[0, 12, 24, 168, 720]), "0"),
    ("tabs.lazy", Bool, "false"),
    ("search.engine", One(address::ENGINES), "\"google\""),
    ("search.custom", Text, "\"\""),
    ("search.customSuggest", Text, "\"\""),
    ("search.shift", Maybe(address::ENGINES), "null"),
    ("search.shiftCustom", Text, "\"\""),
    ("search.suggest", Bool, "false"),
    ("search.keywords", Keywords, "[]"),
    ("field.top", Bool, "false"),
    ("float.leave", Bool, "true"),
    ("float.away", Bool, "false"),
    ("pageZoom", Num(0.5, 3.0), "1"),
    ("newtab.floating", Bool, "false"),
    ("newtab.high", Bool, "false"),
    ("start.fresh", Bool, "false"),
    ("shield", Bool, "true"),
    ("sites.keep", Bool, "true"),
    ("privacy.clickIDs", Bool, "true"),
    ("privacy.gpc", Bool, "true"),
    ("privacy.httpsFirst", Bool, "true"),
    ("keys.backspaceBack", Bool, "false"),
    ("keys.escapeStops", Bool, "false"),
    ("keys.singleNavigation", Bool, "false"),
    ("tiles.auto", Bool, "false"),
    ("tiles.style", One(&["dwindle", "master", "columns", "grid"]), "\"dwindle\""),
    ("tiles.gap", Num(0.0, 32.0), "8"),
    ("tiles.border", One(&["off", "line", "glow"]), "\"line\""),
    ("tiles.hover", Bool, "false"),
    ("tiles.handles", Bool, "true"),
];

/// Items of data/settings.json that work. The interface shows no others.
pub const IMPLEMENTED: &[&str] = &[
    "downloads.folder", "downloads.ask", "quit.confirm", "look", "tabs.layout", "sidebar.hides", "layout.cards", "fold.loadingLine", "window.glass", "window.glass.dark",
    "sidebar.roomy", "tabs.address", "tabs.highContrast", "glyph", "motion.instant", "home.theme", "tabs.newPlace", "tabs.newRowTop", "tabs.newEveryTime", "tabs.newAfterCurrent",
    "tabs.keepWindow", "tabs.closeGoesBack", "tabs.sleep", "tabs.sleep.dim", "tabs.close.after", "tabs.lazy", "search.engine", "search.shift", "search.suggest", "field.top",
    "search.keywords", "float.own", "pageZoom", "newtab.floating", "newtab.high", "start.fresh", "shield", "sites.keep", "privacy.clickIDs", "privacy.gpc", "privacy.httpsFirst",
    "clear.history", "clear.cookies", "clear.cache", "keys.backspaceBack", "keys.escapeStops", "keys.singleNavigation", "updates.version",
    "tiles.auto", "tiles.style", "tiles.gap", "tiles.border", "tiles.hover", "tiles.handles", "bookmarks.import", "bookmarks.export",
];

/// Those of them this system can't do: WebKitGTK has no floating video, and what is behind a window is the desktop's business.
const ABSENT: &[&str] = if cfg!(target_os = "linux") { &["window.glass", "window.glass.dark", "float.own"] } else { &[] };

/// The value as it will be kept, or None when it isn't one this setting can have.
fn check(kind: &Kind, value: Value) -> Option<Value> {
    let ok = match kind {
        Bool => value.is_boolean(),
        Num(low, high) => value.as_f64().is_some_and(|n| (*low..=*high).contains(&n)),
        Int(all) => value.as_i64().is_some_and(|n| all.contains(&n)),
        One(all) => value.as_str().is_some_and(|s| all.contains(&s)),
        Maybe(all) => value.is_null() || value.as_str().is_some_and(|s| all.contains(&s)),
        Text => value.as_str().is_some_and(|s| s.len() <= 2000 && !s.contains(char::is_control)),
        Folder => value.is_null() || value.as_str().is_some_and(|s| Path::new(s).is_absolute() && Path::new(s).is_dir()),
        Keywords => serde_json::from_value::<Vec<address::Keyword>>(value.clone()).is_ok_and(|l| l.len() <= 200 && l.iter().all(address::accepts_keyword)),
        Tuning => value.as_str().is_some_and(|s| s.len() <= 1000 && serde_json::from_str::<Map<String, Value>>(s).is_ok()),
    };
    ok.then_some(value)
}

fn entry(key: &str) -> Option<&'static (&'static str, Kind, &'static str)> {
    TABLE.iter().find(|e| e.0 == key)
}

fn default(key: &str) -> Value {
    // The one search engine here that works without scripts, and keeps no record of who asked.
    if fortress::ON && key == "search.engine" {
        return json!("duckduckgo");
    }
    entry(key).and_then(|e| serde_json::from_str(e.2).ok()).unwrap_or(Value::Null)
}

pub struct Prefs {
    file: PathBuf,
    saver: Saver,
    /// Only what differs from the default, so a better default still reaches everyone who never changed it.
    changed: Map<String, Value>,
    pub shortcuts: Map<String, Value>,
    /// Where downloads go until a folder is chosen.
    downloads: String,
}

impl Prefs {
    pub fn load(file: PathBuf, downloads: String, saver: Saver) -> Self {
        let mut all: Map<String, Value> = Map::new();
        if let Some(map) = store::read_json(&file) {
            all = map;
        }
        let shortcuts = match all.remove("shortcuts") {
            Some(Value::Object(map)) => map,
            _ => Map::new(),
        };
        let changed = all.into_iter().filter_map(|(k, v)| check(&entry(&k)?.1, v).map(|v| (k, v))).collect();
        Self { file, saver, changed, shortcuts, downloads }
    }

    pub fn get(&self, key: &str) -> Value {
        if let Some(v) = fortress::fixed(key) {
            return serde_json::from_str(v).unwrap_or(Value::Null);
        }
        match self.changed.get(key) {
            Some(v) => v.clone(),
            None if key == "downloads" => json!(self.downloads),
            None => default(key),
        }
    }

    pub fn on(&self, key: &str) -> bool {
        self.get(key) == true
    }

    pub fn num(&self, key: &str) -> f64 {
        self.get(key).as_f64().unwrap_or(0.0)
    }

    pub fn text(&self, key: &str) -> String {
        self.get(key).as_str().unwrap_or("").into()
    }

    pub fn keywords(&self) -> Vec<address::Keyword> {
        serde_json::from_value(self.get("search.keywords")).unwrap_or_default()
    }

    /// Whether anything changed. None: no such setting, or not a value it can have.
    pub fn set(&mut self, key: &str, value: Value) -> Option<bool> {
        if fortress::fixed(key).is_some() {
            return Some(false);
        }
        let value = check(&entry(key)?.1, value)?;
        if self.get(key) == value {
            return Some(false);
        }
        if value == default(key) { self.changed.remove(key) } else { self.changed.insert(key.into(), value) };
        self.save();
        Some(true)
    }

    pub fn save(&self) {
        let mut all = self.changed.clone();
        if !self.shortcuts.is_empty() {
            all.insert("shortcuts".into(), Value::Object(self.shortcuts.clone()));
        }
        self.saver.write(self.file.clone(), format!("{:#}", Value::Object(all)).into_bytes());
    }

    #[cfg_attr(target_os = "linux", allow(dead_code))]
    pub fn default_of(key: &str) -> Option<Value> {
        entry(key).map(|_| default(key))
    }

    pub fn message(&self) -> Value {
        let values: Map<String, Value> = TABLE.iter().map(|e| (e.0.into(), self.get(e.0))).collect();
        json!({"type": "prefs", "values": values, "implemented": IMPLEMENTED.iter().filter(|id| !ABSENT.contains(id) && fortress::fixed(id).is_none()).collect::<Vec<_>>()})
    }

    /// Minutes a tab is left alone before it sleeps. None: never.
    pub fn sleep_after(&self) -> Option<u64> {
        self.on("tabs.sleep").then(|| match self.text("tabs.sleep.pace").as_str() {
            "later" => 120,
            "sooner" => 10,
            _ => 30,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prefs(name: &str, text: &str) -> (Prefs, PathBuf) {
        let dir = std::env::temp_dir().join(format!("drift-prefs-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("settings.json");
        std::fs::write(&file, text).unwrap();
        (Prefs::load(file, "C:\\Downloads".into(), Saver::default()), dir)
    }

    #[test]
    fn defaults_pass_their_own_checks() {
        for (key, kind, _) in TABLE {
            assert!(check(kind, default(key)).is_some(), "{key}");
        }
    }

    #[test]
    fn implemented_items_and_their_keys_exist() {
        let all: Value = serde_json::from_str(include_str!("../data/settings.json")).unwrap();
        // Search's keys for parts Drift doesn't have: a tab strip, own filters, Wi-Fi sign-in, a home picture.
        let absent = ["sidebar", "shield.custom", "network.captivePortal", "home.theme.image", "home.theme.behindSidebar"];
        for id in IMPLEMENTED {
            let item = all["items"].as_array().unwrap().iter().find(|i| i["id"] == *id).unwrap_or_else(|| panic!("{id}"));
            for key in item["keys"].as_array().unwrap() {
                let key = key.as_str().unwrap();
                assert!(entry(key).is_some() || absent.contains(&key), "{id}: {key}");
            }
        }
    }

    #[test]
    fn values_are_checked() {
        let (mut p, dir) = prefs("check", "{}");
        assert_eq!(p.set("look", json!("dark")), Some(true));
        assert_eq!(p.set("look", json!("dark")), Some(false));
        for (key, bad) in [
            ("look", json!("pink")), ("look", json!(1)), ("tabs.close.after", json!(13)), ("pageZoom", json!(99)), ("downloads", json!("relative")), ("nope", json!(true)),
            ("search.keywords", json!([{"keyword": "a b", "template": "https://a.com/%s"}])), ("search.keywords", json!([{"keyword": "a", "template": "https://%s.com/"}])),
            ("home.tuning", json!("[1]")), ("search.custom", json!("a\nb")),
        ] {
            assert_eq!(p.set(key, bad.clone()), None, "{key} {bad}");
        }
        assert_eq!(p.set("search.shift", json!("bing")), Some(true));
        assert_eq!(p.set("search.shift", Value::Null), Some(true));
        assert_eq!(p.text("downloads"), "C:\\Downloads");
        p.saver.finish();
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    #[cfg_attr(feature = "fortress", ignore = "Fortress keeps some of these as they are")]
    fn saved_and_read_back() {
        let (mut p, dir) = prefs("save", r#"{"look":"pink","tabs.lazy":true,"stranger":1,"shortcuts":{"view.look":"Ctrl+G"}}"#);
        assert_eq!((p.text("look"), p.on("tabs.lazy")), ("system".into(), true));
        p.set("pageZoom", json!(1.25));
        p.set("tabs.lazy", json!(false));
        let file = p.file.clone();
        p.saver.finish();
        let saved: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        assert_eq!(saved, json!({"pageZoom": 1.25, "shortcuts": {"view.look": "Ctrl+G"}}));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn an_unreadable_file_is_kept() {
        let (p, dir) = prefs("bad", "{oops");
        assert_eq!(p.text("look"), "system");
        assert!(dir.join("settings.json.unreadable").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
