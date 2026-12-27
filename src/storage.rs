use serde::{Serialize, de::DeserializeOwned};
use std::{
    fs, io,
    path::PathBuf,
    sync::OnceLock,
    time::{SystemTime, UNIX_EPOCH},
};

pub const SETTINGS_FILE: &str = "settings.json";
pub const HISTORY_FILE: &str = "history.json";
pub const BOOKMARKS_FILE: &str = "bookmarks.json";
pub const DOWNLOADS_FILE: &str = "downloads.json";
pub const SESSION_FILE: &str = "session.json";
pub const LETTER_FILE: &str = "letter-seen.json";

fn env_dir(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from)
}

pub fn home_dir() -> Option<PathBuf> {
    if cfg!(windows) { env_dir("USERPROFILE") } else { env_dir("HOME") }
}

pub fn data_dir() -> &'static PathBuf {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let base = if cfg!(windows) {
            env_dir("APPDATA")
        } else {
            env_dir("XDG_CONFIG_HOME").or_else(|| home_dir().map(|h| h.join(".config")))
        };
        let dir = base.unwrap_or_else(std::env::temp_dir).join("Chai");
        let _ = fs::create_dir_all(&dir);
        dir
    })
}

pub fn web_data_dir() -> PathBuf {
    let base = if cfg!(windows) { env_dir("LOCALAPPDATA") } else { None };
    match base {
        Some(b) => b.join("Chai").join("WebData"),
        None => data_dir().join("WebData"),
    }
}

pub fn is_new_profile() -> bool {
    ![SETTINGS_FILE, HISTORY_FILE, SESSION_FILE].iter().any(|f| data_dir().join(f).exists())
}

pub fn letter_unread() -> bool {
    !data_dir().join(LETTER_FILE).exists()
}

pub fn mark_letter_read() {
    save_logged(LETTER_FILE, &true);
}

pub fn default_downloads_dir() -> PathBuf {
    home_dir().unwrap_or_else(std::env::temp_dir).join("Downloads")
}

pub fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

pub fn load<T: DeserializeOwned + Default>(name: &str) -> T {
    let path = data_dir().join(name);
    match fs::read(&path) {
        Ok(bytes) => match serde_json::from_slice(&bytes) {
            Ok(value) => value,
            Err(err) => {
                eprintln!("chai: {name} is unreadable ({err}); starting fresh and keeping a backup");
                let _ = fs::rename(&path, path.with_extension("json.bak"));
                T::default()
            }
        },
        Err(_) => T::default(),
    }
}

pub fn save<T: Serialize + ?Sized>(name: &str, value: &T) -> io::Result<()> {
    let path = data_dir().join(name);
    let tmp = path.with_extension("tmp");
    let bytes = serde_json::to_vec(value).map_err(io::Error::other)?;
    fs::write(&tmp, bytes)?;
    fs::rename(&tmp, &path)
}

pub fn save_logged<T: Serialize + ?Sized>(name: &str, value: &T) {
    if let Err(err) = save(name, value) {
        eprintln!("chai: could not save {name}: {err}");
    }
}
