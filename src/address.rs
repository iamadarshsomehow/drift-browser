//! What typed text means, and what may be read out of an address. No Windows calls, no state.

use serde::{Deserialize, Serialize};

pub const ENGINES: &[&str] = &["google", "duckduckgo", "bing", "ecosia", "startpage", "kagi", "brave", "qwant", "custom"];

/// A word before a search that sends it to one site: "yt cats".
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Keyword {
    #[serde(default)]
    pub id: String,
    pub keyword: String,
    pub template: String,
}

/// Scheme and host, lower case. The host is what follows the last `@`, as the engine reads it.
pub fn split(url: &str) -> Option<(String, String)> {
    let (scheme, rest) = url.split_once(':')?;
    if scheme.is_empty() || !scheme.starts_with(|c: char| c.is_ascii_alphabetic()) || !scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c)) {
        return None;
    }
    let scheme = scheme.to_ascii_lowercase();
    let Some(rest) = rest.strip_prefix("//") else { return Some((scheme, String::new())) };
    let authority = rest.split(['/', '\\', '?', '#']).next().unwrap_or("");
    let host = authority.rsplit('@').next().unwrap_or("");
    let host = if host.starts_with('[') { host.split_inclusive(']').next().unwrap_or("") } else { host.split(':').next().unwrap_or("") };
    Some((scheme, host.to_lowercase()))
}

pub fn host(url: &str) -> String {
    split(url).map(|s| s.1).unwrap_or_default()
}

pub fn is_web(url: &str) -> bool {
    !url.chars().any(|c| c.is_whitespace() || c.is_control()) && split(url).is_some_and(|(s, h)| (s == "http" || s == "https") && !h.is_empty())
}

pub fn is_loopback(host: &str) -> bool {
    host == "localhost" || host.ends_with(".localhost") || host == "[::1]" || is_ipv4(host) && host.starts_with("127.")
}

/// Whether two hosts may belong to one site. Without a list of endings like co.uk it says yes too often, never too seldom.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn related(a: &str, b: &str) -> bool {
    let named = |h: &str| !is_ipv4(h) && !h.starts_with('[');
    let end = |h: &str| h.trim_end_matches('.').rsplitn(3, '.').take(2).map(String::from).collect::<Vec<_>>();
    a == b || named(a) && named(b) && end(a) == end(b)
}

/// Places that rarely have https and are left as typed.
pub fn is_local(host: &str) -> bool {
    is_loopback(host) || is_ipv4(host) || host.starts_with('[') || !host.contains('.') || [".test", ".local", ".internal", ".home.arpa"].iter().any(|s| host.ends_with(s))
}

fn is_ipv4(host: &str) -> bool {
    host.split('.').count() == 4 && host.split('.').all(|p| (1..=3).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit()) && p.parse::<u16>().is_ok_and(|n| n < 256))
}

/// The address for text that is one. Everything else, including `javascript:` and `file:`, is a search.
pub fn to_url(text: &str) -> Option<String> {
    // Words like "node.js" are searches, not websites.
    const NOT_SITES: &[&str] = &["js", "ts", "txt", "exe", "dll", "cs", "cpp", "json", "html", "css", "pdf", "png", "jpg", "docx", "xlsx"];
    let text = text.trim();
    if text.is_empty() || text.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    let lower = text.to_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return is_web(text).then(|| text.to_string());
    }
    let mut site = text.split(['/', '?', '#']).next().unwrap_or("");
    if let Some((before, port)) = site.rsplit_once(':') {
        if port.is_empty() || !port.bytes().all(|b| b.is_ascii_digit()) || port.parse::<u16>().is_err() {
            return None;
        }
        site = before;
    }
    let site = site.strip_suffix('.').unwrap_or(site).to_lowercase();
    if site == "localhost" || is_ipv4(&site) {
        return Some(format!("http://{text}"));
    }
    let labels: Vec<&str> = site.split('.').collect();
    let last = labels[labels.len() - 1];
    let named = last.chars().count() > 1 && last.chars().all(char::is_alphabetic) || last.starts_with("xn--");
    let fine = labels.iter().all(|l| !l.is_empty() && l.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_'));
    (labels.len() > 1 && named && fine && !NOT_SITES.contains(&last)).then(|| format!("https://{text}"))
}

