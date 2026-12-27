pub const SCHEME: &str = "chai-app";

pub const DISCORD: &str = "https://discord.gg/2nbMpuRvW8";

pub const PAGES: &[&str] = &["newtab", "settings", "history", "bookmarks", "downloads", "extensions"];

pub fn internal(page: &str) -> String {
    let (name, rest) = split_page(page);
    if cfg!(windows) { format!("https://{SCHEME}.{name}/{rest}") } else { format!("{SCHEME}://{name}/{rest}") }
}

fn split_page(s: &str) -> (&str, &str) {
    let i = s.find(['/', '?', '#']).unwrap_or(s.len());
    let rest = s[i..].trim_start_matches('/');
    (&s[..i], rest)
}

pub fn internal_page(url: &str) -> Option<(&str, &str)> {
    let lower_prefixes = [
        concat!("https://", "chai-app", "."),
        concat!("http://", "chai-app", "."),
        concat!("chai-app", "://"),
        "chai://",
    ];
    for prefix in lower_prefixes {
        if url.len() >= prefix.len() && url[..prefix.len()].eq_ignore_ascii_case(prefix) {
            return Some(split_page(&url[prefix.len()..]));
        }
    }
    None
}

pub fn is_internal(url: &str) -> bool {
    internal_page(url).is_some()
}

pub fn is_newtab(url: &str) -> bool {
    url.is_empty() || url == "about:blank" || matches!(internal_page(url), Some(("newtab", _)))
}

pub fn display(url: &str) -> String {
    match internal_page(url) {
        Some((page, "")) => format!("chai://{page}"),
        Some((page, rest)) => format!("chai://{page}/{rest}"),
        None => url.to_string(),
    }
}

pub fn to_engine(url: &str) -> String {
    match internal_page(url) {
        Some((page, rest)) if PAGES.contains(&page) => {
            if rest.is_empty() {
                internal(page)
            } else {
                internal(&format!("{page}/{rest}"))
            }
        }
        Some(_) => internal("newtab"),
        None => url.to_string(),
    }
}

pub fn host(url: &str) -> &str {
    let after = url.find("://").map(|i| &url[i + 3..]).unwrap_or(url);
    let end = after.find(['/', '?', '#']).unwrap_or(after.len());
    let host = &after[..end];
    let host = host.rsplit('@').next().unwrap_or(host);
    host.split(':').next().unwrap_or(host)
}

pub fn is_web(url: &str) -> bool {
    let l = url.get(..8).unwrap_or(url).to_ascii_lowercase();
    (l.starts_with("http://") || l.starts_with("https://")) && !is_internal(url)
}

pub fn security(url: &str) -> &'static str {
    if is_internal(url) {
        return "internal";
    }
    let l = url.get(..8).unwrap_or(url).to_ascii_lowercase();
    if l.starts_with("https://") {
        "https"
    } else if l.starts_with("http://") {
        "http"
    } else if l.starts_with("file:") {
        "file"
    } else {
        "other"
    }
}

pub fn fallback_title(url: &str) -> String {
    if url.is_empty() || url == "about:blank" {
        return "New Tab".into();
    }
    match internal_page(url) {
        Some(("newtab", _)) => "New Tab".into(),
        Some(("settings", _)) => "Settings".into(),
        Some(("history", _)) => "History".into(),
        Some(("bookmarks", _)) => "Bookmarks".into(),
        Some(("downloads", _)) => "Downloads".into(),
        Some(("extensions", _)) => "Extensions".into(),
        Some(_) => "Chai".into(),
        None => {
            let h = host(url);
            if h.is_empty() { url.to_string() } else { h.trim_start_matches("www.").to_string() }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn internal_round_trip() {
        let e = internal("settings");
        assert_eq!(display(&e), "chai://settings");
        assert_eq!(to_engine("chai://settings"), e);
        assert!(is_newtab(&internal("newtab")));
        assert!(!is_internal("https://chai.com/"));
        assert!(!is_web(&internal("history")));
        assert!(is_web("https://example.com/"));
        assert_eq!(host("https://user@www.example.com:8080/a?b"), "www.example.com");
    }
}
