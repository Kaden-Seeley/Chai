use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
#[derive(Default)]
pub struct Shortcut {
    pub title: String,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct NewTabSettings {
    pub show_search: bool,
    pub show_shortcuts: bool,
    pub show_frequent: bool,
    pub show_recent: bool,
    pub show_clock: bool,
    pub clock24h: bool,
    pub show_discord_prompt: bool,
    pub show_default_prompt: bool,
    pub wallpaper: String,
    pub wallpaper_dim: u32,
    pub order: Vec<String>,
    pub shortcuts: Vec<Shortcut>,
}

impl Default for NewTabSettings {
    fn default() -> Self {
        let sc = |t: &str, u: &str| Shortcut { title: t.into(), url: u.into() };
        Self {
            show_search: true,
            show_shortcuts: true,
            show_frequent: false,
            show_recent: false,
            show_clock: true,
            clock24h: false,
            show_discord_prompt: true,
            show_default_prompt: true,
            wallpaper: "photos".into(),
            wallpaper_dim: 30,
            order: vec!["clock".into(), "search".into(), "shortcuts".into(), "frequent".into(), "recent".into()],
            shortcuts: vec![
                sc("YouTube", "https://www.youtube.com/"),
                sc("Wikipedia", "https://www.wikipedia.org/"),
                sc("GitHub", "https://github.com/"),
                sc("Reddit", "https://www.reddit.com/"),
            ],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub theme: String,
    pub accent: String,
    pub density: String,
    pub font_family: String,
    pub font_size: u32,
    pub ui_scale: f64,
    pub animations: bool,
    pub transparent_background: bool,
    pub glass_opacity: u32,
    pub show_home_button: bool,
    pub show_bookmark_button: bool,
    pub show_downloads_button: bool,
    pub show_full_url: bool,
    pub show_bookmarks_bar: bool,
    pub sidebar_bookmarks_open: bool,
    pub tab_layout: String,
    pub sidebar_side: String,
    pub sidebar_width: u32,
    pub sidebar_collapsed: bool,
    pub tab_min_width: u32,
    pub tab_max_width: u32,
    pub tab_spacing: u32,
    pub startup: String,
    pub homepage: String,
    pub search_engine: String,
    pub custom_search_url: String,
    pub new_tab: NewTabSettings,
    pub block_popups: bool,
    pub adblock: bool,
    pub tracking_protection: String,
    pub save_passwords: bool,
    pub autofill: bool,
    pub clear_history_on_exit: bool,
    pub keep_signed_in: bool,
    pub usage_stats: bool,
    pub voice_enabled: bool,
    pub voice_hotkey: String,
    pub voice_model: String,
    pub download_dir: String,
    pub open_downloads_on_start: bool,
    pub sleep_tabs: bool,
    pub sleep_after_minutes: u32,
    pub lazy_restore: bool,
    pub default_zoom: f64,
    pub devtools: bool,
    #[serde(default)]
    pub defaults_version: u32,
    pub auto_update: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "dark".into(),
            accent: "#e0a35c".into(),
            density: "comfortable".into(),
            font_family: "Segoe UI".into(),
            font_size: 13,
            ui_scale: 1.0,
            animations: true,
            transparent_background: false,
            glass_opacity: 72,
            show_home_button: false,
            show_bookmark_button: true,
            show_downloads_button: true,
            show_full_url: false,
            show_bookmarks_bar: false,
            sidebar_bookmarks_open: false,
            tab_layout: "horizontal".into(),
            sidebar_side: "left".into(),
            sidebar_width: 248,
            sidebar_collapsed: false,
            tab_min_width: 96,
            tab_max_width: 232,
            tab_spacing: 4,
            startup: "restore".into(),
            homepage: "chai://newtab".into(),
            search_engine: "google".into(),
            custom_search_url: String::new(),
            new_tab: NewTabSettings::default(),
            block_popups: true,
            adblock: true,
            tracking_protection: "balanced".into(),
            save_passwords: true,
            autofill: true,
            clear_history_on_exit: false,
            keep_signed_in: true,
            usage_stats: true,
            voice_enabled: false,
            voice_hotkey: "Ctrl+Shift+Space".into(),
            voice_model: crate::voice::DEFAULT_MODEL.into(),
            auto_update: true,
            download_dir: String::new(),
            open_downloads_on_start: false,
            sleep_tabs: true,
            sleep_after_minutes: 30,
            lazy_restore: true,
            default_zoom: 1.0,
            devtools: true,
            defaults_version: DEFAULTS_VERSION,
        }
    }
}

fn one_of(value: &mut String, allowed: &[&str], fallback: &str) {
    if !allowed.contains(&value.as_str()) {
        *value = fallback.into();
    }
}

fn merge(target: &mut Value, patch: &Value) {
    match (target, patch) {
        (Value::Object(t), Value::Object(p)) => {
            for (k, v) in p {
                merge(t.entry(k.clone()).or_insert(Value::Null), v);
            }
        }
        (t, p) => *t = p.clone(),
    }
}

pub const DEFAULTS_VERSION: u32 = 2;

impl Settings {
    pub fn migrate(&mut self) -> bool {
        let from = self.defaults_version;
        if from >= DEFAULTS_VERSION {
            return false;
        }
        if from < 1 && self.font_family == "Cascadia Code" {
            self.font_family = "Segoe UI".into();
        }
        if from < 2 && self.new_tab.wallpaper.is_empty() {
            self.new_tab.wallpaper = "photos".into();
        }
        self.defaults_version = DEFAULTS_VERSION;
        true
    }

