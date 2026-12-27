use crate::{
    events::{Source, UserEvent},
    protocol,
    settings::Settings,
    urls,
};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, RwLock, atomic::AtomicBool},
    time::Instant,
};
use tao::{event_loop::EventLoopProxy, window::Window};
use wry::{NewWindowResponse, PageLoadEvent, Rect, WebContext, WebView, WebViewBuilder, http::Request};

pub const ZOOM_LEVELS: &[f64] = &[0.25, 0.33, 0.5, 0.67, 0.75, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0];

pub struct Tab {
    pub id: u64,
    pub webview: Option<WebView>,
    pub url: String,
    pub title: String,
    pub favicon: String,
    pub loading: bool,
    pub can_back: bool,
    pub can_forward: bool,
    pub zoom: f64,
    pub last_active: Instant,
    pub blocked_popup: Option<String>,
    pub blocked: u32,
}

impl Tab {
    pub fn new(id: u64, url: String, title: String, zoom: f64) -> Self {
        let title = if title.is_empty() { urls::fallback_title(&url) } else { title };
        Self {
            id,
            webview: None,
            url,
            title,
            favicon: String::new(),
            loading: false,
            can_back: false,
            can_forward: false,
            zoom,
            last_active: Instant::now(),
            blocked_popup: None,
            blocked: 0,
        }
    }
}

pub type SharedDir = Arc<RwLock<Option<PathBuf>>>;

pub fn page_background(url: &str, dark: bool, glass: bool) -> (u8, u8, u8, u8) {
    let internal = urls::is_internal(url) || urls::is_newtab(url);
    if internal && glass {
        return (0, 0, 0, 0);
    }
    match (internal, dark) {
        (true, true) => (26, 26, 26, 255),
        (true, false) => (242, 242, 242, 255),
        _ => (255, 255, 255, 255),
    }
}

fn unique_path(dir: &Path, name: &str) -> PathBuf {
    let candidate = dir.join(name);
    if !candidate.exists() {
        return candidate;
    }
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s.to_string(), format!(".{e}")),
        _ => (name.to_string(), String::new()),
    };
    (1..10_000).map(|n| dir.join(format!("{stem} ({n}){ext}"))).find(|p| !p.exists()).unwrap_or(candidate)
}

pub struct TabViewInit<'a> {
    pub id: u64,
    pub url: &'a str,
    pub bounds: Rect,
    pub visible: bool,
    pub private: bool,
    pub dark: bool,
    pub ghost: bool,
    pub glass: bool,
}

