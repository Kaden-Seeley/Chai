use crate::{secure, storage};
use serde::{Deserialize, Serialize};
use std::fs;
use wry::{
    WebView,
    cookie::{Cookie, Expiration, SameSite},
};

const FILE: &str = "signin.dat";
const MAX_COOKIES: usize = 5000;

#[derive(Serialize, Deserialize)]
struct Saved {
    name: String,
    value: String,
    domain: String,
    path: String,
    secure: bool,
    http_only: bool,
    same_site: u8,
}

pub fn save(webview: &WebView) {
    let Ok(all) = webview.cookies() else { return };
    let saved: Vec<Saved> = all
        .iter()
        .filter(|c| matches!(c.expires(), None | Some(Expiration::Session)))
        .filter_map(|c| {
            Some(Saved {
                name: c.name().to_string(),
                value: c.value().to_string(),
                domain: c.domain()?.to_string(),
                path: c.path().unwrap_or("/").to_string(),
                secure: c.secure().unwrap_or(false),
                http_only: c.http_only().unwrap_or(false),
                same_site: match c.same_site() {
                    Some(SameSite::Strict) => 2,
                    Some(SameSite::None) => 0,
                    _ => 1,
                },
            })
        })
        .take(MAX_COOKIES)
        .collect();
    let path = storage::data_dir().join(FILE);
    if saved.is_empty() {
        let _ = fs::remove_file(path);
        return;
    }
    let Ok(json) = serde_json::to_vec(&saved) else { return };
    match secure::protect(&json) {
        Ok(enc) => {
            let tmp = path.with_extension("tmp");
            if fs::write(&tmp, enc).is_ok() {
                let _ = fs::rename(tmp, path);
            }
        }
        Err(e) => eprintln!("chai: couldn't save sign-ins: {e}"),
    }
}

pub fn restore(webview: &WebView) {
    let Ok(enc) = fs::read(storage::data_dir().join(FILE)) else { return };
    let Ok(json) = secure::unprotect(&enc) else { return };
    let Ok(saved) = serde_json::from_slice::<Vec<Saved>>(&json) else { return };
    for s in saved {
        let same_site = match s.same_site {
            2 => SameSite::Strict,
            0 => SameSite::None,
            _ => SameSite::Lax,
        };
        let cookie = Cookie::build((s.name, s.value))
            .domain(s.domain)
            .path(s.path)
            .secure(s.secure)
            .http_only(s.http_only)
            .same_site(same_site)
            .build();
        let _ = webview.set_cookie(&cookie);
    }
}

pub fn import(webview: &WebView, cookies: &[crate::import::ImportedCookie]) -> usize {
    use wry::cookie::time::OffsetDateTime;
    let mut sites = std::collections::HashSet::new();
    for c in cookies {
        let same_site = match c.same_site {
            2 => SameSite::Strict,
            0 => SameSite::None,
            _ => SameSite::Lax,
        };
        let mut b = Cookie::build((c.name.clone(), c.value.clone()))
            .path(c.path.clone())
            .secure(c.secure || same_site == SameSite::None)
            .http_only(c.http_only)
            .same_site(same_site);
        if !c.name.starts_with("__Host-") {
            b = b.domain(c.domain.clone());
        }
        if c.expires > 0
            && let Ok(t) = OffsetDateTime::from_unix_timestamp(c.expires)
        {
            b = b.expires(t);
        }
        if webview.set_cookie(&b.build()).is_ok() {
            sites.insert(c.domain.trim_start_matches('.').trim_start_matches("www.").to_string());
        }
    }
    sites.len()
}

pub fn forget() {
    let _ = fs::remove_file(storage::data_dir().join(FILE));
}