    pub fn apply_patch(&mut self, patch: &Value) -> bool {
        let Ok(mut current) = serde_json::to_value(&*self) else { return false };
        merge(&mut current, patch);
        let Ok(mut next) = serde_json::from_value::<Settings>(current) else { return false };
        next.sanitize();
        if next == *self {
            return false;
        }
        *self = next;
        true
    }

    pub fn sanitize(&mut self) {
        if !crate::voice::MODELS.iter().any(|m| m.id == self.voice_model) {
            self.voice_model = crate::voice::DEFAULT_MODEL.into();
        }
        if self.voice_hotkey.len() > 40 || self.voice_hotkey.trim().is_empty() {
            self.voice_hotkey = "Ctrl+Shift+Space".into();
        }
        one_of(&mut self.theme, &["dark", "light", "system"], "dark");
        one_of(&mut self.density, &["compact", "comfortable", "spacious"], "comfortable");
        one_of(&mut self.tab_layout, &["horizontal", "vertical"], "horizontal");
        one_of(&mut self.sidebar_side, &["left", "right"], "left");
        one_of(&mut self.startup, &["newtab", "restore", "homepage"], "restore");
        one_of(&mut self.tracking_protection, &["off", "basic", "balanced", "strict"], "balanced");
        let hex = self.accent.trim_start_matches('#');
        if hex.len() != 6 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
            self.accent = Settings::default().accent;
        }
        self.font_size = self.font_size.clamp(11, 18);
        self.glass_opacity = self.glass_opacity.clamp(20, 95);
        self.sidebar_width = self.sidebar_width.clamp(180, 480);
        self.tab_min_width = self.tab_min_width.clamp(48, 200);
        self.tab_max_width = self.tab_max_width.clamp(self.tab_min_width.max(120), 360);
        self.tab_spacing = self.tab_spacing.clamp(0, 12);
        self.sleep_after_minutes = self.sleep_after_minutes.clamp(1, 24 * 60);
        if !self.ui_scale.is_finite() {
            self.ui_scale = 1.0;
        }
        self.ui_scale = (self.ui_scale.clamp(0.75, 1.5) * 100.0).round() / 100.0;
        if !self.default_zoom.is_finite() {
            self.default_zoom = 1.0;
        }
        self.default_zoom = self.default_zoom.clamp(0.25, 3.0);
        self.new_tab.wallpaper_dim = self.new_tab.wallpaper_dim.min(80);
        if self.homepage.trim().is_empty() {
            self.homepage = "chai://newtab".into();
        }
        let known = ["clock", "search", "shortcuts", "frequent", "recent"];
        self.new_tab.order.retain(|s| known.contains(&s.as_str()));
        self.new_tab.order.dedup();
        for k in known {
            if !self.new_tab.order.iter().any(|s| s == k) {
                self.new_tab.order.push(k.into());
            }
        }
        self.new_tab.shortcuts.retain(|s| !s.url.trim().is_empty());
        self.new_tab.shortcuts.truncate(24);
    }

    pub fn is_dark_preferred(&self) -> Option<bool> {
        match self.theme.as_str() {
            "dark" => Some(true),
            "light" => Some(false),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_already_sane() {
        let mut s = Settings::default();
        s.sanitize();
        assert_eq!(s, Settings::default());
        if let Ok(path) = std::env::var("CHAI_DUMP_DEFAULTS") {
            std::fs::write(path, serde_json::to_string_pretty(&s).unwrap()).unwrap();
        }
    }

    #[test]
    fn patches_merge_and_clamp() {
        let mut s = Settings::default();
        assert!(s.apply_patch(&serde_json::json!({ "newTab": { "showClock": false }, "sidebarWidth": 9999 })));
        assert!(!s.new_tab.show_clock);
        assert!(s.new_tab.show_search, "sibling keys survive a nested patch");
        assert_eq!(s.sidebar_width, 480);
        assert!(!s.apply_patch(&serde_json::json!({ "theme": "neon" })) || s.theme == "dark");
    }

    #[test]
    fn plain_new_tab_moves_to_photos_once() {
        let mut old: Settings = serde_json::from_str(r#"{"defaultsVersion":1,"newTab":{"wallpaper":""}}"#).unwrap();
        assert!(old.migrate());
        assert_eq!(old.new_tab.wallpaper, "photos");
        old.new_tab.wallpaper = String::new();
        assert!(!old.migrate());
        assert_eq!(old.new_tab.wallpaper, "");
        let mut preset: Settings = serde_json::from_str(r#"{"newTab":{"wallpaper":"preset:dusk"}}"#).unwrap();
        assert!(preset.migrate());
        assert_eq!(preset.new_tab.wallpaper, "preset:dusk");
    }

    #[test]
    fn old_default_font_moves_to_segoe_ui() {
        let mut old: Settings = serde_json::from_str(r#"{"fontFamily":"Cascadia Code"}"#).unwrap();
        assert_eq!(old.defaults_version, 0);
        assert!(old.migrate());
        assert_eq!(old.font_family, "Segoe UI");
        assert!(!old.migrate());
        old.font_family = "Cascadia Code".into();
        assert!(!old.migrate());
        assert_eq!(old.font_family, "Cascadia Code");
        let mut fresh = Settings::default();
        assert!(!fresh.migrate());
        assert_eq!(fresh.font_family, "Segoe UI");
    }
}
