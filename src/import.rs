use crate::history::Entry;
use rusqlite::{Connection, OpenFlags};
use serde::Serialize;
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Chromium,
    Firefox,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    pub id: String,
    pub browser: String,
    pub short: String,
    pub profile: String,
    pub kind: Kind,
    #[serde(skip)]
    pub path: PathBuf,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Options {
    pub bookmarks: bool,
    pub history: bool,
    pub home: bool,
    pub search: bool,
    pub passwords: bool,
    pub cookies: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ImportedCookie {
    pub name: String,
    pub value: String,
    pub domain: String,
    pub path: String,
    pub secure: bool,
    pub http_only: bool,
    pub same_site: u8,
    pub expires: i64,
}

#[derive(Debug, Default)]
pub struct Imported {
    pub source: String,
    pub bookmarks: Vec<(String, String, String)>,
    pub history: Vec<Entry>,
    pub homepage: Option<String>,
    pub startup: Option<String>,
    pub search: Option<(String, String)>,
    pub passwords: Vec<(String, String, String)>,
    pub cookies: Vec<ImportedCookie>,
    pub notes: Vec<String>,
}

const HISTORY_LIMIT: usize = 20_000;

fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from)
}

fn chromium_roots() -> Vec<(&'static str, &'static str, &'static str, PathBuf)> {
    let mut out = Vec::new();
    if cfg!(windows) {
        if let Some(local) = env_path("LOCALAPPDATA") {
            out.push(("chrome", "Google Chrome", "Chrome", local.join("Google/Chrome/User Data")));
            out.push(("edge", "Microsoft Edge", "Edge", local.join("Microsoft/Edge/User Data")));
            out.push(("brave", "Brave", "Brave", local.join("BraveSoftware/Brave-Browser/User Data")));
            out.push(("vivaldi", "Vivaldi", "Vivaldi", local.join("Vivaldi/User Data")));
        }
    } else if let Some(home) = env_path("HOME") {
        let c = home.join(".config");
        out.push(("chrome", "Google Chrome", "Chrome", c.join("google-chrome")));
        out.push(("edge", "Microsoft Edge", "Edge", c.join("microsoft-edge")));
        out.push(("brave", "Brave", "Brave", c.join("BraveSoftware/Brave-Browser")));
        out.push(("vivaldi", "Vivaldi", "Vivaldi", c.join("vivaldi")));
    }
    out
}

fn firefox_root() -> Option<PathBuf> {
    if cfg!(windows) {
        env_path("APPDATA").map(|a| a.join("Mozilla/Firefox"))
    } else {
        env_path("HOME").map(|h| h.join(".mozilla/firefox"))
    }
}

