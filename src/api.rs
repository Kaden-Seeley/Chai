use crate::{app::App, events::UserEvent, import, omnibox, platform, search, settings::Settings, storage, urls};
use serde_json::{Value, json};
use std::path::Path;
use tao::event_loop::EventLoopWindowTarget;

pub fn handle(app: &mut App, target: &EventLoopWindowTarget<UserEvent>, wi: usize, ti: usize, msg: &Value) {
    let call_id = msg["id"].as_u64().unwrap_or(0);
    let tab_id = app.windows[wi].tabs[ti].id;
    let method = msg["method"].as_str().unwrap_or("");
    if method == "import.run" {
        let p = &msg["params"];
        let source = p["source"].as_str().unwrap_or("").to_string();
        let flag = |k: &str| p[k].as_bool().unwrap_or(false);
        let opts = import::Options {
            bookmarks: flag("bookmarks"),
            history: flag("history"),
            home: flag("home"),
            search: flag("search"),
            passwords: flag("passwords"),
            cookies: flag("cookies"),
        };
        let proxy = app.proxy.clone();
        std::thread::spawn(move || {
            let result = import::run(&source, opts);
            let _ = proxy.send_event(UserEvent::ImportDone { tab: tab_id, call: call_id, result });
        });
        return;
    }
    if let Some(result) = extension_request(app, tab_id, call_id, method, &msg["params"]) {
        if let Err(e) = result {
            reply(app, tab_id, call_id, Err(e));
        }
        return;
    }
    let result = call(app, target, wi, ti, method, &msg["params"]);
    reply(app, tab_id, call_id, result);
}

fn extension_request(app: &mut App, tab: u64, call: u64, method: &str, p: &Value) -> Option<Result<(), String>> {
    use crate::{events::ExtOp, extensions};
    let id = p["id"].as_str().unwrap_or("").to_string();
    Some(match method {
        "extensions.install" => (|| {
            let id = extensions::parse_id(&id).ok_or("Paste a Chrome Web Store link or a 32-letter extension ID.")?;
            if app.extensions.get(&id).is_some() {
                return Err("That extension is already added.".into());
            }
            if !cfg!(windows) {
                return Err("Extensions are only supported on Windows.".into());
            }
            let proxy = app.proxy.clone();
            let version = wry::webview_version().unwrap_or_default();
            std::thread::spawn(move || {
                let result = std::panic::catch_unwind(|| extensions::download(&id, &version))
                    .unwrap_or_else(|_| Err("Something went wrong while adding the extension.".into()));
                let _ = proxy.send_event(UserEvent::ExtensionDownloaded { tab, call, result });
            });
            Ok(())
        })(),
        "extensions.remove" | "extensions.enable" => (|| {
            let e = app.extensions.get(&id).ok_or("That extension isn't installed.")?.clone();
            let on = p["enabled"].as_bool().unwrap_or(true);
            let op =
                if method == "extensions.remove" { ExtOp::Remove(id.clone()) } else { ExtOp::Enable(id.clone(), on) };
            let done = app.ext_callback(tab, call, op);
            let Some(wv) = app.profile_view() else { return Err("Open a regular (non-private) window first.".into()) };
            if method == "extensions.remove" {
                platform::remove_extension(wv, e.engine_id, done);
            } else {
                platform::enable_extension(wv, e.engine_id, on, done);
            }
            Ok(())
        })(),
        _ => return None,
    })
}

const LOCAL_ONLY: &[&str] = &["downloadDir"];

pub fn reply(app: &App, tab_id: u64, call_id: u64, result: Result<Value, String>) {
    let Some((wi, ti)) = app.find_tab(tab_id) else { return };
    let (ok, data) = match result {
        Ok(v) => (true, v),
        Err(e) => (false, json!(e)),
    };
    if let Some(wv) = &app.windows[wi].tabs[ti].webview {
        let _ = wv.evaluate_script(&format!("window.__chaiReply && __chaiReply({call_id}, {ok}, {data})"));
    }
}

fn s<'a>(p: &'a Value, k: &str) -> &'a str {
    p[k].as_str().unwrap_or("")
}

fn existing(path: &str) -> Result<&Path, String> {
    let p = Path::new(path);
    if path.is_empty() || !p.exists() { Err("The file has been moved or deleted.".into()) } else { Ok(p) }
}

