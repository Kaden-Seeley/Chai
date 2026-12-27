use crate::{bookmarks::BookmarkStore, history::History, search, settings::Settings, urls};
use serde::Serialize;

pub enum Target {
    Url(String),
    Search(String),
}

fn is_ipv4(s: &str) -> bool {
    let parts: Vec<&str> = s.split('.').collect();
    parts.len() == 4 && parts.iter().all(|p| !p.is_empty() && p.len() <= 3 && p.parse::<u8>().is_ok())
}

fn looks_like_host(host_port: &str) -> bool {
    let host = host_port
        .rsplit_once(':')
        .map_or(host_port, |(h, port)| if port.chars().all(|c| c.is_ascii_digit()) { h } else { host_port });
    if host.eq_ignore_ascii_case("localhost") || is_ipv4(host) {
        return true;
    }
    if host.starts_with('.') || host.ends_with('.') || !host.contains('.') {
        return false;
    }
    let valid = host.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '.');
    let tld = host.rsplit('.').next().unwrap_or("");
    valid && tld.chars().count() >= 2 && tld.chars().all(char::is_alphabetic)
}

pub fn classify(input: &str) -> Option<Target> {
    let text = input.trim();
    if text.is_empty() {
        return None;
    }
    let lower = text.to_ascii_lowercase();
    if lower.starts_with("chai://") {
        return Some(Target::Url(urls::to_engine(text)));
    }
    const SCHEMES: [&str; 6] = ["http://", "https://", "file:", "about:", "data:", "view-source:"];
    if SCHEMES.iter().any(|s| lower.starts_with(s)) {
        return Some(Target::Url(text.to_string()));
    }
    let b = text.as_bytes();
    if b.len() > 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/') {
        return Some(Target::Url(format!("file:///{}", text.replace('\\', "/"))));
    }
    if text.contains(char::is_whitespace) {
        return Some(Target::Search(text.to_string()));
    }
    let host_port = text.split(['/', '?', '#']).next().unwrap_or("");
    if looks_like_host(host_port) {
        let h = host_port.split(':').next().unwrap_or("");
        let scheme = if h.eq_ignore_ascii_case("localhost") || is_ipv4(h) { "http" } else { "https" };
        return Some(Target::Url(format!("{scheme}://{text}")));
    }
    Some(Target::Search(text.to_string()))
}

pub fn resolve(input: &str, settings: &Settings) -> Option<String> {
    Some(match classify(input)? {
        Target::Url(u) => u,
        Target::Search(q) => search::search_url(settings, &q),
    })
}

#[derive(Serialize, Clone, Debug)]
pub struct Suggestion {
    pub kind: &'static str,
    pub title: String,
    pub url: String,
    pub fill: String,
}

fn strip(url: &str) -> &str {
    let u = url.split_once("://").map_or(url, |(_, r)| r);
    u.strip_prefix("www.").unwrap_or(u)
}

fn score(url: &str, title: &str, q: &str, visits: u32) -> Option<u32> {
    let s = strip(url).to_lowercase();
    let base = if s.starts_with(q) {
        1000
    } else if s.contains(q) {
        400
    } else if title.to_lowercase().contains(q) {
        300
    } else {
        return None;
    };
    Some(base + visits.min(500))
}

pub fn suggest(input: &str, settings: &Settings, history: &History, bookmarks: &BookmarkStore) -> Vec<Suggestion> {
    let text = input.trim();
    let mut out = Vec::new();
    let Some(target) = classify(text) else { return out };
    out.push(match target {
        Target::Url(u) => Suggestion { kind: "url", title: urls::display(&u), fill: text.to_string(), url: u },
        Target::Search(q) => {
            Suggestion { kind: "search", title: q.clone(), url: search::search_url(settings, &q), fill: q }
        }
    });
    let q = text.to_lowercase();
    let mut matches: Vec<(u32, Suggestion)> = Vec::new();
    for b in &bookmarks.items {
        if let Some(s) = score(&b.url, &b.title, &q, 0) {
            matches.push((
                s + 150,
                Suggestion { kind: "bookmark", title: b.title.clone(), fill: b.url.clone(), url: b.url.clone() },
            ));
        }
    }
    for e in history.entries() {
        if let Some(s) = score(&e.url, &e.title, &q, e.visits) {
            matches.push((
                s,
                Suggestion { kind: "history", title: e.title.clone(), fill: e.url.clone(), url: e.url.clone() },
            ));
        }
    }
    matches.sort_unstable_by_key(|m| std::cmp::Reverse(m.0));
    for (_, m) in matches {
        if out.len() >= 8 {
            break;
        }
        if !out.iter().any(|o| o.url == m.url) {
            out.push(m);
        }
    }
    if out.len() < 8 && out[0].kind == "url" {
        let q = text.to_string();
        out.push(Suggestion { kind: "search", title: q.clone(), url: search::search_url(settings, &q), fill: q });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn url(s: &str) -> Option<String> {
        match classify(s)? {
            Target::Url(u) => Some(u),
            Target::Search(_) => None,
        }
    }
    #[test]
    fn classifies() {
        assert_eq!(url("example.com").as_deref(), Some("https://example.com"));
        assert_eq!(url("localhost:3000/x").as_deref(), Some("http://localhost:3000/x"));
        assert_eq!(url("192.168.1.1").as_deref(), Some("http://192.168.1.1"));
        assert!(url("rust lang").is_none());
        assert!(url("hello").is_none());
        assert!(url("v1.2").is_none());
        assert_eq!(url("https://a.b/c d").as_deref(), Some("https://a.b/c d"));
    }
}