pub fn detect() -> Vec<Source> {
    let mut out = Vec::new();
    for (id, browser, short, root) in chromium_roots() {
        if !root.is_dir() {
            continue;
        }
        let state: Value = fs::read(root.join("Local State"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or(Value::Null);
        let mut dirs: Vec<(String, String)> = state["profile"]["info_cache"]
            .as_object()
            .map(|m| {
                m.iter().map(|(dir, info)| (dir.clone(), info["name"].as_str().unwrap_or(dir).to_string())).collect()
            })
            .unwrap_or_default();
        if dirs.is_empty() {
            dirs.push(("Default".into(), "Default".into()));
        }
        dirs.sort_by_key(|(d, _)| (d != "Default", d.clone()));
        for (dir, name) in dirs {
            let path = root.join(&dir);
            if path.join("Bookmarks").exists() || path.join("History").exists() {
                out.push(Source {
                    id: format!("{id}|{dir}"),
                    browser: browser.into(),
                    short: short.into(),
                    profile: name,
                    kind: Kind::Chromium,
                    path,
                });
            }
        }
    }
    if let Some(root) = firefox_root()
        && let Ok(ini) = fs::read_to_string(root.join("profiles.ini"))
    {
        let mut name = String::new();
        let mut rel = true;
        let mut path = String::new();
        let flush = |name: &mut String, rel: &mut bool, path: &mut String, out: &mut Vec<Source>| {
            if !path.is_empty() {
                let p = if *rel {
                    root.join(path.replace('/', std::path::MAIN_SEPARATOR_STR))
                } else {
                    PathBuf::from(&*path)
                };
                if p.join("places.sqlite").exists() {
                    out.push(Source {
                        id: format!("firefox|{path}"),
                        browser: "Mozilla Firefox".into(),
                        short: "Firefox".into(),
                        profile: if name.is_empty() { path.clone() } else { name.clone() },
                        kind: Kind::Firefox,
                        path: p,
                    });
                }
            }
            name.clear();
            path.clear();
            *rel = true;
        };
        for line in ini.lines().map(str::trim) {
            if line.starts_with('[') {
                flush(&mut name, &mut rel, &mut path, &mut out);
            } else if let Some(v) = line.strip_prefix("Name=") {
                name = v.to_string();
            } else if let Some(v) = line.strip_prefix("Path=") {
                path = v.to_string();
            } else if let Some(v) = line.strip_prefix("IsRelative=") {
                rel = v != "0";
            }
        }
        flush(&mut name, &mut rel, &mut path, &mut out);
    }
    out
}

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> std::io::Result<Self> {
        let dir = std::env::temp_dir().join(format!("chai-import-{}-{}", std::process::id(), crate::storage::now_ms()));
        fs::create_dir_all(&dir)?;
        Ok(Self(dir))
    }

    fn open_db(&self, src: &Path, browser: &str) -> Result<Connection, String> {
        let name = src.file_name().ok_or("bad path")?;
        let dest = self.0.join(name);
        fs::copy(src, &dest)
            .map_err(|e| format!("Couldn't read {browser}'s data ({e}). Close {browser} completely and try again."))?;
        for suffix in ["-wal", "-shm"] {
            let mut side = src.as_os_str().to_owned();
            side.push(suffix);
            let side = PathBuf::from(side);
            if side.exists() {
                let mut d = dest.as_os_str().to_owned();
                d.push(suffix);
                let _ = fs::copy(&side, PathBuf::from(d));
            }
        }
        Connection::open_with_flags(&dest, OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX)
            .map_err(|e| format!("Couldn't open {browser}'s data: {e}"))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn usable_url(url: &str) -> bool {
    let l = url.to_ascii_lowercase();
    l.starts_with("http://") || l.starts_with("https://") || l.starts_with("file:") || l.starts_with("ftp://")
}

fn folder_name(short: &str, path: &[String]) -> String {
    match path.last() {
        Some(f) if !f.is_empty() => format!("{short} / {f}"),
        _ => format!("Imported from {short}"),
    }
}

fn map_search(template: &str) -> Option<(String, String)> {
    let host = crate::urls::host(template).to_ascii_lowercase();
    let known = [
        ("google.", "google"),
        ("bing.com", "bing"),
        ("duckduckgo.com", "duckduckgo"),
        ("search.brave.com", "brave"),
        ("startpage.com", "startpage"),
        ("ecosia.org", "ecosia"),
    ];
    for (needle, id) in known {
        if host.contains(needle) {
            return Some((id.into(), String::new()));
        }
    }
    (template.contains("{searchTerms}") && template.starts_with("http"))
        .then(|| ("custom".into(), template.replace("{searchTerms}", "%s")))
}

fn chromium(src: &Source, opts: Options) -> Result<Imported, String> {
    let mut out = Imported { source: format!("{} ({})", src.browser, src.profile), ..Default::default() };
    if opts.bookmarks {
        match fs::read(src.path.join("Bookmarks")).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()) {
            Some(json) => {
                fn walk(node: &Value, path: &mut Vec<String>, short: &str, out: &mut Vec<(String, String, String)>) {
                    match node["type"].as_str() {
                        Some("url") => {
                            let url = node["url"].as_str().unwrap_or("");
                            if usable_url(url) {
                                let title = node["name"].as_str().unwrap_or(url).to_string();
                                out.push((title, url.to_string(), folder_name(short, path)));
                            }
                        }
                        _ => {
                            let name = node["name"].as_str().unwrap_or("").to_string();
                            let pushed = !path.is_empty() || node.get("type").is_some();
                            if pushed {
                                path.push(name);
                            }
                            for child in node["children"].as_array().into_iter().flatten() {
                                walk(child, path, short, out);
                            }
                            if pushed {
                                path.pop();
                            }
                        }
                    }
                }
                for root in ["bookmark_bar", "other", "synced"] {
                    let node = &json["roots"][root];
                    let mut path = Vec::new();
                    for child in node["children"].as_array().into_iter().flatten() {
                        walk(child, &mut path, &src.short, &mut out.bookmarks);
                    }
                }
            }
            None => out.notes.push(format!("{} has no bookmarks to import.", src.short)),
        }
    }
    if opts.history && src.path.join("History").exists() {
        let scratch = Scratch::new().map_err(|e| e.to_string())?;
        let db = scratch.open_db(&src.path.join("History"), &src.browser)?;
        let mut stmt = db
            .prepare(
                "SELECT url, title, visit_count, last_visit_time FROM urls \
                 WHERE hidden = 0 ORDER BY last_visit_time DESC LIMIT ?1",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([HISTORY_LIMIT as i64], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?, r.get::<_, i64>(2)?, r.get::<_, i64>(3)?))
            })
            .map_err(|e| e.to_string())?;
        for (url, title, visits, t) in rows.flatten() {
            let ms = (t / 1000) - 11_644_473_600_000;
            if usable_url(&url) && ms > 0 {
                out.history.push(Entry {
                    url,
                    title: title.unwrap_or_default(),
                    last_visit: ms as u64,
                    visits: visits.clamp(1, u32::MAX as i64) as u32,
                });
            }
        }
    }
    if opts.cookies
        && let Err(e) = chromium_cookies(src, &mut out)
    {
        out.notes.push(format!("Sign-ins: {e}"));
    }
    if opts.passwords
        && let Err(e) = chromium_passwords(src, &mut out)
    {
        out.notes.push(format!("Passwords: {e}"));
    }
    if opts.home || opts.search {
        let prefs: Value = fs::read(src.path.join("Preferences"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or(Value::Null);
        if opts.home {
            let home = prefs["homepage"].as_str().filter(|h| usable_url(h));
            let ntp = prefs["homepage_is_newtabpage"].as_bool().unwrap_or(true);
            if let (Some(h), false) = (home, ntp) {
                out.homepage = Some(h.to_string());
            }
            out.startup = match prefs["session"]["restore_on_startup"].as_i64() {
                Some(1) => Some("restore".into()),
                Some(5) => Some("newtab".into()),
                Some(4) => {
                    let first = prefs["session"]["startup_urls"][0].as_str().filter(|u| usable_url(u));
                    if let Some(u) = first {
                        out.homepage = Some(u.to_string());
                        Some("homepage".into())
                    } else {
                        None
                    }
                }
                _ => None,
            };
        }
        if opts.search {
            let t = prefs["default_search_provider_data"]["template_url_data"]["url"].as_str();
            match t.and_then(map_search) {
                Some(s) => out.search = Some(s),
                None => out.notes.push(format!(
                    "{} is using its built-in default search engine, so it was left unchanged.",
                    src.short
                )),
            }
        }
    }
    Ok(out)
}

fn chromium_passwords(src: &Source, out: &mut Imported) -> Result<(), String> {
    if !cfg!(windows) {
        out.notes.push("Password import from Chromium browsers works on Windows only.".into());
        return Ok(());
    }
    let login_data = src.path.join("Login Data");
    if !login_data.exists() {
        return Ok(());
    }
    let key = chromium_key(src)?;
    let scratch = Scratch::new().map_err(|e| e.to_string())?;
    let db = scratch.open_db(&login_data, &src.browser)?;
    let mut stmt = db
        .prepare("SELECT origin_url, username_value, password_value FROM logins WHERE blacklisted_by_user = 0")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, Vec<u8>>(2)?)))
        .map_err(|e| e.to_string())?;
    let mut locked = 0;
    for (url, user, blob) in rows.flatten() {
        if !url.starts_with("http") || blob.is_empty() {
            continue;
        }
        match decrypt_chromium(&key, &blob) {
            Some(p) if !p.is_empty() => out.passwords.push((url, user, p)),
            Some(_) => {}
            None => locked += 1,
        }
    }
    if locked > 0 {
        out.notes.push(format!(
            "{locked} password(s) are locked by {}'s app-bound encryption and can't be read by other apps. \
             Export them from {}'s password manager as a CSV file, then use “Import passwords from a file” below.",
            src.short, src.short
        ));
    }
    Ok(())
}

