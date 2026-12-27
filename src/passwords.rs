use crate::{secure, storage};
use serde::{Deserialize, Serialize};

const FILE: &str = "passwords.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Login {
    pub id: u64,
    pub origin: String,
    pub username: String,
    pub secret: String,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub added: u64,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PasswordStore {
    pub items: Vec<Login>,
    pub next_id: u64,
    #[serde(skip)]
    pub dirty: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoginInfo<'a> {
    pub id: u64,
    pub origin: &'a str,
    pub username: &'a str,
    pub source: &'a str,
}

pub fn origin_of(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    if scheme != "https" && scheme != "http" {
        return None;
    }
    let host_port = rest.split(['/', '?', '#']).next()?.rsplit('@').next()?.to_ascii_lowercase();
    (!host_port.is_empty()).then(|| format!("{scheme}://{host_port}"))
}

impl PasswordStore {
    pub fn load() -> Self {
        let mut s: Self = storage::load(FILE);
        let max = s.items.iter().map(|l| l.id).max().unwrap_or(0);
        s.next_id = s.next_id.max(max + 1);
        s
    }

    pub fn save(&mut self) {
        if self.dirty {
            storage::save_logged(FILE, self);
            self.dirty = false;
        }
    }

    pub fn add(&mut self, url: &str, username: &str, password: &str, source: &str) -> Result<bool, String> {
        let origin = origin_of(url).ok_or("not a website address")?;
        if password.is_empty() {
            return Err("empty password".into());
        }
        let secret = secure::protect_string(password)?;
        self.dirty = true;
        if let Some(l) = self.items.iter_mut().find(|l| l.origin == origin && l.username == username) {
            l.secret = secret;
            return Ok(false);
        }
        let id = self.next_id.max(1);
        self.next_id = id + 1;
        self.items.push(Login {
            id,
            origin,
            username: username.to_string(),
            secret,
            source: source.to_string(),
            added: storage::now_ms(),
        });
        Ok(true)
    }

    pub fn for_page(&self, page_url: &str) -> Vec<(String, String)> {
        let Some(origin) = origin_of(page_url) else { return Vec::new() };
        self.items
            .iter()
            .filter(|l| l.origin == origin)
            .filter_map(|l| secure::unprotect_string(&l.secret).ok().map(|p| (l.username.clone(), p)))
            .collect()
    }

    pub fn list(&self) -> Vec<LoginInfo<'_>> {
        let mut v: Vec<LoginInfo> = self
            .items
            .iter()
            .map(|l| LoginInfo { id: l.id, origin: &l.origin, username: &l.username, source: &l.source })
            .collect();
        v.sort_by(|a, b| a.origin.cmp(b.origin).then(a.username.cmp(b.username)));
        v
    }

    pub fn remove(&mut self, id: u64) {
        self.items.retain(|l| l.id != id);
        self.dirty = true;
    }

    pub fn clear(&mut self) {
        self.items.clear();
        self.dirty = true;
    }
}

pub fn parse_csv(text: &str) -> Result<Vec<(String, String, String)>, String> {
    let rows = csv_rows(text.trim_start_matches('\u{feff}'));
    let header: Vec<String> =
        rows.first().ok_or("The file is empty.")?.iter().map(|h| h.trim().to_lowercase()).collect();
    let col = |names: &[&str]| header.iter().position(|h| names.contains(&h.as_str()));
    let url = col(&["url", "origin", "login_uri", "website", "origin_url"]);
    let user = col(&["username", "login_username", "user", "login", "email"]);
    let pass = col(&["password", "login_password"]);
    let (Some(url), Some(user), Some(pass)) = (url, user, pass) else {
        return Err("This doesn't look like a password export. It needs url, username and password columns.".into());
    };
    Ok(rows
        .iter()
        .skip(1)
        .filter_map(|r| Some((r.get(url)?.clone(), r.get(user)?.clone(), r.get(pass)?.clone())))
        .filter(|(u, _, p)| !u.is_empty() && !p.is_empty())
        .collect())
}

fn csv_rows(text: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, quoted) {
            ('"', true) if chars.peek() == Some(&'"') => {
                field.push('"');
                chars.next();
            }
            ('"', true) => quoted = false,
            ('"', false) if field.is_empty() => quoted = true,
            (',', false) => row.push(std::mem::take(&mut field)),
            ('\r', false) => {}
            ('\n', false) => {
                row.push(std::mem::take(&mut field));
                if row.iter().any(|f| !f.is_empty()) {
                    rows.push(std::mem::take(&mut row));
                } else {
                    row.clear();
                }
            }
            _ => field.push(c),
        }
    }
    row.push(field);
    if row.iter().any(|f| !f.is_empty()) {
        rows.push(row);
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origins() {
        assert_eq!(origin_of("https://User@Example.com:8443/login?x").as_deref(), Some("https://example.com:8443"));
        assert_eq!(origin_of("android://abc@com.app/"), None);
    }

    #[test]
    fn parses_chrome_and_firefox_csv() {
        let chrome =
            "name,url,username,password,note\r\nexample.com,https://example.com/login,me@x.com,\"p,a\"\"ss\",\r\n";
        assert_eq!(
            parse_csv(chrome).unwrap(),
            vec![("https://example.com/login".into(), "me@x.com".into(), "p,a\"ss".into())]
        );
        let ff = "\"url\",\"username\",\"password\",\"httpRealm\"\n\"https://a.org\",\"bob\",\"s3cret\",\"\"\n";
        assert_eq!(parse_csv(ff).unwrap(), vec![("https://a.org".into(), "bob".into(), "s3cret".into())]);
        assert!(parse_csv("a,b\n1,2").is_err());
    }
}
