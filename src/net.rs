#![allow(dead_code)]

use std::{fs, time::Duration};

#[derive(Debug)]
pub enum NetError {
    NotFound,
    Status(u16),
    Failed(String),
}

impl std::fmt::Display for NetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NetError::NotFound => write!(f, "not found"),
            NetError::Status(s) => write!(f, "the server returned an error ({s})"),
            NetError::Failed(e) => write!(f, "{e}"),
        }
    }
}

pub fn get(url: &str, user_agent: &str, limit: u64) -> Result<Vec<u8>, NetError> {
    get_with_progress(url, user_agent, limit, &|_, _| {})
}

pub fn get_with_progress(
    url: &str,
    user_agent: &str,
    limit: u64,
    progress: &dyn Fn(u64, Option<u64>),
) -> Result<Vec<u8>, NetError> {
    match get_direct(url, user_agent, limit, progress) {
        Ok(data) => Ok(data),
        Err(e @ (NetError::NotFound | NetError::Status(_))) => Err(e),
        Err(NetError::Failed(first)) if cfg!(windows) => get_curl(url, user_agent, limit)
            .map_err(|second| NetError::Failed(format!("{first}\n\nWindows' curl also failed: {second}"))),
        Err(e) => Err(e),
    }
}

pub fn post_json(url: &str, user_agent: &str, body: &[u8]) -> Result<Vec<u8>, NetError> {
    let mut res = agent()
        .post(url)
        .header("User-Agent", user_agent)
        .header("Content-Type", "application/json")
        .send(body)
        .map_err(|e| NetError::Failed(format!("couldn't connect ({e})")))?;
    let status = res.status().as_u16();
    if status >= 400 {
        return Err(NetError::Status(status));
    }
    res.body_mut()
        .with_config()
        .limit(1024 * 1024)
        .read_to_vec()
        .map_err(|e| NetError::Failed(format!("the response failed ({e})")))
}

fn agent() -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::NativeTls)
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build();
    let config = ureq::Agent::config_builder()
        .tls_config(tls)
        .timeout_global(Some(Duration::from_secs(300)))
        .timeout_connect(Some(Duration::from_secs(20)))
        .http_status_as_error(false)
        .build();
    ureq::Agent::new_with_config(config)
}

pub fn browser_agent(chrome_version: &str) -> String {
    format!("Mozilla/5.0 (Windows NT 10.0; Win64; x64) Chrome/{chrome_version}")
}

fn get_direct(
    url: &str,
    user_agent: &str,
    limit: u64,
    progress: &dyn Fn(u64, Option<u64>),
) -> Result<Vec<u8>, NetError> {
    let mut res = agent()
        .get(url)
        .header("User-Agent", user_agent)
        .call()
        .map_err(|e| NetError::Failed(format!("couldn't connect ({e})")))?;
    let status = res.status().as_u16();
    if status == 204 || status == 404 {
        return Err(NetError::NotFound);
    }
    if status >= 400 {
        return Err(NetError::Status(status));
    }
    let total = res.body().content_length();
    let mut reader = res.body_mut().with_config().limit(limit).reader();
    let mut data = Vec::with_capacity(total.unwrap_or(0).min(limit) as usize);
    let mut buf = vec![0u8; 64 * 1024];
    let mut last = 0u64;
    loop {
        use std::io::Read;
        let n = reader.read(&mut buf).map_err(|e| NetError::Failed(format!("the download failed ({e})")))?;
        if n == 0 {
            break;
        }
        data.extend_from_slice(&buf[..n]);
        let got = data.len() as u64;
        if got - last >= 256 * 1024 {
            last = got;
            progress(got, total);
        }
    }
    progress(data.len() as u64, total);
    Ok(data)
}

fn get_curl(url: &str, user_agent: &str, limit: u64) -> Result<Vec<u8>, String> {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let out = std::env::temp_dir().join(format!("chai-net-{}-{stamp}.tmp", std::process::id()));
    let mut cmd = std::process::Command::new("curl.exe");
    cmd.args(["-L", "-f", "-sS", "--ssl-revoke-best-effort", "--max-time", "300", "--max-filesize"])
        .arg(limit.to_string())
        .arg("-A")
        .arg(user_agent)
        .arg("-o")
        .arg(&out)
        .arg(url);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let result = cmd.output().map_err(|e| format!("couldn't run curl.exe ({e})"))?;
    let data = fs::read(&out).unwrap_or_default();
    let _ = fs::remove_file(&out);
    if !result.status.success() {
        let msg = String::from_utf8_lossy(&result.stderr).trim().to_string();
        return Err(if msg.is_empty() { format!("exit code {:?}", result.status.code()) } else { msg });
    }
    Ok(data)
}