/// The window title. The real host always comes first, because pages choose their own titles.
pub fn window_title(url: &str, title: &str) -> String {
    let Some((scheme, host)) = split(url) else { return crate::fortress::NAME.into() };
    let mut name = if host.is_empty() { format!("{scheme}:") } else { host };
    if scheme == "http" && !is_loopback(&name) {
        name = format!("Not secure: {name}");
    }
    let title: String = title.chars().filter(|c| !c.is_control()).collect();
    if title.is_empty() || title == url { name } else { format!("{name} - {title}") }
}

// ---------- Search engines ----------

/// A custom engine as people bring it: with `{searchTerms}`, or without its https://.
pub fn written(template: &str) -> String {
    let text = template.trim().replace("{searchTerms}", "%s");
    if text.is_empty() || text.contains("://") { text } else { format!("https://{text}") }
}

/// http or https, with the words after the host, where they can't decide which site is asked.
pub fn accepts(template: &str) -> bool {
    let site = template.split(['/', '\\', '?', '#']).nth(2).unwrap_or("");
    template.contains("%s") && is_web(&template.replace("%s", "a")) && !site.contains('%')
}

pub fn accepts_keyword(k: &Keyword) -> bool {
    let word = k.keyword.trim();
    !word.is_empty() && !word.contains(char::is_whitespace) && accepts(&written(&k.template)) && k.template.matches("%s").count() + k.template.matches("{searchTerms}").count() == 1
}

pub fn engine(name: &str, custom: &str) -> String {
    match name {
        "duckduckgo" => "https://duckduckgo.com/?q=%s",
        "bing" => "https://www.bing.com/search?q=%s",
        "ecosia" => "https://www.ecosia.org/search?q=%s",
        "startpage" => "https://www.startpage.com/sp/search?query=%s",
        "kagi" => "https://kagi.com/search?q=%s",
        "brave" => "https://search.brave.com/search?q=%s",
        "qwant" => "https://www.qwant.com/?q=%s",
        "custom" if accepts(&written(custom)) => return written(custom),
        _ => "https://www.google.com/search?q=%s",
    }
    .into()
}

pub fn suggest_engine(name: &str, custom: &str) -> Option<String> {
    Some(match name {
        "google" => "https://suggestqueries.google.com/complete/search?client=firefox&ie=utf-8&oe=utf-8&q=%s".into(),
        "duckduckgo" => "https://duckduckgo.com/ac/?q=%s&type=list".into(),
        "bing" => "https://www.bing.com/osjson.aspx?query=%s".into(),
        "ecosia" => "https://ac.ecosia.org/autocomplete?q=%s&type=list".into(),
        "startpage" => "https://www.startpage.com/osuggestions?q=%s".into(),
        "kagi" => "https://kagi.com/api/autosuggest?q=%s".into(),
        "brave" => "https://search.brave.com/api/suggest?q=%s".into(),
        "qwant" => "https://api.qwant.com/api/suggest/?q=%s&client=opensearch".into(),
        _ => Some(written(custom)).filter(|t| accepts(t) && t.to_lowercase().starts_with("https://"))?,
    })
}

pub fn search(template: &str, words: &str) -> String {
    let mut escaped = String::new();
    for b in words.trim().bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { escaped.push(b as char) } else { escaped.push_str(&format!("%{b:02X}")) }
    }
    template.replace("%s", &escaped)
}

/// "yt cats": the shortcut named and the words after it.
pub fn keyword<'a>(text: &'a str, list: &'a [Keyword]) -> Option<(&'a Keyword, &'a str)> {
    let (word, rest) = text.trim().split_once(char::is_whitespace)?;
    let k = list.iter().find(|k| k.keyword.trim().to_lowercase() == word.to_lowercase() && accepts_keyword(k))?;
    Some((k, rest.trim()))
}

// ---------- Suggestions ----------

/// Whether these words may be sent to a search engine while they are still being typed.
pub fn sendable(typed: &str) -> bool {
    let text = typed.trim();
    if text.is_empty() || text.chars().count() > 80 || text.contains(['\n', '\r', '\\']) || to_url(text).is_some() {
        return false;
    }
    let first = text.split_whitespace().next().unwrap_or("");
    if first.starts_with(['/', '~']) || first.starts_with("./") || first.starts_with("../") {
        return false;
    }
    // A scheme of any kind: mailto:x, javascript:..., c:/...
    if let Some((scheme, rest)) = first.split_once(':') {
        if !rest.is_empty() && scheme.starts_with(char::is_alphabetic) && scheme.chars().all(|c| c.is_alphanumeric() || "+-.".contains(c)) {
            return false;
        }
    }
    let alone = !text.contains(char::is_whitespace);
    !(alone && text.contains(['.', '/'])) && !text.split_whitespace().any(|t| t.contains('@') && t.contains('.') || secret_like(t))
}