fn chromium_key(src: &Source) -> Result<Vec<u8>, String> {
    let state: Value = src
        .path
        .parent()
        .and_then(|root| fs::read(root.join("Local State")).ok())
        .and_then(|b| serde_json::from_slice(&b).ok())
        .ok_or("Couldn't read the browser's settings to unlock its data.")?;
    state["os_crypt"]["encrypted_key"]
        .as_str()
        .ok_or("This browser's encryption key is missing.")
        .map_err(str::to_string)
        .and_then(crate::secure::b64_decode)
        .and_then(|k| {
            k.strip_prefix(b"DPAPI").map(crate::secure::unprotect).unwrap_or_else(|| Err("Unknown key format.".into()))
        })
}

fn decrypt_chromium_bytes(key: &[u8], blob: &[u8]) -> Option<Vec<u8>> {
    use aes_gcm::{Aes256Gcm, KeyInit, aead::Aead};
    if blob.starts_with(b"v10") || blob.starts_with(b"v11") {
        if blob.len() < 15 + 16 || key.len() != 32 {
            return None;
        }
        let cipher = Aes256Gcm::new_from_slice(key).ok()?;
        let nonce = aes_gcm::Nonce::try_from(&blob[3..15]).ok()?;
        cipher.decrypt(&nonce, &blob[15..]).ok()
    } else if blob.starts_with(b"v20") {
        None
    } else {
        crate::secure::unprotect(blob).ok()
    }
}

