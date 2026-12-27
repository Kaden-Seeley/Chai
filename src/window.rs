use crate::{
    events::{Source, UserEvent},
    omnibox::Suggestion,
    popup::Popup,
    protocol,
    settings::Settings,
    tabs::Tab,
    urls,
};
use serde_json::Value;
use tao::{
    dpi::{LogicalPosition, LogicalSize},
    event_loop::{EventLoopProxy, EventLoopWindowTarget},
    window::{Theme, Window, WindowBuilder},
};
use wry::{Rect, WebContext, WebView, WebViewBuilder, http::Request};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Insets {
    pub top: f64,
    pub left: f64,
    pub right: f64,
}

impl Insets {
    pub fn guess(s: &Settings) -> Self {
        (if s.tab_layout == "vertical" {
            let w = if s.sidebar_collapsed { 56.0 } else { s.sidebar_width as f64 };
            let top = match s.density.as_str() {
                "compact" => 30.0,
                "spacious" => 38.0,
                _ => 34.0,
            };
            if s.sidebar_side == "right" {
                Insets { top, left: 0.0, right: w }
            } else {
                Insets { top, left: w, right: 0.0 }
            }
        } else {
            let (top, bookmarks) = match s.density.as_str() {
                "compact" => (74.0, 28.0),
                "spacious" => (94.0, 34.0),
                _ => (84.0, 30.0),
            };
            let top = if s.show_bookmarks_bar { top + bookmarks } else { top };
            Insets { top, left: 0.0, right: 0.0 }
        })
        .scaled(s.ui_scale)
    }

    pub fn has_sidebar(self) -> bool {
        self.left > 0.0 || self.right > 0.0
    }

    pub fn scaled(self, k: f64) -> Self {
        Insets { top: self.top * k, left: self.left * k, right: self.right * k }
    }
}

fn chrome_rect_for(i: Insets, w: f64, h: f64) -> Rect {
    if i.has_sidebar() { rect(0.0, 0.0, w, h) } else { rect(0.0, 0.0, w, i.top) }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WinMode {
    Normal,
    Private,
    Ghost,
}

pub struct ClosedTab {
    pub url: String,
    pub title: String,
    pub index: usize,
}

pub fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect { position: LogicalPosition::new(x, y).into(), size: LogicalSize::new(w.max(1.0), h.max(1.0)).into() }
}

pub fn app_icon() -> Option<tao::window::Icon> {
    const RGBA: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/icon-128.rgba"));
    tao::window::Icon::from_rgba(RGBA.to_vec(), 128, 128).ok()
}

pub fn tao_theme(s: &Settings) -> Option<Theme> {
    s.is_dark_preferred().map(|d| if d { Theme::Dark } else { Theme::Light })
}

pub struct BrowserWindow {
    pub tabs: Vec<Tab>,
    pub popup: Option<Popup>,
    pub chrome: WebView,
    pub window: Window,
    pub id: u64,
    pub active: usize,
    pub private: bool,
    pub ghost: bool,
    pub closed: Vec<ClosedTab>,
    pub insets: Insets,
    pub chrome_ready: bool,
    pub suggestions: Vec<Suggestion>,
    pub suggest_sel: Option<usize>,
    pub suggest_text: String,
    pub last_state: String,
    pub focused: bool,
    pub fullscreen: Option<u64>,
}

