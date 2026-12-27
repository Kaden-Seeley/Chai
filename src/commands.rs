use crate::{
    api,
    app::{App, UiRect},
    events::{Source, UserEvent},
    popup::PopupKind,
    urls,
    window::{Insets, WinMode},
};
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use tao::{event_loop::EventLoopWindowTarget, window::ResizeDirection};

type Target = EventLoopWindowTarget<UserEvent>;

fn str_of<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or("")
}

fn id_of(v: &Value, key: &str) -> u64 {
    v[key].as_u64().unwrap_or(0)
}

pub fn handle_ipc(app: &mut App, target: &Target, source: Source, url: &str, body: &str) {
    let Ok(msg) = serde_json::from_str::<Value>(body) else { return };
    let cmd = str_of(&msg, "cmd");
    match source {
        Source::Chrome(win) => {
            if urls::internal_page(url).map(|p| p.0) != Some("ui") {
                return;
            }
            if let Some(wi) = app.find_window(win) {
                chrome_command(app, target, wi, cmd, &msg);
            }
        }
        Source::Popup(win) => {
            if urls::internal_page(url).map(|p| p.0) != Some("popup") {
                return;
            }
            if let Some(wi) = app.find_window(win) {
                popup_command(app, target, wi, cmd, &msg);
            }
        }
        Source::Tab(tab) => tab_command(app, target, tab, url, cmd, &msg),
    }
}

fn chrome_command(app: &mut App, target: &Target, wi: usize, cmd: &str, msg: &Value) {
    let tab_ti = |app: &App| app.windows[wi].tab_index(id_of(msg, "id"));
    match cmd {
        "ready" => {
            let w = &mut app.windows[wi];
            w.chrome_ready = true;
            w.last_state.clear();
            app.push_state(wi);
            app.send_bookmarks(Some(wi));
            let w = &app.windows[wi];
            if urls::is_newtab(&w.tabs[w.active].url) {
                app.focus_address(wi);
            }
        }
        "layout" => {
            let k = app.settings.ui_scale;
            let f = |key: &str| msg[key].as_f64().unwrap_or(0.0).clamp(0.0, 2000.0) * k;
            let insets = Insets { top: f("top"), left: f("left"), right: f("right") };
            let w = &mut app.windows[wi];
            if insets != w.insets {
                w.insets = insets;
                w.relayout();
            }
        }
        "action" => {
            let tab = msg["tab"].as_u64();
            run_action(app, target, wi, str_of(msg, "name"), tab);
        }
        "activate" => {
            if let Some(ti) = tab_ti(app) {
                app.activate(wi, ti);
            }
        }
        "close" => {
            if let Some(ti) = tab_ti(app) {
                app.close_tab(wi, ti);
            }
        }
        "move" => {
            let to = msg["index"].as_u64().unwrap_or(0) as usize;
            app.move_tab(wi, id_of(msg, "id"), to);
        }
        "tabMenu" => {
            let id = id_of(msg, "id");
            if app.windows[wi].tab_index(id).is_some() {
                let payload = app.tab_menu_payload(wi, id);
                app.open_popup(target, wi, PopupKind::TabMenu(id), UiRect::from(&msg["rect"]), false, payload);
            }
        }
        "navigate" => {
            let new_tab = msg["newTab"].as_bool().unwrap_or(false);
            app.navigate_input(wi, str_of(msg, "text"), new_tab);
        }
        "suggest" => app.suggest(target, wi, str_of(msg, "text"), UiRect::from(&msg["rect"])),
        "suggestMove" => app.suggest_move(wi, msg["delta"].as_i64().unwrap_or(1)),
        "suggestClose" | "pointer" => app.windows[wi].hide_popup(),
        "menu" => {
            let payload = app.menu_payload(wi);
            app.open_popup(target, wi, PopupKind::Menu, UiRect::from(&msg["rect"]), true, payload);
        }
        "bookmark" => app.bookmark_popup(target, wi, UiRect::from(&msg["rect"])),
        "voice" => {
            let to = if msg["address"].as_bool().unwrap_or(false) {
                crate::app::VoiceTarget::Address
            } else {
                let w = &app.windows[wi];
                match w.tabs.get(w.active) {
                    Some(t) => crate::app::VoiceTarget::Tab(t.id),
                    None => return,
                }
            };
            app.voice_toggle(target, wi, to);
        }
        "openBookmark" => {
            let op = if msg["newTab"].as_bool().unwrap_or(false) { "bmTab" } else { "bm" };
            app.bookmark_action(target, wi, op, &id_of(msg, "id").to_string());
        }
        "bookmarkFolder" | "bookmarkOverflow" | "bookmarkItemMenu" | "bookmarksBarMenu" => {
            let payload = match cmd {
                "bookmarkFolder" => app.bookmark_folder_menu(wi, msg["folder"].as_str()),
                "bookmarkOverflow" => {
                    let ids: Vec<u64> =
                        msg["ids"].as_array().map(|a| a.iter().filter_map(Value::as_u64).collect()).unwrap_or_default();
                    app.bookmark_list_menu(wi, &ids)
                }
                "bookmarkItemMenu" => app.bookmark_item_menu(id_of(msg, "id")),
                _ => app.bookmarks_bar_menu(),
            };
            app.open_popup(target, wi, PopupKind::Menu, UiRect::from(&msg["rect"]), false, payload);
        }
        "extensions" => {
            let payload = app.extensions_panel();
            app.open_popup(target, wi, PopupKind::Extensions, UiRect::from(&msg["rect"]), true, payload);
        }
        "settings" => app.apply_settings_patch(&msg["patch"]),
        "window" => {
            let w = &mut app.windows[wi];
            match str_of(msg, "op") {
                "minimize" => {
                    w.hide_popup();
                    w.window.set_minimized(true);
                }
                "maximize" => {
                    w.hide_popup();
                    w.window.set_maximized(!w.window.is_maximized());
                }
                "drag" => {
                    w.hide_popup();
                    let _ = w.window.drag_window();
                }
                "resize" => {
                    if !w.window.is_maximized() {
                        let dir = match str_of(msg, "dir") {
                            "nw" => ResizeDirection::NorthWest,
                            "ne" => ResizeDirection::NorthEast,
                            _ => ResizeDirection::North,
                        };
                        w.hide_popup();
                        let _ = w.window.drag_resize_window(dir);
                    }
                }
                "close" => app.close_window(wi),
                _ => {}
            }
        }
        "openPage" => {
            let section = str_of(msg, "section");
            let hash = if !section.is_empty() && section.chars().all(|c| c.is_ascii_alphanumeric()) {
                format!("#{section}")
            } else {
                String::new()
            };
            app.open_page_at(wi, str_of(msg, "page"), &hash);
        }
        _ => {}
    }
}

