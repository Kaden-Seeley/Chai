use crate::{
    events::{Source, UserEvent},
    platform, protocol, urls,
};
use serde_json::Value;
use tao::{
    dpi::{LogicalSize, PhysicalPosition, PhysicalSize},
    event_loop::{EventLoopProxy, EventLoopWindowTarget},
    window::{Window, WindowBuilder},
};
use wry::{WebContext, WebView, WebViewBuilder, http::Request};

pub const PAD: f64 = 12.0;
pub const FOCUS_GRACE: std::time::Duration = std::time::Duration::from_millis(600);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PopupKind {
    Menu,
    TabMenu(u64),
    Suggest,
    Bookmark(u64),
    Extensions,
    Command,
    Voice,
}

impl PopupKind {
    pub fn takes_focus(self) -> bool {
        matches!(self, PopupKind::Bookmark(_) | PopupKind::Command)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Anchor {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub scale: f64,
    pub zoom: f64,
    pub align_right: bool,
    pub monitor: Option<(f64, f64, f64, f64)>,
}

pub struct Popup {
    pub webview: WebView,
    pub window: Window,
    pub kind: Option<PopupKind>,
    pub visible: bool,
    pub focused: bool,
    pub shown_at: Option<std::time::Instant>,
    focusable: bool,
    zoom: f64,
    ready: bool,
    pending: Option<String>,
    anchor: Option<Anchor>,
}

impl Popup {
    pub fn new(
        target: &EventLoopWindowTarget<UserEvent>,
        owner: &Window,
        ctx: &mut WebContext,
        proxy: &EventLoopProxy<UserEvent>,
        win_id: u64,
    ) -> Result<Self, String> {
        let builder = WindowBuilder::new()
            .with_title("Chai")
            .with_decorations(false)
            .with_transparent(true)
            .with_visible(false)
            .with_focusable(false)
            .with_resizable(false)
            .with_inner_size(LogicalSize::new(10.0, 10.0));
        #[cfg(windows)]
        let builder = {
            use tao::platform::windows::{WindowBuilderExtWindows, WindowExtWindows};
            builder.with_owner_window(owner.hwnd()).with_skip_taskbar(true).with_undecorated_shadow(false)
        };
        #[cfg(not(windows))]
        let builder = {
            let _ = owner;
            builder.with_always_on_top(true)
        };
        let window = builder.build(target).map_err(|e| e.to_string())?;

        let p = proxy.clone();
        let builder = WebViewBuilder::new_with_web_context(ctx)
            .with_url(urls::internal("popup"))
            .with_transparent(true)
            .with_background_color((0, 0, 0, 0))
            .with_custom_protocol(urls::SCHEME.into(), |_, req| protocol::handle(&req))
            .with_ipc_handler(move |req: Request<String>| {
                let url = req.uri().to_string();
                let _ = p.send_event(UserEvent::Ipc { source: Source::Popup(win_id), url, body: req.into_body() });
            })
            .with_hotkeys_zoom(false)
            .with_devtools(cfg!(debug_assertions));
        #[cfg(windows)]
        let builder = {
            use wry::WebViewBuilderExtWindows;
            builder
                .with_https_scheme(true)
                .with_browser_accelerator_keys(false)
                .with_default_context_menus(false)
                .with_browser_extensions_enabled(true)
        };
        let webview = builder.build(&window).map_err(|e| e.to_string())?;
        Ok(Self {
            webview,
            window,
            kind: None,
            visible: false,
            focused: false,
            shown_at: None,
            focusable: false,
            zoom: 1.0,
            ready: false,
            pending: None,
            anchor: None,
        })
    }

    pub fn eval(&mut self, js: String) {
        if self.ready {
            let _ = self.webview.evaluate_script(&js);
        } else {
            self.pending = Some(js);
        }
    }

    pub fn on_ready(&mut self) {
        self.ready = true;
        if let Some(js) = self.pending.take() {
            let _ = self.webview.evaluate_script(&js);
        }
    }

    pub fn open(&mut self, kind: PopupKind, anchor: Anchor, payload: &Value) {
        let focus = kind.takes_focus();
        if self.visible && self.kind.is_some_and(|k| k.takes_focus() != focus) {
            self.hide();
        }
        if !self.visible && self.focusable != focus {
            self.window.set_focusable(focus);
            self.focusable = focus;
        }
        if (self.zoom - anchor.zoom).abs() > 1e-6 {
            let _ = self.webview.zoom(anchor.zoom);
            self.zoom = anchor.zoom;
        }
        self.kind = Some(kind);
        self.anchor = Some(anchor);
        self.eval(format!("popup.render({payload})"));
    }

    pub fn on_size(&mut self, width: f64, height: f64) {
        let (Some(kind), Some(a)) = (self.kind, self.anchor) else { return };
        let k = a.scale * a.zoom;
        let (pw, ph) = (width * k, height * k);
        let pad = PAD * k;
        let gap = if a.h > 0.0 { 4.0 * a.scale } else { 0.0 };
        let mut x = if a.align_right { a.x + a.w - pw + pad } else { a.x - pad };
        let mut y = a.y + a.h + gap - pad;
        if kind == PopupKind::Voice {
            x = a.x + (a.w - pw) / 2.0;
            y = a.y - ph + pad;
        } else if let Some((mx, my, mw, mh)) = a.monitor {
            if y + ph > my + mh {
                y = a.y - ph - gap + pad;
            }
            x = x.clamp(mx - pad, (mx + mw - pw + pad).max(mx - pad));
            y = y.max(my - pad);
        }
        self.window.set_inner_size(PhysicalSize::new(pw.ceil() as u32, ph.ceil() as u32));
        self.window.set_outer_position(PhysicalPosition::new(x.round() as i32, y.round() as i32));
        if !self.visible {
            platform::show_popup(&self.window, kind.takes_focus());
            self.visible = true;
            self.shown_at = Some(std::time::Instant::now());
            if kind.takes_focus() {
                let _ = self.webview.focus();
            }
        }
    }

    pub fn eval_now(&self, js: &str) -> bool {
        if self.ready {
            let _ = self.webview.evaluate_script(js);
        }
        self.ready
    }

    pub fn hide(&mut self) {
        if self.visible {
            platform::hide_popup(&self.window);
        }
        self.visible = false;
        self.shown_at = None;
        self.kind = None;
        self.anchor = None;
    }
}
