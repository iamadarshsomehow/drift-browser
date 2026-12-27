//! Asks the search engine for suggestions: no cookies, no redirects, no waiting around.

use crate::address;
use gtk::{gio, glib};
use soup::prelude::*;

#[derive(Clone)]
pub struct Suggest(soup::Session);

impl Suggest {
    pub fn new() -> Self {
        Self(soup::Session::builder().timeout(1).user_agent("Mozilla/5.0").build())
    }

    /// `done` gets the answers, and nothing at all if there are none to be had.
    pub fn ask(&self, words: String, url: &str, done: impl FnOnce(String, Vec<String>) + 'static) {
        let Some(message) = url.starts_with("https://").then(|| soup::Message::new("GET", url).ok()).flatten() else { return };
        message.set_flags(soup::MessageFlags::NO_REDIRECT | soup::MessageFlags::DO_NOT_USE_AUTH_CACHE);
        let asked = message.clone();
        self.0.send_and_read_async(&message, glib::Priority::DEFAULT, gio::Cancellable::NONE, move |body| {
            if let Some(body) = body.ok().filter(|b| asked.status() == soup::Status::Ok && b.len() < 65536) {
                let found = address::suggestions(&body, &words);
                done(words, found);
            }
        });
    }
}