fn popup_command(app: &mut App, target: &Target, wi: usize, cmd: &str, msg: &Value) {
    match cmd {
        "voice" => match str_of(msg, "op") {
            "stop" => app.voice_finish(target),
            _ => app.voice_cancel(),
        },
        "ready" => {
            if let Some(p) = app.windows[wi].popup.as_mut() {
                p.on_ready();
            }
        }
        "size" => {
            let (w, h) = (msg["w"].as_f64().unwrap_or(0.0), msg["h"].as_f64().unwrap_or(0.0));
            if let Some(p) = app.windows[wi].popup.as_mut() {
                p.on_size(w.clamp(40.0, 1200.0), h.clamp(20.0, 1200.0));
            }
        }
        "menu" => {
            let action = str_of(msg, "action").to_string();
            let kind = app.windows[wi].popup.as_ref().and_then(|p| p.kind);
            let tab = match kind {
                Some(PopupKind::TabMenu(id)) => Some(id),
                _ => None,
            };
            if !action.starts_with("zoom") {
                app.windows[wi].hide_popup();
            }
            run_action(app, target, wi, &action, tab);
        }
        "ext" => {
            let id = str_of(msg, "id").to_string();
            match str_of(msg, "op") {
                "toggle" => {
                    if let Some(e) = app.extensions.get(&id).cloned() {
                        let done = app.ext_callback(0, 0, crate::events::ExtOp::Enable(id, !e.enabled));
                        if let Some(wv) = app.profile_view() {
                            crate::platform::enable_extension(wv, e.engine_id, !e.enabled, done);
                        }
                    }
                }
                op @ ("popup" | "options") => {
                    app.windows[wi].hide_popup();
                    let _ = app.open_extension_page(wi, &id, op);
                }
                "store" => {
                    app.windows[wi].hide_popup();
                    app.open_page(wi, "extensions");
                }
                "manage" => {
                    app.windows[wi].hide_popup();
                    app.open_page_at(wi, "extensions", "#installed");
                }
                _ => {}
            }
        }
        "qc" => quick_command_op(app, target, wi, msg),
        "suggestPick" => {
            let index = msg["index"].as_u64().unwrap_or(0) as usize;
            let w = &mut app.windows[wi];
            if index < w.suggestions.len() {
                w.suggest_sel = Some(index);
                let in_new_tab = msg["newTab"].as_bool().unwrap_or(false);
                app.navigate_input(wi, "", in_new_tab);
            }
        }
        "bookmarkUpdate" => {
            let title = msg["title"].as_str();
            let folder = msg["folder"].as_str();
            if app.bookmarks.update(id_of(msg, "id"), title, None, folder) {
                app.bookmarks_changed();
            }
        }
        "bookmarkRemove" => {
            app.windows[wi].hide_popup();
            if app.bookmarks.remove(id_of(msg, "id")) {
                app.bookmarks_changed();
            }
            app.windows[wi].window.set_focus();
        }
        "close" => {
            let w = &mut app.windows[wi];
            let had_focus = w.popup.as_ref().and_then(|p| p.kind).is_some_and(PopupKind::takes_focus);
            w.hide_popup();
            if had_focus {
                w.window.set_focus();
            }
        }
        _ => {}
    }
}

