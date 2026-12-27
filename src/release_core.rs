#![allow(dead_code)]

use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;

pub const MANIFEST_NAME: &str = "latest.json";
pub const EXE_NAME: &str = "Chai.exe";
pub const INSTALLER_NAME: &str = "chai_installer.exe";
pub const UNINSTALLER_NAME: &str = "uninstall.exe";
pub const UNINSTALL_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\ChaiBrowser";

#[derive(Debug, Clone, Default)]
pub struct ReleaseConfig {
    pub repo: String,
    pub public_key: String,
    pub ga_measurement_id: String,
    pub ga_api_secret: String,
}

impl ReleaseConfig {
    pub fn parse(text: &str) -> Self {
        let mut c = Self::default();
        for line in text.lines() {
            let line = line.trim();
            if line.starts_with('#') {
                continue;
            }
            let Some((k, v)) = line.split_once('=') else { continue };
            let v = v.trim();
            let v = v.split_once(" #").map_or(v, |(a, _)| a).trim().trim_matches('"').trim().to_string();
            match k.trim() {
                "repo" => c.repo = v,
                "public_key" => c.public_key = v,
                "ga_measurement_id" => c.ga_measurement_id = v,
                "ga_api_secret" => c.ga_api_secret = v,
                _ => {}
            }
        }
        c
    }

    pub fn render(&self) -> String {
        format!("repo = \"{}\"\npublic_key = \"{}\"\n", self.repo, self.public_key)
    }

    pub fn render_analytics(&self) -> String {
        format!("ga_measurement_id = \"{}\"\nga_api_secret = \"{}\"\n", self.ga_measurement_id, self.ga_api_secret)
    }

    pub fn analytics_configured(&self) -> bool {
        valid_measurement_id(&self.ga_measurement_id) && valid_api_secret(&self.ga_api_secret)
    }

    pub fn analytics_url(&self, debug: bool) -> String {
        format!(
            "https://www.google-analytics.com/{}mp/collect?measurement_id={}&api_secret={}",
            if debug { "debug/" } else { "" },
            self.ga_measurement_id,
            self.ga_api_secret
        )
    }

    pub fn is_configured(&self) -> bool {
        valid_repo(&self.repo) && self.verifying_key().is_some()
    }

    pub fn verifying_key(&self) -> Option<VerifyingKey> {
        let bytes: [u8; 32] = from_hex(&self.public_key)?.try_into().ok()?;
        VerifyingKey::from_bytes(&bytes).ok()
    }

    pub fn manifest_url(&self) -> String {
        format!("https://github.com/{}/releases/latest/download/{MANIFEST_NAME}", self.repo)
    }

    pub fn installer_url(&self) -> String {
        format!("https://github.com/{}/releases/latest/download/{INSTALLER_NAME}", self.repo)
    }

    pub fn exe_url(&self, version: &str) -> String {
        format!("https://github.com/{}/releases/download/v{version}/{EXE_NAME}", self.repo)
    }
}

pub fn valid_measurement_id(id: &str) -> bool {
    id.strip_prefix("G-")
        .is_some_and(|rest| (4..=20).contains(&rest.len()) && rest.chars().all(|c| c.is_ascii_alphanumeric()))
}

pub fn valid_api_secret(s: &str) -> bool {
    (8..=64).contains(&s.len()) && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
}