fn decrypt_chromium(key: &[u8], blob: &[u8]) -> Option<String> {
    decrypt_chromium_bytes(key, blob).and_then(|p| String::from_utf8(p).ok())
}

const CHROMIUM_EPOCH_OFFSET: i64 = 11_644_473_600;

fn chromium_cookies(src: &Source, out: &mut Imported) -> Result<(), String> {
    let path = [src.path.join("Network").join("Cookies"), src.path.join("Cookies")]
        .into_iter()
        .find(|p| p.exists())
        .ok_or("No sign-in data found in this profile.")?;
    let key = chromium_key(src).unwrap_or_default();
    let scratch = Scratch::new().map_err(|e| e.to_string())?;
    let db = scratch.open_db(&path, &src.browser)?;
    let version: i64 = db
        .query_row("SELECT value FROM meta WHERE key = 'version'", [], |r| r.get::<_, String>(0))
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let mut stmt = db
        .prepare(
            "SELECT host_key, name, value, encrypted_value, path, expires_utc, is_secure, is_httponly, \
             samesite, has_expires FROM cookies",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, Vec<u8>>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, i64>(5)?,
                r.get::<_, i64>(6)?,
                r.get::<_, i64>(7)?,
                r.get::<_, i64>(8)?,
                r.get::<_, i64>(9)?,
            ))
        })
        .map_err(|e| e.to_string())?;
    let now = (crate::storage::now_ms() / 1000) as i64;
    let mut locked = 0;
    for (host, name, plain, enc, path, expires_utc, secure, http_only, same_site, has_expires) in rows.flatten() {
        let expires =
            if has_expires == 0 || expires_utc == 0 { 0 } else { expires_utc / 1_000_000 - CHROMIUM_EPOCH_OFFSET };
        if expires != 0 && expires <= now {
            continue;
        }
        let value = if !plain.is_empty() || enc.is_empty() {
            plain
        } else {
            match decrypt_chromium_bytes(&key, &enc) {
                Some(mut bytes) => {
                    if version >= 24 && bytes.len() >= 32 {
                        bytes.drain(..32);
                    }
                    match String::from_utf8(bytes) {
                        Ok(v) => v,
                        Err(_) => continue,
                    }
                }
                None => {
                    locked += 1;
                    continue;
                }
            }
        };
        out.cookies.push(ImportedCookie {
            name,
            value,
            domain: host,
            path: if path.is_empty() { "/".into() } else { path },
            secure: secure != 0,
            http_only: http_only != 0,
            same_site: match same_site {
                0 => 0,
                2 => 2,
                _ => 1,
            },
            expires,
        });
    }
    if locked > 0 {
        out.notes.push(format!(
            "{locked} sign-in cookie(s) are locked by {}'s app-bound encryption, which other apps can't read. \
             You'll need to sign in to those sites again in Chai.",
            src.short
        ));
    }
    Ok(())
}

