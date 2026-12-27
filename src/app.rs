use crate::{
    bookmarks::{BookmarkStore, DEFAULT_FOLDER},
    commands,
    downloads::DownloadStore,
    events::{UserEvent, VoiceEvent},
    history::History,
    omnibox, platform,
    popup::{Anchor, Popup, PopupKind},
    search,
    session::{Session, SessionTab, SessionWindow},
    settings::Settings,
    storage::{self, SESSION_FILE, SETTINGS_FILE},
    tabs::{self, SharedDir, Tab, TabViewInit, ZOOM_LEVELS},
    urls,
    window::{BrowserWindow, ClosedTab, Insets, WinMode, tao_theme},
};
use serde_json::{Value, json};
use std::{
    path::PathBuf,
    sync::{
        Arc, RwLock,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use tao::{
    dpi::PhysicalPosition,
    event::WindowEvent,
    event_loop::{EventLoopProxy, EventLoopWindowTarget},
    window::{Theme, WindowId},
};
use wry::WebContext;

const FLUSH_DELAY: Duration = Duration::from_secs(2);
const SLEEP_CHECK: Duration = Duration::from_secs(30);
const MAX_CLOSED_TABS: usize = 25;

#[derive(Clone, Copy, Debug, Default)]
pub struct UiRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl UiRect {
    pub fn from(v: &Value) -> Self {
        let f = |k: &str| v[k].as_f64().unwrap_or(0.0);
        Self { x: f("x"), y: f("y"), w: f("w"), h: f("h") }
    }
}

fn ghost_dir() -> PathBuf {
    storage::web_data_dir().parent().map(|p| p.join("Ghost")).unwrap_or_else(|| storage::data_dir().join("Ghost"))
}

fn custom_download_dir(s: &Settings) -> Option<PathBuf> {
    let d = s.download_dir.trim();
    (!d.is_empty()).then(|| PathBuf::from(d))
}

pub struct App {
    pub windows: Vec<BrowserWindow>,
    pub ctx: WebContext,
    pub proxy: EventLoopProxy<UserEvent>,
    pub settings: Settings,
    pub history: History,
    pub bookmarks: BookmarkStore,
    pub downloads: DownloadStore,
    pub passwords: crate::passwords::PasswordStore,
    pub extensions: crate::extensions::ExtensionStore,
    signins_restored: bool,
    ghost_ctx: Option<WebContext>,
    ghost_cleanup: Option<(Instant, u32)>,
    pub download_dir: SharedDir,
    pub adblock_on: Arc<AtomicBool>,
    pub page_token: String,
    next_id: u64,
    settings_dirty: bool,
    session_dirty: bool,
    flush_at: Option<Instant>,
    blur_check_at: Option<Instant>,
    sleep_check_at: Instant,
    pub last_web_action: Instant,
    pub last_focused: u64,
    shut_down: bool,
    pub launch_urls: Vec<String>,
    voice_worker: Option<crate::voice::Worker>,
    voice: Option<VoiceSession>,
    voice_seq: u64,
    voice_download: Option<(String, u64, Option<u64>)>,
    voice_error: Option<String>,
    voice_ui_at: Option<Instant>,
    voice_hide_at: Option<(u64, Instant)>,
    voice_notice: Option<u64>,
    analytics_at: Option<Instant>,
    analytics_launched: bool,
    analytics_session: u64,
    pub is_default_browser: bool,
    pub launch: crate::updater::Launch,
    pub update_status: crate::updater::Status,
    update_check_at: Option<Instant>,
    update_busy: bool,
    update_restart_requested: bool,
    relaunch_after_update: bool,
}

impl App {
    pub fn new(proxy: EventLoopProxy<UserEvent>, launch: crate::updater::Launch) -> Self {
        if storage::is_new_profile() {
            storage::mark_letter_read();
        }
        let mut settings: Settings = storage::load(SETTINGS_FILE);
        settings.sanitize();
        if settings.migrate() && storage::data_dir().join(SETTINGS_FILE).exists() {
            storage::save_logged(SETTINGS_FILE, &settings);
        }
        let download_dir = Arc::new(RwLock::new(custom_download_dir(&settings)));
        let adblock_on = Arc::new(AtomicBool::new(settings.adblock));
        crate::adblock::preload();
        let page_token = {
            use std::hash::{BuildHasher, Hasher};
            let mut a = std::collections::hash_map::RandomState::new().build_hasher();
            a.write_u64(storage::now_ms());
            let b = std::collections::hash_map::RandomState::new().build_hasher();
            format!("{:016x}{:016x}", a.finish(), b.finish())
        };
        Self {
            windows: Vec::new(),
            ctx: WebContext::new(Some(storage::web_data_dir())),
            proxy,
            history: History::load(),
            bookmarks: BookmarkStore::load(),
            downloads: DownloadStore::load(),
            passwords: crate::passwords::PasswordStore::load(),
            extensions: crate::extensions::ExtensionStore::load(),
            signins_restored: false,
            ghost_ctx: None,
            ghost_cleanup: {
                let _ = std::fs::remove_dir_all(ghost_dir());
                None
            },
            settings,
            download_dir,
            adblock_on,
            page_token,
            next_id: 0,
            settings_dirty: false,
            session_dirty: false,
            flush_at: None,
            blur_check_at: None,
            sleep_check_at: Instant::now() + SLEEP_CHECK,
            last_web_action: Instant::now() - Duration::from_secs(10),
            last_focused: 0,
            shut_down: false,
            launch_urls: Vec::new(),
            voice_worker: None,
            voice: None,
            voice_seq: 0,
            voice_download: None,
            voice_error: None,
            voice_ui_at: None,
            voice_hide_at: None,
            voice_notice: None,
            analytics_at: None,
            analytics_launched: false,
            analytics_session: storage::now_ms() / 1000,
            is_default_browser: crate::default_browser::is_default(),
            update_status: initial_update_status(&launch),
            launch,
            update_check_at: None,
            update_busy: false,
            update_restart_requested: false,
            relaunch_after_update: false,
        }
    }

    pub fn next_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    pub fn start(&mut self, target: &EventLoopWindowTarget<UserEvent>) -> bool {
        let restore = self.settings.startup == "restore" || self.launch.restore;
        let session: Session = if restore { storage::load(SESSION_FILE) } else { Session::default() };
        if crate::updater::disabled_reason().is_none() && self.settings.auto_update {
            self.update_check_at = Some(Instant::now() + crate::updater::FIRST_CHECK);
        }
        if crate::analytics::available() && self.settings.usage_stats {
            self.analytics_at = Some(Instant::now() + crate::analytics::FIRST_EVENT);
        }
        let mut opened = false;
        for sw in session.windows.iter().filter(|w| !w.tabs.is_empty()) {
            let tabs = sw.tabs.iter().map(|t| (urls::to_engine(&t.url), t.title.clone())).collect();
            opened |= self.open_window(target, WinMode::Normal, tabs, sw.active).is_some();
        }
        if !cfg!(debug_assertions) && crate::default_browser::supported() {
            let _ = crate::default_browser::register();
        }
        let links = std::mem::take(&mut self.launch_urls);
        if !links.is_empty() {
            if opened {
                self.open_from_os(target, links);
            } else {
                let tabs = links.into_iter().map(|u| (u, String::new())).collect();
                opened = self.open_window(target, WinMode::Normal, tabs, 0).is_some();
            }
        }
        if !opened {
            let url = if self.settings.startup == "homepage" { self.home_url() } else { urls::internal("newtab") };
            opened = self.open_window(target, WinMode::Normal, vec![(url, String::new())], 0).is_some();
        }
        opened
    }

    pub fn shutdown(&mut self) {
        if self.shut_down {
            return;
        }
        self.shut_down = true;
        if self.settings.clear_history_on_exit {
            self.history.clear_since(0);
        }
        self.ghost_ctx = None;
        let _ = std::fs::remove_dir_all(ghost_dir());
        self.flush();
        if let Some(p) = crate::updater::pending() {
            match crate::updater::install(&p) {
                Ok(exe) if self.relaunch_after_update => {
                    if let Err(e) = crate::updater::relaunch(&exe, crate::updater::VERSION) {
                        crate::platform::message_box(&e, "Chai");
                    }
                }
                Ok(_) => {}
                Err(e) if self.relaunch_after_update => crate::platform::message_box(&e, "Chai couldn't update"),
                Err(_) => {}
            }
        }
    }

    pub fn home_url(&self) -> String {
        omnibox::resolve(&self.settings.homepage, &self.settings).unwrap_or_else(|| urls::internal("newtab"))
    }

    pub fn schedule_flush(&mut self) {
        if self.flush_at.is_none() {
            self.flush_at = Some(Instant::now() + FLUSH_DELAY);
        }
    }

    pub fn mark_session(&mut self) {
        self.session_dirty = true;
        self.schedule_flush();
    }

    pub fn flush(&mut self) {
        if self.settings_dirty {
            storage::save_logged(SETTINGS_FILE, &self.settings);
            self.settings_dirty = false;
        }
        self.history.save();
        self.bookmarks.save();
        self.downloads.save();
        self.passwords.save();
        self.extensions.save();
        if self.session_dirty {
            self.save_session();
        }
        self.flush_at = None;
    }

    fn save_session(&mut self) {
        let windows: Vec<SessionWindow> = self
            .windows
            .iter()
            .filter(|w| !w.private)
            .map(|w| SessionWindow {
                tabs: w
                    .tabs
                    .iter()
                    .map(|t| SessionTab { url: urls::display(&t.url), title: t.title.clone() })
                    .collect(),
                active: w.active,
            })
            .filter(|w| !w.tabs.is_empty())
            .collect();
        if !windows.is_empty() {
            storage::save_logged(SESSION_FILE, &Session { windows });
        }
        self.session_dirty = false;
    }

    pub fn tick(&mut self) {
        let now = Instant::now();
        if self.flush_at.is_some_and(|t| now >= t) {
            self.flush();
        }
        if self.blur_check_at.is_some_and(|t| now >= t) {
            self.blur_check_at = None;
            self.check_popup_focus(now);
        }
        if let Some((at, tries)) = self.ghost_cleanup
            && now >= at
        {
            let dir = ghost_dir();
            let _ = std::fs::remove_dir_all(&dir);
            self.ghost_cleanup = (dir.exists() && tries < 15).then(|| (now + Duration::from_secs(2), tries + 1));
        }
        if now >= self.sleep_check_at {
            self.sleep_check_at = now + SLEEP_CHECK;
            self.sleep_inactive_tabs();
        }
        if self.update_check_at.is_some_and(|t| now >= t) {
            self.update_check_at = None;
            self.check_for_updates();
        }
        if self.analytics_at.is_some_and(|t| now >= t) {
            let event = if self.analytics_launched { "chai_active" } else { "chai_launch" };
            self.analytics_launched = true;
            crate::analytics::send(event, self.analytics_session);
            self.analytics_at = Some(now + crate::analytics::HEARTBEAT);
        }
        self.voice_tick(now);
        if std::mem::take(&mut self.update_restart_requested) {
            self.restart_to_update();
        }
    }

    pub fn next_wake(&self) -> Instant {
        [
            self.flush_at,
            self.blur_check_at,
            self.ghost_cleanup.map(|c| c.0),
            self.update_check_at,
            self.analytics_at,
            self.voice_ui_at,
            self.voice_hide_at.map(|h| h.1),
            Some(self.sleep_check_at),
        ]
        .into_iter()
        .flatten()
        .min()
        .unwrap()
    }

    fn sleep_inactive_tabs(&mut self) {
        if !self.settings.sleep_tabs {
            return;
        }
        let limit = Duration::from_secs(self.settings.sleep_after_minutes as u64 * 60);
        for wi in 0..self.windows.len() {
            let w = &mut self.windows[wi];
            if w.private {
                continue;
            }
            let active = w.active;
            let mut changed = false;
            for (ti, t) in w.tabs.iter_mut().enumerate() {
                let asleep = match &t.webview {
                    Some(wv) => ti != active && t.last_active.elapsed() >= limit && !platform::is_playing_audio(wv),
                    None => false,
                };
                if asleep {
                    t.webview = None;
                    t.loading = false;
                    changed = true;
                }
            }
            if changed {
                self.push_state(wi);
            }
        }
    }

    pub fn find_window(&self, id: u64) -> Option<usize> {
        self.windows.iter().position(|w| w.id == id)
    }

    pub fn find_tab(&self, id: u64) -> Option<(usize, usize)> {
        self.windows.iter().enumerate().find_map(|(wi, w)| w.tab_index(id).map(|ti| (wi, ti)))
    }

    fn is_dark(&self, wi: usize) -> bool {
        self.settings.is_dark_preferred().unwrap_or_else(|| self.windows[wi].window.theme() == Theme::Dark)
    }

    pub fn open_window(
        &mut self,
        target: &EventLoopWindowTarget<UserEvent>,
        mode: WinMode,
        tabs: Vec<(String, String)>,
        active: usize,
    ) -> Option<usize> {
        let id = self.next_id();
        let private = mode != WinMode::Normal;
        if mode == WinMode::Ghost && self.ghost_ctx.is_none() {
            self.ghost_cleanup = None;
            self.ghost_ctx = Some(WebContext::new(Some(ghost_dir())));
        }
        let bw = match BrowserWindow::create(target, &mut self.ctx, &self.proxy, id, mode, &self.settings) {
            Ok(w) => w,
            Err(e) => {
                platform::fatal(&format!(
                    "Chai couldn't open a window.\n\n{e}\n\nChai needs the Microsoft Edge WebView2 Runtime, \
                     which is built into Windows 10 and 11. If it's missing, install it from \
                     https://developer.microsoft.com/microsoft-edge/webview2/"
                ));
                return None;
            }
        };
        if !private && !self.signins_restored {
            self.signins_restored = true;
            if self.settings.keep_signed_in {
                crate::signin::restore(&bw.chrome);
            }
        }
        self.windows.push(bw);
        let wi = self.windows.len() - 1;
        let mut tabs = tabs;
        if tabs.is_empty() {
            tabs.push((urls::internal("newtab"), String::new()));
        }
        let active = active.min(tabs.len() - 1);
        for (i, (url, title)) in tabs.into_iter().enumerate() {
            let tid = self.next_id();
            self.windows[wi].tabs.push(Tab::new(tid, url, title, self.settings.default_zoom));
            if i == active || !self.settings.lazy_restore {
                self.spawn_webview(wi, i, i == active);
            }
        }
        self.windows[wi].active = active;
        self.apply_profile(wi);
        self.apply_glass(wi);
        self.last_focused = id;
        self.mark_session();
        Some(wi)
    }

    pub fn close_window(&mut self, wi: usize) {
        if wi >= self.windows.len() {
            return;
        }
        if !self.windows[wi].private {
            let normal = self.windows.iter().filter(|w| !w.private).count();
            if normal == 1 {
                self.save_session();
                if self.settings.keep_signed_in {
                    crate::signin::save(&self.windows[wi].chrome);
                } else {
                    crate::signin::forget();
                }
            } else {
                self.session_dirty = true;
            }
        }
        let w = self.windows.remove(wi);
        let was_ghost = w.ghost;
        drop(w);
        if was_ghost && !self.windows.iter().any(|w| w.ghost) {
            self.ghost_ctx = None;
            self.ghost_cleanup = Some((Instant::now() + Duration::from_secs(2), 0));
        }
        if self.session_dirty && !self.windows.is_empty() {
            self.schedule_flush();
        }
    }

    pub fn on_window_event(&mut self, id: WindowId, event: WindowEvent, _target: &EventLoopWindowTarget<UserEvent>) {
        if let Some(wi) = self.windows.iter().position(|w| w.window.id() == id) {
            match event {
                WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                    let w = &mut self.windows[wi];
                    w.relayout();
                    w.hide_popup();
                    self.push_state(wi);
                }
                WindowEvent::Moved(_) => self.windows[wi].hide_popup(),
                WindowEvent::Focused(focused) => {
                    let w = &mut self.windows[wi];
                    w.focused = focused;
                    if focused {
                        self.last_focused = w.id;
                        if w.popup.as_ref().is_some_and(|p| p.visible) {
                            self.blur_check_at = Some(Instant::now() + Duration::from_millis(60));
                        }
                        self.refresh_default_browser();
                    } else {
                        self.blur_check_at = Some(Instant::now() + Duration::from_millis(150));
                    }
                }
                WindowEvent::CloseRequested => self.close_window(wi),
                _ => {}
            }
            return;
        }
        let popup_owner = self.windows.iter().position(|w| w.popup.as_ref().is_some_and(|p| p.window.id() == id));
        if let (Some(wi), WindowEvent::Focused(focused)) = (popup_owner, event) {
            let w = &mut self.windows[wi];
            if let Some(p) = w.popup.as_mut() {
                p.focused = focused;
                if !focused {
                    self.blur_check_at = Some(Instant::now() + Duration::from_millis(100));
                }
            }
        }
    }

    pub fn apply_profile(&self, wi: usize) {
        let w = &self.windows[wi];
        if let Some(wv) = w.tabs.iter().find_map(|t| t.webview.as_ref()) {
            if w.ghost {
                platform::apply_profile(wv, "strict", false);
            } else {
                platform::apply_profile(wv, &self.settings.tracking_protection, self.settings.save_passwords);
            }
        }
    }

    pub fn apply_glass(&self, wi: usize) {
        let glass = self.settings.transparent_background;
        let dark = self.is_dark(wi);
        let w = &self.windows[wi];
        let solid = if dark { (26, 26, 26, 255) } else { (242, 242, 242, 255) };
        platform::set_glass(&w.window, glass);
        w.window.set_background_color(if glass { None } else { Some(solid) });
        let _ = w.chrome.set_background_color(if glass { (0, 0, 0, 0) } else { solid });
        for t in &w.tabs {
            if let Some(wv) = &t.webview {
                let _ = wv.set_background_color(tabs::page_background(&t.url, dark, glass));
            }
        }
    }

    pub fn spawn_webview(&mut self, wi: usize, ti: usize, visible: bool) -> bool {
        let dark = self.is_dark(wi);
        let App { windows, ctx, ghost_ctx, proxy, settings, download_dir, adblock_on, page_token, .. } = self;
        let w = &mut windows[wi];
        let bounds = w.content_rect();
        let (private, ghost) = (w.private, w.ghost);
        let glass = settings.transparent_background;
        let ctx = match (ghost, ghost_ctx) {
            (true, Some(g)) => g,
            _ => ctx,
        };
        let tab = &mut w.tabs[ti];
        let url = tab.url.clone();
        let init = TabViewInit { id: tab.id, url: &url, bounds, visible, private, dark, ghost, glass };
        match tabs::build_webview(&w.window, ctx, proxy, settings, download_dir, adblock_on, page_token, init) {
            Ok(wv) => {
                if (tab.zoom - 1.0).abs() > 1e-6 {
                    let _ = wv.zoom(tab.zoom);
                }
                platform::set_tab_active(&wv, visible);
                tab.webview = Some(wv);
                tab.loading = true;
                true
            }
            Err(e) => {
                eprintln!("chai: could not create a tab: {e}");
                false
            }
        }
    }

    pub fn new_tab(&mut self, wi: usize, url: Option<String>, foreground: bool, index: Option<usize>) -> usize {
        let url = url.unwrap_or_else(|| urls::internal("newtab"));
        let id = self.next_id();
        let tab = Tab::new(id, url, String::new(), self.settings.default_zoom);
        let w = &mut self.windows[wi];
        let at = index.unwrap_or(w.tabs.len()).min(w.tabs.len());
        w.tabs.insert(at, tab);
        if w.tabs.len() > 1 && at <= w.active {
            w.active += 1;
        }
        self.spawn_webview(wi, at, false);
        if foreground {
            self.activate(wi, at);
        } else {
            self.mark_session();
            self.push_state(wi);
        }
        at
    }

    pub fn activate(&mut self, wi: usize, ti: usize) {
        let Some(w) = self.windows.get_mut(wi) else { return };
        if ti >= w.tabs.len() {
            return;
        }
        let prev = w.active;
        let next_id = w.tabs[ti].id;
        if let Some(full) = w.fullscreen.filter(|id| *id != next_id) {
            if let Some(wv) = w.tabs.iter().find(|t| t.id == full).and_then(|t| t.webview.as_ref()) {
                let _ = wv.evaluate_script("document.fullscreenElement && document.exitFullscreen()");
            }
            w.set_fullscreen(None);
        }
        if prev != ti
            && let Some(t) = w.tabs.get_mut(prev)
        {
            t.last_active = Instant::now();
            if let Some(wv) = &t.webview {
                let _ = wv.set_visible(false);
                platform::set_tab_active(wv, false);
            }
        }
        w.active = ti;
        w.hide_popup();
        if w.tabs[ti].webview.is_none() {
            self.spawn_webview(wi, ti, true);
        } else {
            let rect = w.content_rect();
            if let Some(wv) = &w.tabs[ti].webview {
                let _ = wv.set_bounds(rect);
                let _ = wv.set_visible(true);
                platform::set_tab_active(wv, true);
            }
        }
        let w = &mut self.windows[wi];
        let tab = &mut w.tabs[ti];
        tab.last_active = Instant::now();
        if urls::is_newtab(&tab.url) {
            self.focus_address(wi);
        } else if let Some(wv) = &tab.webview {
            let _ = wv.focus();
        }
        self.mark_session();
        self.push_state(wi);
    }

    pub fn close_tab(&mut self, wi: usize, ti: usize) {
        let Some(w) = self.windows.get_mut(wi) else { return };
        if ti >= w.tabs.len() {
            return;
        }
        w.hide_popup();
        if w.fullscreen == Some(w.tabs[ti].id) {
            w.set_fullscreen(None);
        }
        let tab = w.tabs.remove(ti);
        if !urls::is_newtab(&tab.url) {
            w.closed.push(ClosedTab { url: tab.url.clone(), title: tab.title.clone(), index: ti });
            if w.closed.len() > MAX_CLOSED_TABS {
                w.closed.remove(0);
            }
        }
        drop(tab);
        if w.tabs.is_empty() {
            self.close_window(wi);
            return;
        }
        let next = if ti < w.active {
            w.active - 1
        } else if ti == w.active {
            ti.min(w.tabs.len() - 1)
        } else {
            w.active
        };
        w.active = next;
        self.activate(wi, next);
    }

    pub fn close_tabs_where(&mut self, wi: usize, keep: impl Fn(usize, u64) -> bool) {
        let ids: Vec<u64> =
            self.windows[wi].tabs.iter().enumerate().filter(|(i, t)| !keep(*i, t.id)).map(|(_, t)| t.id).collect();
        for id in ids {
            let Some(wi) = self.find_tab(id).map(|(w, _)| w) else { continue };
            if let Some(ti) = self.windows[wi].tab_index(id) {
                self.close_tab(wi, ti);
            }
        }
    }

    pub fn reopen_tab(&mut self, wi: usize) {
        let Some(c) = self.windows[wi].closed.pop() else { return };
        let ti = self.new_tab(wi, Some(c.url), true, Some(c.index));
        self.windows[wi].tabs[ti].title = c.title;
        self.push_state(wi);
    }

    pub fn move_tab(&mut self, wi: usize, id: u64, to: usize) {
        let w = &mut self.windows[wi];
        let Some(from) = w.tab_index(id) else { return };
        let to = to.min(w.tabs.len() - 1);
        if from != to {
            let active_id = w.tabs[w.active].id;
            let t = w.tabs.remove(from);
            w.tabs.insert(to, t);
            w.active = w.tab_index(active_id).unwrap_or(0);
            self.mark_session();
        }
        self.windows[wi].last_state.clear();
        self.push_state(wi);
    }

    pub fn load_url(&mut self, wi: usize, ti: usize, url: String) {
        let dark = self.is_dark(wi);
        let w = &mut self.windows[wi];
        w.hide_popup();
        let is_active = ti == w.active;
        let tab = &mut w.tabs[ti];
        tab.url = url.clone();
        tab.loading = true;
        tab.favicon.clear();
        tab.blocked_popup = None;
        if let Some(wv) = &tab.webview {
            let _ = wv.set_background_color(tabs::page_background(&url, dark, self.settings.transparent_background));
            let _ = wv.load_url(&url);
            if is_active {
                let _ = wv.focus();
            }
        } else {
            self.spawn_webview(wi, ti, is_active);
        }
        self.mark_session();
        self.push_state(wi);
    }

    pub fn open_page(&mut self, wi: usize, page: &str) {
        self.open_page_at(wi, page, "");
    }

    pub fn open_page_at(&mut self, wi: usize, page: &str, hash: &str) {
        if !urls::PAGES.contains(&page) {
            return;
        }
        let url = urls::internal(&format!("{page}{hash}"));
        let w = &self.windows[wi];
        if let Some(ti) = w.tabs.iter().position(|t| urls::internal_page(&t.url).is_some_and(|(p, _)| p == page)) {
            self.activate(wi, ti);
            if !hash.is_empty() {
                self.load_url(wi, ti, url);
            }
            return;
        }
        if urls::is_newtab(&w.tabs[w.active].url) && page != "newtab" {
            let ti = w.active;
            self.load_url(wi, ti, url);
        } else {
            let at = w.active + 1;
            self.new_tab(wi, Some(url), true, Some(at));
        }
    }

    pub fn navigate_input(&mut self, wi: usize, text: &str, in_new_tab: bool) {
        let w = &self.windows[wi];
        let picked = w.suggest_sel.and_then(|i| w.suggestions.get(i)).map(|s| s.url.clone());
        let url = picked.or_else(|| omnibox::resolve(text, &self.settings));
        self.windows[wi].hide_popup();
        let Some(url) = url else { return };
        let active = self.windows[wi].active;
        if in_new_tab {
            self.new_tab(wi, Some(url), true, Some(active + 1));
        } else {
            self.load_url(wi, active, url);
        }
    }

    pub fn focus_address(&mut self, wi: usize) {
        let w = &self.windows[wi];
        let _ = w.chrome.focus();
        w.send(&json!({ "type": "focusAddress" }));
    }

    pub fn zoom(&mut self, wi: usize, direction: i32) {
        let default = self.settings.default_zoom;
        let w = &mut self.windows[wi];
        let active = w.active;
        let tab = &mut w.tabs[active];
        let z = match direction {
            0 => default,
            d if d > 0 => ZOOM_LEVELS.iter().copied().find(|&l| l > tab.zoom + 0.001).unwrap_or(3.0),
            _ => ZOOM_LEVELS.iter().rev().copied().find(|&l| l < tab.zoom - 0.001).unwrap_or(0.25),
        };
        tab.zoom = z;
        if let Some(wv) = &tab.webview {
            let _ = wv.zoom(z);
        }
        let pct = (z * 100.0).round();
        if let Some(p) = w.popup.as_mut().filter(|p| p.kind == Some(PopupKind::Menu)) {
            p.eval(format!("popup.setZoom({pct})"));
        }
        self.push_state(wi);
    }

    pub fn push_state(&mut self, wi: usize) {
        let Some(w) = self.windows.get(wi) else { return };
        if !w.chrome_ready || w.tabs.is_empty() {
            return;
        }
        let active = &w.tabs[w.active];
        let tabs: Vec<Value> = w
            .tabs
            .iter()
            .map(|t| {
                json!({
                    "id": t.id,
                    "title": t.title,
                    "url": urls::display(&t.url),
                    "favicon": t.favicon,
                    "loading": t.loading && t.webview.is_some(),
                    "sleeping": t.webview.is_none() && t.id != active.id,
                })
            })
            .collect();
        let bookmarkable = urls::is_web(&active.url) || active.url.starts_with("file:");
        let msg = json!({
            "type": "state",
            "tabs": tabs,
            "activeId": active.id,
            "nav": {
                "url": urls::display(&active.url),
                "isNewTab": urls::is_newtab(&active.url),
                "security": urls::security(&active.url),
                "canBack": active.can_back,
                "canForward": active.can_forward,
                "loading": active.loading,
                "bookmarked": self.bookmarks.find_by_url(&active.url).is_some(),
                "bookmarkable": bookmarkable,
                "zoom": (active.zoom * 100.0).round(),
                "defaultZoom": (self.settings.default_zoom * 100.0).round(),
                "blockedPopup": active.blocked_popup.is_some(),
            },
            "maximized": w.window.is_maximized(),
            "adblock": { "on": self.settings.adblock, "blocked": active.blocked },
            "update": self.update_badge(),
            "downloads": { "active": self.downloads.active(), "session": self.downloads.session_count },
            "closedCount": w.closed.len(),
            "engine": search::engine_name(&self.settings),
        })
        .to_string();
        let title =
            if w.private { format!("{} - Chai (Private)", active.title) } else { format!("{} - Chai", active.title) };
        let w = &mut self.windows[wi];
        if msg != w.last_state {
            let _ = w.chrome.evaluate_script(&format!("window.chai && chai.recv({msg})"));
            w.last_state = msg;
        }
        if w.window.title() != title {
            w.window.set_title(&title);
        }
    }

    pub fn push_all(&mut self) {
        for wi in 0..self.windows.len() {
            self.push_state(wi);
        }
    }

    pub fn broadcast_pages(&self, name: &str, data: &Value) {
        let js = format!("window.__chaiEvent && __chaiEvent({}, {data})", json!(name));
        for w in &self.windows {
            for t in &w.tabs {
                if let (true, Some(wv)) = (urls::is_internal(&t.url), &t.webview) {
                    let _ = wv.evaluate_script(&js);
                }
            }
        }
    }

    pub fn bookmarks_changed(&mut self) {
        self.schedule_flush();
        let data = json!({ "items": self.bookmarks.items, "folders": self.bookmarks.folders() });
        self.broadcast_pages("bookmarks", &data);
        self.send_bookmarks(None);
        self.push_all();
    }

    pub fn downloads_changed(&mut self) {
        self.schedule_flush();
        let data = json!({ "items": self.downloads.items });
        self.broadcast_pages("downloads", &data);
        self.push_all();
    }

    pub fn apply_settings_patch(&mut self, patch: &Value) {
        let old = self.settings.clone();
        if !self.settings.apply_patch(patch) {
            return;
        }
        self.settings_dirty = true;
        self.schedule_flush();
        if let Ok(mut d) = self.download_dir.write() {
            *d = custom_download_dir(&self.settings);
        }
        let s = self.settings.clone();
        let layout_changed = old.tab_layout != s.tab_layout
            || old.sidebar_side != s.sidebar_side
            || old.sidebar_collapsed != s.sidebar_collapsed
            || old.density != s.density
            || (old.ui_scale - s.ui_scale).abs() > 1e-6;
        let scale_changed = (old.ui_scale - s.ui_scale).abs() > 1e-6;
        let flags_changed =
            old.block_popups != s.block_popups || old.tab_layout != s.tab_layout || old.adblock != s.adblock;
        self.adblock_on.store(s.adblock, Ordering::Relaxed);
        if old.auto_update != s.auto_update {
            self.auto_update_changed();
        }
        if s.voice_enabled && (!old.voice_enabled || old.voice_model != s.voice_model) {
            self.voice_ensure_model();
        }
        if old.voice_enabled && !s.voice_enabled {
            self.voice_cancel();
        }
        if old.voice_enabled != s.voice_enabled
            || old.voice_model != s.voice_model
            || old.voice_hotkey != s.voice_hotkey
        {
            let data = self.voice_status_json();
            self.broadcast_pages("voice", &data);
        }
        if old.usage_stats != s.usage_stats {
            if s.usage_stats && crate::analytics::available() {
                self.analytics_at = Some(Instant::now() + Duration::from_secs(5));
            } else {
                self.analytics_at = None;
                crate::analytics::forget();
            }
        }
        let flags_js = tabs::live_flags_js(&s, &self.page_token);
        let theme_changed = old.theme != s.theme;
        let zoom_changed = (old.default_zoom - s.default_zoom).abs() > 1e-6;
        let msg = json!({ "type": "settings", "settings": s });
        for w in &mut self.windows {
            w.hide_popup();
            if layout_changed {
                w.insets = Insets::guess(&s);
                w.relayout();
            }
            if theme_changed {
                w.window.set_theme(tao_theme(&s));
            }
            if scale_changed {
                let _ = w.chrome.zoom(s.ui_scale);
            }
            w.send(&msg);
            for t in &mut w.tabs {
                if zoom_changed && (t.zoom - old.default_zoom).abs() < 1e-6 {
                    t.zoom = s.default_zoom;
                    if let Some(wv) = &t.webview {
                        let _ = wv.zoom(t.zoom);
                    }
                }
                let Some(wv) = &t.webview else { continue };
                if theme_changed {
                    platform::set_page_theme(wv, s.is_dark_preferred());
                }
                if flags_changed {
                    let _ = wv.evaluate_script(&flags_js);
                    platform::add_document_script(wv, &flags_js);
                }
            }
        }
        if old.transparent_background != s.transparent_background || theme_changed {
            for wi in 0..self.windows.len() {
                self.apply_glass(wi);
            }
        }
        if old.keep_signed_in && !s.keep_signed_in {
            crate::signin::forget();
        }
        if old.tracking_protection != s.tracking_protection || old.save_passwords != s.save_passwords {
            for wi in 0..self.windows.len() {
                self.apply_profile(wi);
            }
        }
        self.broadcast_pages("settings", &json!(s));
        for w in &mut self.windows {
            w.last_state.clear();
        }
        self.push_all();
    }

    pub fn quick_command(&mut self, target: &EventLoopWindowTarget<UserEvent>, wi: usize) {
        let w = &self.windows[wi];
        let (ww, wh) = w.size();
        let k = self.settings.ui_scale;
        let width = (ww / k - 48.0).clamp(340.0, 760.0);
        let height = (wh / k - 110.0).clamp(240.0, 500.0);
        let current = w.tabs.get(w.active).map(|t| t.id);
        let tabs: Vec<Value> = self
            .windows
            .iter()
            .enumerate()
            .filter(|(j, o)| if w.private { *j == wi } else { !o.private })
            .flat_map(|(j, o)| {
                o.tabs.iter().map(move |t| {
                    json!({
                        "id": t.id, "title": t.title, "url": urls::display(&t.url), "favicon": t.favicon,
                        "current": Some(t.id) == current, "here": j == wi,
                    })
                })
            })
            .collect();
        let history: Vec<Value> = if w.private {
            Vec::new()
        } else {
            self.history.recent(1500).into_iter().map(|e| json!({ "url": e.url, "title": e.title })).collect()
        };
        let bookmarks: Vec<Value> =
            self.bookmarks.items.iter().map(|b| json!({ "id": b.id, "title": b.title, "url": b.url })).collect();
        let s = &self.settings;
        let payload = json!({
            "kind": "command", "width": width, "height": height,
            "tabs": tabs, "bookmarks": bookmarks, "history": history,
            "engine": search::engine_name(s),
            "state": {
                "theme": s.theme, "vertical": s.tab_layout == "vertical", "adblock": s.adblock,
                "transparent": s.transparent_background, "closed": w.closed.len(),
                "private": w.private, "ghost": w.ghost,
            },
        });
        let rect = UiRect { x: (ww / k - width) / 2.0, y: (wh / k * 0.11).clamp(36.0, 120.0), w: width, h: 0.0 };
        self.open_popup(target, wi, PopupKind::Command, rect, false, payload);
    }

    pub fn profile_view(&self) -> Option<&wry::WebView> {
        self.windows.iter().find(|w| !w.private).map(|w| &w.chrome)
    }

    pub fn ext_callback(&self, tab: u64, call: u64, op: crate::events::ExtOp) -> platform::ExtDone {
        let p = self.proxy.clone();
        Box::new(move |result| {
            let _ = p.send_event(UserEvent::ExtensionDone { tab, call, op, result });
        })
    }

    pub fn extensions_json(&self) -> Value {
        let installed: Vec<Value> = self
            .extensions
            .items
            .iter()
            .map(|e| {
                let mut v = json!(e);
                v["iconUrl"] = json!(e.icon.as_ref().map(|_| format!("/exticon/{}", e.id)));
                v
            })
            .collect();
        json!({ "catalog": crate::extensions::CATALOG, "installed": installed, "supported": cfg!(windows) })
    }

    pub fn extensions_panel(&self) -> Value {
        json!({ "kind": "extensions", "width": 320, "items": self.extensions_json()["installed"] })
    }

    fn extensions_changed(&mut self) {
        self.schedule_flush();
        let data = self.extensions_json();
        self.broadcast_pages("extensions", &data);
        let panel = self.extensions_panel();
        for w in &mut self.windows {
            if let Some(p) = w.popup.as_mut().filter(|p| p.kind == Some(PopupKind::Extensions)) {
                p.eval(format!("popup.render({panel})"));
            }
        }
    }

    pub fn open_extension_page(&mut self, wi: usize, id: &str, which: &str) -> Result<(), String> {
        let e = self.extensions.get(id).ok_or("That extension isn't installed.")?;
        let page = if which == "options" { e.options.clone() } else { e.popup.clone() };
        let page = page.ok_or("This extension doesn't have that page.")?;
        if e.engine_id.is_empty() {
            return Err("The extension hasn't finished loading.".into());
        }
        let url = format!("chrome-extension://{}/{}", e.engine_id, page);
        let at = self.windows[wi].active + 1;
        self.new_tab(wi, Some(url), true, Some(at));
        Ok(())
    }

    fn on_extension_downloaded(&mut self, tab: u64, call: u64, result: Result<crate::extensions::Installed, String>) {
        use crate::extensions::{extensions_dir, folder};
        let info = match result {
            Ok(i) => i,
            Err(e) => return crate::api::reply(self, tab, call, Err(e)),
        };
        if let Some(icon) = &info.icon {
            let dir = extensions_dir().join("icons");
            let _ = std::fs::create_dir_all(&dir);
            let _ = std::fs::copy(folder(&info.id).join(icon), dir.join(format!("{}.png", info.id)));
        }
        let path = folder(&info.id);
        let done = self.ext_callback(tab, call, crate::events::ExtOp::Add(info));
        match self.profile_view() {
            Some(wv) => platform::add_extension(wv, &path, done),
            None => done(Err("Open a regular (non-private) window to add extensions.".into())),
        }
    }

    fn on_extension_done(&mut self, tab: u64, call: u64, op: crate::events::ExtOp, result: Result<String, String>) {
        use crate::{events::ExtOp, extensions::*};
        let reply = match (op, result) {
            (ExtOp::Add(mut info), Ok(engine_id)) => {
                info.engine_id = engine_id;
                info.enabled = true;
                let v = json!(info);
                self.extensions.upsert(info);
                Ok(v)
            }
            (ExtOp::Add(info), Err(e)) => {
                let _ = std::fs::remove_dir_all(folder(&info.id));
                Err(format!("Chai's engine couldn't load {}: {e}", info.name))
            }
            (ExtOp::Remove(id), Ok(_)) => {
                self.extensions.remove(&id);
                let _ = std::fs::remove_dir_all(folder(&id));
                let _ = std::fs::remove_file(extensions_dir().join("icons").join(format!("{id}.png")));
                Ok(Value::Null)
            }
            (ExtOp::Enable(id, on), Ok(_)) => {
                if let Some(e) = self.extensions.items.iter_mut().find(|e| e.id == id) {
                    e.enabled = on;
                    self.extensions.dirty = true;
                }
                Ok(Value::Null)
            }
            (_, Err(e)) => Err(e),
        };
        self.extensions_changed();
        if tab != 0 {
            crate::api::reply(self, tab, call, reply);
        }
    }

    fn apply_import(&mut self, data: crate::import::Imported) -> Value {
        let mut bookmarks = 0;
        for (title, url, folder) in &data.bookmarks {
            if self.bookmarks.find_by_url(url).is_none() {
                self.bookmarks.add(title, url, folder);
                bookmarks += 1;
            }
        }
        let history = if data.history.is_empty() { 0 } else { self.history.import(data.history) };
        let sites = match self.windows.iter().find(|w| !w.private) {
            Some(w) if !data.cookies.is_empty() => crate::signin::import(&w.chrome, &data.cookies),
            _ => 0,
        };
        let mut passwords = 0;
        for (url, user, pass) in &data.passwords {
            if self.passwords.add(url, user, pass, &data.source).is_ok() {
                passwords += 1;
            }
        }
        let mut patch = serde_json::Map::new();
        let mut changed = Vec::new();
        if let Some(h) = data.homepage {
            patch.insert("homepage".into(), json!(h));
            changed.push("home page");
        }
        if let Some(s) = data.startup {
            patch.insert("startup".into(), json!(s));
            changed.push("startup behavior");
        }
        if let Some((engine, custom)) = data.search {
            patch.insert("searchEngine".into(), json!(engine));
            if !custom.is_empty() {
                patch.insert("customSearchUrl".into(), json!(custom));
            }
            changed.push("search engine");
        }
        if !patch.is_empty() {
            self.apply_settings_patch(&Value::Object(patch));
        }
        if bookmarks > 0 {
            self.bookmarks_changed();
        }
        self.schedule_flush();
        self.broadcast_pages("history", &Value::Null);
        json!({ "source": data.source, "bookmarks": bookmarks, "history": history, "passwords": passwords, "sites": sites, "settings": changed, "notes": data.notes })
    }

    pub fn open_popup(
        &mut self,
        target: &EventLoopWindowTarget<UserEvent>,
        wi: usize,
        kind: PopupKind,
        rect: UiRect,
        align_right: bool,
        mut payload: Value,
    ) {
        if self.windows[wi].popup.is_none() {
            let App { windows, ctx, proxy, .. } = self;
            let w = &mut windows[wi];
            match Popup::new(target, &w.window, ctx, proxy, w.id) {
                Ok(p) => w.popup = Some(p),
                Err(e) => {
                    eprintln!("chai: could not create popup: {e}");
                    return;
                }
            }
        }
        let s = &self.settings;
        let w = &mut self.windows[wi];
        payload["look"] = json!({
            "theme": s.theme, "accent": s.accent, "density": s.density, "fontFamily": s.font_family,
            "fontSize": s.font_size, "animations": s.animations, "private": w.private, "ghost": w.ghost,
        });
        let scale = w.window.scale_factor();
        let zoom = s.ui_scale;
        let rect = UiRect { x: rect.x * zoom, y: rect.y * zoom, w: rect.w * zoom, h: rect.h * zoom };
        let pos = w.window.inner_position().unwrap_or(PhysicalPosition::new(0, 0));
        let (ox, oy) = w.chrome_origin();
        let monitor = w.window.current_monitor().map(|m| {
            let (p, sz) = (m.position(), m.size());
            (p.x as f64, p.y as f64, sz.width as f64, sz.height as f64)
        });
        let anchor = Anchor {
            x: pos.x as f64 + (ox + rect.x) * scale,
            zoom,
            y: pos.y as f64 + (oy + rect.y) * scale,
            w: rect.w * scale,
            h: rect.h * scale,
            scale,
            align_right,
            monitor,
        };
        let name = match kind {
            PopupKind::Menu => "menu",
            PopupKind::TabMenu(_) => "tabmenu",
            PopupKind::Suggest => "suggest",
            PopupKind::Bookmark(_) => "bookmark",
            PopupKind::Extensions => "extensions",
            PopupKind::Command => "command",
            PopupKind::Voice => "voice",
        };
        if let Some(p) = w.popup.as_mut() {
            p.open(kind, anchor, &payload);
        }
        w.send(&json!({ "type": "popup", "kind": name }));
    }

    pub fn suggest(&mut self, target: &EventLoopWindowTarget<UserEvent>, wi: usize, text: &str, rect: UiRect) {
        if text.trim().is_empty() {
            self.windows[wi].hide_popup();
            return;
        }
        let list = omnibox::suggest(text, &self.settings, &self.history, &self.bookmarks);
        let payload = json!({
            "kind": "suggest", "items": list, "selected": null, "width": rect.w.max(380.0),
            "engine": search::engine_name(&self.settings),
        });
        let w = &mut self.windows[wi];
        w.suggestions = list;
        w.suggest_sel = None;
        w.suggest_text = text.to_string();
        self.open_popup(target, wi, PopupKind::Suggest, rect, false, payload);
    }

    pub fn suggest_move(&mut self, wi: usize, delta: i64) {
        let w = &mut self.windows[wi];
        let n = w.suggestions.len();
        if n == 0 {
            return;
        }
        let sel = match (w.suggest_sel, delta > 0) {
            (None, true) => Some(0),
            (None, false) => Some(n - 1),
            (Some(i), true) => (i + 1 < n).then_some(i + 1),
            (Some(i), false) => i.checked_sub(1),
        };
        w.suggest_sel = sel;
        let fill = sel.map(|i| w.suggestions[i].fill.clone()).unwrap_or_else(|| w.suggest_text.clone());
        w.send(&json!({ "type": "suggestFill", "text": fill }));
        let index = sel.map(|i| i as i64).unwrap_or(-1);
        if let Some(p) = w.popup.as_mut() {
            p.eval(format!("popup.select({index})"));
        }
    }

    pub fn menu_payload(&self, wi: usize) -> Value {
        let w = &self.windows[wi];
        let zoom = (w.tabs[w.active].zoom * 100.0).round();
        let mut items = vec![
            json!({"id": "newTab", "label": "New tab", "shortcut": "Ctrl+T", "icon": "plus"}),
            json!({"id": "newWindow", "label": "New window", "shortcut": "Ctrl+N", "icon": "window"}),
            json!({"id": "privateWindow", "label": "New private window", "shortcut": "Ctrl+Shift+N", "icon": "private"}),
            json!({"id": "ghostWindow", "label": "New Ghost window", "shortcut": "Ctrl+Shift+G", "icon": "ghost"}),
            json!({"id": "reopenTab", "label": "Reopen closed tab", "shortcut": "Ctrl+Shift+T", "icon": "undo",
                   "disabled": w.closed.is_empty()}),
            json!({"type": "sep"}),
            json!({"id": "history", "label": "History", "shortcut": "Ctrl+H", "icon": "history"}),
            json!({"id": "bookmarks", "label": "Bookmarks", "shortcut": "Ctrl+Shift+O", "icon": "bookmark"}),
            json!({"id": "downloads", "label": "Downloads", "shortcut": "Ctrl+J", "icon": "download"}),
            json!({"id": "extensions", "label": "Extensions", "icon": "puzzle"}),
            json!({"type": "sep"}),
            json!({"type": "zoom", "value": zoom}),
            json!({"id": "print", "label": "Print…", "shortcut": "Ctrl+P", "icon": "print"}),
        ];
        if self.settings.devtools {
            items.push(json!({"id": "devtools", "label": "Developer tools", "shortcut": "F12", "icon": "code"}));
        }
        items.extend([
            json!({"type": "sep"}),
            json!({"id": "settings", "label": "Settings", "shortcut": "Ctrl+,", "icon": "settings"}),
            json!({"id": "discord", "label": "Join our Discord", "icon": "chat"}),
            json!({"id": "closeWindow", "label": "Close window", "icon": "close"}),
        ]);
        json!({ "kind": "menu", "width": 272, "items": items })
    }

    pub fn tab_menu_payload(&self, wi: usize, tab: u64) -> Value {
        let w = &self.windows[wi];
        let ti = w.tab_index(tab).unwrap_or(0);
        let vertical = self.settings.tab_layout == "vertical";
        json!({ "kind": "menu", "width": 248, "items": [
            {"id": "newTabRight", "label": "New tab to the right", "icon": "plus"},
            {"type": "sep"},
            {"id": "reloadTab", "label": "Reload", "icon": "reload"},
            {"id": "duplicateTab", "label": "Duplicate", "icon": "copy"},
            {"type": "sep"},
            {"id": "closeTab", "label": "Close tab", "shortcut": "Ctrl+W", "icon": "close"},
            {"id": "closeOtherTabs", "label": "Close other tabs", "disabled": w.tabs.len() < 2},
            {"id": "closeTabsRight", "label": if vertical { "Close tabs below" } else { "Close tabs to the right" },
             "disabled": ti + 1 >= w.tabs.len()},
            {"type": "sep"},
            {"id": "reopenTab", "label": "Reopen closed tab", "shortcut": "Ctrl+Shift+T", "icon": "undo",
             "disabled": w.closed.is_empty()},
            {"type": "sep"},
            {"id": "toggleTabLayout", "label": if vertical { "Use horizontal tabs" } else { "Use vertical tabs" },
             "icon": "sidebar"},
        ]})
    }

    pub fn bookmark_popup(&mut self, target: &EventLoopWindowTarget<UserEvent>, wi: usize, rect: UiRect) {
        let w = &self.windows[wi];
        let t = &w.tabs[w.active];
        if !(urls::is_web(&t.url) || t.url.starts_with("file:")) {
            return;
        }
        let (url, title) = (t.url.clone(), t.title.clone());
        let (id, is_new) = match self.bookmarks.find_by_url(&url) {
            Some(b) => (b.id, false),
            None => (self.bookmarks.add(&title, &url, DEFAULT_FOLDER), true),
        };
        let Some(b) = self.bookmarks.get(id).cloned() else { return };
        let payload = json!({
            "kind": "bookmark", "width": 320, "id": id, "title": b.title, "folder": b.folder,
            "folders": self.bookmarks.folders(), "isNew": is_new,
        });
        if is_new {
            self.bookmarks_changed();
        }
        self.open_popup(target, wi, PopupKind::Bookmark(id), rect, true, payload);
    }

    pub fn on_engine_event(&mut self, ev: UserEvent, target: &EventLoopWindowTarget<UserEvent>) {
        match ev {
            UserEvent::Ipc { source, url, body } => commands::handle_ipc(self, target, source, &url, &body),
            UserEvent::TabTitle { tab, title } => {
                let Some((wi, ti)) = self.find_tab(tab) else { return };
                let private = self.windows[wi].private;
                let t = &mut self.windows[wi].tabs[ti];
                let title = title.trim();
                t.title =
                    if title.is_empty() { urls::fallback_title(&t.url) } else { title.chars().take(400).collect() };
                if !private && urls::is_web(&t.url) {
                    let (u, ti_title) = (t.url.clone(), t.title.clone());
                    self.history.update_title(&u, &ti_title);
                }
                self.push_state(wi);
            }
            UserEvent::TabNavigating { tab, url } => {
                let Some((wi, ti)) = self.find_tab(tab) else { return };
                let dark = self.is_dark(wi);
                let glass = self.settings.transparent_background;
                let t = &mut self.windows[wi].tabs[ti];
                if url != t.url && !url.is_empty() && url != "about:blank" {
                    t.url = url;
                    t.favicon.clear();
                }
                t.loading = true;
                t.blocked_popup = None;
                t.blocked = 0;
                if let Some(wv) = &t.webview {
                    let _ = wv.set_background_color(tabs::page_background(&t.url, dark, glass));
                }
                self.push_state(wi);
            }
            UserEvent::TabLoad { tab, finished, url } => {
                let Some((wi, ti)) = self.find_tab(tab) else { return };
                let private = self.windows[wi].private;
                let t = &mut self.windows[wi].tabs[ti];
                if !url.is_empty() && url != "about:blank" {
                    t.url = url;
                }
                t.loading = !finished;
                if let Some(wv) = &t.webview {
                    t.can_back = wv.can_go_back().unwrap_or(false);
                    t.can_forward = wv.can_go_forward().unwrap_or(false);
                }
                if finished {
                    if t.favicon.is_empty() && urls::is_web(&t.url) {
                        let scheme = if t.url.starts_with("http://") { "http" } else { "https" };
                        t.favicon = format!("{scheme}://{}/favicon.ico", urls::host(&t.url));
                    }
                    if t.title.is_empty() {
                        t.title = urls::fallback_title(&t.url);
                    }
                    if !private && urls::is_web(&t.url) {
                        let (u, ti_title) = (t.url.clone(), t.title.clone());
                        self.history.record(&u, &ti_title);
                        self.schedule_flush();
                    }
                    self.mark_session();
                }
                self.push_state(wi);
            }
            UserEvent::TabFullscreen { tab, on } => {
                let Some((wi, ti)) = self.find_tab(tab) else { return };
                let w = &mut self.windows[wi];
                if on && ti == w.active {
                    w.set_fullscreen(Some(tab));
                } else if !on && w.fullscreen == Some(tab) {
                    w.set_fullscreen(None);
                }
            }
            UserEvent::AdBlocked { tab } => {
                let Some((wi, ti)) = self.find_tab(tab) else { return };
                let w = &mut self.windows[wi];
                w.tabs[ti].blocked = w.tabs[ti].blocked.saturating_add(1);
                if w.active == ti {
                    self.push_state(wi);
                }
            }
            UserEvent::TabNewWindow { tab, url } => {
                let Some((wi, ti)) = self.find_tab(tab) else { return };
                if !url.is_empty() {
                    self.new_tab(wi, Some(url), true, Some(ti + 1));
                }
            }
            UserEvent::DownloadStarted { url, path, tab } => {
                if self.find_tab(tab).is_some_and(|(wi, _)| self.windows[wi].ghost) {
                    return;
                }
                self.downloads.started(&url, &path);
                self.downloads_changed();
                if self.settings.open_downloads_on_start {
                    let wi = self.find_window(self.last_focused).unwrap_or(0);
                    if wi < self.windows.len() {
                        self.open_page(wi, "downloads");
                    }
                }
            }
            UserEvent::ExtensionDownloaded { tab, call, result } => self.on_extension_downloaded(tab, call, result),
            UserEvent::ExtensionDone { tab, call, op, result } => self.on_extension_done(tab, call, op, result),
            UserEvent::Update { status, done } => self.on_update_event(status, done),
            UserEvent::OpenFromOs { urls } => self.open_from_os(target, urls),
            UserEvent::Voice(e) => self.on_voice_event(target, e),
            UserEvent::ImportDone { tab, call, result } => {
                let result = result.map(|data| self.apply_import(data));
                crate::api::reply(self, tab, call, result);
            }
            UserEvent::DownloadFinished { url, path, ok } => {
                self.downloads.finished(&url, path.as_deref(), ok);
                self.downloads_changed();
            }
        }
    }
}

fn initial_update_status(launch: &crate::updater::Launch) -> crate::updater::Status {
    use crate::updater::{self, Status};
    if let Some(reason) = updater::disabled_reason() {
        return Status::Disabled { reason: reason.into() };
    }
    if let Some(e) = &launch.install_error {
        return Status::Error { message: e.clone() };
    }
    match updater::pending() {
        Some(p) => Status::Ready { version: p.manifest.version, notes: p.manifest.notes },
        None => Status::Idle,
    }
}

impl App {
    pub fn check_for_updates(&mut self) {
        use crate::updater::{self, Status};
        if let Some(reason) = updater::disabled_reason() {
            self.update_status = Status::Disabled { reason: reason.into() };
            return;
        }
        if self.update_busy {
            return;
        }
        self.update_busy = true;
        self.set_update_status(Status::Checking);
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            let progress = proxy.clone();
            let report = move |status| {
                let _ = progress.send_event(UserEvent::Update { status, done: false });
            };
            let status = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| updater::check(&report)))
                .unwrap_or_else(|_| Status::Error { message: "The update check stopped unexpectedly.".into() });
            let _ = proxy.send_event(UserEvent::Update { status, done: true });
        });
    }

    pub fn on_update_event(&mut self, status: crate::updater::Status, done: bool) {
        if done {
            self.update_busy = false;
            if self.settings.auto_update {
                self.update_check_at = Some(Instant::now() + crate::updater::RECHECK);
            }
        }
        self.set_update_status(status);
    }

    fn set_update_status(&mut self, status: crate::updater::Status) {
        self.update_status = status;
        let data = self.update_json();
        self.broadcast_pages("update", &data);
        self.push_all();
    }

    pub fn update_json(&self) -> Value {
        json!({
            "status": self.update_status,
            "version": crate::updater::VERSION,
            "auto": self.settings.auto_update,
            "updatedFrom": self.launch.updated_from,
            "repo": crate::updater::config().repo,
        })
    }

    fn update_badge(&self) -> Value {
        match &self.update_status {
            crate::updater::Status::Ready { version, .. } => json!({ "ready": true, "version": version }),
            _ => json!({
                "ready": false,
                "updatedTo": self.launch.updated_from.as_ref().map(|_| crate::updater::VERSION),
            }),
        }
    }

    pub fn update_seen(&mut self) {
        if self.launch.updated_from.take().is_some() {
            self.push_all();
        }
    }

    pub fn request_update_restart(&mut self) {
        self.update_restart_requested = true;
    }

    fn restart_to_update(&mut self) {
        if crate::updater::pending().is_none() {
            self.set_update_status(crate::updater::Status::Error {
                message: "The downloaded update is missing. Check for updates again.".into(),
            });
            return;
        }
        self.save_session();
        if let Some(w) = self.windows.iter().find(|w| !w.private) {
            if self.settings.keep_signed_in {
                crate::signin::save(&w.chrome);
            } else {
                crate::signin::forget();
            }
        }
        self.relaunch_after_update = true;
        for w in &self.windows {
            w.window.set_visible(false);
        }
        self.windows.clear();
    }

    pub fn auto_update_changed(&mut self) {
        self.update_check_at = (self.settings.auto_update && crate::updater::disabled_reason().is_none())
            .then(|| Instant::now() + Duration::from_secs(2));
        let data = self.update_json();
        self.broadcast_pages("update", &data);
    }
}

