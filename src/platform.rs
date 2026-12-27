use std::path::Path;
use tao::window::Window;
use wry::WebView;

#[cfg(windows)]
mod win {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn ShowWindow(hwnd: isize, cmd: i32) -> i32;
        fn MessageBoxW(hwnd: isize, text: *const u16, caption: *const u16, kind: u32) -> i32;
        fn GetForegroundWindow() -> isize;
        fn SetForegroundWindow(hwnd: isize) -> i32;
    }

    pub fn foreground() -> isize {
        unsafe { GetForegroundWindow() }
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn OpenClipboard(owner: isize) -> i32;
        fn EmptyClipboard() -> i32;
        fn SetClipboardData(format: u32, mem: isize) -> isize;
        fn CloseClipboard() -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GlobalAlloc(flags: u32, bytes: usize) -> isize;
        fn GlobalLock(mem: isize) -> *mut u16;
        fn GlobalUnlock(mem: isize) -> i32;
        fn GlobalFree(mem: isize) -> isize;
    }

    pub fn set_clipboard(text: &str) {
        const CF_UNICODETEXT: u32 = 13;
        const GMEM_MOVEABLE: u32 = 0x2;
        let wide: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
        unsafe {
            if OpenClipboard(0) == 0 {
                return;
            }
            EmptyClipboard();
            let mem = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2);
            if mem != 0 {
                let p = GlobalLock(mem);
                if !p.is_null() {
                    std::ptr::copy_nonoverlapping(wide.as_ptr(), p, wide.len());
                    GlobalUnlock(mem);
                    if SetClipboardData(CF_UNICODETEXT, mem) == 0 {
                        GlobalFree(mem);
                    }
                } else {
                    GlobalFree(mem);
                }
            }
            CloseClipboard();
        }
    }
    const SW_HIDE: i32 = 0;
    const SW_SHOWNOACTIVATE: i32 = 4;
    const SW_SHOW: i32 = 5;

    pub fn show(hwnd: isize, activate: bool) {
        unsafe {
            ShowWindow(hwnd, if activate { SW_SHOW } else { SW_SHOWNOACTIVATE });
            if activate {
                SetForegroundWindow(hwnd);
            }
        }
    }
    pub fn hide(hwnd: isize) {
        unsafe { ShowWindow(hwnd, SW_HIDE) };
    }
    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn CreateRectRgn(left: i32, top: i32, right: i32, bottom: i32) -> isize;
        fn CombineRgn(dest: isize, a: isize, b: isize, mode: i32) -> i32;
        fn DeleteObject(obj: isize) -> i32;
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn SetWindowRgn(hwnd: isize, rgn: isize, redraw: i32) -> i32;
        fn GetClientRect(hwnd: isize, rect: *mut [i32; 4]) -> i32;
    }
    const RGN_DIFF: i32 = 4;

    pub fn set_hole(hwnd: isize, hole: Option<(i32, i32, i32, i32)>) {
        unsafe {
            match hole {
                None => {
                    SetWindowRgn(hwnd, 0, 1);
                }
                Some((l, t, r, b)) => {
                    let mut rc = [0i32; 4];
                    GetClientRect(hwnd, &mut rc);
                    let full = CreateRectRgn(0, 0, rc[2].max(r), rc[3].max(b));
                    let cut = CreateRectRgn(l, t, r, b);
                    if full != 0 && cut != 0 {
                        CombineRgn(full, full, cut, RGN_DIFF);
                        SetWindowRgn(hwnd, full, 1);
                    } else if full != 0 {
                        DeleteObject(full);
                    }
                    if cut != 0 {
                        DeleteObject(cut);
                    }
                }
            }
        }
    }

    pub fn message_box(text: &str, caption: &str) {
        let w = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
        let (t, c) = (w(text), w(caption));
        unsafe { MessageBoxW(0, t.as_ptr(), c.as_ptr(), 0x10) };
    }
}

pub fn show_popup(window: &Window, activate: bool) {
    #[cfg(windows)]
    {
        use tao::platform::windows::WindowExtWindows;
        win::show(window.hwnd(), activate);
    }
    #[cfg(not(windows))]
    {
        window.set_visible(true);
        if activate {
            window.set_focus();
        }
    }
}

pub fn set_clipboard(text: &str) {
    #[cfg(windows)]
    win::set_clipboard(text);
    #[cfg(not(windows))]
    let _ = text;
}

pub fn is_foreground(window: &Window) -> bool {
    #[cfg(windows)]
    {
        use tao::platform::windows::WindowExtWindows;
        win::foreground() == window.hwnd() as isize
    }
    #[cfg(not(windows))]
    window.is_focused()
}