impl BrowserWindow {
    pub fn create(
        target: &EventLoopWindowTarget<UserEvent>,
        ctx: &mut WebContext,
        proxy: &EventLoopProxy<UserEvent>,
        id: u64,
        mode: WinMode,
        settings: &Settings,
    ) -> Result<Self, String> {
        let private = mode != WinMode::Normal;
        let ghost = mode == WinMode::Ghost;
        let dark = settings.is_dark_preferred().unwrap_or(true);
        let bg = if dark { (26, 26, 26, 255) } else { (242, 242, 242, 255) };
        let builder = WindowBuilder::new()
            .with_title(match mode {
                WinMode::Normal => "Chai",
                WinMode::Private => "Chai (Private)",
                WinMode::Ghost => "Chai (Ghost Mode)",
            })
            .with_transparent(true)
            .with_decorations(false)
            .with_window_icon(app_icon())
            .with_inner_size(LogicalSize::new(1280.0, 820.0))
            .with_min_inner_size(LogicalSize::new(480.0, 360.0))
            .with_theme(tao_theme(settings))
            .with_background_color(bg);
        #[cfg(windows)]
        let builder = {
            use tao::platform::windows::WindowBuilderExtWindows;
            builder.with_undecorated_shadow(true)
        };
        let window = builder.build(target).map_err(|e| e.to_string())?;

        let insets = Insets::guess(settings);
        let boot = serde_json::json!({ "settings": settings, "private": private, "ghost": ghost });
        let p = proxy.clone();
        let size = window.inner_size().to_logical::<f64>(window.scale_factor());
        let me_rect = chrome_rect_for(insets, size.width, size.height);
        let builder = WebViewBuilder::new_with_web_context(ctx)
            .with_url(urls::internal("ui"))
            .with_bounds(me_rect)
            .with_background_color(bg)
            .with_initialization_script(format!("window.__CHAI_BOOT = {boot};"))
            .with_custom_protocol(urls::SCHEME.into(), |_, req| protocol::handle(&req))
            .with_ipc_handler(move |req: Request<String>| {
                let url = req.uri().to_string();
                let _ = p.send_event(UserEvent::Ipc { source: Source::Chrome(id), url, body: req.into_body() });
            })
            .with_hotkeys_zoom(false)
            .with_clipboard(true)
            .with_devtools(cfg!(debug_assertions));
        #[cfg(windows)]
        let builder = {
            use wry::WebViewBuilderExtWindows;
            builder.with_https_scheme(true).with_browser_accelerator_keys(false).with_browser_extensions_enabled(true)
        };
        let chrome = builder.build_as_child(&window).map_err(|e| e.to_string())?;
        if (settings.ui_scale - 1.0).abs() > 1e-6 {
            let _ = chrome.zoom(settings.ui_scale);
        }

        Ok(Self {
            tabs: Vec::new(),
            popup: None,
            chrome,
            window,
            id,
            active: 0,
            private,
            ghost,
            closed: Vec::new(),
            insets,
            chrome_ready: false,
            suggestions: Vec::new(),
            suggest_sel: None,
            suggest_text: String::new(),
            last_state: String::new(),
            focused: true,
            fullscreen: None,
        })
    }

    pub fn size(&self) -> (f64, f64) {
        let s = self.window.inner_size().to_logical::<f64>(self.window.scale_factor());
        (s.width, s.height)
    }

    pub fn chrome_origin(&self) -> (f64, f64) {
        (0.0, 0.0)
    }

    pub fn chrome_rect(&self) -> Rect {
        let (w, h) = self.size();
        chrome_rect_for(self.insets, w, h)
    }

    pub fn content_rect(&self) -> Rect {
        let (w, h) = self.size();
        if self.fullscreen.is_some() {
            return rect(0.0, 0.0, w, h);
        }
        let i = self.insets;
        rect(i.left, i.top, w - i.left - i.right, h - i.top)
    }

    pub fn relayout(&self) {
        let _ = self.chrome.set_bounds(self.chrome_rect());
        let hole = (self.insets.has_sidebar() && self.fullscreen.is_none()).then(|| {
            let c = self.content_rect();
            let k = self.window.scale_factor();
            let (p, s) = (c.position.to_logical::<f64>(1.0), c.size.to_logical::<f64>(1.0));
            let px = |v: f64| (v * k).round() as i32;
            (px(p.x), px(p.y), px(p.x + s.width), px(p.y + s.height))
        });
        crate::platform::set_view_hole(&self.chrome, hole);
        if let Some(wv) = self.tabs.get(self.active).and_then(|t| t.webview.as_ref()) {
            let _ = wv.set_bounds(self.content_rect());
        }
    }

    pub fn set_fullscreen(&mut self, tab: Option<u64>) {
        use tao::window::Fullscreen;
        if self.fullscreen == tab {
            return;
        }
        self.hide_popup();
        self.fullscreen = tab;
        let on = tab.is_some();
        let _ = self.chrome.set_visible(!on);
        self.window.set_fullscreen(on.then_some(Fullscreen::Borderless(None)));
        self.relayout();
        if !on {
            let _ = self.chrome.focus();
        }
    }

    pub fn tab_index(&self, id: u64) -> Option<usize> {
        self.tabs.iter().position(|t| t.id == id)
    }

    pub fn send(&self, msg: &Value) {
        if self.chrome_ready {
            let _ = self.chrome.evaluate_script(&format!("window.chai && chai.recv({msg})"));
        }
    }

    pub fn hide_popup(&mut self) {
        if let Some(p) = self.popup.as_mut().filter(|p| p.visible || p.kind.is_some()) {
            p.hide();
            self.send(&serde_json::json!({ "type": "popup", "kind": null }));
        }
        self.suggestions.clear();
        self.suggest_sel = None;
    }
}
