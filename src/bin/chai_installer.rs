#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[path = "../net.rs"]
mod net;
#[path = "../release_core.rs"]
mod release_core;

use release_core::{EXE_NAME, MANIFEST_NAME, Manifest, ReleaseConfig, UNINSTALL_KEY, UNINSTALLER_NAME, sha256_hex};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy},
    window::WindowBuilder,
};
use wry::{WebContext, WebViewBuilder, http::Request};

const CONFIG_TEXT: &str = include_str!("../../chai-release.toml");
const PAGE: &str = include_str!("../../assets/installer.html");
const LOGO_SVG: &str = include_str!("../../assets/favicon.svg");
const ICON_ICO: &[u8] = include_bytes!("../../assets/chai.ico");
const ICON_RGBA: &[u8] = include_bytes!("../../assets/icon-128.rgba");
const ICON_FILE: &str = "chai.ico";
const SHORTCUT: &str = "Chai.lnk";
const MAX_EXE: u64 = 400 * 1024 * 1024;

enum Ev {
    Ipc(String),
    Script(String),
    Finished(Result<Done, String>),
}

struct Done {
    title: String,
    text: String,
    launch: Option<PathBuf>,
    auto_launch: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Install,
    Uninstall,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let value = |flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).cloned();
    let mode = if args.iter().any(|a| a == "--uninstall") { Mode::Uninstall } else { Mode::Install };

    if let Some(pid) = value("--wait-pid").and_then(|p| p.parse().ok()) {
        wait_for_exit(pid, Duration::from_secs(10));
    }
    if mode == Mode::Uninstall && running_from_install_dir() {
        let temp = std::env::temp_dir().join(format!("chai_uninstall_{}.exe", std::process::id()));
        if let Ok(me) = std::env::current_exe()
            && fs::copy(&me, &temp).is_ok()
            && Command::new(&temp).args(["--uninstall", "--wait-pid", &std::process::id().to_string()]).spawn().is_ok()
        {
            return;
        }
    }

    if let Err(e) = run(mode) {
        fatal(&e);
    }
}