pub fn valid_repo(repo: &str) -> bool {
    let mut parts = repo.split('/');
    let ok = |p: Option<&str>| {
        p.is_some_and(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')))
    };
    ok(parts.next()) && ok(parts.next()) && parts.next().is_none()
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Manifest {
    pub version: String,
    pub notes: String,
    pub url: String,
    pub sha256: String,
    pub size: u64,
    pub pub_date: String,
    pub signature: String,
}

impl Manifest {
    pub fn signed_bytes(&self) -> Vec<u8> {
        format!("chai-update-v1\n{}\n{}\n{}\n", self.version, self.sha256.to_ascii_lowercase(), self.size).into_bytes()
    }

    pub fn verify(&self, key: &VerifyingKey) -> Result<(), String> {
        let sig: [u8; 64] =
            from_hex(&self.signature).and_then(|b| b.try_into().ok()).ok_or("The update isn't signed.")?;
        key.verify(&self.signed_bytes(), &Signature::from_bytes(&sig))
            .map_err(|_| "The update's signature doesn't match. It was not published by Chai's developers.".to_string())
    }

    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
        let m: Manifest =
            serde_json::from_slice(bytes).map_err(|e| format!("The update information is unreadable ({e})."))?;
        if parse_version(&m.version).is_none() {
            return Err(format!("The update has an invalid version number ({}).", m.version));
        }
        if m.sha256.len() != 64 || from_hex(&m.sha256).is_none() {
            return Err("The update information is missing its checksum.".into());
        }
        if m.size == 0 || !m.url.starts_with("https://") {
            return Err("The update information is incomplete.".into());
        }
        Ok(m)
    }
}

pub fn parse_version(v: &str) -> Option<(Vec<u64>, Option<String>)> {
    let v = v.trim().trim_start_matches('v');
    let (main, pre) = match v.split_once('-') {
        Some((m, p)) if !p.is_empty() => (m, Some(p.to_string())),
        Some(_) => return None,
        None => (v, None),
    };
    let nums: Option<Vec<u64>> = main.split('.').map(|p| p.parse().ok()).collect();
    nums.filter(|n| !n.is_empty() && n.len() <= 4).map(|n| (n, pre))
}

pub fn compare_versions(a: &str, b: &str) -> Option<Ordering> {
    let (an, ap) = parse_version(a)?;
    let (bn, bp) = parse_version(b)?;
    let len = an.len().max(bn.len());
    for i in 0..len {
        let (x, y) = (an.get(i).copied().unwrap_or(0), bn.get(i).copied().unwrap_or(0));
        if x != y {
            return Some(x.cmp(&y));
        }
    }
    Some(match (ap, bp) {
        (None, None) => Ordering::Equal,
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (Some(x), Some(y)) => x.cmp(&y),
    })
}

pub fn is_newer(candidate: &str, current: &str) -> bool {
    compare_versions(candidate, current) == Some(Ordering::Greater)
}

pub fn sha256_hex(data: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    to_hex(&Sha256::digest(data))
}

pub fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn from_hex(s: &str) -> Option<Vec<u8>> {
    let s = s.trim();
    if !s.len().is_multiple_of(2) || !s.is_ascii() {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    #[test]
    fn versions_compare_like_semver() {
        assert!(is_newer("0.2.0", "0.1.9"));
        assert!(is_newer("1.0.0", "1.0.0-beta.2"));
        assert!(is_newer("1.10.0", "1.9.0"));
        assert!(is_newer("v1.0.1", "1.0"));
        assert!(!is_newer("1.0.0", "1.0.0"));
        assert!(!is_newer("0.9", "1.0.0"));
        assert!(!is_newer("garbage", "1.0.0"));
    }

    #[test]
    fn config_round_trips() {
        let c = ReleaseConfig {
            repo: "me/chai".into(),
            public_key: "ab".repeat(32),
            ga_measurement_id: "G-AB12CD34EF".into(),
            ga_api_secret: "s3cr3t-Value_x".into(),
        };
        let back = ReleaseConfig::parse(&c.render());
        assert_eq!(back.repo, "me/chai");
        assert_eq!(back.public_key, c.public_key);
        assert!(!back.analytics_configured());
        assert!(!c.render().contains(&c.ga_api_secret));
        assert!(ReleaseConfig::parse(&c.render_analytics()).analytics_configured());
        assert!(!valid_measurement_id("UA-1234-1"));
        assert!(!valid_api_secret("has space"));
        assert!(!valid_repo("me"));
        assert!(!valid_repo("me/chai/x"));
        assert!(!valid_repo("OWNER/REPO with space"));
    }

    #[test]
    fn signatures_bind_version_hash_and_size() {
        let key = SigningKey::from_bytes(&[7u8; 32]);
        let mut m = Manifest {
            version: "1.2.0".into(),
            url: "https://example.com/Chai.exe".into(),
            sha256: sha256_hex(b"hello"),
            size: 5,
            ..Default::default()
        };
        m.signature = to_hex(&key.sign(&m.signed_bytes()).to_bytes());
        let json = serde_json::to_vec(&m).unwrap();
        let parsed = Manifest::parse(&[b"\xEF\xBB\xBF".as_slice(), &json].concat()).unwrap();
        assert!(parsed.verify(&key.verifying_key()).is_ok());

        let mut tampered = parsed.clone();
        tampered.version = "9.9.9".into();
        assert!(tampered.verify(&key.verifying_key()).is_err());
        let mut tampered = parsed.clone();
        tampered.sha256 = sha256_hex(b"evil");
        assert!(tampered.verify(&key.verifying_key()).is_err());
        let other = SigningKey::from_bytes(&[8u8; 32]);
        assert!(parsed.verify(&other.verifying_key()).is_err());
    }
}
