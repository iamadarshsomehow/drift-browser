//! Ad blocking: WebKit's own content filter, given the list of domains that Android's Drift uses.

use gtk::{gio, glib};
use serde_json::{json, Value};
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    path::Path,
};

const LIST: &str = include_str!("../../android/app/src/main/assets/blocked.txt");

fn domains() -> impl Iterator<Item = &'static str> {
    LIST.lines().map(|l| l.split('#').next().unwrap_or("").trim()).filter(|l| !l.is_empty())
}

/// Refuses a domain and all below it, except on the company's own site.
fn rules() -> Vec<u8> {
    let rules: Vec<Value> = domains()
        .map(|d| {
            let site = format!("^[a-z]+://([^/]*[.@])?{}[.]?[:/]", d.replace('.', "[.]"));
            json!({"trigger": {"url-filter": site, "unless-top-url": [site]}, "action": {"type": "block"}})
        })
        .collect();
    serde_json::to_vec(&rules).unwrap_or_default()
}

/// WebKit turns the list into a fast form once and keeps that in the folder.
pub fn load(folder: &Path, done: impl FnOnce(Result<webkit::UserContentFilter, glib::Error>) + 'static) {
    let rules = rules();
    let mut hash = DefaultHasher::new();
    (rules.as_slice(), webkit::functions::major_version(), webkit::functions::minor_version()).hash(&mut hash);
    let name = format!("ads-{:016x}", hash.finish());
    let store = webkit::UserContentFilterStore::new(&folder.to_string_lossy());
    let again = store.clone();
    store.load(&name.clone(), gio::Cancellable::NONE, move |kept| match kept {
        Ok(filter) => done(Ok(filter)),
        Err(_) => again.save(&name, &glib::Bytes::from_owned(rules), gio::Cancellable::NONE, done),
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_makes_rules() {
        let rules: Vec<Value> = serde_json::from_slice(&rules()).unwrap();
        assert!(rules.len() > 100 && rules.len() == domains().count());
        assert!(rules.iter().any(|r| r["trigger"]["url-filter"] == "^[a-z]+://([^/]*[.@])?doubleclick[.]net[.]?[:/]"));
        assert!(domains().all(|d| d.contains('.') && d.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || ".-".contains(c))));
    }
}
