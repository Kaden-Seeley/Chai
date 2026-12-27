use serde::{Deserialize, Serialize};
use std::path::Path;

const FLAGS_WITH_VALUE: [&str; 2] = ["--updated-from", "--wait-pid"];

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Request {
    pub args: Vec<String>,
    pub cwd: String,
}

impl Request {
    pub fn from_command_line() -> Self {
        let mut args = Vec::new();
        let mut it = std::env::args().skip(1);
        while let Some(a) = it.next() {
            if FLAGS_WITH_VALUE.contains(&a.as_str()) {
                it.next();
            } else if !a.starts_with("--") && !a.trim().is_empty() {
                args.push(a);
            }
        }
        let cwd = std::env::current_dir().map(|d| d.display().to_string()).unwrap_or_default();
        Self { args, cwd }
    }

    pub fn urls(&self) -> Vec<String> {
        self.args.iter().filter_map(|a| to_url(a, Path::new(&self.cwd))).collect()
    }
}

fn to_url(arg: &str, cwd: &Path) -> Option<String> {
    let arg = arg.trim().trim_matches('"');
    let lower = arg.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return Some(arg.to_string());
    }
    if lower.starts_with("file:") {
        return Some(arg.to_string());
    }
    let path = Path::new(arg);
    let path = if path.is_absolute() { path.to_path_buf() } else { cwd.join(path) };
    path.is_file().then(|| file_url(&path))
}

pub fn file_url(path: &Path) -> String {
    let s = path.display().to_string();
    let s = s.strip_prefix(r"\\?\").unwrap_or(&s);
    let (prefix, rest) = match s.strip_prefix(r"\\") {
        Some(unc) => ("file://", unc.to_string()),
        None if s.starts_with('/') => ("file://", s.to_string()),
        None => ("file:///", s.to_string()),
    };
    let mut out = String::from(prefix);
    for c in rest.chars() {
        match c {
            '\\' => out.push('/'),
            ' ' => out.push_str("%20"),
            '%' => out.push_str("%25"),
            '#' => out.push_str("%23"),
            '?' => out.push_str("%3F"),
            c => out.push(c),
        }
    }
    out
}

#[cfg_attr(not(windows), allow(dead_code))]
fn pipe_name() -> String {
    let user: String = std::env::var("USERNAME")
        .unwrap_or_default()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        .collect();
    format!(r"\\.\pipe\ChaiBrowser-{user}")
}

pub fn forward(req: &Request) -> bool {
    #[cfg(windows)]
    {
        use std::io::Write;
        let Ok(json) = serde_json::to_vec(req) else { return false };
        for _ in 0..20 {
            match std::fs::OpenOptions::new().write(true).open(pipe_name()) {
                Ok(mut pipe) => {
                    win::allow_foreground();
                    return pipe.write_all(&json).is_ok();
                }
                Err(e) if e.raw_os_error() == Some(231) => std::thread::sleep(std::time::Duration::from_millis(50)),
                Err(_) => return false,
            }
        }
        false
    }
    #[cfg(not(windows))]
    {
        let _ = req;
        false
    }
}

pub fn listen(on_request: impl Fn(Request) + Send + 'static) {
    #[cfg(windows)]
    std::thread::spawn(move || win::serve(&pipe_name(), &on_request));
    #[cfg(not(windows))]
    let _ = on_request;
}

#[cfg(windows)]
mod win {
    use super::Request;
    use std::{ffi::c_void, fs::File, io::Read, os::windows::io::FromRawHandle};

    type Handle = *mut c_void;
    const INVALID: Handle = -1isize as Handle;
    const PIPE_ACCESS_INBOUND: u32 = 0x1;
    const FILE_FLAG_FIRST_PIPE_INSTANCE: u32 = 0x0008_0000;
    const PIPE_REJECT_REMOTE_CLIENTS: u32 = 0x8;
    const ERROR_PIPE_CONNECTED: i32 = 535;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateNamedPipeW(
            name: *const u16,
            open_mode: u32,
            pipe_mode: u32,
            max: u32,
            out_buf: u32,
            in_buf: u32,
            timeout: u32,
            security: *const c_void,
        ) -> Handle;
        fn ConnectNamedPipe(pipe: Handle, overlapped: *mut c_void) -> i32;
        fn CloseHandle(handle: Handle) -> i32;
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn AllowSetForegroundWindow(pid: u32) -> i32;
    }

    pub fn allow_foreground() {
        unsafe { AllowSetForegroundWindow(u32::MAX) };
    }

    pub fn serve(name: &str, on_request: &dyn Fn(Request)) {
        let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
        let mut first = true;
        loop {
            let flags = PIPE_ACCESS_INBOUND | if first { FILE_FLAG_FIRST_PIPE_INSTANCE } else { 0 };
            let pipe = unsafe {
                CreateNamedPipeW(
                    wide.as_ptr(),
                    flags,
                    PIPE_REJECT_REMOTE_CLIENTS,
                    255,
                    0,
                    64 * 1024,
                    0,
                    std::ptr::null(),
                )
            };
            if pipe == INVALID || pipe.is_null() {
                return;
            }
            first = false;
            let ok = unsafe { ConnectNamedPipe(pipe, std::ptr::null_mut()) } != 0
                || std::io::Error::last_os_error().raw_os_error() == Some(ERROR_PIPE_CONNECTED);
            if !ok {
                unsafe { CloseHandle(pipe) };
                continue;
            }
            let file = unsafe { File::from_raw_handle(pipe) };
            let mut data = Vec::new();
            let mut buf = [0u8; 4096];
            let mut reader = file.take(256 * 1024);
            loop {
                match reader.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => data.extend_from_slice(&buf[..n]),
                }
            }
            if let Ok(req) = serde_json::from_slice::<Request>(&data) {
                on_request(req);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_urls_are_escaped() {
        assert_eq!(file_url(Path::new(r"C:\My Files\a#1.html")), "file:///C:/My%20Files/a%231.html");
        assert_eq!(file_url(Path::new(r"\\server\share\a.html")), "file://server/share/a.html");
        assert_eq!(file_url(Path::new("/tmp/x y.html")), "file:///tmp/x%20y.html");
    }

    #[test]
    fn only_web_links_and_real_files_open() {
        let cwd = std::env::temp_dir();
        let f = cwd.join("chai-instance-test.html");
        std::fs::write(&f, "<p>hi</p>").unwrap();
        let req = Request {
            args: vec![
                "https://example.com/".into(),
                "javascript:alert(1)".into(),
                "chai-instance-test.html".into(),
                "missing-file.html".into(),
                "mailto:a@b.c".into(),
            ],
            cwd: cwd.display().to_string(),
        };
        let urls = req.urls();
        assert_eq!(urls.len(), 2);
        assert_eq!(urls[0], "https://example.com/");
        assert!(urls[1].starts_with("file://") && urls[1].ends_with("chai-instance-test.html"));
        let _ = std::fs::remove_file(f);
    }
}
