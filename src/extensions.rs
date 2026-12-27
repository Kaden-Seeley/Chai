use crate::storage;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    fs,
    io::Cursor,
    path::{Path, PathBuf},
};

const FILE: &str = "extensions.json";

#[derive(Serialize, Clone, Copy)]
#[serde(rename_all = "camelCase")]
pub struct CatalogItem {
    pub id: &'static str,
    pub name: &'static str,
    pub author: &'static str,
    pub category: &'static str,
    pub description: &'static str,
    pub color: &'static str,
}

pub const CATALOG: &[CatalogItem] = &[
    CatalogItem {
        id: "eimadpbcbfnmbkopoojfekhnkhdbieeh",
        name: "Dark Reader",
        author: "Dark Reader Ltd",
        category: "Appearance",
        description: "Dark mode for every website. Easy on the eyes at night.",
        color: "#2d2d3a",
    },
    CatalogItem {
        id: "gebbhagfogifgggkldgodflihgfeippi",
        name: "Return YouTube Dislike",
        author: "Dmitry Selivanov",
        category: "YouTube",
        description: "Brings back the dislike count on YouTube videos.",
        color: "#cc2b2b",
    },
    CatalogItem {
        id: "mnjggcdmjocbbbhaepdhchncahnbgone",
        name: "SponsorBlock",
        author: "Ajay Ramachandran",
        category: "YouTube",
        description: "Skips sponsor segments, intros and other annoyances in YouTube videos.",
        color: "#c11b22",
    },
    CatalogItem {
        id: "enamippconapkdmgfgjchkhakpfinmaj",
        name: "DeArrow",
        author: "Ajay Ramachandran",
        category: "YouTube",
        description: "Replaces clickbait YouTube titles and thumbnails with accurate ones.",
        color: "#1f6feb",
    },
    CatalogItem {
        id: "nffaoalbilbmmfgbnbgppjihopabppdk",
        name: "Video Speed Controller",
        author: "igrigorik",
        category: "Productivity",
        description: "Speed up, slow down and rewind any HTML5 video with keyboard shortcuts.",
        color: "#3d7a3d",
    },
    CatalogItem {
        id: "edibdbjcniadpccecjdfdjjppcpchdlm",
        name: "I still don't care about cookies",
        author: "OhMyGuus",
        category: "Privacy",
        description: "Gets rid of cookie consent pop-ups on most websites.",
        color: "#b07a2a",
    },
    CatalogItem {
        id: "ddkjiahejlhfcafbddmgiahcphecmpfh",
        name: "uBlock Origin Lite",
        author: "Raymond Hill",
        category: "Privacy",
        description: "Extra content blocking on top of Chai's built-in ad blocker.",
        color: "#800000",
    },
    CatalogItem {
        id: "dneaehbmnbhcippjikoajpoabadpodje",
        name: "Old Reddit Redirect",
        author: "Tom Watson",
        category: "Reading",
        description: "Always opens Reddit in the classic old.reddit.com design.",
        color: "#ff4500",
    },
    CatalogItem {
        id: "hlepfoohegkhhmjieoechaddaejaokhf",
        name: "Refined GitHub",
        author: "Refined GitHub",
        category: "Developer",
        description: "Dozens of small improvements to GitHub's interface.",
        color: "#24292f",
    },
    CatalogItem {
        id: "dnhpnfgdlenaccegplpojghhmaamnnfp",
        name: "Augmented Steam",
        author: "IsThereAnyDeal",
        category: "Gaming",
        description: "Price history, ratings and more on the Steam store.",
        color: "#1b2838",
    },
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Installed {
    pub id: String,
    #[serde(default)]
    pub engine_id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    #[serde(default = "yes")]
    pub enabled: bool,
    pub icon: Option<String>,
    pub options: Option<String>,
    pub popup: Option<String>,
    pub manifest_version: u32,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ExtensionStore {
    pub items: Vec<Installed>,
    #[serde(skip)]
    pub dirty: bool,
}

impl ExtensionStore {
    pub fn load() -> Self {
        storage::load(FILE)
    }

    pub fn save(&mut self) {
        if self.dirty {
            storage::save_logged(FILE, self);
            self.dirty = false;
        }
    }

    pub fn get(&self, id: &str) -> Option<&Installed> {
        self.items.iter().find(|e| e.id == id)
    }

    pub fn upsert(&mut self, ext: Installed) {
        self.items.retain(|e| e.id != ext.id);
        self.items.push(ext);
        self.dirty = true;
    }

    pub fn remove(&mut self, id: &str) {
        self.items.retain(|e| e.id != id);
        self.dirty = true;
    }
}

pub fn extensions_dir() -> PathBuf {
    storage::web_data_dir()
        .parent()
        .map(|p| p.join("Extensions"))
        .unwrap_or_else(|| storage::data_dir().join("Extensions"))
}

pub fn folder(id: &str) -> PathBuf {
    extensions_dir().join(id)
}

fn is_id(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| (b'a'..=b'p').contains(&b))
}

pub fn parse_id(input: &str) -> Option<String> {
    let input = input.trim();
    if is_id(input) {
        return Some(input.to_string());
    }
    input.split(['/', '?', '#', '&', '=']).find(|part| is_id(part)).map(str::to_string)
}

pub fn crx_to_zip(data: &[u8]) -> Result<&[u8], String> {
    if data.starts_with(b"PK\x03\x04") {
        return Ok(data);
    }
    if data.len() < 16 || &data[..4] != b"Cr24" {
        return Err("The download isn't a valid extension package.".into());
    }
    let u32_at = |i: usize| u32::from_le_bytes([data[i], data[i + 1], data[i + 2], data[i + 3]]) as usize;
    let start = match u32_at(4) {
        3 => 12 + u32_at(8),
        2 => 16 + u32_at(8) + u32_at(12),
        v => return Err(format!("Unsupported extension package version {v}.")),
    };
    data.get(start..).filter(|z| z.starts_with(b"PK")).ok_or_else(|| "The extension package is damaged.".to_string())
}

fn localize(dir: &Path, manifest: &Value, text: &str) -> String {
    let Some(key) = text.strip_prefix("__MSG_").and_then(|t| t.strip_suffix("__")) else { return text.to_string() };
    let default = manifest["default_locale"].as_str().unwrap_or("en");
    for locale in ["en", "en_US", default] {
        let Ok(bytes) = fs::read(dir.join("_locales").join(locale).join("messages.json")) else { continue };
        let Ok(msgs) = serde_json::from_slice::<Value>(&bytes) else { continue };
        if let Some(obj) = msgs.as_object()
            && let Some((_, v)) = obj.iter().find(|(k, _)| k.eq_ignore_ascii_case(key))
            && let Some(m) = v["message"].as_str()
        {
            return m.to_string();
        }
    }
    text.to_string()
}

pub fn read_manifest(id: &str, dir: &Path) -> Result<Installed, String> {
    let bytes = fs::read(dir.join("manifest.json")).map_err(|_| "The extension has no manifest.".to_string())?;
    let text = String::from_utf8_lossy(&bytes);
    let m: Value =
        serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| format!("Bad manifest: {e}"))?;
    let icon = m["icons"]
        .as_object()
        .and_then(|icons| icons.iter().max_by_key(|(size, _)| size.parse::<u32>().unwrap_or(0)))
        .and_then(|(_, p)| p.as_str())
        .map(|p| p.trim_start_matches('/').to_string());
    let action = if m["action"].is_object() { &m["action"] } else { &m["browser_action"] };
    let page = |v: &Value| v.as_str().map(|p| p.trim_start_matches('/').to_string()).filter(|p| !p.is_empty());
    Ok(Installed {
        id: id.to_string(),
        engine_id: String::new(),
        name: localize(dir, &m, m["name"].as_str().unwrap_or(id)),
        version: m["version"].as_str().unwrap_or("").to_string(),
        description: localize(dir, &m, m["description"].as_str().unwrap_or("")),
        enabled: true,
        icon,
        options: page(&m["options_ui"]["page"]).or_else(|| page(&m["options_page"])),
        popup: page(&action["default_popup"]),
        manifest_version: m["manifest_version"].as_u64().unwrap_or(0) as u32,
    })
}