/// A long run mixing letters and digits, a long number, or a key's encoding.
fn secret_like(token: &str) -> bool {
    let n = token.chars().count();
    let (letters, digits) = (token.contains(char::is_alphabetic), token.contains(char::is_numeric));
    n >= 12 && letters && digits
        || n >= 9 && digits && token.chars().all(|c| c.is_numeric() || c == '-')
        || n >= 24 && token.chars().all(|c| c.is_ascii_alphanumeric() || "+/=_-".contains(c))
}

/// The words in an OpenSearch answer, `["asked", ["one", "two"]]`.
pub fn suggestions(body: &[u8], asked: &str) -> Vec<String> {
    let Ok(serde_json::Value::Array(top)) = serde_json::from_slice(body) else { return vec![] };
    let mut seen = vec![asked.trim().to_lowercase()];
    let mut out = vec![];
    for word in top.get(1).and_then(|w| w.as_array()).into_iter().flatten().filter_map(|w| w.as_str()) {
        let word = word.trim();
        if word.is_empty() || word.chars().count() > 200 || word.chars().any(char::is_control) || seen.contains(&word.to_lowercase()) {
            continue;
        }
        seen.push(word.to_lowercase());
        out.push(word.to_string());
        if out.len() == 6 {
            break;
        }
    }
    out
}

// ---------- Click trackers ----------

/// What ad networks add to a link.
pub const CLICK_IDS: &[&str] = &["fbclid", "gclid", "dclid", "gbraid", "wbraid", "msclkid", "yclid", "twclid", "ttclid", "mc_eid", "igshid", "igsh", "_hsenc", "_hsmi", "mkt_tok"];
/// Signs that an address is signed, and would break if it were changed.
pub const SIGNED: &[&str] = &["x-amz-signature", "x-goog-signature", "signature", "sig"];