impl App {
    pub fn open_from_os(&mut self, target: &EventLoopWindowTarget<UserEvent>, urls: Vec<String>) {
        let regular = |w: &BrowserWindow| !w.private;
        let wi = self
            .windows
            .iter()
            .position(|w| w.id == self.last_focused && regular(w))
            .or_else(|| self.windows.iter().rposition(regular));
        match (wi, urls.is_empty()) {
            (_, true) => {
                let url = if self.settings.startup == "homepage" { self.home_url() } else { urls::internal("newtab") };
                self.open_window(target, WinMode::Normal, vec![(url, String::new())], 0);
            }
            (None, false) => {
                let tabs = urls.into_iter().map(|u| (u, String::new())).collect();
                self.open_window(target, WinMode::Normal, tabs, 0);
            }
            (Some(wi), false) => {
                for url in urls {
                    self.new_tab(wi, Some(url), true, None);
                }
                let w = &self.windows[wi].window;
                w.set_minimized(false);
                w.set_visible(true);
                w.set_focus();
            }
        }
    }

    pub fn refresh_default_browser(&mut self) {
        let now = crate::default_browser::is_default();
        if now != self.is_default_browser {
            self.is_default_browser = now;
            let data = self.default_browser_json();
            self.broadcast_pages("defaultBrowser", &data);
        }
    }