fn call(
    app: &mut App,
    _target: &EventLoopWindowTarget<UserEvent>,
    wi: usize,
    ti: usize,
    method: &str,
    p: &Value,
) -> Result<Value, String> {
    let private = app.windows[wi].private;
    match method {
        "init" => Ok(json!({
            "settings": app.settings,
            "engines": search::ENGINES,
            "engineName": search::engine_name(&app.settings),
            "private": private,
            "ghost": app.windows[wi].ghost,
            "version": env!("CARGO_PKG_VERSION"),
            "analytics": crate::analytics::available(),
            "engineVersion": wry::webview_version().ok(),
            "dataDir": storage::data_dir(),
            "defaultDownloads": storage::default_downloads_dir(),
        })),
        "settings.set" => {
            app.apply_settings_patch(&p["patch"]);
            Ok(json!(app.settings))
        }
        "settings.reset" => {
            let defaults = serde_json::to_value(Settings::default()).map_err(|e| e.to_string())?;
            app.apply_settings_patch(&defaults);
            Ok(json!(app.settings))
        }
        "newtab.data" => {
            if private {
                return Ok(json!({ "frequent": [], "recent": [] }));
            }
            Ok(json!({
                "frequent": app.history.frequent(8),
                "recent": app.history.recent(8),
                "defaultBrowser": app.default_browser_json(),
                "letter": storage::letter_unread(),
            }))
        }
        "letter.close" => {
            storage::mark_letter_read();
            app.broadcast_pages("letterClosed", &Value::Null);
            Ok(Value::Null)
        }
        "search" => {
            let url = omnibox::resolve(s(p, "text"), &app.settings).ok_or("Type something to search for.")?;
            app.load_url(wi, ti, url);
            Ok(Value::Null)
        }
        "navigate" => {
            let url = urls::to_engine(s(p, "url"));
            if url.is_empty() {
                return Err("No address given.".into());
            }
            if p["newTab"].as_bool().unwrap_or(false) {
                let at = app.windows[wi].active + 1;
                app.new_tab(wi, Some(url), false, Some(at));
            } else {
                app.load_url(wi, ti, url);
            }
            Ok(Value::Null)
        }
        "openPage" => {
            app.open_page(wi, s(p, "page"));
            Ok(Value::Null)
        }
        "history.query" => {
            let limit = p["limit"].as_u64().unwrap_or(100).min(500) as usize;
            Ok(json!(app.history.query(s(p, "text"), p["before"].as_u64(), limit)))
        }
        "history.remove" => {
            for url in p["urls"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                app.history.remove(url);
            }
            app.schedule_flush();
            Ok(Value::Null)
        }
        "history.clear" => {
            let now = storage::now_ms();
            let hour = 3_600_000;
            let since = match s(p, "range") {
                "hour" => now.saturating_sub(hour),
                "day" => now.saturating_sub(24 * hour),
                "week" => now.saturating_sub(7 * 24 * hour),
                "month" => now.saturating_sub(28 * 24 * hour),
                _ => 0,
            };
            app.history.clear_since(since);
            app.schedule_flush();
            app.broadcast_pages("history", &Value::Null);
            Ok(Value::Null)
        }
        "browsing.clearSiteData" => {
            let wv = app
                .windows
                .iter()
                .filter(|w| !w.private)
                .flat_map(|w| w.tabs.iter())
                .find_map(|t| t.webview.as_ref())
                .ok_or("Open a regular window first.")?;
            wv.clear_all_browsing_data().map_err(|e| e.to_string())?;
            crate::signin::forget();
            Ok(Value::Null)
        }
        "voice.status" => Ok(app.voice_status_json()),
        "voice.download" => {
            app.voice_ensure_model();
            Ok(app.voice_status_json())
        }
        "voice.delete" => {
            let model = p["model"].as_str().unwrap_or_default().to_string();
            app.voice_delete_model(&model);
            Ok(app.voice_status_json())
        }
        "browser.defaultStatus" => {
            app.refresh_default_browser();
            Ok(app.default_browser_json())
        }
        "browser.makeDefault" => {
            app.make_default_browser()?;
            Ok(json!(true))
        }
        "updates.status" => Ok(app.update_json()),
        "updates.check" => {
            app.check_for_updates();
            Ok(app.update_json())
        }
        "updates.restart" => {
            if crate::updater::pending().is_none() {
                return Err("There's no downloaded update to install yet.".into());
            }
            app.request_update_restart();
            Ok(json!(true))
        }
        "import.detect" => Ok(json!(import::detect())),
        "extensions.list" => Ok(app.extensions_json()),
        "extensions.open" => {
            app.open_extension_page(wi, s(p, "id"), s(p, "page"))?;
            Ok(Value::Null)
        }
        "settings.export" => {
            let mut settings = json!(app.settings);
            for k in LOCAL_ONLY {
                settings.as_object_mut().map(|o| o.remove(*k));
            }
            Ok(json!({ "format": "chai-config", "version": 1, "app": env!("CARGO_PKG_VERSION"), "settings": settings }))
        }
        "settings.importConfig" => {
            let config = &p["config"];
            let mut settings = match (config["format"].as_str(), &config["settings"]) {
                (Some("chai-config"), s @ Value::Object(_)) => s.clone(),
                _ => return Err("This isn't a Chai settings file.".into()),
            };
            for k in LOCAL_ONLY {
                settings.as_object_mut().map(|o| o.remove(*k));
            }
            let before = json!(app.settings);
            app.apply_settings_patch(&settings);
            let after = json!(app.settings);
            let changed = after.as_object().map_or(0, |a| a.iter().filter(|(k, v)| before.get(*k) != Some(*v)).count());
            Ok(json!({ "changed": changed }))
        }
        "passwords.list" => Ok(json!(app.passwords.list())),
        "passwords.remove" => {
            app.passwords.remove(p["id"].as_u64().unwrap_or(0));
            app.schedule_flush();
            Ok(Value::Null)
        }
        "passwords.clear" => {
            app.passwords.clear();
            app.schedule_flush();
            Ok(Value::Null)
        }
        "passwords.importCsv" => {
            let rows = crate::passwords::parse_csv(s(p, "text"))?;
            let (mut added, mut updated, mut skipped) = (0, 0, 0);
            for (url, user, pass) in rows {
                match app.passwords.add(&url, &user, &pass, "File") {
                    Ok(true) => added += 1,
                    Ok(false) => updated += 1,
                    Err(_) => skipped += 1,
                }
            }
            app.schedule_flush();
            Ok(json!({ "added": added, "updated": updated, "skipped": skipped }))
        }
        "bookmarks.list" => Ok(json!({ "items": app.bookmarks.items, "folders": app.bookmarks.folders() })),
        "bookmarks.add" => {
            let url = omnibox::resolve(s(p, "url"), &app.settings).ok_or("Enter an address.")?;
            let id = app.bookmarks.add(s(p, "title"), &urls::to_engine(&url), s(p, "folder"));
            app.bookmarks_changed();
            Ok(json!(id))
        }
        "bookmarks.update" => {
            let id = p["id"].as_u64().unwrap_or(0);
            let url = p["url"].as_str().and_then(|u| omnibox::resolve(u, &app.settings));
            if !app.bookmarks.update(id, p["title"].as_str(), url.as_deref(), p["folder"].as_str()) {
                return Err("That bookmark no longer exists.".into());
            }
            app.bookmarks_changed();
            Ok(Value::Null)
        }
        "bookmarks.remove" => {
            app.bookmarks.remove(p["id"].as_u64().unwrap_or(0));
            app.bookmarks_changed();
            Ok(Value::Null)
        }
        "downloads.list" => Ok(json!({ "items": app.downloads.items })),
        "downloads.open" | "downloads.reveal" => {
            let d = app.downloads.get(p["id"].as_u64().unwrap_or(0)).ok_or("Download not found.")?;
            let path = existing(&d.path)?;
            if method == "downloads.open" {
                platform::open_path(path)
            } else {
                platform::reveal_path(path)
            }
            Ok(Value::Null)
        }
        "downloads.remove" => {
            app.downloads.remove(p["id"].as_u64().unwrap_or(0));
            app.downloads_changed();
            Ok(Value::Null)
        }
        "downloads.clear" => {
            app.downloads.clear();
            app.downloads_changed();
            Ok(Value::Null)
        }
        "downloads.openFolder" => {
            let dir = app.settings.download_dir.trim();
            let dir = if dir.is_empty() { storage::default_downloads_dir() } else { dir.into() };
            let _ = std::fs::create_dir_all(&dir);
            platform::open_path(&dir);
            Ok(Value::Null)
        }
        _ => Err(format!("Unknown request: {method}")),
    }
}
