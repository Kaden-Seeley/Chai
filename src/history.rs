use crate::storage::{self, HISTORY_FILE};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

const MAX_ENTRIES: usize = 20_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub url: String,
    pub title: String,
    pub last_visit: u64,
    pub visits: u32,
}

#[derive(Default)]
pub struct History {
    map: HashMap<String, Entry>,
    pub dirty: bool,
}

#[derive(Serialize)]
pub struct Site {
    pub url: String,
    pub title: String,
    pub host: String,
}

impl History {
    pub fn load() -> Self {
        let entries: Vec<Entry> = storage::load(HISTORY_FILE);
        Self { map: entries.into_iter().map(|e| (e.url.clone(), e)).collect(), dirty: false }
    }

    pub fn save(&mut self) {
        if self.dirty {
            let list: Vec<&Entry> = self.map.values().collect();
            storage::save_logged(HISTORY_FILE, &list);
            self.dirty = false;
        }
    }

    pub fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.map.values()
    }

    pub fn record(&mut self, url: &str, title: &str) {
        let now = storage::now_ms();
        let e = self.map.entry(url.to_string()).or_insert_with(|| Entry {
            url: url.to_string(),
            title: String::new(),
            last_visit: 0,
            visits: 0,
        });
        if now.saturating_sub(e.last_visit) > 3_000 {
            e.visits = e.visits.saturating_add(1);
        }
        e.last_visit = now;
        if !title.is_empty() {
            e.title = title.to_string();
        }
        self.dirty = true;
        if self.map.len() > MAX_ENTRIES {
            self.prune();
        }
    }

    pub fn import(&mut self, entries: Vec<Entry>) -> usize {
        let mut added = 0;
        for e in entries {
            match self.map.get_mut(&e.url) {
                Some(cur) => {
                    if e.last_visit > cur.last_visit {
                        cur.last_visit = e.last_visit;
                    }
                    cur.visits = cur.visits.max(e.visits);
                    if cur.title.is_empty() {
                        cur.title = e.title;
                    }
                }
                None => {
                    self.map.insert(e.url.clone(), e);
                    added += 1;
                }
            }
        }
        if self.map.len() > MAX_ENTRIES {
            self.prune();
        }
        self.dirty = true;
        added
    }

    pub fn update_title(&mut self, url: &str, title: &str) {
        if let Some(e) = self.map.get_mut(url)
            && !title.is_empty()
            && e.title != title
        {
            e.title = title.to_string();
            self.dirty = true;
        }
    }

    fn prune(&mut self) {
        let mut times: Vec<u64> = self.map.values().map(|e| e.last_visit).collect();
        times.sort_unstable();
        let cutoff = times[times.len() / 10];
        self.map.retain(|_, e| e.last_visit > cutoff);
    }

    pub fn query(&self, text: &str, before: Option<u64>, limit: usize) -> Vec<Entry> {
        let q = text.trim().to_lowercase();
        let mut list: Vec<&Entry> = self
            .map
            .values()
            .filter(|e| before.is_none_or(|b| e.last_visit < b))
            .filter(|e| q.is_empty() || e.url.to_lowercase().contains(&q) || e.title.to_lowercase().contains(&q))
            .collect();
        list.sort_unstable_by_key(|e| std::cmp::Reverse(e.last_visit));
        list.into_iter().take(limit).cloned().collect()
    }

    pub fn recent(&self, limit: usize) -> Vec<Entry> {
        self.query("", None, limit)
    }

    pub fn frequent(&self, limit: usize) -> Vec<Site> {
        let mut by_host: HashMap<&str, (u32, &Entry)> = HashMap::new();
        for e in self.map.values() {
            let h = crate::urls::host(&e.url);
            if h.is_empty() {
                continue;
            }
            let slot = by_host.entry(h).or_insert((0, e));
            slot.0 += e.visits;
            if e.visits > slot.1.visits {
                slot.1 = e;
            }
        }
        let mut list: Vec<_> = by_host.into_iter().filter(|(_, (v, _))| *v >= 2).collect();
        list.sort_unstable_by_key(|e| std::cmp::Reverse(e.1.0));
        list.into_iter()
            .take(limit)
            .map(|(host, (_, e))| {
                let scheme = if e.url.starts_with("http://") { "http" } else { "https" };
                Site {
                    url: format!("{scheme}://{host}/"),
                    title: if e.title.is_empty() {
                        host.trim_start_matches("www.").to_string()
                    } else {
                        e.title.clone()
                    },
                    host: host.to_string(),
                }
            })
            .collect()
    }

    pub fn remove(&mut self, url: &str) {
        if self.map.remove(url).is_some() {
            self.dirty = true;
        }
    }

    pub fn clear_since(&mut self, since_ms: u64) {
        let before = self.map.len();
        self.map.retain(|_, e| e.last_visit < since_ms);
        if self.map.len() != before {
            self.dirty = true;
        }
    }
}