#[allow(clippy::too_many_arguments)]
pub fn build_webview(
    parent: &Window,
    ctx: &mut WebContext,
    proxy: &EventLoopProxy<UserEvent>,
    settings: &Settings,
    download_dir: &SharedDir,
    adblock: &Arc<AtomicBool>,
    token: &str,
    init: TabViewInit,
) -> wry::Result<WebView> {
    let tab = init.id;
    let flag = |b: bool| if b { "true" } else { "false" };
    let script = include_str!("../assets/inject.js")
        .replace("__CHAI_TOKEN__", &serde_json::json!(token).to_string())
        .replace("__CHAI_BLOCK_POPUPS__", flag(settings.block_popups))
        .replace("__CHAI_VERTICAL__", flag(settings.tab_layout == "vertical"))
        .replace("__CHAI_ADBLOCK__", flag(settings.adblock || init.ghost))
        .replace("__CHAI_VOICE_KEY__", &serde_json::json!(voice_key(settings)).to_string())
        .replace("__CHAI_GHOST__", flag(init.ghost));

    let builder = if init.ghost {
        WebViewBuilder::new_with_web_context(ctx).with_incognito(true)
    } else if init.private {
        WebViewBuilder::new().with_incognito(true)
    } else {
        WebViewBuilder::new_with_web_context(ctx)
    };

    let p = proxy.clone();
    let ipc = move |req: Request<String>| {
        let url = req.uri().to_string();
        let _ = p.send_event(UserEvent::Ipc { source: Source::Tab(tab), url, body: req.into_body() });
    };
    let p = proxy.clone();
    let title = move |title: String| {
        let _ = p.send_event(UserEvent::TabTitle { tab, title });
    };
    let p = proxy.clone();
    let load = move |ev: PageLoadEvent, url: String| {
        let finished = matches!(ev, PageLoadEvent::Finished);
        let _ = p.send_event(UserEvent::TabLoad { tab, finished, url });
    };
    let p = proxy.clone();
    let navigating = move |url: String| {
        let _ = p.send_event(UserEvent::TabNavigating { tab, url });
        true
    };
    let p = proxy.clone();
    let new_window = move |url: String, features: wry::NewWindowFeatures| {
        if features.size.is_some() {
            return NewWindowResponse::Allow;
        }
        let _ = p.send_event(UserEvent::TabNewWindow { tab, url });
        NewWindowResponse::Deny
    };
    let p = proxy.clone();
    let dir = download_dir.clone();
    let download_started = move |url: String, path: &mut PathBuf| {
        let custom = dir.read().ok().and_then(|d| d.clone());
        if let Some(custom) = custom {
            let _ = std::fs::create_dir_all(&custom);
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "download".into());
            *path = unique_path(&custom, &name);
        }
        let _ = p.send_event(UserEvent::DownloadStarted { url, path: path.clone(), tab });
        true
    };
    let p = proxy.clone();
    let download_finished = move |url: String, path: Option<PathBuf>, ok: bool| {
        let _ = p.send_event(UserEvent::DownloadFinished { url, path, ok });
    };

    let builder = builder
        .with_url(init.url)
        .with_bounds(init.bounds)
        .with_visible(init.visible)
        .with_focused(init.visible)
        .with_background_color(page_background(init.url, init.dark, init.glass))
        .with_initialization_script_for_main_only(script, true)
        .with_custom_protocol(urls::SCHEME.into(), |_, req| protocol::handle(&req))
        .with_ipc_handler(ipc)
        .with_document_title_changed_handler(title)
        .with_on_page_load_handler(load)
        .with_navigation_handler(navigating)
        .with_new_window_req_handler(new_window)
        .with_download_started_handler(download_started)
        .with_download_completed_handler(download_finished)
        .with_hotkeys_zoom(false)
        .with_clipboard(true)
        .with_devtools(settings.devtools)
        .with_general_autofill_enabled(settings.autofill && !init.ghost);

    #[cfg(windows)]
    let builder = {
        use wry::{Theme, WebViewBuilderExtWindows};
        let theme = match settings.is_dark_preferred() {
            Some(true) => Theme::Dark,
            Some(false) => Theme::Light,
            None => Theme::Auto,
        };
        builder.with_https_scheme(true).with_theme(theme).with_browser_extensions_enabled(!init.private)
    };

    let webview = builder.build_as_child(parent)?;
    let p = proxy.clone();
    crate::platform::watch_fullscreen(&webview, move |on| {
        let _ = p.send_event(UserEvent::TabFullscreen { tab, on });
    });
    let p = proxy.clone();
    let enabled = if init.ghost { Arc::new(AtomicBool::new(true)) } else { adblock.clone() };
    crate::platform::install_adblock(&webview, enabled, init.ghost, move || {
        let _ = p.send_event(UserEvent::AdBlocked { tab });
    });
    Ok(webview)
}

fn voice_key(settings: &Settings) -> &str {
    if settings.voice_enabled { &settings.voice_hotkey } else { "" }
}

pub fn live_flags_js(settings: &Settings, token: &str) -> String {
    let flags = serde_json::json!({
        "popups": settings.block_popups,
        "vertical": settings.tab_layout == "vertical",
        "adblock": settings.adblock,
        "voiceKey": voice_key(settings),
    });
    format!("window.__chaiApply && __chaiApply({}, {flags})", serde_json::json!(token))
}