    pub fn default_browser_json(&self) -> Value {
        json!({ "supported": crate::default_browser::supported(), "isDefault": self.is_default_browser })
    }

    pub fn make_default_browser(&mut self) -> Result<(), String> {
        crate::default_browser::ask_windows()
    }
}

impl App {
    fn check_popup_focus(&mut self, now: Instant) {
        let mut recheck: Option<Instant> = None;
        for w in &mut self.windows {
            let Some(p) = w.popup.as_ref() else { continue };
            if !p.visible {
                continue;
            }
            let popup_active = crate::platform::is_foreground(&p.window);
            let window_active = crate::platform::is_foreground(&w.window);
            let close = if p.kind == Some(PopupKind::Voice) {
                false
            } else if p.kind.is_some_and(PopupKind::takes_focus) {
                match p.shown_at.map(|t| t + crate::popup::FOCUS_GRACE) {
                    _ if popup_active => false,
                    Some(grace_end) if now < grace_end => {
                        recheck = Some(recheck.map_or(grace_end, |r| r.min(grace_end)));
                        false
                    }
                    _ => true,
                }
            } else {
                !popup_active && !window_active
            };
            if close {
                w.hide_popup();
            }
        }
        if let Some(t) = recheck {
            self.blur_check_at = Some(self.blur_check_at.map_or(t, |b| b.min(t)));
        }
    }
}

