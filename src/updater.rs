use crate::{
    net::{self, NetError},
    release_core::{self as core, Manifest, ReleaseConfig},
    storage,
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::OnceLock,
    time::Duration,
};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const CONFIG_TEXT: &str = include_str!("../chai-release.toml");
const PENDING_FILE: &str = "pending.json";
pub const FIRST_CHECK: Duration = Duration::from_secs(6);
pub const RECHECK: Duration = Duration::from_secs(6 * 60 * 60);
const MAX_MANIFEST: u64 = 256 * 1024;
const MAX_EXE: u64 = 400 * 1024 * 1024;

pub fn config() -> &'static ReleaseConfig {
    static C: OnceLock<ReleaseConfig> = OnceLock::new();
    C.get_or_init(|| ReleaseConfig {
        ga_measurement_id: option_env!("CHAI_GA_ID").unwrap_or_default().into(),
        ga_api_secret: option_env!("CHAI_GA_SECRET").unwrap_or_default().into(),
        ..ReleaseConfig::parse(CONFIG_TEXT)
    })
}

pub fn disabled_reason() -> Option<&'static str> {
    if cfg!(debug_assertions) && std::env::var_os("CHAI_UPDATES_IN_DEBUG").is_none() {
        return Some("Updates are off in development builds. Release builds update automatically.");
    }
    if !config().is_configured() {
        return Some("This copy of Chai wasn't built with an update source, so it can't update itself.");
    }
    None
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum Status {
    Idle,
    Disabled {
        reason: String,
    },
    Checking,
    UpToDate {
        checked: u64,
    },
    Downloading {
        version: String,
    },
    Ready {
        version: String,
        notes: String,
    },
    Error {
        message: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Pending {
    pub manifest: Manifest,
    pub path: PathBuf,
}

fn updates_dir() -> PathBuf {
    storage::web_data_dir().parent().map(|p| p.join("Updates")).unwrap_or_else(|| storage::data_dir().join("Updates"))
}

fn user_agent() -> String {
    format!("Chai/{VERSION} (Windows; updater)")
}

pub fn check(report: &dyn Fn(Status)) -> Status {
    if let Some(reason) = disabled_reason() {
        return Status::Disabled { reason: reason.into() };
    }
    match check_inner(report) {
        Ok(s) => s,
        Err(message) => Status::Error { message },
    }
}

fn check_inner(report: &dyn Fn(Status)) -> Result<Status, String> {
    let cfg = config();
    let key = cfg.verifying_key().ok_or("The update key is invalid.")?;
    let up_to_date = || Status::UpToDate { checked: storage::now_ms() };

    let bytes = match net::get(&cfg.manifest_url(), &user_agent(), MAX_MANIFEST) {
        Ok(b) => b,
        Err(NetError::NotFound) => return Ok(up_to_date()),
        Err(e) => return Err(format!("Couldn't check for updates: {e}")),
    };
    let m = Manifest::parse(&bytes)?;
    m.verify(&key)?;

    if !core::is_newer(&m.version, VERSION) {
        clear_pending();
        return Ok(up_to_date());
    }
    if let Some(p) = pending()
        && p.manifest == m
    {
        return Ok(Status::Ready { version: m.version.clone(), notes: m.notes.clone() });
    }
    if m.size > MAX_EXE {
        return Err("The update is unexpectedly large, so it wasn't downloaded.".into());
    }

    report(Status::Downloading { version: m.version.clone() });
    let data = net::get(&m.url, &user_agent(), m.size + 1).map_err(|e| format!("The update download failed: {e}"))?;
    if data.len() as u64 != m.size || core::sha256_hex(&data) != m.sha256.to_ascii_lowercase() {
        return Err(
            "The downloaded update was damaged or altered, so it was thrown away. Chai will try again later.".into()
        );
    }

    let dir = updates_dir();
    clear_pending();
    fs::create_dir_all(&dir).map_err(|e| format!("Couldn't save the update ({e})."))?;
    let path = dir.join(format!("Chai-{}.exe", sanitize(&m.version)));
    let part = path.with_extension("part");
    fs::write(&part, &data)
        .and_then(|_| fs::rename(&part, &path))
        .map_err(|e| format!("Couldn't save the update ({e})."))?;
    let pending = Pending { manifest: m.clone(), path };
    let json = serde_json::to_vec_pretty(&pending).map_err(|e| e.to_string())?;
    fs::write(dir.join(PENDING_FILE), json).map_err(|e| format!("Couldn't save the update ({e})."))?;
    Ok(Status::Ready { version: m.version, notes: m.notes })
}

fn sanitize(v: &str) -> String {
    v.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-')).collect()
}

pub fn pending() -> Option<Pending> {
    let text = fs::read(updates_dir().join(PENDING_FILE)).ok()?;
    let p: Pending = serde_json::from_slice(&text).ok()?;
    (core::is_newer(&p.manifest.version, VERSION) && p.path.is_file() && p.path.starts_with(updates_dir())).then_some(p)
}

pub fn clear_pending() {
    let dir = updates_dir();
    if let Ok(entries) = fs::read_dir(&dir) {
        for e in entries.flatten() {
            let _ = fs::remove_file(e.path());
        }
    }
}

pub fn install(p: &Pending) -> Result<PathBuf, String> {
    if disabled_reason().is_some() {
        return Err("Updates are off in this copy of Chai.".into());
    }
    let key = config().verifying_key().ok_or("The update key is invalid.")?;
    let verified = p.manifest.verify(&key).and_then(|_| {
        let data = fs::read(&p.path).map_err(|e| format!("Couldn't read the update ({e})."))?;
        if data.len() as u64 == p.manifest.size && core::sha256_hex(&data) == p.manifest.sha256.to_ascii_lowercase() {
            Ok(data)
        } else {
            Err("The downloaded update was damaged, so it was thrown away.".into())
        }
    });
    let data = match verified {
        Ok(d) => d,
        Err(e) => {
            clear_pending();
            return Err(e);
        }
    };

    let exe = std::env::current_exe().map_err(|e| format!("Couldn't find Chai's program file ({e})."))?;
    let old = old_path(&exe);
    let _ = fs::remove_file(&old);
    if let Err(e) = fs::rename(&exe, &old) {
        return Err(if e.kind() == std::io::ErrorKind::PermissionDenied {
            format!(
                "Chai can't update itself in {} because Windows doesn't allow changes there without \
                 administrator rights. Move Chai.exe to a folder you own (for example your user folder) \
                 and it will update itself from then on.",
                exe.parent().unwrap_or(&exe).display()
            )
        } else {
            format!("Couldn't install the update ({e}).")
        });
    }
    if let Err(e) = fs::write(&exe, &data) {
        let _ = fs::remove_file(&exe);
        let _ = fs::rename(&old, &exe);
        return Err(format!("Couldn't install the update ({e}). Chai is unchanged."));
    }
    clear_pending();
    record_installed(&exe, &p.manifest);
    Ok(exe)
}

fn record_installed(exe: &Path, m: &Manifest) {
    let Some(dir) = exe.parent() else { return };
    if let Ok(json) = serde_json::to_string_pretty(m) {
        let _ = fs::write(dir.join(core::MANIFEST_NAME), json + "\n");
    }
    if cfg!(windows) && dir.join(core::UNINSTALLER_NAME).is_file() {
        let mut cmd = std::process::Command::new("reg.exe");
        cmd.args(["add", core::UNINSTALL_KEY, "/v", "DisplayVersion", "/t", "REG_SZ", "/d", &m.version, "/f"]);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        let _ = cmd.output();
    }
}

fn old_path(exe: &Path) -> PathBuf {
    let name = exe.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "chai.exe".into());
    exe.with_file_name(format!("{name}.old"))
}

pub fn relaunch(exe: &Path, from_version: &str) -> Result<(), String> {
    std::process::Command::new(exe)
        .arg("--updated-from")
        .arg(from_version)
        .arg("--wait-pid")
        .arg(std::process::id().to_string())
        .arg("--restore")
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Couldn't start the updated Chai ({e})."))
}

#[derive(Debug, Default)]
pub struct Launch {
    pub updated_from: Option<String>,
    pub restore: bool,
    pub install_error: Option<String>,
}

pub fn on_launch() -> Launch {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let value = |flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).cloned();
    let mut launch = Launch {
        updated_from: value("--updated-from"),
        restore: args.iter().any(|a| a == "--restore"),
        install_error: None,
    };
    if let Some(pid) = value("--wait-pid").and_then(|p| p.parse::<u32>().ok()) {
        wait_for_exit(pid, Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(400));
    }
    if let Ok(exe) = std::env::current_exe() {
        let old = old_path(&exe);
        for _ in 0..10 {
            if !old.exists() || fs::remove_file(&old).is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(300));
        }
    }
    if let Some(p) = pending() {
        match install(&p) {
            Ok(exe) => {
                if relaunch(&exe, VERSION).is_ok() {
                    std::process::exit(0);
                }
            }
            Err(e) => launch.install_error = Some(e),
        }
    }
    launch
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
    const SYNCHRONIZE: u32 = 0x0010_0000;
    unsafe {
        let h = OpenProcess(SYNCHRONIZE, 0, pid);
        if !h.is_null() {
            WaitForSingleObject(h, timeout.as_millis() as u32);
            CloseHandle(h);
        }
    }
}

#[cfg(not(windows))]
fn wait_for_exit(_pid: u32, _timeout: Duration) {}
