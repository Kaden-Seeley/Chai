#![cfg_attr(not(windows), allow(dead_code))]

use std::sync::OnceLock;

static LIST: &str = include_str!("../assets/adblock-domains.txt");

fn domains() -> &'static [&'static str] {
    static SORTED: OnceLock<Vec<&'static str>> = OnceLock::new();
    SORTED.get_or_init(|| {
        let mut v: Vec<&str> = LIST.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).collect();
        v.sort_unstable();
        v.dedup();
        v
    })
}

fn host_of(url: &str) -> Option<&str> {
    let rest = url.split_once("://")?.1;
    let host = rest.split(['/', '?', '#']).next()?;
    let host = host.rsplit('@').next()?;
    let host = host.split(':').next()?;
    (!host.is_empty()).then_some(host)
}

pub fn should_block(url: &str) -> bool {
    let Some(host) = host_of(url) else { return false };
    let lower;
    let host = if host.bytes().any(|b| b.is_ascii_uppercase()) {
        lower = host.to_ascii_lowercase();
        lower.as_str()
    } else {
        host
    };
    let list = domains();
    let mut h = host;
    loop {
        if list.binary_search(&h).is_ok() {
            return true;
        }
        match h.split_once('.') {
            Some((_, parent)) if parent.contains('.') => h = parent,
            _ => return false,
        }
    }
}

pub fn preload() {
    std::thread::spawn(|| {
        domains();
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn blocks_ads_not_sites() {
        assert!(should_block("https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js"));
        assert!(should_block("https://securepubads.g.doubleclick.net/tag/js/gpt.js"));
        assert!(should_block("https://NEW-SUBDOMAIN.doubleclick.net/x"), "subdomains of listed domains are blocked");
        assert!(!should_block("https://www.youtube.com/watch?v=x"));
        assert!(!should_block("https://rr1---sn-abc.googlevideo.com/videoplayback"));
        assert!(!should_block("https://github.com/"));
        assert!(!should_block("https://discord.com/invite/x"));
        assert!(!should_block("chai-app://newtab/"));
    }
}
