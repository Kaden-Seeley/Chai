#[path = "../net.rs"]
mod net;
#[path = "../release_core.rs"]
mod release_core;

use ed25519_dalek::{Signer, SigningKey};
use release_core::{Manifest, ReleaseConfig, from_hex, sha256_hex, to_hex};
use std::{
    fs,
    path::{Path, PathBuf},
    process::ExitCode,
};

const CONFIG_FILE: &str = "chai-release.toml";
const KEY_FILE: &str = "release-key.secret";
const ANALYTICS_FILE: &str = "analytics.secret.toml";
const VERSION: &str = env!("CARGO_PKG_VERSION");

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("setup") => setup(&args[1..]),
        Some("sign") => sign(&args[1..]),
        Some("verify") => verify(&args[1..]),
        Some("analytics") => analytics(&args[1..]),
        Some("analytics-test") => analytics_test(),
        Some("key") => load_key().map(|k| println!("{}", to_hex(&k.verifying_key().to_bytes()))),
        _ => Err(USAGE.into()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

const USAGE: &str = "usage:
  chai-release setup <owner/repo>
  chai-release sign <Chai.exe> [--notes TEXT] [--notes-file PATH] [--version X.Y.Z] [--out latest.json]
  chai-release verify <latest.json> [Chai.exe]
  chai-release analytics <G-XXXXXXXXXX> <api-secret>   (or: analytics off)
  chai-release analytics-test
  chai-release key";

fn flag(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
}

fn positional(args: &[String]) -> Vec<&String> {
    let mut out = Vec::new();
    let mut skip = false;
    for a in args {
        if skip {
            skip = false;
        } else if a.starts_with("--") {
            skip = true;
        } else {
            out.push(a);
        }
    }
    out
}

fn load_config() -> ReleaseConfig {
    ReleaseConfig::parse(&fs::read_to_string(root().join(CONFIG_FILE)).unwrap_or_default())
}

fn load_analytics() -> ReleaseConfig {
    ReleaseConfig::parse(&fs::read_to_string(root().join(ANALYTICS_FILE)).unwrap_or_default())
}

fn save_analytics(config: &ReleaseConfig) -> Result<(), String> {
    ensure_ignored(&root().join(".gitignore"), ANALYTICS_FILE);
    fs::write(root().join(ANALYTICS_FILE), config.render_analytics())
        .map_err(|e| format!("couldn't write {ANALYTICS_FILE}: {e}"))
}

fn load_key() -> Result<SigningKey, String> {
    let path = root().join(KEY_FILE);
    let text = fs::read_to_string(&path)
        .map_err(|_| format!("{} not found. Run `chai-release setup <owner/repo>` first.", path.display()))?;
    let bytes: [u8; 32] = text
        .lines()
        .find(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .and_then(from_hex)
        .and_then(|b| b.try_into().ok())
        .ok_or_else(|| format!("{} is damaged.", path.display()))?;
    Ok(SigningKey::from_bytes(&bytes))
}

fn setup(args: &[String]) -> Result<(), String> {
    let repo = positional(args).first().map(|s| s.trim().to_string()).ok_or(USAGE)?;
    if !release_core::valid_repo(&repo) {
        return Err(format!("\"{repo}\" isn't a GitHub repository. Use the form owner/name, e.g. jane/chai."));
    }
    let key_path = root().join(KEY_FILE);
    let key = if key_path.exists() {
        println!("Using your existing signing key ({KEY_FILE}).");
        load_key()?
    } else {
        let mut secret = [0u8; 32];
        getrandom::fill(&mut secret).map_err(|e| format!("couldn't generate a key: {e}"))?;
        let key = SigningKey::from_bytes(&secret);
        let text = format!(
            "# Chai release signing key. KEEP THIS PRIVATE AND BACKED UP.\n\
             # Anyone with this file can publish updates that every Chai install will accept.\n\
             # If you lose it, existing installs can't be updated with a new key.\n{}\n",
            to_hex(&secret)
        );
        fs::write(&key_path, text).map_err(|e| format!("couldn't save {}: {e}", key_path.display()))?;
        println!("Created a new signing key: {}", key_path.display());
        key
    };
    let config = ReleaseConfig { repo, public_key: to_hex(&key.verifying_key().to_bytes()), ..load_config() };
    fs::write(root().join(CONFIG_FILE), config.render()).map_err(|e| format!("couldn't write {CONFIG_FILE}: {e}"))?;
    ensure_ignored(&root().join(".gitignore"), KEY_FILE);
    ensure_ignored(&root().join(".gitignore"), "/dist");
    println!("Wrote {CONFIG_FILE}: updates come from https://github.com/{}/releases", config.repo);
    println!();
    println!("Next:");
    println!("  1. Back up {KEY_FILE} somewhere safe (password manager, USB drive). Never commit or share it.");
    println!("  2. Build and publish with: powershell -ExecutionPolicy Bypass -File scripts\\publish-release.ps1");
    Ok(())
}

fn ensure_ignored(gitignore: &Path, entry: &str) {
    let text = fs::read_to_string(gitignore).unwrap_or_default();
    if !text.lines().any(|l| l.trim() == entry) {
        let sep = if text.is_empty() || text.ends_with('\n') { "" } else { "\n" };
        let _ = fs::write(gitignore, format!("{text}{sep}{entry}\n"));
    }
}

fn sign(args: &[String]) -> Result<(), String> {
    let exe = positional(args).first().map(PathBuf::from).ok_or(USAGE)?;
    let config = load_config();
    if !config.is_configured() {
        return Err(format!("{CONFIG_FILE} isn't set up. Run `chai-release setup <owner/repo>` first."));
    }
    let key = load_key()?;
    if to_hex(&key.verifying_key().to_bytes()) != config.public_key.to_ascii_lowercase() {
        return Err(format!(
            "{KEY_FILE} doesn't match the public key in {CONFIG_FILE}. Chai would reject this update."
        ));
    }
    let version = flag(args, "--version").unwrap_or_else(|| VERSION.to_string());
    if release_core::parse_version(&version).is_none() {
        return Err(format!("\"{version}\" isn't a version number like 1.2.3"));
    }
    let notes = match (flag(args, "--notes"), flag(args, "--notes-file")) {
        (_, Some(f)) => fs::read_to_string(&f).map_err(|e| format!("couldn't read {f}: {e}"))?,
        (Some(n), None) => n,
        (None, None) => String::new(),
    };
    let data = fs::read(&exe).map_err(|e| format!("couldn't read {}: {e}", exe.display()))?;
    if data.len() < 2 || &data[..2] != b"MZ" {
        return Err(format!("{} isn't a Windows program.", exe.display()));
    }
    let mut m = Manifest {
        version: version.clone(),
        notes: notes.trim().replace("\r\n", "\n"),
        url: config.exe_url(&version),
        sha256: sha256_hex(&data),
        size: data.len() as u64,
        pub_date: now_rfc3339(),
        signature: String::new(),
    };
    m.signature = to_hex(&key.sign(&m.signed_bytes()).to_bytes());
    let out = flag(args, "--out")
        .map(PathBuf::from)
        .unwrap_or_else(|| exe.parent().unwrap_or(Path::new(".")).join(release_core::MANIFEST_NAME));
    let json = serde_json::to_string_pretty(&m).map_err(|e| e.to_string())?;
    fs::write(&out, json + "\n").map_err(|e| format!("couldn't write {}: {e}", out.display()))?;
    println!("Signed Chai {version} ({:.1} MB)", m.size as f64 / 1_048_576.0);
    println!("Wrote {}", out.display());
    println!(
        "Upload {} and {} to a GitHub release tagged v{version}.",
        release_core::EXE_NAME,
        release_core::MANIFEST_NAME
    );
    Ok(())
}

fn verify(args: &[String]) -> Result<(), String> {
    let pos = positional(args);
    let manifest_path = pos.first().ok_or(USAGE)?;
    let config = load_config();
    let key = config.verifying_key().ok_or(format!("{CONFIG_FILE} has no valid public key."))?;
    let bytes = fs::read(manifest_path).map_err(|e| format!("couldn't read {manifest_path}: {e}"))?;
    let m = Manifest::parse(&bytes)?;
    m.verify(&key)?;
    println!("Signature OK: Chai {} ({} bytes)", m.version, m.size);
    if let Some(exe) = pos.get(1) {
        let data = fs::read(exe).map_err(|e| format!("couldn't read {exe}: {e}"))?;
        if data.len() as u64 != m.size || sha256_hex(&data) != m.sha256 {
            return Err(format!("{exe} doesn't match the manifest."));
        }
        println!("File OK: {exe} matches.");
    }
    Ok(())
}

fn analytics(args: &[String]) -> Result<(), String> {
    let pos = positional(args);
    let mut config = load_analytics();
    if pos.first().map(|s| s.as_str()) == Some("off") {
        config.ga_measurement_id.clear();
        config.ga_api_secret.clear();
        save_analytics(&config)?;
        println!("Usage statistics are off. Rebuild and publish to apply it.");
        return Ok(());
    }
    let (Some(id), Some(secret)) = (pos.first(), pos.get(1)) else { return Err(USAGE.into()) };
    let id = id.trim().to_ascii_uppercase();
    if !release_core::valid_measurement_id(&id) {
        return Err(format!("\"{id}\" isn't a Google Analytics 4 measurement ID (it looks like G-XXXXXXXXXX)."));
    }
    if !release_core::valid_api_secret(secret.trim()) {
        return Err("That API secret doesn't look right. Copy the \"Secret value\" column, not the nickname.".into());
    }
    config.ga_measurement_id = id;
    config.ga_api_secret = secret.trim().to_string();
    save_analytics(&config)?;
    println!("Saved to {ANALYTICS_FILE}. Never commit or share it. Check the keys with: cargo run --bin chai-release -- analytics-test");
    println!("Releases made with publish-release.ps1 from now on count users (they can turn it off in Settings).");
    Ok(())
}

fn analytics_test() -> Result<(), String> {
    let config = load_analytics();
    if !config.analytics_configured() {
        return Err("Analytics isn't set up. Run: chai-release analytics <G-XXXXXXXXXX> <api-secret>".into());
    }
    let body = serde_json::json!({
        "client_id": "123456789.987654321",
        "events": [{ "name": "chai_launch", "params": { "app_version": VERSION, "engagement_time_msec": 1, "session_id": 1 } }],
    });
    let url = config.analytics_url(true);
    let reply = net::post_json(&url, "chai-release", body.to_string().as_bytes()).map_err(|e| e.to_string())?;
    let reply: serde_json::Value = serde_json::from_slice(&reply).unwrap_or_default();
    let problems = reply["validationMessages"].as_array().cloned().unwrap_or_default();
    if problems.is_empty() {
        println!("Google accepted the test event. The measurement ID's format is fine.");
        println!("(Google's checker can't confirm the API secret. To be sure, open Chai from a release");
        println!(" build and watch Reports → Realtime in Google Analytics for a minute.)");
        Ok(())
    } else {
        for p in problems {
            eprintln!("- {}", p["description"].as_str().unwrap_or("unknown problem"));
        }
        Err("Google rejected the test event.".into())
    }
}

fn now_rfc3339() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let (days, rem) = (secs / 86_400, secs % 86_400);
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rem / 3600, rem % 3600 / 60, rem % 60)
}
