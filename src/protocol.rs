use std::borrow::Cow;
use wry::http::{Request, Response, header};

macro_rules! assets {
    ($($name:literal),* $(,)?) => {
        &[$(($name, include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/", $name)) as &[u8])),*]
    };
}

static ASSETS: &[(&str, &[u8])] = assets![
    "theme.css",
    "icons.js",
    "chrome.html",
    "chrome.css",
    "chrome.js",
    "popup.html",
    "popup.css",
    "popup.js",
    "palette.js",
    "voice.js",
    "pages.css",
    "bridge.js",
    "newtab.html",
    "newtab.css",
    "newtab.js",
    "settings.html",
    "settings.js",
    "history.html",
    "history.js",
    "bookmarks.html",
    "bookmarks.js",
    "downloads.html",
    "downloads.js",
    "extensions.html",
    "extensions.js",
    "favicon.svg",
    "photos/lake.webp",
    "photos/dunes.webp",
    "photos/canyon.webp",
    "photos/ridges.webp",
    "photos/fern.webp",
    "photos/shore.webp",
    "photos/valley.webp",
    "photos/dusk.webp",
    "photos/pier.webp",
    "photos/dahlia.webp",
    "photos/forest.webp",
    "photos/sunrise.webp",
    "photos/juniper.webp",
    "photos/cliffs.webp",
    "photos/glacier.webp",
    "photos/tulips.webp",
];

fn page_file(page: &str) -> Option<&'static str> {
    Some(match page {
        "ui" => "chrome.html",
        "popup" => "popup.html",
        "newtab" => "newtab.html",
        "settings" => "settings.html",
        "history" => "history.html",
        "bookmarks" => "bookmarks.html",
        "downloads" => "downloads.html",
        "extensions" => "extensions.html",
        _ => return None,
    })
}

fn mime(name: &str) -> &'static str {
    match name.rsplit('.').next() {
        Some("html") => "text/html; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("webp") => "image/webp",
        _ => "application/octet-stream",
    }
}

const NOT_FOUND: &str = "<!doctype html><meta charset=utf-8><title>Not found</title>\
<body style=\"font:15px system-ui;background:#1a1a1a;color:#e8e8e8;display:grid;place-items:center;height:100vh;margin:0\">\
<div><h2 style=\"margin:0 0 8px\">This Chai page doesn't exist</h2><p style=\"color:#a2a2a2;margin:0\">Check the address, or press Ctrl+T for a new tab.</p></div>";

pub fn handle(req: &Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
    let uri = req.uri();
    let host = uri.host().unwrap_or_default();
    let page = host.strip_prefix(concat!("chai-app", ".")).unwrap_or(host);
    let path = uri.path().trim_start_matches('/');
    if let Some(id) = path.strip_prefix("exticon/") {
        let bytes = (id.len() == 32 && id.bytes().all(|b| (b'a'..=b'p').contains(&b)))
            .then(|| std::fs::read(crate::extensions::extensions_dir().join("icons").join(format!("{id}.png"))).ok())
            .flatten();
        let res = match bytes {
            Some(b) => Response::builder().status(200).header(header::CONTENT_TYPE, "image/png").body(Cow::Owned(b)),
            None => Response::builder().status(404).body(Cow::Borrowed(&b""[..])),
        };
        return res.unwrap_or_else(|_| Response::new(Cow::Borrowed(&b""[..])));
    }
    let file = if path.is_empty() { page_file(page) } else { Some(path) };
    let found = file.and_then(|f| ASSETS.iter().find(|(n, _)| *n == f));
    let builder =
        Response::builder().header(header::CACHE_CONTROL, "no-cache").header("X-Content-Type-Options", "nosniff");
    let res = match found {
        Some((name, body)) => builder.status(200).header(header::CONTENT_TYPE, mime(name)).body(Cow::Borrowed(*body)),
        None => builder
            .status(404)
            .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
            .body(Cow::Borrowed(NOT_FOUND.as_bytes())),
    };
    res.unwrap_or_else(|_| Response::new(Cow::Borrowed(&b""[..])))
}
