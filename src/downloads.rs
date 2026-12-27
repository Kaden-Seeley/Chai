use crate::storage::{self, DOWNLOADS_FILE};
use serde::{Deserialize, Serialize};
use std::path::Path;

const MAX_ITEMS: usize = 300;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Download {
    pub id: u64,
    pub url: String,
    pub path: String,
    pub file_name: String,
    pub state: String,
    pub started: u64,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DownloadStore {
    pub items: Vec<Download>,
    pub next_id: u64,
    #[serde(skip)]
    pub dirty: bool,
    #[serde(skip)]
    pub session_count: u32,
}

fn file_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

impl DownloadStore {
    pub fn load() -> Self {
        let mut s: Self = storage::load(DOWNLOADS_FILE);
        for d in &mut s.items {
            if d.state == "progress" {
                d.state = "failed".into();
            }
        }
        let max = s.items.iter().map(|d| d.id).max().unwrap_or(0);
        s.next_id = s.next_id.max(max + 1);
        s
    }

    pub fn save(&mut self) {
        if self.dirty {
            storage::save_logged(DOWNLOADS_FILE, self);
            self.dirty = false;
        }
    }

    pub fn started(&mut self, url: &str, path: &Path) {
        let id = self.next_id.max(1);
        self.next_id = id + 1;
        self.items.insert(
            0,
            Download {
                id,
                url: url.to_string(),
                path: path.to_string_lossy().into_owned(),
                file_name: file_name(path),
                state: "progress".into(),
                started: storage::now_ms(),
            },
        );
        self.items.truncate(MAX_ITEMS);
        self.session_count += 1;
        self.dirty = true;
    }

    pub fn finished(&mut self, url: &str, path: Option<&Path>, ok: bool) {
        if let Some(d) = self.items.iter_mut().find(|d| d.url == url && d.state == "progress") {
            if let Some(p) = path.filter(|p| !p.as_os_str().is_empty()) {
                d.path = p.to_string_lossy().into_owned();
                d.file_name = file_name(p);
            }
            d.state = if ok { "done".into() } else { "failed".into() };
            self.dirty = true;
        }
    }

    pub fn active(&self) -> usize {
        self.items.iter().filter(|d| d.state == "progress").count()
    }

    pub fn get(&self, id: u64) -> Option<&Download> {
        self.items.iter().find(|d| d.id == id)
    }

    pub fn remove(&mut self, id: u64) {
        self.items.retain(|d| d.id != id);
        self.dirty = true;
    }

    pub fn clear(&mut self) {
        self.items.retain(|d| d.state == "progress");
        self.dirty = true;
    }
}