pub fn hide_popup(window: &Window) {
    #[cfg(windows)]
    {
        use tao::platform::windows::WindowExtWindows;
        win::hide(window.hwnd());
    }
    #[cfg(not(windows))]
    window.set_visible(false);
}

pub fn message_box(text: &str, caption: &str) {
    eprintln!("chai: {caption}: {text}");
    #[cfg(windows)]
    win::message_box(text, caption);
}

pub fn fatal(text: &str) {
    eprintln!("chai: {text}");
    #[cfg(windows)]
    win::message_box(text, "Chai Browser");
}

pub fn set_view_hole(webview: &WebView, hole: Option<(i32, i32, i32, i32)>) {
    #[cfg(windows)]
    {
        use wry::WebViewExtWindows;
        let hwnd = webview.hwnd().0 as isize;
        win::set_hole(hwnd, hole);
    }
    #[cfg(not(windows))]
    let _ = (webview, hole);
}

pub fn install_adblock(
    webview: &WebView,
    enabled: std::sync::Arc<std::sync::atomic::AtomicBool>,
    do_not_track: bool,
    mut on_block: impl FnMut() + 'static,
) {
    #[cfg(windows)]
    {
        use std::sync::atomic::Ordering;
        use webview2_com::{Microsoft::Web::WebView2::Win32::*, WebResourceRequestedEventHandler, take_pwstr};
        use windows_core::{HSTRING, Interface, PWSTR};
        use wry::WebViewExtWindows;
        let core = webview.webview();
        let env = webview.environment();
        let filter = HSTRING::from("*");
        unsafe {
            let added = match core.cast::<ICoreWebView2_22>() {
                Ok(w22) => w22.AddWebResourceRequestedFilterWithRequestSourceKinds(
                    &filter,
                    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
                    COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL,
                ),
                Err(_) => core.AddWebResourceRequestedFilter(&filter, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL),
            };
            if added.is_err() {
                return;
            }
            let handler = WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                if do_not_track {
                    let headers = args.Request()?.Headers()?;
                    let _ = headers.SetHeader(&HSTRING::from("Sec-GPC"), &HSTRING::from("1"));
                    let _ = headers.SetHeader(&HSTRING::from("DNT"), &HSTRING::from("1"));
                }
                if !enabled.load(Ordering::Relaxed) {
                    return Ok(());
                }
                let mut context = COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL;
                args.ResourceContext(&mut context)?;
                if context == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT {
                    return Ok(());
                }
                let mut uri = PWSTR::null();
                args.Request()?.Uri(&mut uri)?;
                let uri = take_pwstr(uri);
                if crate::adblock::should_block(&uri) {
                    let response =
                        env.CreateWebResourceResponse(None, 403, &HSTRING::from("Blocked by Chai"), &HSTRING::new())?;
                    args.SetResponse(&response)?;
                    on_block();
                }
                Ok(())
            }));
            let mut token = 0i64;
            let _ = core.add_WebResourceRequested(&handler, &mut token);
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (webview, enabled, do_not_track);
        let _ = &mut on_block;
    }
}

pub fn watch_fullscreen(webview: &WebView, mut on_change: impl FnMut(bool) + 'static) {
    #[cfg(windows)]
    {
        use webview2_com::ContainsFullScreenElementChangedEventHandler;
        use windows_core::BOOL;
        use wry::WebViewExtWindows;
        let handler = ContainsFullScreenElementChangedEventHandler::create(Box::new(move |sender, _| {
            if let Some(wv) = sender {
                let mut full = BOOL(0);
                unsafe { wv.ContainsFullScreenElement(&mut full)? };
                on_change(full.as_bool());
            }
            Ok(())
        }));
        let mut token = 0i64;
        unsafe {
            let _ = webview.webview().add_ContainsFullScreenElementChanged(&handler, &mut token);
        }
    }
    #[cfg(not(windows))]
    {
        let _ = webview;
        let _ = &mut on_change;
    }
}

pub fn add_document_script(webview: &WebView, js: &str) {
    #[cfg(windows)]
    {
        use webview2_com::AddScriptToExecuteOnDocumentCreatedCompletedHandler;
        use windows_core::HSTRING;
        use wry::WebViewExtWindows;
        unsafe {
            let done = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(|_, _| Ok(())));
            let _ = webview.webview().AddScriptToExecuteOnDocumentCreated(&HSTRING::from(js), &done);
        }
    }
    #[cfg(not(windows))]
    let _ = (webview, js);
}

