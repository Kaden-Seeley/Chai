use crate::{net, release_core::ReleaseConfig, storage, updater};
use serde_json::{Value, json};
use std::{fs, path::PathBuf, time::Duration};

pub const HEARTBEAT: Duration = Duration::from_secs(12 * 60 * 60);
pub const FIRST_EVENT: Duration = Duration::from_secs(10);
const ID_FILE: &str = "analytics-id";

fn config() -> &'static ReleaseConfig {
    updater::config()
}

pub fn available() -> bool {
    config().analytics_configured()
        && (!cfg!(debug_assertions) || std::env::var_os("CHAI_ANALYTICS_IN_DEBUG").is_some())
}

fn id_path() -> PathBuf {
    storage::data_dir().join(ID_FILE)
}

fn client_id() -> Option<(String, bool)> {
    let path = id_path();
    if let Ok(id) = fs::read_to_string(&path) {
        let id = id.trim().to_string();
        if !id.is_empty() {
            return Some((id, false));
        }
    }
    let mut bytes = [0u8; 8];
    getrandom::fill(&mut bytes).ok()?;
    let id = format!(
        "{}.{}",
        u32::from_le_bytes(bytes[..4].try_into().ok()?),
        u32::from_le_bytes(bytes[4..].try_into().ok()?)
    );
    fs::write(&path, &id).ok()?;
    Some((id, true))
}

pub fn forget() {
    let _ = fs::remove_file(id_path());
}

pub fn send(event: &'static str, session: u64) {
    std::thread::spawn(move || {
        let Some((id, new)) = client_id() else { return };
        let mut events = Vec::new();
        if new {
            events.push(event_json("chai_install", session));
        }
        events.push(event_json(event, session));
        let body = json!({
            "client_id": id,
            "non_personalized_ads": true,
            "user_properties": { "app_version": { "value": updater::VERSION } },
            "device": { "category": "desktop", "operating_system": "Windows" },
            "events": events,
        });
        let ua = format!("Chai/{}", updater::VERSION);
        if net::post_json(&config().analytics_url(false), &ua, body.to_string().as_bytes()).is_err() && new {
            forget();
        }
    });
}

fn event_json(name: &str, session: u64) -> Value {
    json!({
        "name": name,
        "params": {
            "session_id": session,
            "engagement_time_msec": 1000,
            "app_version": updater::VERSION,
        },
    })
}
