#![cfg_attr(not(windows), allow(dead_code))]

use std::path::{Path, PathBuf};

pub const APP_NAME: &str = "Chai";
const URL_CLASS: &str = "ChaiURL";
const FILE_CLASS: &str = "ChaiHTML";
const FILE_TYPES: [&str; 9] = [".htm", ".html", ".shtml", ".xht", ".xhtml", ".svg", ".pdf", ".webp", ".mht"];
const LINK_TYPES: [&str; 2] = ["http", "https"];
const CAPABILITIES: &str = r"Software\Clients\StartMenuInternet\Chai\Capabilities";

pub fn supported() -> bool {
    cfg!(windows)
}

pub fn is_default() -> bool {
    #[cfg(windows)]
    {
        LINK_TYPES.iter().all(|scheme| {
            win::get_string(
                &format!(r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\{scheme}\UserChoice"),
                "ProgId",
            )
            .is_some_and(|p| p.eq_ignore_ascii_case(URL_CLASS))
        })
    }
    #[cfg(not(windows))]
    false
}

fn icon_path(exe: &Path) -> PathBuf {
    let beside = exe.with_file_name("chai.ico");
    if beside.is_file() {
        return beside;
    }
    const ICO: &[u8] = include_bytes!("../assets/chai.ico");
    let copy = crate::storage::web_data_dir().parent().map(|p| p.join("chai.ico")).unwrap_or(beside);
    if std::fs::read(&copy).ok().as_deref() != Some(ICO) {
        let _ = std::fs::create_dir_all(copy.parent().unwrap_or(Path::new(".")));
        let _ = std::fs::write(&copy, ICO);
    }
    copy
}

pub fn register() -> Result<(), String> {
    #[cfg(windows)]
    {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let exe_s = exe.display().to_string();
        let icon = format!("{},0", icon_path(&exe).display());
        let open = format!("\"{exe_s}\" \"%1\"");
        let client = r"Software\Clients\StartMenuInternet\Chai";
        let set = |key: &str, name: &str, value: &str| win::set_string(key, name, value);

        set(client, "", "Chai")?;
        set(&format!(r"{client}\DefaultIcon"), "", &icon)?;
        set(&format!(r"{client}\shell\open\command"), "", &format!("\"{exe_s}\""))?;
        set(CAPABILITIES, "ApplicationName", "Chai")?;
        set(CAPABILITIES, "ApplicationDescription", "A fast, lightweight and customizable web browser.")?;
        set(CAPABILITIES, "ApplicationIcon", &icon)?;
        set(&format!(r"{CAPABILITIES}\StartMenu"), "StartMenuInternet", "Chai")?;
        for scheme in LINK_TYPES {
            set(&format!(r"{CAPABILITIES}\URLAssociations"), scheme, URL_CLASS)?;
        }
        for ext in FILE_TYPES {
            set(&format!(r"{CAPABILITIES}\FileAssociations"), ext, FILE_CLASS)?;
            set(&format!(r"Software\Classes\{ext}\OpenWithProgids"), FILE_CLASS, "")?;
        }
        set(r"Software\RegisteredApplications", APP_NAME, CAPABILITIES)?;

        for (class, name) in [(URL_CLASS, "Chai URL"), (FILE_CLASS, "Chai HTML Document")] {
            let base = format!(r"Software\Classes\{class}");
            set(&base, "", name)?;
            set(&base, "FriendlyTypeName", name)?;
            set(&format!(r"{base}\DefaultIcon"), "", &icon)?;
            set(&format!(r"{base}\shell\open\command"), "", &open)?;
            set(&format!(r"{base}\Application"), "ApplicationName", "Chai")?;
            set(&format!(r"{base}\Application"), "ApplicationIcon", &icon)?;
        }
        set(&format!(r"Software\Classes\{URL_CLASS}"), "URL Protocol", "")?;
        win::notify_associations_changed();
        Ok(())
    }
    #[cfg(not(windows))]
    Err("Setting the default browser is only supported on Windows.".into())
}

pub fn ask_windows() -> Result<(), String> {
    register()?;
    #[cfg(windows)]
    win::shell_open(&format!("ms-settings:defaultapps?registeredAppUser={APP_NAME}"));
    Ok(())
}

#[cfg(windows)]
mod win {
    use std::ffi::c_void;

    const HKEY_CURRENT_USER: isize = 0x8000_0001u32 as i32 as isize;
    const REG_SZ: u32 = 1;
    const RRF_RT_REG_SZ: u32 = 0x2;

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegSetKeyValueW(
            key: isize,
            sub: *const u16,
            name: *const u16,
            kind: u32,
            data: *const c_void,
            len: u32,
        ) -> i32;
        fn RegGetValueW(
            key: isize,
            sub: *const u16,
            name: *const u16,
            flags: u32,
            kind: *mut u32,
            data: *mut c_void,
            len: *mut u32,
        ) -> i32;
    }
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SHChangeNotify(event: i32, flags: u32, a: *const c_void, b: *const c_void);
        fn ShellExecuteW(
            hwnd: isize,
            op: *const u16,
            file: *const u16,
            params: *const u16,
            dir: *const u16,
            show: i32,
        ) -> isize;
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    pub fn set_string(key: &str, name: &str, value: &str) -> Result<(), String> {
        let (k, n, v) = (wide(key), wide(name), wide(value));
        let rc = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                k.as_ptr(),
                if name.is_empty() { std::ptr::null() } else { n.as_ptr() },
                REG_SZ,
                v.as_ptr().cast(),
                (v.len() * 2) as u32,
            )
        };
        if rc == 0 { Ok(()) } else { Err(format!("Windows refused to save Chai's registration (error {rc}).")) }
    }

    pub fn get_string(key: &str, name: &str) -> Option<String> {
        let (k, n) = (wide(key), wide(name));
        let mut buf = vec![0u16; 512];
        let mut len = (buf.len() * 2) as u32;
        let rc = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                k.as_ptr(),
                n.as_ptr(),
                RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                buf.as_mut_ptr().cast(),
                &mut len,
            )
        };
        if rc != 0 {
            return None;
        }
        let chars = (len as usize / 2).min(buf.len());
        let s = String::from_utf16_lossy(&buf[..chars]);
        Some(s.trim_end_matches('\0').to_string())
    }

    pub fn notify_associations_changed() {
        const SHCNE_ASSOCCHANGED: i32 = 0x0800_0000;
        unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, 0, std::ptr::null(), std::ptr::null()) };
    }

    pub fn shell_open(target: &str) {
        let (op, t) = (wide("open"), wide(target));
        unsafe { ShellExecuteW(0, op.as_ptr(), t.as_ptr(), std::ptr::null(), std::ptr::null(), 1) };
    }
}