fn run(mode: Mode) -> Result<(), String> {
    let event_loop = EventLoopBuilder::<Ev>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let title = if mode == Mode::Install { "Chai Setup" } else { "Uninstall Chai" };
    let builder = WindowBuilder::new()
        .with_title(title)
        .with_inner_size(LogicalSize::new(560.0, 440.0))
        .with_resizable(false)
        .with_maximizable(false)
        .with_decorations(false)
        .with_window_icon(tao::window::Icon::from_rgba(ICON_RGBA.to_vec(), 128, 128).ok())
        .with_background_color((26, 26, 26, 255));
    #[cfg(windows)]
    let builder = {
        use tao::platform::windows::WindowBuilderExtWindows;
        builder.with_undecorated_shadow(true)
    };
    let window = builder.build(&event_loop).map_err(|e| e.to_string())?;

    let scratch = std::env::temp_dir().join(format!("ChaiSetup-{}", std::process::id()));
    let mut ctx = WebContext::new(Some(scratch.clone()));
    let ipc_proxy = proxy.clone();
    let html = PAGE.replace("'__LOGO__'", &serde_json::to_string(LOGO_SVG).unwrap_or_default());
    let webview = WebViewBuilder::new_with_web_context(&mut ctx)
        .with_html(html)
        .with_background_color((26, 26, 26, 255))
        .with_devtools(false)
        .with_ipc_handler(move |req: Request<String>| {
            let _ = ipc_proxy.send_event(Ev::Ipc(req.into_body()));
        })
        .build(&window)
        .map_err(|e| e.to_string())?;

    let mut busy = false;
    let mut launch_path: Option<PathBuf> = None;
    let mut exit_after = false;
    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        let call = |f: &str, v: Value| {
            let _ = webview.evaluate_script(&format!("setup.{f}({v})"));
        };
        match event {
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } if !busy => exit_after = true,
            Event::UserEvent(Ev::Script(js)) => {
                let _ = webview.evaluate_script(&js);
            }
            Event::UserEvent(Ev::Finished(result)) => {
                busy = false;
                match result {
                    Ok(done) => {
                        if done.auto_launch
                            && let Some(exe) = &done.launch
                        {
                            launch(exe);
                            exit_after = true;
                        } else {
                            launch_path = done.launch.clone();
                            call(
                                "done",
                                json!({ "title": done.title, "text": done.text, "canLaunch": done.launch.is_some() }),
                            );
                        }
                    }
                    Err(e) => call("error", json!(e)),
                }
            }
            Event::UserEvent(Ev::Ipc(body)) => {
                let msg: Value = serde_json::from_str(&body).unwrap_or_default();
                match msg["cmd"].as_str().unwrap_or("") {
                    "ready" => {
                        let dir = install_dir();
                        let error = (mode == Mode::Install && !config().is_configured()).then_some(
                            "This installer wasn't built with an update source, so it can't download Chai. \
                             Run `cargo run --bin chai-release -- setup <owner/repo>`, then build it again.",
                        );
                        call(
                            "init",
                            json!({
                                "mode": if mode == Mode::Install { "install" } else { "uninstall" },
                                "dir": dir.display().to_string(),
                                "installed": installed_version(&dir),
                                "error": error,
                            }),
                        );
                    }
                    "install" if !busy && mode == Mode::Install => {
                        busy = true;
                        let opts = InstallOptions {
                            desktop: msg["desktop"].as_bool().unwrap_or(true),
                            launch: msg["launch"].as_bool().unwrap_or(true),
                        };
                        spawn_job(proxy.clone(), move |report| install(opts, report));
                    }
                    "uninstall" if !busy && mode == Mode::Uninstall => {
                        busy = true;
                        let remove_data = msg["removeData"].as_bool().unwrap_or(false);
                        spawn_job(proxy.clone(), move |report| uninstall(remove_data, report));
                    }
                    "launch" => {
                        if let Some(exe) = &launch_path {
                            launch(exe);
                        }
                        exit_after = true;
                    }
                    "close" if !busy => exit_after = true,
                    "minimize" => window.set_minimized(true),
                    "drag" => {
                        let _ = window.drag_window();
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        if exit_after {
            let _ = fs::remove_dir_all(&scratch);
            if mode == Mode::Uninstall {
                delete_self_later();
            }
            *control_flow = ControlFlow::Exit;
        }
    });
}

type Report<'a> = &'a dyn Fn(&str, Option<(u64, Option<u64>)>);

fn spawn_job(proxy: EventLoopProxy<Ev>, job: impl FnOnce(Report) -> Result<Done, String> + Send + 'static) {
    std::thread::spawn(move || {
        let p = proxy.clone();
        let report = move |title: &str, bytes: Option<(u64, Option<u64>)>| {
            let (received, total) = bytes.unwrap_or((0, None));
            let v = json!({ "title": title, "received": received, "total": total });
            let _ = p.send_event(Ev::Script(format!("setup.progress({v})")));
        };
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| job(&report)))
            .unwrap_or_else(|_| Err("Setup stopped unexpectedly.".into()));
        let _ = proxy.send_event(Ev::Finished(result));
    });
}

struct InstallOptions {
    desktop: bool,
    launch: bool,
}

fn config() -> ReleaseConfig {
    ReleaseConfig::parse(CONFIG_TEXT)
}

fn install_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local").join("share")))
        .unwrap_or_else(std::env::temp_dir);
    base.join("Programs").join("Chai")
}

fn installed_version(dir: &Path) -> Option<String> {
    if !dir.join(EXE_NAME).is_file() {
        return None;
    }
    let m: Value = serde_json::from_slice(&fs::read(dir.join(MANIFEST_NAME)).ok()?).ok()?;
    m["version"].as_str().map(str::to_string)
}

