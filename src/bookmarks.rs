use crate::storage::{self, BOOKMARKS_FILE};
use serde::{Deserialize, Serialize};

pub const DEFAULT_FOLDER: &str = "Bookmarks";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Bookmark {
    pub id: u64,
    pub title: String,
    pub url: String,
    #[serde(default)]
    pub folder: String,
    #[serde(default)]
    pub added: u64,
    #[serde(default)]
    pub icon: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct BookmarkStore {
    pub items: Vec<Bookmark>,
    pub next_id: u64,
    #[serde(skip)]
    pub dirty: bool,
}

fn clean_folder(folder: &str) -> String {
    let f = folder.trim();
    if f.is_empty() { DEFAULT_FOLDER.into() } else { f.chars().take(80).collect() }
}

impl BookmarkStore {
    pub fn load() -> Self {
        let mut s: Self = storage::load(BOOKMARKS_FILE);
        let max = s.items.iter().map(|b| b.id).max().unwrap_or(0);
        s.next_id = s.next_id.max(max + 1);
        s
    }

    pub fn save(&mut self) {
        if self.dirty {
            storage::save_logged(BOOKMARKS_FILE, self);
            self.dirty = false;
        }
    }

    pub fn add(&mut self, title: &str, url: &str, folder: &str) -> u64 {
        let id = self.next_id.max(1);
        self.next_id = id + 1;
        self.items.push(Bookmark {
            id,
            title: if title.trim().is_empty() { url.to_string() } else { title.trim().to_string() },
            url: url.trim().to_string(),
            folder: clean_folder(folder),
            added: storage::now_ms(),
            icon: String::new(),
        });
        self.dirty = true;
        id
    }

    pub fn update(&mut self, id: u64, title: Option<&str>, url: Option<&str>, folder: Option<&str>) -> bool {
        let Some(b) = self.items.iter_mut().find(|b| b.id == id) else { return false };
        if let Some(t) = title {
            b.title = t.trim().to_string();
        }
        if let Some(u) = url.map(str::trim).filter(|u| !u.is_empty()) {
            b.url = u.to_string();
        }
        if let Some(f) = folder {
            b.folder = clean_folder(f);
        }
        self.dirty = true;
        true
    }

    pub fn remove(&mut self, id: u64) -> bool {
        let before = self.items.len();
        self.items.retain(|b| b.id != id);
        self.dirty |= self.items.len() != before;
        self.items.len() != before
    }

    pub fn set_icon(&mut self, url: &str, icon: &str) -> bool {
        let mut changed = false;
        for b in self.items.iter_mut().filter(|b| b.url == url && b.icon != icon) {
            b.icon = icon.to_string();
            changed = true;
        }
        self.dirty |= changed;
        changed
    }

    pub fn find_by_url(&self, url: &str) -> Option<&Bookmark> {
        self.items.iter().find(|b| b.url == url)
    }

    pub fn get(&self, id: u64) -> Option<&Bookmark> {
        self.items.iter().find(|b| b.id == id)
    }

    pub fn folders(&self) -> Vec<String> {
        let mut f: Vec<String> = self.items.iter().map(|b| clean_folder(&b.folder)).collect();
        f.push(DEFAULT_FOLDER.into());
        f.sort_unstable_by_key(|s| (s != DEFAULT_FOLDER, s.to_lowercase()));
        f.dedup();
        f
    }
}