fn tab_command(app: &mut App, target: &Target, tab: u64, url: &str, cmd: &str, msg: &Value) {
    let Some((wi, ti)) = app.find_tab(tab) else { return };
    let internal = urls::is_internal(url) && urls::is_internal(&app.windows[wi].tabs[ti].url);
    match cmd {
        "voice" if str_of(msg, "token") == app.page_token => {
            app.voice_toggle(target, wi, crate::app::VoiceTarget::Tab(tab));
        }
        "action" => {
            let name = str_of(msg, "name");
            if !internal && (matches!(name, "restartToUpdate" | "updateSeen" | "makeDefault") || name.starts_with("bm"))
            {
                return;
            }
            if !internal && matches!(name, "newTab" | "newWindow" | "privateWindow" | "ghostWindow" | "reopenTab") {
                if app.last_web_action.elapsed() < Duration::from_millis(300) {
                    return;
                }
                app.last_web_action = Instant::now();
            }
            run_action(app, target, wi, name, None);
        }
        "pageDown" => {
            let w = &mut app.windows[wi];
            if w.popup.as_ref().and_then(|p| p.kind).is_some_and(|k| !k.takes_focus()) {
                w.hide_popup();
            }
        }
        "meta" => {
            let private = app.windows[wi].private;
            let t = &mut app.windows[wi].tabs[ti];
            let page_url = str_of(msg, "url");
            let icon = str_of(msg, "icon");
            let title = str_of(msg, "title").trim();
            let mut record = false;
            if urls::is_web(page_url) && page_url != t.url && urls::host(page_url) == urls::host(&t.url) {
                t.url = page_url.to_string();
                record = true;
            }
            let mut icon_for: Option<(String, String)> = None;
            if icon.starts_with("http") || icon.starts_with("data:image") {
                t.favicon = icon.chars().take(4096).collect();
                if !private {
                    icon_for = Some((t.url.clone(), t.favicon.clone()));
                }
            }
            if !title.is_empty() {
                t.title = title.chars().take(400).collect();
            }
            if record && !private {
                let (u, ti_title) = (t.url.clone(), t.title.clone());
                app.history.record(&u, &ti_title);
                app.schedule_flush();
                app.mark_session();
            }
            if let Some((u, i)) = icon_for
                && app.bookmarks.set_icon(&u, &i)
            {
                app.bookmarks_changed();
            }
            app.push_state(wi);
        }
        "pwQuery" => {
            use crate::passwords::origin_of;
            let origin = origin_of(url);
            let secure = url.starts_with("https://") || urls::host(url) == "localhost";
            if origin.is_none() || !secure || origin != origin_of(&app.windows[wi].tabs[ti].url) {
                return;
            }
            let list: Vec<Value> =
                app.passwords.for_page(url).into_iter().map(|(u, p)| json!({ "u": u, "p": p })).collect();
            if let Some(wv) = &app.windows[wi].tabs[ti].webview {
                let js = format!("window.__chaiLogins && __chaiLogins({}, {})", json!(origin), Value::Array(list));
                let _ = wv.evaluate_script(&js);
            }
        }
        "popupBlocked" => {
            let blocked = str_of(msg, "url");
            if urls::is_web(blocked) {
                app.windows[wi].tabs[ti].blocked_popup = Some(blocked.to_string());
                app.push_state(wi);
            }
        }
        "api" if internal => api::handle(app, target, wi, ti, msg),
        _ => {}
    }
}