pub type ExtDone = Box<dyn FnOnce(Result<String, String>)>;

#[cfg(windows)]
mod ext {
    use super::ExtDone;
    use std::{cell::RefCell, rc::Rc};
    use webview2_com::{
        BrowserExtensionEnableCompletedHandler, BrowserExtensionRemoveCompletedHandler,
        Microsoft::Web::WebView2::Win32::*, ProfileAddBrowserExtensionCompletedHandler,
        ProfileGetBrowserExtensionsCompletedHandler, take_pwstr,
    };
    use windows_core::{HSTRING, Interface, PWSTR};
    use wry::{WebView, WebViewExtWindows};

    fn profile(webview: &WebView) -> windows_core::Result<ICoreWebView2Profile7> {
        unsafe { webview.webview().cast::<ICoreWebView2_13>()?.Profile()?.cast::<ICoreWebView2Profile7>() }
    }

    fn message(e: windows_core::Error) -> String {
        let m = e.message();
        if m.trim().is_empty() { format!("error {:#010x}", e.code().0) } else { m }
    }

    fn once(done: ExtDone) -> (impl Fn(Result<String, String>) + Clone) {
        let cell = Rc::new(RefCell::new(Some(done)));
        move |r| {
            if let Some(f) = cell.borrow_mut().take() {
                f(r)
            }
        }
    }

    pub fn add(webview: &WebView, path: &std::path::Path, done: ExtDone) {
        let done = once(done);
        let d = done.clone();
        let result = profile(webview).and_then(|p| unsafe {
            let handler = ProfileAddBrowserExtensionCompletedHandler::create(Box::new(move |r, ext| {
                let out = match (r, ext) {
                    (Ok(()), Some(ext)) => {
                        let mut id = PWSTR::null();
                        ext.Id(&mut id).map(|_| take_pwstr(id)).map_err(message)
                    }
                    (Err(e), _) => Err(message(e)),
                    _ => Err("The engine didn't return the extension.".into()),
                };
                d(out);
                Ok(())
            }));
            p.AddBrowserExtension(&HSTRING::from(path), &handler)
        });
        if let Err(e) = result {
            done(Err(message(e)));
        }
    }

    fn find(
        webview: &WebView,
        engine_id: String,
        done: ExtDone,
        f: impl FnOnce(ICoreWebView2BrowserExtension, ExtDone) + 'static,
    ) {
        let done = once(done);
        let d = done.clone();
        let result = profile(webview).and_then(|p| unsafe {
            let handler = ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |r, list| {
                let search = || -> windows_core::Result<Option<ICoreWebView2BrowserExtension>> {
                    r?;
                    let Some(list) = list else { return Ok(None) };
                    let mut n = 0u32;
                    list.Count(&mut n)?;
                    for i in 0..n {
                        let e = list.GetValueAtIndex(i)?;
                        let mut id = PWSTR::null();
                        e.Id(&mut id)?;
                        if take_pwstr(id) == engine_id {
                            return Ok(Some(e));
                        }
                    }
                    Ok(None)
                };
                match search() {
                    Ok(Some(e)) => f(e, Box::new(d)),
                    Ok(None) => d(Ok(engine_id.clone())),
                    Err(e) => d(Err(message(e))),
                }
                Ok(())
            }));
            p.GetBrowserExtensions(&handler)
        });
        if let Err(e) = result {
            done(Err(message(e)));
        }
    }

    pub fn remove(webview: &WebView, engine_id: String, done: ExtDone) {
        let id = engine_id.clone();
        find(webview, engine_id, done, move |e, done| unsafe {
            let handler = BrowserExtensionRemoveCompletedHandler::create(Box::new(move |r| {
                done(r.map(|_| id).map_err(message));
                Ok(())
            }));
            let _ = e.Remove(&handler);
        });
    }

    pub fn enable(webview: &WebView, engine_id: String, enabled: bool, done: ExtDone) {
        let id = engine_id.clone();
        find(webview, engine_id, done, move |e, done| unsafe {
            let handler = BrowserExtensionEnableCompletedHandler::create(Box::new(move |r| {
                done(r.map(|_| id).map_err(message));
                Ok(())
            }));
            let _ = e.Enable(enabled, &handler);
        });
    }
}

pub fn add_extension(webview: &WebView, path: &Path, done: ExtDone) {
    #[cfg(windows)]
    ext::add(webview, path, done);
    #[cfg(not(windows))]
    {
        let _ = (webview, path);
        done(Err("Extensions are only supported on Windows.".into()));
    }
}