fn running_from_install_dir() -> bool {
    let canon = |p: &Path| fs::canonicalize(p).ok();
    match (std::env::current_exe().ok().and_then(|e| e.parent().and_then(canon)), canon(&install_dir())) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

fn user_agent() -> String {
    format!("ChaiSetup/{} (Windows)", env!("CARGO_PKG_VERSION"))
}

fn fetch_release(report: Report) -> Result<(Manifest, Vec<u8>), String> {
    let cfg = config();
    let key = cfg.verifying_key().ok_or("This installer has no valid update key.")?;
    report("Checking for the newest version", None);

    let beside = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf));
    let local =
        beside.filter(|d| !running_from_install_dir() && d.join(EXE_NAME).is_file() && d.join(MANIFEST_NAME).is_file());
    let (m, data) = if let Some(dir) = local {
        let m = Manifest::parse(&fs::read(dir.join(MANIFEST_NAME)).map_err(|e| e.to_string())?)?;
        m.verify(&key)?;
        let data = fs::read(dir.join(EXE_NAME)).map_err(|e| format!("Couldn't read {EXE_NAME} ({e})."))?;
        (m, data)
    } else {
        let bytes = net::get(&cfg.manifest_url(), &user_agent(), 256 * 1024).map_err(|e| match e {
            net::NetError::NotFound => format!("No version of Chai has been published yet on github.com/{}.", cfg.repo),
            e => format!("Couldn't reach the download server: {e}\n\nCheck your internet connection and try again."),
        })?;
        let m = Manifest::parse(&bytes)?;
        m.verify(&key)?;
        if m.size > MAX_EXE {
            return Err("The download is unexpectedly large, so setup stopped.".into());
        }
        let title = format!("Downloading Chai {}", m.version);
        let data = net::get_with_progress(&m.url, &user_agent(), m.size + 1, &|got, total| {
            report(&title, Some((got, total.or(Some(m.size)))))
        })
        .map_err(|e| format!("The download failed: {e}\n\nCheck your internet connection and try again."))?;
        (m, data)
    };
    if data.len() as u64 != m.size || sha256_hex(&data) != m.sha256.to_ascii_lowercase() {
        return Err("The downloaded file was damaged or altered, so it wasn't installed. Try again.".into());
    }
    Ok((m, data))
}

fn install(opts: InstallOptions, report: Report) -> Result<Done, String> {
    let (m, data) = fetch_release(report)?;
    report(&format!("Installing Chai {}", m.version), None);

    let dir = install_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("Couldn't create {} ({e}).", dir.display()))?;
    let exe = dir.join(EXE_NAME);
    let was_running = is_running(&exe);

    if exe.exists() {
        let mut old = dir.join(format!("{EXE_NAME}.old"));
        if old.exists() && fs::remove_file(&old).is_err() {
            old = dir.join(format!("{EXE_NAME}.{}.old", std::process::id()));
        }
        fs::rename(&exe, &old).map_err(|e| format!("Couldn't replace the installed Chai ({e})."))?;
        if let Err(e) = fs::write(&exe, &data) {
            let _ = fs::remove_file(&exe);
            let _ = fs::rename(&old, &exe);
            return Err(format!("Couldn't install Chai ({e}). Your existing copy is unchanged."));
        }
        if !was_running {
            let _ = fs::remove_file(&old);
        }
    } else {
        fs::write(&exe, &data).map_err(|e| format!("Couldn't install Chai ({e})."))?;
    }

    let manifest = serde_json::to_string_pretty(&m).map_err(|e| e.to_string())?;
    fs::write(dir.join(MANIFEST_NAME), manifest + "\n").map_err(|e| format!("Couldn't save {MANIFEST_NAME} ({e})."))?;
    let icon = dir.join(ICON_FILE);
    let _ = fs::write(&icon, ICON_ICO);
    let uninstaller = dir.join(UNINSTALLER_NAME);
    if let Ok(me) = std::env::current_exe()
        && !running_from_install_dir()
    {
        let _ = fs::copy(&me, &uninstaller);
    }

    let mut problems = Vec::new();
    if let Err(e) = create_shortcuts(&exe, &dir, &icon, opts.desktop) {
        problems.push(format!("Shortcuts couldn't be created ({e})."));
    }
    if let Err(e) = register(&dir, &icon, &uninstaller, &m.version, data.len() as u64) {
        problems.push(format!("Chai couldn't be added to Windows' installed apps list ({e})."));
    }
    if cfg!(windows) {
        let mut cmd = Command::new(&exe);
        cmd.arg("--register-browser");
        let _ = hidden(cmd).status();
    }

    let mut text = if was_running {
        "Chai is open right now. Close it and open it again to use the new version.".to_string()
    } else {
        format!(
            "Find it in the Start menu{}. Chai keeps itself up to date.",
            if opts.desktop { " and on your desktop" } else { "" }
        )
    };
    for p in problems {
        text.push_str("\n\n");
        text.push_str(&p);
    }
    Ok(Done {
        title: format!("Chai {} is installed", m.version),
        text,
        launch: (!was_running).then_some(exe),
        auto_launch: opts.launch && !was_running,
    })
}