impl App {
    pub fn send_bookmarks(&self, wi: Option<usize>) {
        let items: Vec<Value> = self
            .bookmarks
            .items
            .iter()
            .map(|b| json!({ "id": b.id, "title": b.title, "url": b.url, "folder": b.folder, "icon": b.icon }))
            .collect();
        let msg = json!({ "type": "bookmarks", "items": items, "defaultFolder": crate::bookmarks::DEFAULT_FOLDER });
        for (i, w) in self.windows.iter().enumerate() {
            if wi.is_none_or(|x| x == i) {
                w.send(&msg);
            }
        }
    }

    fn bookmark_entry(&self, b: &crate::bookmarks::Bookmark, private: bool) -> Value {
        let mut e = json!({ "id": format!("bm:{}", b.id), "label": b.title, "icon": "globe" });
        if !private
            && (b.icon.starts_with("https://") || b.icon.starts_with("http://") || b.icon.starts_with("data:image"))
        {
            e["img"] = json!(b.icon);
        }
        e
    }

    pub fn bookmark_folder_menu(&self, wi: usize, folder: Option<&str>) -> Value {
        let private = self.windows[wi].private;
        let mut items = Vec::new();
        match folder {
            Some(f) => {
                let list: Vec<_> = self.bookmarks.items.iter().filter(|b| b.folder == f).collect();
                items.extend(list.iter().map(|b| self.bookmark_entry(b, private)));
                if list.len() > 1 {
                    items.push(json!({"type": "sep"}));
                    items.push(json!({"id": format!("bmOpenAll:{f}"), "label": format!("Open all {} in new tabs", list.len()), "icon": "tabs"}));
                }
            }
            None => {
                for f in self.bookmarks.folders() {
                    let list: Vec<_> = self.bookmarks.items.iter().filter(|b| b.folder == f).collect();
                    if list.is_empty() {
                        continue;
                    }
                    items.push(json!({"type": "header", "label": f}));
                    items.extend(list.iter().map(|b| self.bookmark_entry(b, private)));
                }
                if !items.is_empty() {
                    items.push(json!({"type": "sep"}));
                }
                items.push(json!({"id": "bookmarks", "label": "Manage bookmarks", "shortcut": "Ctrl+Shift+O", "icon": "bookmark"}));
            }
        }
        if items.is_empty() {
            items.push(json!({"id": "bookmarks", "label": "This folder is empty", "disabled": true}));
        }
        json!({ "kind": "menu", "width": 280, "items": items })
    }