fn firefox_cookies(src: &Source, out: &mut Imported) -> Result<(), String> {
    let path = src.path.join("cookies.sqlite");
    if !path.exists() {
        return Ok(());
    }
    let scratch = Scratch::new().map_err(|e| e.to_string())?;
    let db = scratch.open_db(&path, &src.browser)?;
    let mut stmt = db
        .prepare("SELECT host, name, value, path, expiry, isSecure, isHttpOnly, sameSite FROM moz_cookies")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, i64>(4)?,
                r.get::<_, i64>(5)?,
                r.get::<_, i64>(6)?,
                r.get::<_, i64>(7)?,
            ))
        })
        .map_err(|e| e.to_string())?;
    let now = (crate::storage::now_ms() / 1000) as i64;
    for (host, name, value, path, expiry, secure, http_only, same_site) in rows.flatten() {
        let expires = if expiry > 100_000_000_000 { expiry / 1000 } else { expiry };
        if expires != 0 && expires <= now {
            continue;
        }
        out.cookies.push(ImportedCookie {
            name,
            value,
            domain: host,
            path: if path.is_empty() { "/".into() } else { path },
            secure: secure != 0,
            http_only: http_only != 0,
            same_site: match same_site {
                0 => 0,
                2 => 2,
                _ => 1,
            },
            expires,
        });
    }
    Ok(())
}

fn firefox_pref<'a>(prefs: &'a str, key: &str) -> Option<&'a str> {
    let needle = format!("user_pref(\"{key}\",");
    let line = prefs.lines().find(|l| l.trim_start().starts_with(&needle))?;
    let v = line.trim_start()[needle.len()..].trim().trim_end_matches(';').trim_end_matches(')').trim();
    Some(v.trim_matches('"'))
}