fn is_running(exe: &Path) -> bool {
    cfg!(windows)
        && exe.is_file()
        && fs::OpenOptions::new().append(true).open(exe).err().and_then(|e| e.raw_os_error()) == Some(32)
}

fn launch(exe: &Path) {
    let mut cmd = Command::new(exe);
    if let Some(dir) = exe.parent() {
        cmd.current_dir(dir);
    }
    let _ = cmd.spawn();
}

fn hidden(mut cmd: Command) -> Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    #[cfg(not(windows))]
    let _ = &mut cmd;
    cmd
}

fn powershell(script: &str, env: &[(&str, &Path)]) -> Result<(), String> {
    if !cfg!(windows) {
        return Ok(());
    }
    let mut cmd = Command::new("powershell.exe");
    cmd.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script]);
    for (k, v) in env {
        cmd.env(k, v);
    }
    let out = hidden(cmd).output().map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).lines().next().unwrap_or("PowerShell failed").trim().to_string())
    }
}

fn create_shortcuts(exe: &Path, dir: &Path, icon: &Path, desktop: bool) -> Result<(), String> {
    let script = format!(
        "$ErrorActionPreference = 'Stop'
         $ws = New-Object -ComObject WScript.Shell
         $places = @('Programs'{})
         foreach ($place in $places) {{
           $s = $ws.CreateShortcut([IO.Path]::Combine([Environment]::GetFolderPath($place), '{SHORTCUT}'))
           $s.TargetPath = $env:CHAI_EXE
           $s.WorkingDirectory = $env:CHAI_DIR
           $s.IconLocation = $env:CHAI_ICON + ',0'
           $s.Description = 'Chai Browser'
           $s.Save()
         }}",
        if desktop { ", 'Desktop'" } else { "" }
    );
    powershell(&script, &[("CHAI_EXE", exe), ("CHAI_DIR", dir), ("CHAI_ICON", icon)])
}

fn remove_shortcuts() {
    let script = format!(
        "foreach ($place in 'Programs', 'Desktop') {{
           $p = [IO.Path]::Combine([Environment]::GetFolderPath($place), '{SHORTCUT}')
           if (Test-Path -LiteralPath $p) {{ Remove-Item -LiteralPath $p -Force }}
         }}"
    );
    let _ = powershell(&script, &[]);
}

fn reg(args: &[&str]) -> Result<(), String> {
    if !cfg!(windows) {
        return Ok(());
    }
    let mut cmd = Command::new("reg.exe");
    cmd.args(args);
    let out = hidden(cmd).output().map_err(|e| e.to_string())?;
    if out.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&out.stderr).trim().to_string()) }
}

fn register(dir: &Path, icon: &Path, uninstaller: &Path, version: &str, size: u64) -> Result<(), String> {
    let s = |p: &Path| p.display().to_string();
    let uninstall = format!("\"{}\" --uninstall", s(uninstaller));
    let size_kb = ((size + ICON_ICO.len() as u64) / 1024 + 1).to_string();
    let repo_url = format!("https://github.com/{}", config().repo);
    let values: [(&str, &str, String); 10] = [
        ("DisplayName", "REG_SZ", "Chai".into()),
        ("DisplayVersion", "REG_SZ", version.into()),
        ("Publisher", "REG_SZ", "Chai".into()),
        ("DisplayIcon", "REG_SZ", s(icon)),
        ("InstallLocation", "REG_SZ", s(dir)),
        ("UninstallString", "REG_SZ", uninstall),
        ("URLInfoAbout", "REG_SZ", repo_url),
        ("EstimatedSize", "REG_DWORD", size_kb),
        ("NoModify", "REG_DWORD", "1".into()),
        ("NoRepair", "REG_DWORD", "1".into()),
    ];
    for (name, kind, data) in &values {
        reg(&["add", UNINSTALL_KEY, "/v", name, "/t", kind, "/d", data, "/f"])?;
    }
    Ok(())
}