    pub fn bookmark_list_menu(&self, wi: usize, ids: &[u64]) -> Value {
        let private = self.windows[wi].private;
        let items: Vec<Value> =
            ids.iter().filter_map(|id| self.bookmarks.get(*id)).map(|b| self.bookmark_entry(b, private)).collect();
        json!({ "kind": "menu", "width": 280, "items": items })
    }

    pub fn bookmark_item_menu(&self, id: u64) -> Value {
        json!({ "kind": "menu", "width": 248, "items": [
            {"id": format!("bmTab:{id}"), "label": "Open in new tab", "icon": "plus"},
            {"id": format!("bmWindow:{id}"), "label": "Open in new window", "icon": "window"},
            {"id": format!("bmPrivate:{id}"), "label": "Open in private window", "icon": "private"},
            {"type": "sep"},
            {"id": format!("bmEdit:{id}"), "label": "Edit…", "icon": "edit"},
            {"id": format!("bmDelete:{id}"), "label": "Delete", "icon": "trash"},
            {"type": "sep"},
            {"id": "toggleBookmarksBar", "label": "Hide bookmarks bar", "shortcut": "Ctrl+Shift+B", "icon": "star"},
        ]})
    }

    pub fn bookmarks_bar_menu(&self) -> Value {
        json!({ "kind": "menu", "width": 248, "items": [
            {"id": "bookmarks", "label": "Manage bookmarks", "shortcut": "Ctrl+Shift+O", "icon": "bookmark"},
            {"id": "importData", "label": "Import bookmarks…", "icon": "import"},
            {"type": "sep"},
            {"id": "toggleBookmarksBar", "label": "Hide bookmarks bar", "shortcut": "Ctrl+Shift+B", "icon": "star"},
        ]})
    }