fn firefox(src: &Source, opts: Options) -> Result<Imported, String> {
    let mut out = Imported { source: format!("{} ({})", src.browser, src.profile), ..Default::default() };
    if opts.bookmarks || opts.history {
        let scratch = Scratch::new().map_err(|e| e.to_string())?;
        let db = scratch.open_db(&src.path.join("places.sqlite"), &src.browser)?;
        if opts.bookmarks {
            let mut stmt = db
                .prepare(
                    "SELECT b.title, p.url, parent.title, parent.guid FROM moz_bookmarks b \
                     JOIN moz_places p ON p.id = b.fk \
                     LEFT JOIN moz_bookmarks parent ON parent.id = b.parent \
                     WHERE b.type = 1 ORDER BY b.dateAdded",
                )
                .map_err(|e| e.to_string())?;
            let roots = ["menu________", "toolbar_____", "unfiled_____", "mobile______", "root________"];
            let rows = stmt
                .query_map([], |r| {
                    Ok((
                        r.get::<_, Option<String>>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, Option<String>>(2)?,
                        r.get::<_, Option<String>>(3)?,
                    ))
                })
                .map_err(|e| e.to_string())?;
            for (title, url, parent, guid) in rows.flatten() {
                if !usable_url(&url) {
                    continue;
                }
                let is_root = guid.as_deref().is_some_and(|g| roots.contains(&g));
                let path: Vec<String> = if is_root { vec![] } else { parent.into_iter().collect() };
                let title = title.filter(|t| !t.is_empty()).unwrap_or_else(|| url.clone());
                out.bookmarks.push((title, url, folder_name(&src.short, &path)));
            }
        }
        if opts.history {
            let mut stmt = db
                .prepare(
                    "SELECT url, title, visit_count, last_visit_date FROM moz_places \
                     WHERE last_visit_date IS NOT NULL AND hidden = 0 ORDER BY last_visit_date DESC LIMIT ?1",
                )
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map([HISTORY_LIMIT as i64], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, Option<String>>(1)?,
                        r.get::<_, i64>(2)?,
                        r.get::<_, i64>(3)?,
                    ))
                })
                .map_err(|e| e.to_string())?;
            for (url, title, visits, t) in rows.flatten() {
                if usable_url(&url) && t > 0 {
                    out.history.push(Entry {
                        url,
                        title: title.unwrap_or_default(),
                        last_visit: (t / 1000) as u64,
                        visits: visits.clamp(1, u32::MAX as i64) as u32,
                    });
                }
            }
        }
    }
    if opts.home {
        let prefs = fs::read_to_string(src.path.join("prefs.js")).unwrap_or_default();
        if let Some(h) = firefox_pref(&prefs, "browser.startup.homepage") {
            let first = h.split('|').next().unwrap_or("");
            if usable_url(first) {
                out.homepage = Some(first.to_string());
            }
        }
        out.startup = match firefox_pref(&prefs, "browser.startup.page") {
            Some("3") => Some("restore".into()),
            Some("1") if out.homepage.is_some() => Some("homepage".into()),
            Some("0") => Some("newtab".into()),
            _ => None,
        };
    }
    if opts.cookies
        && let Err(e) = firefox_cookies(src, &mut out)
    {
        out.notes.push(format!("Sign-ins: {e}"));
    }
    if opts.passwords {
        out.notes.push(
            "Firefox locks its passwords with its own encryption. In Firefox, open about:logins, choose \
             ⋯ › Export Logins, then use “Import passwords from a file” below."
                .into(),
        );
    }
    if opts.search {
        out.notes.push(
            "Firefox stores its search engine in a format Chai can't read yet, so search was left unchanged.".into(),
        );
    }
    Ok(out)
}