fn quick_command_op(app: &mut App, target: &Target, wi: usize, msg: &Value) {
    let op = str_of(msg, "op");
    let id = id_of(msg, "id");
    match op {
        "removeHistory" => {
            app.history.remove(str_of(msg, "url"));
            app.schedule_flush();
            return;
        }
        "removeBookmark" => {
            if app.bookmarks.remove(id) {
                app.bookmarks_changed();
            }
            return;
        }
        _ => {}
    }
    app.windows[wi].hide_popup();
    app.windows[wi].window.set_focus();
    let active = app.windows[wi].active;
    let open = |app: &mut App, url: String, new_tab: bool| {
        if new_tab {
            app.new_tab(wi, Some(url), true, Some(active + 1));
        } else {
            app.load_url(wi, active, url);
        }
    };
    let new_tab = msg["newTab"].as_bool().unwrap_or(false);
    match op {
        "tab" => {
            if let Some((wj, tj)) = app.find_tab(id) {
                app.activate(wj, tj);
                app.windows[wj].window.set_focus();
            }
        }
        "closeTab" => {
            if let Some((wj, tj)) = app.find_tab(id) {
                app.close_tab(wj, tj);
            }
        }
        "duplicateTab" => {
            if let Some((wj, tj)) = app.find_tab(id) {
                let url = app.windows[wj].tabs[tj].url.clone();
                app.new_tab(wj, Some(url), true, Some(tj + 1));
            }
        }
        "open" => {
            if let Some(url) = crate::omnibox::resolve(str_of(msg, "url"), &app.settings) {
                open(app, url, new_tab);
            }
        }
        "search" => {
            if let Some(url) = crate::omnibox::resolve(str_of(msg, "text"), &app.settings) {
                open(app, url, new_tab);
            }
        }
        "action" => run_action(app, target, wi, str_of(msg, "name"), None),
        "patch" => app.apply_settings_patch(&msg["patch"]),
        "settings" => {
            let section = str_of(msg, "section").chars().filter(char::is_ascii_alphanumeric).collect::<String>();
            app.open_page_at(wi, "settings", &format!("#{section}"));
        }
        _ => {}
    }
}