pub fn unpack(id: &str, zip_bytes: &[u8]) -> Result<Installed, String> {
    let dest = folder(id);
    let tmp = extensions_dir().join(format!(".{id}.tmp"));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    let mut archive =
        zip::ZipArchive::new(Cursor::new(zip_bytes)).map_err(|e| format!("Couldn't open the package: {e}"))?;
    archive.extract(&tmp).map_err(|e| format!("Couldn't unpack the extension: {e}"))?;
    let info = read_manifest(id, &tmp)?;
    let _ = fs::remove_dir_all(&dest);
    fs::rename(&tmp, &dest).map_err(|e| e.to_string())?;
    Ok(info)
}

fn http_get(url: &str, chrome_version: &str) -> Result<Vec<u8>, String> {
    use crate::net::{self, NetError};
    net::get(url, &net::browser_agent(chrome_version), 150 * 1024 * 1024).map_err(|e| match e {
        NetError::NotFound => "The Chrome Web Store doesn't have that extension (it may have been removed).".into(),
        NetError::Status(s) => format!("The Chrome Web Store returned an error ({s})."),
        NetError::Failed(e) => format!("Couldn't reach the Chrome Web Store: {e}"),
    })
}

pub fn download(id: &str, engine_version: &str) -> Result<Installed, String> {
    let version =
        if engine_version.chars().next().is_some_and(|c| c.is_ascii_digit()) { engine_version } else { "131.0.0.0" };
    let url = format!(
        "https://clients2.google.com/service/update2/crx?response=redirect&prodversion={version}\
         &acceptformat=crx2,crx3&x=id%3D{id}%26uc"
    );
    let data = http_get(&url, version)?;
    if data.is_empty() {
        return Err("The Chrome Web Store doesn't have that extension.".into());
    }
    unpack(id, crx_to_zip(&data)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn zip_with(files: &[(&str, &str)]) -> Vec<u8> {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut buf);
            for (name, body) in files {
                z.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
                z.write_all(body.as_bytes()).unwrap();
            }
            z.finish().unwrap();
        }
        buf.into_inner()
    }

    #[test]
    fn parses_ids_and_links() {
        let id = "eimadpbcbfnmbkopoojfekhnkhdbieeh";
        assert_eq!(parse_id(id).as_deref(), Some(id));
        assert_eq!(
            parse_id(&format!("https://chromewebstore.google.com/detail/dark-reader/{id}?hl=en")).as_deref(),
            Some(id)
        );
        assert_eq!(parse_id(&format!("https://chrome.google.com/webstore/detail/{id}")).as_deref(), Some(id));
        assert_eq!(parse_id("not an id"), None);
        assert!(CATALOG.iter().all(|c| is_id(c.id)));
    }

    #[test]
    fn unpacks_crx3_with_localized_manifest() {
        unsafe {
            std::env::set_var("LOCALAPPDATA", std::env::temp_dir().join(format!("chai-ext-{}", std::process::id())))
        };
        let zip = zip_with(&[
            (
                "manifest.json",
                r#"{"manifest_version":3,"name":"__MSG_appName__","version":"1.2","default_locale":"en",
               "icons":{"16":"i16.png","128":"/i128.png"},"action":{"default_popup":"popup.html"},
               "options_ui":{"page":"options.html"}}"#,
            ),
            ("_locales/en/messages.json", r#"{"appName":{"message":"Test Ext"}}"#),
            ("popup.html", "<p>hi</p>"),
        ]);
        let header = [8u8, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8];
        let crx =
            [b"Cr24".as_slice(), &3u32.to_le_bytes(), &(header.len() as u32).to_le_bytes(), &header, &zip].concat();
        let z = crx_to_zip(&crx).unwrap();
        let info = unpack("abcdefghijklmnopabcdefghijklmnop", z).unwrap();
        assert_eq!(info.name, "Test Ext");
        assert_eq!(info.version, "1.2");
        assert_eq!(info.icon.as_deref(), Some("i128.png"));
        assert_eq!(info.popup.as_deref(), Some("popup.html"));
        assert_eq!(info.options.as_deref(), Some("options.html"));
        assert!(folder("abcdefghijklmnopabcdefghijklmnop").join("popup.html").exists());
        assert!(crx_to_zip(b"Cr24\x05\0\0\0aaaaaaaa").is_err());
    }
}