pub fn run(source_id: &str, opts: Options) -> Result<Imported, String> {
    let src = detect().into_iter().find(|s| s.id == source_id).ok_or("That browser profile can no longer be found.")?;
    match src.kind {
        Kind::Chromium => chromium(&src, opts),
        Kind::Firefox => firefox(&src, opts),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn decrypts_chromium_v10() {
        use aes_gcm::{Aes256Gcm, KeyInit, aead::Aead};
        let key = [7u8; 32];
        let nonce = [9u8; 12];
        let cipher = Aes256Gcm::new_from_slice(&key).unwrap();
        let ct = cipher.encrypt(&aes_gcm::Nonce::try_from(&nonce[..]).unwrap(), &b"hunter2"[..]).unwrap();
        let blob = [b"v10".as_slice(), &nonce, &ct].concat();
        assert_eq!(decrypt_chromium(&key, &blob).as_deref(), Some("hunter2"));
        assert_eq!(decrypt_chromium(&key, b"v20xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx"), None);
    }

    #[test]
    fn maps_search_engines() {
        assert_eq!(map_search("https://www.google.com/search?q={searchTerms}").unwrap().0, "google");
        assert_eq!(
            map_search("https://kagi.com/search?q={searchTerms}").unwrap(),
            ("custom".to_string(), "https://kagi.com/search?q=%s".to_string())
        );
    }
    #[test]
    fn reads_firefox_prefs() {
        let p = "user_pref(\"browser.startup.page\", 3);\nuser_pref(\"browser.startup.homepage\", \"https://a.com|https://b.com\");";
        assert_eq!(firefox_pref(p, "browser.startup.page"), Some("3"));
        assert_eq!(firefox_pref(p, "browser.startup.homepage"), Some("https://a.com|https://b.com"));
    }

    #[cfg(not(windows))]
    #[test]
    fn imports_real_profile_files() {
        let home = std::env::temp_dir().join(format!("chai-import-test-{}", std::process::id()));
        let chrome = home.join(".config/google-chrome/Default");
        let ff_root = home.join(".mozilla/firefox");
        let ff = ff_root.join("abc.default-release");
        fs::create_dir_all(&chrome).unwrap();
        fs::create_dir_all(&ff).unwrap();
        unsafe { std::env::set_var("HOME", &home) };

        fs::write(
            home.join(".config/google-chrome/Local State"),
            r#"{"profile":{"info_cache":{"Default":{"name":"Person 1"}}}}"#,
        )
        .unwrap();
        fs::write(
            chrome.join("Bookmarks"),
            r#"{"roots":{"bookmark_bar":{"children":[
                {"type":"url","name":"Rust","url":"https://www.rust-lang.org/"},
                {"type":"folder","name":"Dev","children":[{"type":"url","name":"Docs","url":"https://docs.rs/"}]},
                {"type":"url","name":"Bad","url":"javascript:alert(1)"}],"type":"folder"},
              "other":{"children":[],"type":"folder"}}}"#,
        )
        .unwrap();
        fs::write(
            chrome.join("Preferences"),
            r#"{"homepage":"https://example.com/","homepage_is_newtabpage":false,
               "session":{"restore_on_startup":1},
               "default_search_provider_data":{"template_url_data":{"url":"https://duckduckgo.com/?q={searchTerms}"}}}"#,
        )
        .unwrap();
        let db = Connection::open(chrome.join("History")).unwrap();
        db.execute_batch(
            "CREATE TABLE urls(id INTEGER PRIMARY KEY, url TEXT, title TEXT, visit_count INTEGER, last_visit_time INTEGER, hidden INTEGER);
             INSERT INTO urls(url,title,visit_count,last_visit_time,hidden) VALUES
               ('https://news.ycombinator.com/','HN',12,13350000000000000,0),
               ('https://hidden.example/','x',1,13350000000000000,1);",
        )
        .unwrap();
        drop(db);

        fs::write(
            ff_root.join("profiles.ini"),
            "[Profile0]\nName=default-release\nIsRelative=1\nPath=abc.default-release\n",
        )
        .unwrap();
        fs::write(ff.join("prefs.js"), "user_pref(\"browser.startup.homepage\", \"https://mozilla.org/|https://b.com\");\nuser_pref(\"browser.startup.page\", 1);\n").unwrap();
        let db = Connection::open(ff.join("places.sqlite")).unwrap();
        db.execute_batch(
            "CREATE TABLE moz_places(id INTEGER PRIMARY KEY, url TEXT, title TEXT, visit_count INTEGER, last_visit_date INTEGER, hidden INTEGER);
             CREATE TABLE moz_bookmarks(id INTEGER PRIMARY KEY, type INTEGER, fk INTEGER, parent INTEGER, title TEXT, guid TEXT, dateAdded INTEGER);
             INSERT INTO moz_places VALUES (1,'https://developer.mozilla.org/','MDN',5,1700000000000000,0);
             INSERT INTO moz_bookmarks VALUES (1,2,NULL,0,'','root________',0),(2,2,NULL,1,'toolbar','toolbar_____',0),
               (3,2,NULL,2,'Reading','folderguid01',0),(4,1,1,3,'MDN Docs','bm1',1);",
        )
        .unwrap();
        drop(db);

        std::fs::create_dir_all(chrome.join("Network")).unwrap();
        let db = Connection::open(chrome.join("Network/Cookies")).unwrap();
        db.execute_batch(
            "CREATE TABLE meta(key TEXT, value TEXT); INSERT INTO meta VALUES ('version','24');
             CREATE TABLE cookies(host_key TEXT, name TEXT, value TEXT, encrypted_value BLOB, path TEXT, expires_utc INTEGER,
               is_secure INTEGER, is_httponly INTEGER, samesite INTEGER, has_expires INTEGER);
             INSERT INTO cookies VALUES ('.youtube.com','SID','abc',x'',  '/', 99999999999000000, 1, 1, 0, 1);
             INSERT INTO cookies VALUES ('.old.com','X','gone',x'',  '/', 13000000000000000, 0, 0, 1, 1);
             INSERT INTO cookies VALUES ('accounts.google.com','S','v',x'',  '', 0, 1, 1, 2, 0);
             INSERT INTO cookies VALUES ('.locked.com','L','',x'763230aabbcc',  '/', 0, 1, 1, 1, 0);",
        )
        .unwrap();
        drop(db);
        let db = Connection::open(ff.join("cookies.sqlite")).unwrap();
        db.execute_batch(
            "CREATE TABLE moz_cookies(host TEXT, name TEXT, value TEXT, path TEXT, expiry INTEGER, isSecure INTEGER,
               isHttpOnly INTEGER, sameSite INTEGER);
             INSERT INTO moz_cookies VALUES ('.github.com','user_session','zzz','/', 4102444800000, 1, 1, 1);",
        )
        .unwrap();
        drop(db);

        let found = detect();
        let ids: Vec<&str> = found.iter().map(|s| s.id.as_str()).collect();
        assert!(ids.contains(&"chrome|Default"), "{ids:?}");
        assert!(ids.contains(&"firefox|abc.default-release"), "{ids:?}");
        assert_eq!(found.iter().find(|s| s.id == "chrome|Default").unwrap().profile, "Person 1");

        let all = Options { bookmarks: true, history: true, home: true, search: true, passwords: false, cookies: true };
        let c = run("chrome|Default", all).unwrap();
        assert_eq!(c.bookmarks.len(), 2, "javascript: links are skipped");
        assert_eq!(c.bookmarks[0].2, "Imported from Chrome");
        assert_eq!(c.bookmarks[1].2, "Chrome / Dev");
        assert_eq!(c.history.len(), 1, "hidden entries are skipped");
        assert_eq!(c.history[0].visits, 12);
        assert!(c.history[0].last_visit > 1_600_000_000_000, "Chromium time converted to Unix ms");
        assert_eq!(c.homepage.as_deref(), Some("https://example.com/"));
        assert_eq!(c.startup.as_deref(), Some("restore"));
        assert_eq!(c.search.as_ref().unwrap().0, "duckduckgo");
        let names: Vec<&str> = c.cookies.iter().map(|k| k.name.as_str()).collect();
        assert_eq!(names, vec!["SID", "S"], "expired and locked cookies are skipped");
        let sid = &c.cookies[0];
        assert_eq!((sid.domain.as_str(), sid.secure, sid.http_only, sid.same_site), (".youtube.com", true, true, 0));
        assert_eq!(sid.expires, 99999999999 - CHROMIUM_EPOCH_OFFSET);
        assert_eq!((c.cookies[1].expires, c.cookies[1].path.as_str(), c.cookies[1].same_site), (0, "/", 2));
        assert!(c.notes.iter().any(|n| n.contains("1 sign-in cookie")), "{:?}", c.notes);

        let f = run("firefox|abc.default-release", all).unwrap();
        assert_eq!(
            f.bookmarks,
            vec![(
                "MDN Docs".to_string(),
                "https://developer.mozilla.org/".to_string(),
                "Firefox / Reading".to_string()
            )]
        );
        assert_eq!(f.history.len(), 1);
        assert_eq!(f.history[0].last_visit, 1_700_000_000_000);
        assert_eq!(f.homepage.as_deref(), Some("https://mozilla.org/"));
        assert_eq!(f.startup.as_deref(), Some("homepage"));
        assert!(f.search.is_none());
        assert_eq!(f.cookies.len(), 1);
        assert_eq!(f.cookies[0].expires, 4102444800, "milliseconds converted to seconds");

        let _ = fs::remove_dir_all(&home);
    }
}