/// The address without the ids ad networks add, or None when there are none. Signed addresses are left alone.
pub fn without_click_ids(url: &str) -> Option<String> {
    if !is_web(url) {
        return None;
    }
    let (page, fragment) = url.split_once('#').map_or((url, None), |(a, b)| (a, Some(b)));
    let (base, query) = page.split_once('?')?;
    let name = |piece: &str| piece.split('=').next().unwrap_or("").to_ascii_lowercase();
    if query.split('&').any(|p| SIGNED.contains(&name(p).as_str())) {
        return None;
    }
    let kept: Vec<&str> = query.split('&').filter(|p| !CLICK_IDS.contains(&name(p).as_str())).collect();
    if kept.len() == query.split('&').count() {
        return None;
    }
    let mut clean = base.to_string();
    if !kept.is_empty() {
        clean = format!("{clean}?{}", kept.join("&"));
    }
    if let Some(f) = fragment {
        clean = format!("{clean}#{f}");
    }
    Some(clean)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_open() {
        for (typed, url) in [
            ("example.com", "https://example.com"),
            (" example.com/a?b=c ", "https://example.com/a?b=c"),
            ("HTTP://Example.com", "HTTP://Example.com"),
            ("localhost:8770/a", "http://localhost:8770/a"),
            ("192.168.1.1", "http://192.168.1.1"),
            ("bücher.de", "https://bücher.de"),
            ("site.xn--p1ai", "https://site.xn--p1ai"),
            ("example.com.", "https://example.com."),
        ] {
            assert_eq!(to_url(typed).as_deref(), Some(url), "{typed}");
        }
    }

    #[test]
    fn everything_else_is_a_search() {
        for typed in ["", "cats", "node.js", "what is example.com", "javascript:alert(1)", "file:///c:/x", "data:text/html,x", "999.1.1.1", "3.14", "a..b", "example.com:99999", "http://", "c:\\x", "me@example", "about:blank"] {
            assert_eq!(to_url(typed), None, "{typed}");
        }
        assert_eq!(search(&engine("google", ""), " a b&c/é "), "https://www.google.com/search?q=a%20b%26c%2F%C3%A9");
    }

    #[test]
    fn hosts_are_the_real_ones() {
        assert_eq!(host("https://google.com@evil.com/x"), "evil.com");
        assert_eq!(host("https://evil.com\\@google.com"), "evil.com");
        assert_eq!(host("http://[::1]:80/"), "[::1]");
        assert!(!is_web("file:///c:/x") && !is_web("https://") && !is_web("https://a b"));
        assert_eq!(window_title("http://a.com/", "google.com"), "Not secure: a.com - google.com");
        assert_eq!(window_title("http://localhost:1/", ""), "localhost");
        assert_eq!(window_title("http://127.evil.com/", ""), "Not secure: 127.evil.com");
        assert_eq!(window_title("about:blank", "bank.com"), "about: - bank.com");
        assert_eq!(window_title("", ""), crate::fortress::NAME);
    }

    #[test]
    fn custom_engines() {
        assert_eq!(engine("custom", "a.com/?q={searchTerms}"), "https://a.com/?q=%s");
        for bad in ["", "a.com", "javascript:%s", "https://%s.com/", "https://%s@a.com%s"] {
            assert!(!accepts(&written(bad)), "{bad}");
        }
        assert_eq!(engine("custom", "https://%s.com/"), engine("google", ""));
        assert_eq!(suggest_engine("custom", "http://a.com/%s"), None);
        let list = [Keyword { id: String::new(), keyword: "yt".into(), template: "youtube.com/results?search_query=%s".into() }];
        assert_eq!(keyword("YT  cats and dogs", &list).unwrap().1, "cats and dogs");
        assert!(keyword("yt", &list).is_none() && keyword("ytx cats", &list).is_none());
    }

    #[test]
    fn private_text_is_not_sent() {
        for ok in ["cats", "how tall is everest", "c++ map", "what is 2.5 inches"] {
            assert!(sendable(ok), "{ok}");
        }
        for no in ["", "example.com", "foo.txt", "/etc/passwd", "~/x", "c:\\users", "c:/users", "me@mail.com", "write to me@mail.com", "mailto:a", "hunter2hunter2", "4111-1111-1111", "my key AIzaabcdefghijklmnopqrstu", "a\nb"] {
            assert!(!sendable(no), "{no}");
        }
        assert!(!sendable(&"a ".repeat(60)));
    }

    #[test]
    fn suggestion_answers() {
        assert_eq!(suggestions(br#"["ca",["ca","cat","Cat","",3,"car"]]"#, "ca"), ["cat", "car"]);
        assert!(suggestions(b"<html>", "ca").is_empty() && suggestions(b"[1]", "ca").is_empty());
    }

    #[test]
    fn click_ids() {
        assert_eq!(without_click_ids("https://a.com/?x=1&gclid=2#f").as_deref(), Some("https://a.com/?x=1#f"));
        assert_eq!(without_click_ids("https://a.com/?FBCLID=2").as_deref(), Some("https://a.com/"));
        assert_eq!(without_click_ids("https://a.com/?utm_source=2"), None);
        assert_eq!(without_click_ids("https://a.com/?sig=1&gclid=2"), None);
        assert_eq!(without_click_ids("https://a.com/#?gclid=2"), None);
        for other in ["data:text/html,x?gclid=1", "file:///c:/x?gclid=1", "myapp://do/it?a=1&gclid=1", "mailto:a@b.c?gclid=1"] {
            assert_eq!(without_click_ids(other), None, "{other}");
        }
    }

    #[test]
    fn one_site_or_two() {
        for (a, b) in [("a.com", "a.com"), ("www.a.com", "login.a.com"), ("a.com", "x.a.com"), ("a.co.uk", "b.co.uk"), ("10.0.0.1", "10.0.0.1")] {
            assert!(related(a, b), "{a} {b}");
        }
        for (a, b) in [("a.com", "b.com"), ("a.com", "aa.com"), ("a.com", "a.com.evil.org"), ("10.0.0.1", "9.9.0.1"), ("localhost", "127.0.0.1"), ("", "a.com")] {
            assert!(!related(a, b), "{a} {b}");
        }
    }

    #[test]
    fn local_places() {
        assert!(is_local("localhost") && is_local("10.0.0.1") && is_local("nas") && is_local("x.test") && !is_local("a.com"));
        assert!(is_loopback("127.0.0.1") && !is_loopback("127.0.0.1.evil.com"));
    }
}
