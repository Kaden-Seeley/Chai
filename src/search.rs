use crate::settings::Settings;
use serde::Serialize;

#[derive(Serialize, Clone, Copy)]
pub struct Engine {
    pub id: &'static str,
    pub name: &'static str,
    pub url: &'static str,
}

pub const ENGINES: &[Engine] = &[
    Engine { id: "google", name: "Google", url: "https://www.google.com/search?q={q}" },
    Engine { id: "duckduckgo", name: "DuckDuckGo", url: "https://duckduckgo.com/?q={q}" },
    Engine { id: "bing", name: "Bing", url: "https://www.bing.com/search?q={q}" },
    Engine { id: "brave", name: "Brave Search", url: "https://search.brave.com/search?q={q}" },
    Engine { id: "startpage", name: "Startpage", url: "https://www.startpage.com/do/search?q={q}" },
    Engine { id: "ecosia", name: "Ecosia", url: "https://www.ecosia.org/search?q={q}" },
];

pub fn encode(query: &str) -> String {
    let mut out = String::with_capacity(query.len() * 3);
    for b in query.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn engine(settings: &Settings) -> &'static Engine {
    ENGINES.iter().find(|e| e.id == settings.search_engine).unwrap_or(&ENGINES[0])
}

fn custom_template(settings: &Settings) -> Option<&str> {
    let t = settings.custom_search_url.trim();
    (settings.search_engine == "custom" && t.contains("%s") && t.starts_with("http")).then_some(t)
}

pub fn search_url(settings: &Settings, query: &str) -> String {
    match custom_template(settings) {
        Some(t) => t.replace("%s", &encode(query)),
        None => engine(settings).url.replace("{q}", &encode(query)),
    }
}

pub fn engine_name(settings: &Settings) -> String {
    match custom_template(settings) {
        Some(t) => crate::urls::host(t).trim_start_matches("www.").to_string(),
        None => engine(settings).name.to_string(),
    }
}