fn uninstall(remove_data: bool, report: Report) -> Result<Done, String> {
    report("Uninstalling Chai", None);
    let dir = install_dir();
    let exe = dir.join(EXE_NAME);
    if is_running(&exe) {
        return Err("Chai is still open. Close all Chai windows, then try again.".into());
    }
    remove_shortcuts();
    let _ = reg(&["delete", UNINSTALL_KEY, "/f"]);
    unregister_browser();
    if dir.exists() {
        retry(|| fs::remove_dir_all(&dir)).map_err(|e| {
            format!("Some files in {} couldn't be removed ({e}). Close Chai and try again.", dir.display())
        })?;
    }
    let mut text = "Chai was removed from this computer.".to_string();
    if remove_data {
        report("Deleting your browsing data", None);
        let mut left = Vec::new();
        for var in ["APPDATA", "LOCALAPPDATA"] {
            if let Some(base) = std::env::var_os(var) {
                let data = PathBuf::from(base).join("Chai");
                if data.exists() && retry(|| fs::remove_dir_all(&data)).is_err() {
                    left.push(data.display().to_string());
                }
            }
        }
        text = if left.is_empty() {
            "Chai and your browsing data were removed from this computer.".into()
        } else {
            format!("Chai was removed. Some data was still in use and is left in:\n{}", left.join("\n"))
        };
    } else {
        text.push_str(" Your bookmarks, history and settings are kept in case you install it again.");
    }
    Ok(Done { title: "Chai was uninstalled".into(), text, launch: None, auto_launch: false })
}

fn unregister_browser() {
    for key in [
        r"HKCU\Software\Clients\StartMenuInternet\Chai",
        r"HKCU\Software\Classes\ChaiURL",
        r"HKCU\Software\Classes\ChaiHTML",
    ] {
        let _ = reg(&["delete", key, "/f"]);
    }
    let _ = reg(&["delete", r"HKCU\Software\RegisteredApplications", "/v", "Chai", "/f"]);
    for ext in [".htm", ".html", ".shtml", ".xht", ".xhtml", ".svg", ".pdf", ".webp", ".mht"] {
        let key = format!(r"HKCU\Software\Classes\{ext}\OpenWithProgids");
        let _ = reg(&["delete", &key, "/v", "ChaiHTML", "/f"]);
    }
}

fn retry(f: impl Fn() -> std::io::Result<()>) -> std::io::Result<()> {
    let mut last = Ok(());
    for _ in 0..10 {
        last = f();
        if last.is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    last
}

fn delete_self_later() {
    let Ok(me) = std::env::current_exe() else { return };
    let in_temp = me.parent().is_some_and(|p| fs::canonicalize(p).ok() == fs::canonicalize(std::env::temp_dir()).ok());
    if !cfg!(windows) || !in_temp {
        return;
    }
    let mut cmd = Command::new("cmd.exe");
    cmd.env("CHAI_SELF", &me);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.raw_arg("/d /c \"ping -n 3 127.0.0.1 >nul & del /f /q \"%CHAI_SELF%\"\"");
    }
    let _ = hidden(cmd).spawn();
}

#[cfg(windows)]
fn wait_for_exit(pid: u32, timeout: Duration) {
    type Handle = *mut std::ffi::c_void;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
        fn WaitForSingleObject(handle: Handle, ms: u32) -> u32;
        fn CloseHandle(handle: Handle) -> i32;
    }
    unsafe {
        let h = OpenProcess(0x0010_0000, 0, pid);
        if !h.is_null() {
            WaitForSingleObject(h, timeout.as_millis() as u32);
            CloseHandle(h);
        }
    }
}

#[cfg(not(windows))]
fn wait_for_exit(_pid: u32, _timeout: Duration) {}

fn fatal(text: &str) {
    eprintln!("chai_installer: {text}");
    #[cfg(windows)]
    {
        #[link(name = "user32")]
        unsafe extern "system" {
            fn MessageBoxW(hwnd: isize, text: *const u16, caption: *const u16, kind: u32) -> i32;
        }
        let w = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
        let msg = format!(
            "Chai Setup couldn't start: {text}\n\nChai needs the Microsoft Edge WebView2 Runtime, which comes with \
             Windows 10 and 11. If it's missing, get it from https://go.microsoft.com/fwlink/p/?LinkId=2124703"
        );
        let (t, c) = (w(&msg), w("Chai Setup"));
        unsafe { MessageBoxW(0, t.as_ptr(), c.as_ptr(), 0x10) };
    }
}