    pub fn bookmark_action(&mut self, target: &EventLoopWindowTarget<UserEvent>, wi: usize, op: &str, arg: &str) {
        if op == "bmOpenAll" {
            let urls: Vec<String> =
                self.bookmarks.items.iter().filter(|b| b.folder == arg).map(|b| b.url.clone()).take(50).collect();
            for (n, url) in urls.into_iter().enumerate() {
                self.new_tab(wi, Some(url), n == 0, None);
            }
            return;
        }
        let Some(b) = arg.parse::<u64>().ok().and_then(|id| self.bookmarks.get(id)) else { return };
        let (id, url) = (b.id, b.url.clone());
        match op {
            "bm" => {
                let ti = self.windows[wi].active;
                self.load_url(wi, ti, url);
                self.windows[wi].window.set_focus();
            }
            "bmTab" => {
                let at = self.windows[wi].active + 1;
                self.new_tab(wi, Some(url), true, Some(at));
            }
            "bmWindow" => {
                self.open_window(target, WinMode::Normal, vec![(url, String::new())], 0);
            }
            "bmPrivate" => {
                self.open_window(target, WinMode::Private, vec![(url, String::new())], 0);
            }
            "bmEdit" => self.open_page(wi, "bookmarks"),
            "bmDelete" if self.bookmarks.remove(id) => self.bookmarks_changed(),
            _ => {}
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum VoiceTarget {
    Tab(u64),
    Address,
}

pub struct VoiceSession {
    id: u64,
    window: u64,
    target: VoiceTarget,
    recorder: Option<crate::voice::audio::Recorder>,
    transcribing: bool,
}

impl App {
    fn voice_worker(&mut self) -> &crate::voice::Worker {
        self.voice_worker.get_or_insert_with(crate::voice::Worker::new)
    }

    fn window_index(&self, id: u64) -> Option<usize> {
        self.windows.iter().position(|w| w.id == id)
    }

    pub fn voice_status_json(&self) -> Value {
        let models: Vec<Value> = crate::voice::MODELS
            .iter()
            .map(|m| json!({ "id": m.id, "label": m.label, "sizeMb": m.size_mb, "downloaded": crate::voice::is_downloaded(m.id) }))
            .collect();
        json!({
            "enabled": self.settings.voice_enabled,
            "hotkey": self.settings.voice_hotkey,
            "model": self.settings.voice_model,
            "models": models,
            "download": self.voice_download.as_ref().map(|(m, r, t)| json!({ "model": m, "received": r, "total": t })),
            "error": self.voice_error,
        })
    }

    pub fn voice_ensure_model(&mut self) {
        let model = self.settings.voice_model.clone();
        if crate::voice::is_downloaded(&model) || self.voice_download.is_some() {
            return;
        }
        self.voice_error = None;
        self.voice_download = Some((model.clone(), 0, None));
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            let last = std::sync::atomic::AtomicU64::new(0);
            let progress = |received: u64, total: Option<u64>| {
                let step = total.unwrap_or(300 << 20) / 100;
                if received >= last.load(std::sync::atomic::Ordering::Relaxed) + step.max(1) || Some(received) == total
                {
                    last.store(received, std::sync::atomic::Ordering::Relaxed);
                    let _ = proxy.send_event(UserEvent::Voice(VoiceEvent::Progress {
                        model: model.clone(),
                        received,
                        total,
                    }));
                }
            };
            let result =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| crate::voice::download(&model, &progress)))
                    .unwrap_or_else(|_| Err("The download stopped unexpectedly.".into()));
            let _ = proxy.send_event(UserEvent::Voice(VoiceEvent::Downloaded { result }));
        });
        let data = self.voice_status_json();
        self.broadcast_pages("voice", &data);
    }

    pub fn voice_delete_model(&mut self, model: &str) {
        if self.voice_download.as_ref().is_some_and(|d| d.0 == model) {
            return;
        }
        self.voice_worker = None;
        crate::voice::delete(model);
        let data = self.voice_status_json();
        self.broadcast_pages("voice", &data);
    }

    fn voice_overlay(&mut self, target: &EventLoopWindowTarget<UserEvent>, wi: usize, state: Value) {
        let showing = self.windows[wi].popup.as_ref().is_some_and(|p| p.kind == Some(PopupKind::Voice));
        if showing {
            let js = format!("window.voiceUpdate && voiceUpdate({state})");
            if self.windows[wi].popup.as_ref().is_some_and(|p| p.eval_now(&js)) {
                return;
            }
        }
        let w = &self.windows[wi];
        let (ww, wh) = w.size();
        let k = self.settings.ui_scale;
        let ins = w.insets;
        let rect = UiRect { x: ins.left / k, y: wh / k - 26.0, w: (ww - ins.left - ins.right) / k, h: 0.0 };
        let mut payload = state;
        payload["kind"] = json!("voice");
        payload["width"] = json!(340);
        self.open_popup(target, wi, PopupKind::Voice, rect, false, payload);
    }

    fn voice_message(&mut self, target: &EventLoopWindowTarget<UserEvent>, wi: usize, text: &str, tone: &str) {
        self.voice_overlay(target, wi, json!({ "state": "message", "text": text, "tone": tone }));
        let secs = if tone == "ok" { 3 } else { 6 };
        self.voice_hide_at = Some((self.windows[wi].id, Instant::now() + Duration::from_secs(secs)));
    }

    fn voice_hide(&mut self, window: u64) {
        if let Some(wi) = self.window_index(window)
            && self.windows[wi].popup.as_ref().is_some_and(|p| p.kind == Some(PopupKind::Voice))
        {
            self.windows[wi].hide_popup();
        }
    }

    pub fn voice_toggle(&mut self, target: &EventLoopWindowTarget<UserEvent>, wi: usize, to: VoiceTarget) {
        if !self.settings.voice_enabled || wi >= self.windows.len() {
            return;
        }
        if let Some(v) = &self.voice {
            if v.transcribing {
                return;
            }
            if v.window == self.windows[wi].id {
                self.voice_finish(target);
            } else {
                self.voice_cancel();
            }
            return;
        }
        let model = self.settings.voice_model.clone();
        if !crate::voice::is_downloaded(&model) {
            self.voice_ensure_model();
            self.voice_notice = Some(self.windows[wi].id);
            self.voice_hide_at = None;
            let (r, t) = self.voice_download.as_ref().map(|d| (d.1, d.2)).unwrap_or((0, None));
            self.voice_overlay(target, wi, json!({ "state": "downloading", "received": r, "total": t }));
            return;
        }
        match crate::voice::audio::Recorder::start() {
            Err(e) => self.voice_message(target, wi, &e, "warn"),
            Ok(rec) => {
                self.voice_worker().preload(&model);
                self.voice_seq += 1;
                self.voice = Some(VoiceSession {
                    id: self.voice_seq,
                    window: self.windows[wi].id,
                    target: to,
                    recorder: Some(rec),
                    transcribing: false,
                });
                self.voice_hide_at = None;
                self.voice_notice = None;
                let hotkey = self.settings.voice_hotkey.clone();
                self.voice_overlay(target, wi, json!({ "state": "listening", "hotkey": hotkey }));
                self.voice_ui_at = Some(Instant::now());
            }
        }
    }

    pub fn voice_finish(&mut self, target: &EventLoopWindowTarget<UserEvent>) {
        let Some(v) = self.voice.as_mut() else { return };
        let Some(rec) = v.recorder.take() else { return };
        self.voice_ui_at = None;
        let (session, window) = (v.id, v.window);
        let (pcm, peak) = rec.finish();
        let Some(wi) = self.window_index(window) else {
            self.voice = None;
            return;
        };
        if peak < 1e-4 {
            self.voice = None;
            self.voice_message(
                target,
                wi,
                "Chai didn't hear anything. Check that your microphone isn't muted, and that Windows lets apps use it (Settings → Privacy & security → Microphone).",
                "warn",
            );
            return;
        }
        if pcm.len() < (crate::voice::audio::RATE as usize) * 2 / 5 {
            self.voice = None;
            self.voice_hide(window);
            return;
        }
        if let Some(v) = self.voice.as_mut() {
            v.transcribing = true;
        }
        self.voice_overlay(target, wi, json!({ "state": "transcribing" }));
        let proxy = self.proxy.clone();
        let model = self.settings.voice_model.clone();
        self.voice_worker().transcribe(&model, pcm, move |result| {
            let _ = proxy.send_event(UserEvent::Voice(VoiceEvent::Transcribed { session, result }));
        });
    }

    pub fn voice_cancel(&mut self) {
        self.voice_ui_at = None;
        if let Some(v) = self.voice.take() {
            self.voice_hide(v.window);
        }
    }

    fn voice_tick(&mut self, now: Instant) {
        if let Some((window, at)) = self.voice_hide_at
            && now >= at
        {
            self.voice_hide_at = None;
            if self.voice.is_none() {
                self.voice_hide(window);
            }
        }
        let Some(at) = self.voice_ui_at else { return };
        if now < at {
            return;
        }
        let Some(v) = self.voice.as_ref() else {
            self.voice_ui_at = None;
            return;
        };
        let Some(wi) = self.window_index(v.window) else {
            self.voice_cancel();
            return;
        };
        if self.windows[wi].popup.as_ref().is_none_or(|p| p.kind != Some(PopupKind::Voice)) {
            self.voice_cancel();
            return;
        }
        let Some(rec) = v.recorder.as_ref() else { return };
        if rec.seconds() as u64 >= crate::voice::audio::MAX_SECONDS {
            self.voice_ui_at = None;
            let _ = self.proxy.send_event(UserEvent::Voice(VoiceEvent::Finish));
            return;
        }
        let levels: Vec<String> = rec.levels().iter().map(|l| format!("{l:.3}")).collect();
        if let Some(p) = self.windows[wi].popup.as_ref() {
            p.eval_now(&format!("window.voiceLevels && voiceLevels([{}])", levels.join(",")));
        }
        self.voice_ui_at = Some(now + Duration::from_millis(33));
    }

    fn on_voice_event(&mut self, target: &EventLoopWindowTarget<UserEvent>, e: VoiceEvent) {
        match e {
            VoiceEvent::Progress { model, received, total } => {
                self.voice_download = Some((model, received, total));
                let data = self.voice_status_json();
                self.broadcast_pages("voice", &data);
                if let Some(wi) = self.voice_notice.and_then(|id| self.window_index(id)) {
                    self.voice_overlay(
                        target,
                        wi,
                        json!({ "state": "downloading", "received": received, "total": total }),
                    );
                }
            }
            VoiceEvent::Downloaded { result } => {
                self.voice_download = None;
                self.voice_error = result.as_ref().err().cloned();
                let data = self.voice_status_json();
                self.broadcast_pages("voice", &data);
                if let Some(wi) = self.voice_notice.take().and_then(|id| self.window_index(id)) {
                    match result {
                        Ok(()) => {
                            let text = format!(
                                "The voice model is ready. Press {} and start talking.",
                                self.settings.voice_hotkey
                            );
                            self.voice_message(target, wi, &text, "ok");
                        }
                        Err(e) => self.voice_message(target, wi, &e, "warn"),
                    }
                }
            }
            VoiceEvent::Transcribed { session, result } => {
                let Some(v) = self.voice.as_ref().filter(|v| v.id == session) else { return };
                let (window, to) = (v.window, v.target);
                let Some(wi) = self.window_index(window) else {
                    self.voice = None;
                    return;
                };
                match result {
                    Err(e) => {
                        self.voice = None;
                        self.voice_message(target, wi, &e, "warn");
                    }
                    Ok(text) if text.trim().is_empty() => {
                        self.voice = None;
                        self.voice_message(
                            target,
                            wi,
                            "Chai didn't catch any words. Try again, a little closer to the microphone.",
                            "warn",
                        );
                    }
                    Ok(text) => self.voice_type(target, wi, session, to, text),
                }
            }
            VoiceEvent::Finish => self.voice_finish(target),
            VoiceEvent::Typed { session, outcome, text } => {
                let Some(v) = self.voice.take_if(|v| v.id == session) else { return };
                let Some(wi) = self.window_index(v.window) else { return };
                if outcome == "ok" {
                    self.voice_hide(v.window);
                } else {
                    crate::platform::set_clipboard(&text);
                    self.voice_message(
                        target,
                        wi,
                        "No text box was selected, so Chai copied what you said. Press Ctrl+V to paste it.",
                        "ok",
                    );
                }
            }
        }
    }

    fn voice_type(
        &mut self,
        target: &EventLoopWindowTarget<UserEvent>,
        wi: usize,
        session: u64,
        to: VoiceTarget,
        text: String,
    ) {
        let proxy = self.proxy.clone();
        match to {
            VoiceTarget::Address => {
                self.windows[wi].send(&json!({ "type": "insertText", "text": text }));
                let _ = proxy.send_event(UserEvent::Voice(VoiceEvent::Typed { session, outcome: "ok".into(), text }));
            }
            VoiceTarget::Tab(id) => {
                let webview = self.windows[wi].tab_index(id).and_then(|ti| self.windows[wi].tabs[ti].webview.as_ref());
                let Some(webview) = webview else {
                    let _ =
                        proxy.send_event(UserEvent::Voice(VoiceEvent::Typed { session, outcome: "none".into(), text }));
                    return;
                };
                let js =
                    format!("window.__chaiType ? __chaiType({}, {}) : 'none'", json!(self.page_token), json!(text));
                let typed = text.clone();
                let sent = webview.evaluate_script_with_callback(&js, move |res| {
                    let outcome = serde_json::from_str::<String>(&res).unwrap_or_else(|_| "none".into());
                    let _ =
                        proxy.send_event(UserEvent::Voice(VoiceEvent::Typed { session, outcome, text: typed.clone() }));
                });
                if sent.is_err() {
                    let _ = self.proxy.send_event(UserEvent::Voice(VoiceEvent::Typed {
                        session,
                        outcome: "none".into(),
                        text,
                    }));
                }
                let _ = target;
            }
        }
    }
}