pub fn run_action(app: &mut App, target: &Target, wi: usize, name: &str, tab: Option<u64>) {
    if wi >= app.windows.len() {
        return;
    }
    if let Some((op, arg)) = name.split_once(':')
        && op.starts_with("bm")
    {
        app.bookmark_action(target, wi, op, arg);
        return;
    }
    let w = &app.windows[wi];
    let n = w.tabs.len();
    let active = w.active;
    let ti = tab.and_then(|id| w.tab_index(id)).unwrap_or(active);
    let private = w.private;
    match name {
        "newTab" => {
            app.new_tab(wi, None, true, None);
        }
        "newTabRight" => {
            app.new_tab(wi, None, true, Some(ti + 1));
        }
        "newWindow" => {
            app.open_window(target, WinMode::Normal, vec![(urls::internal("newtab"), String::new())], 0);
        }
        "privateWindow" => {
            app.open_window(target, WinMode::Private, vec![(urls::internal("newtab"), String::new())], 0);
        }
        "ghostWindow" => {
            app.open_window(target, WinMode::Ghost, vec![(urls::internal("newtab"), String::new())], 0);
        }
        "closeTab" => app.close_tab(wi, ti),
        "closeWindow" => app.close_window(wi),
        "closeOtherTabs" => {
            let keep = app.windows[wi].tabs[ti].id;
            app.close_tabs_where(wi, |_, id| id == keep);
        }
        "closeTabsRight" => app.close_tabs_where(wi, |i, _| i <= ti),
        "reopenTab" => app.reopen_tab(wi),
        "duplicateTab" => {
            let url = app.windows[wi].tabs[ti].url.clone();
            app.new_tab(wi, Some(url), true, Some(ti + 1));
        }
        "nextTab" => app.activate(wi, (active + 1) % n),
        "prevTab" => app.activate(wi, (active + n - 1) % n),
        "tabLast" => app.activate(wi, n - 1),
        t if t.starts_with("tab") && t.len() == 4 => {
            if let Some(i) = t[3..].parse::<usize>().ok().filter(|i| (1..=8).contains(i))
                && i <= n
            {
                app.activate(wi, i - 1);
            }
        }
        "focusAddress" => app.focus_address(wi),
        "reload" | "reloadTab" => {
            let t = &app.windows[wi].tabs[ti];
            match &t.webview {
                Some(wv) => {
                    let _ = wv.reload();
                }
                None => {
                    let visible = ti == active;
                    app.spawn_webview(wi, ti, visible);
                }
            }
            app.push_state(wi);
        }
        "stop" => {
            let t = &mut app.windows[wi].tabs[active];
            if let Some(wv) = &t.webview {
                crate::platform::stop_loading(wv);
            }
            t.loading = false;
            app.push_state(wi);
        }
        "back" | "forward" => {
            if let Some(wv) = &app.windows[wi].tabs[active].webview {
                let _ = if name == "back" { wv.go_back() } else { wv.go_forward() };
                let _ = wv.focus();
            }
        }
        "home" => {
            let url = app.home_url();
            app.load_url(wi, active, url);
        }
        "bookmark" => app.windows[wi].send(&json!({ "type": "bookmarkPopup" })),
        "history" | "downloads" | "bookmarks" | "settings" | "extensions" => app.open_page(wi, name),
        "zoomIn" => app.zoom(wi, 1),
        "zoomOut" => app.zoom(wi, -1),
        "zoomReset" => app.zoom(wi, 0),
        "print" => {
            if let Some(wv) = &app.windows[wi].tabs[active].webview {
                let _ = wv.print();
            }
        }
        "devtools" => {
            if app.settings.devtools
                && let Some(wv) = &app.windows[wi].tabs[active].webview
            {
                wv.open_devtools();
            }
        }
        "toggleTabLayout" => {
            let next = if app.settings.tab_layout == "vertical" { "horizontal" } else { "vertical" };
            app.apply_settings_patch(&json!({ "tabLayout": next }));
        }
        "toggleSidebar" if app.settings.tab_layout == "vertical" => {
            let next = !app.settings.sidebar_collapsed;
            app.apply_settings_patch(&json!({ "sidebarCollapsed": next }));
        }
        "importData" => app.open_page_at(wi, "settings", "#import"),
        "quickCommand" => app.quick_command(target, wi),
        "discord" => {
            app.new_tab(wi, Some(urls::DISCORD.to_string()), true, Some(active + 1));
        }
        "toggleBookmarksBar" => {
            let on = !app.settings.show_bookmarks_bar;
            app.apply_settings_patch(&json!({ "showBookmarksBar": on }));
        }
        "makeDefault" => {
            if let Err(e) = app.make_default_browser() {
                crate::platform::message_box(&e, "Chai");
            }
        }
        "restartToUpdate" => app.request_update_restart(),
        "updateSeen" => app.update_seen(),
        "toggleAdblock" => {
            let on = !app.settings.adblock;
            app.apply_settings_patch(&json!({ "adblock": on }));
            let t = &mut app.windows[wi].tabs[active];
            if urls::is_web(&t.url) {
                t.blocked = 0;
                if let Some(wv) = &t.webview {
                    let _ = wv.reload();
                }
            }
            app.push_state(wi);
        }
        "openBlocked" => {
            if let Some(url) = app.windows[wi].tabs[active].blocked_popup.take() {
                app.new_tab(wi, Some(url), true, Some(active + 1));
            }
        }
        "dismissBlocked" => {
            app.windows[wi].tabs[active].blocked_popup = None;
            app.push_state(wi);
        }
        _ => {
            let _ = private;
        }
    }
}