pub fn remove_extension(webview: &WebView, engine_id: String, done: ExtDone) {
    #[cfg(windows)]
    ext::remove(webview, engine_id, done);
    #[cfg(not(windows))]
    {
        let _ = webview;
        done(Ok(engine_id));
    }
}

pub fn enable_extension(webview: &WebView, engine_id: String, enabled: bool, done: ExtDone) {
    #[cfg(windows)]
    ext::enable(webview, engine_id, enabled, done);
    #[cfg(not(windows))]
    {
        let _ = (webview, enabled);
        done(Ok(engine_id));
    }
}

pub fn set_glass(window: &Window, on: bool) {
    let _ = if on { window_vibrancy::apply_acrylic(window, None) } else { window_vibrancy::clear_acrylic(window) };
}

pub fn set_tab_active(webview: &WebView, active: bool) {
    #[cfg(windows)]
    {
        use wry::{MemoryUsageLevel, WebViewExtWindows};
        let level = if active { MemoryUsageLevel::Normal } else { MemoryUsageLevel::Low };
        let _ = webview.set_memory_usage_level(level);
    }
    #[cfg(not(windows))]
    let _ = (webview, active);
}

#[cfg(windows)]
pub fn is_playing_audio(webview: &WebView) -> bool {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_8;
    use windows_core::{BOOL, Interface};
    use wry::WebViewExtWindows;
    let mut playing = BOOL(0);
    unsafe {
        if let Ok(w8) = webview.webview().cast::<ICoreWebView2_8>() {
            let _ = w8.IsDocumentPlayingAudio(&mut playing);
        }
    }
    playing.as_bool()
}

#[cfg(not(windows))]
pub fn is_playing_audio(_webview: &WebView) -> bool {
    false
}

pub fn stop_loading(webview: &WebView) {
    #[cfg(windows)]
    {
        use wry::WebViewExtWindows;
        unsafe {
            let _ = webview.webview().Stop();
        }
    }
    #[cfg(not(windows))]
    let _ = webview.evaluate_script("window.stop()");
}

pub fn apply_profile(webview: &WebView, tracking: &str, save_passwords: bool) {
    #[cfg(windows)]
    {
        use webview2_com::Microsoft::Web::WebView2::Win32::*;
        use windows_core::Interface;
        use wry::WebViewExtWindows;
        let level = match tracking {
            "off" => COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_NONE,
            "basic" => COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BASIC,
            "strict" => COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_STRICT,
            _ => COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BALANCED,
        };
        unsafe {
            let core = webview.webview();
            if let Ok(profile) = core.cast::<ICoreWebView2_13>().and_then(|c| c.Profile()) {
                if let Ok(p3) = profile.cast::<ICoreWebView2Profile3>() {
                    let _ = p3.SetPreferredTrackingPreventionLevel(level);
                }
                if let Ok(p6) = profile.cast::<ICoreWebView2Profile6>() {
                    let _ = p6.SetIsPasswordAutosaveEnabled(save_passwords);
                }
            }
        }
    }
    #[cfg(not(windows))]
    let _ = (webview, tracking, save_passwords);
}

pub fn set_page_theme(webview: &WebView, dark: Option<bool>) {
    #[cfg(windows)]
    {
        use wry::{Theme, WebViewExtWindows};
        let theme = match dark {
            Some(true) => Theme::Dark,
            Some(false) => Theme::Light,
            None => Theme::Auto,
        };
        let _ = webview.set_theme(theme);
    }
    #[cfg(not(windows))]
    let _ = (webview, dark);
}

pub fn open_path(path: &Path) {
    #[cfg(windows)]
    let r = std::process::Command::new("explorer").arg(path).spawn();
    #[cfg(not(windows))]
    let r = std::process::Command::new("xdg-open").arg(path).spawn();
    if let Err(e) = r {
        eprintln!("chai: could not open {}: {e}", path.display());
    }
}

pub fn reveal_path(path: &Path) {
    #[cfg(windows)]
    let r = {
        use std::os::windows::process::CommandExt;
        let mut arg = std::ffi::OsString::from("/select,\"");
        arg.push(path.as_os_str());
        arg.push("\"");
        std::process::Command::new("explorer").raw_arg(arg).spawn()
    };
    #[cfg(not(windows))]
    let r = std::process::Command::new("xdg-open").arg(path.parent().unwrap_or(path)).spawn();
    if let Err(e) = r {
        eprintln!("chai: could not show {}: {e}", path.display());
    }
}
