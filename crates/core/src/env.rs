//! Keep a project's `.env` pointing at its BocaServ URL.
//!
//! Line-based edit: comments, order, unknown keys and each value's quote style are kept.
//! `APP_URL` is added if missing; the other keys are only updated when the file already has them.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Result;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Change {
    pub key: String,
    pub old: Option<String>,
    pub new: String,
}

/// The values BocaServ manages for a site served at `url` (e.g. "https://shop.test").
pub fn wanted(url: &str) -> Vec<(&'static str, String, bool)> {
    let host = url
        .split("://")
        .nth(1)
        .unwrap_or(url)
        .split(['/', ':'])
        .next()
        .unwrap_or("")
        .to_string();
    // (key, value, add when missing)
    vec![
        ("APP_URL", url.to_string(), true),
        ("ASSET_URL", url.to_string(), false),
        ("VITE_APP_URL", url.to_string(), false),
        ("SESSION_DOMAIN", host.clone(), false),
        ("SANCTUM_STATEFUL_DOMAINS", host, false),
    ]
}

/// Changes `content` needs, and the new content.
pub fn plan(content: &str, url: &str) -> (Vec<Change>, String) {
    plan_with(content, url, &[])
}

/// Like `plan`, plus `extra` keys (added when missing), e.g. the DB_* values of a BocaServ database.
pub fn plan_with(
    content: &str,
    url: &str,
    extra: &[(&'static str, String)],
) -> (Vec<Change>, String) {
    let mut changes = Vec::new();
    let mut lines: Vec<String> = content.lines().map(str::to_string).collect();
    for (key, value, add) in wanted(url)
        .into_iter()
        .chain(extra.iter().map(|(k, v)| (*k, v.clone(), true)))
    {
        let found = lines
            .iter()
            .position(|l| parse(l).is_some_and(|(k, _)| k == key));
        match found {
            Some(i) => {
                let (_, raw) = parse(&lines[i]).unwrap();
                let old = unquote(raw);
                // SESSION_DOMAIN=null (or empty) already means "this host": leave it.
                let unset = key == "SESSION_DOMAIN" && matches!(old.as_str(), "null" | "");
                if old != value && !unset {
                    let quote = raw.chars().next().filter(|c| *c == '"' || *c == '\'');
                    let newval = match quote {
                        Some(q) => format!("{q}{value}{q}"),
                        None => value.clone(),
                    };
                    let prefix = if lines[i].trim_start().starts_with("export ") {
                        "export "
                    } else {
                        ""
                    };
                    let comment = if quote.is_none() {
                        raw.find(" #").map_or("", |c| &raw[c..])
                    } else {
                        ""
                    };
                    lines[i] = format!("{prefix}{key}={newval}{comment}");
                    changes.push(Change {
                        key: key.into(),
                        old: Some(old),
                        new: value,
                    });
                }
            }
            None if add => {
                // After the last key of the same group (DB_…, MAIL_…), else after APP_…, else at the top.
                let group = format!("{}_", key.split('_').next().unwrap_or(key));
                let after = |p: &str| {
                    lines
                        .iter()
                        .rposition(|l| parse(l).is_some_and(|(k, _)| k.starts_with(p)))
                };
                let at = after(&group).or_else(|| after("APP_")).map_or(0, |i| i + 1);
                lines.insert(at, format!("{key}={value}"));
                changes.push(Change {
                    key: key.into(),
                    old: None,
                    new: value,
                });
            }
            None => {}
        }
    }
    let mut out = lines.join("\n");
    if content.ends_with('\n') || content.is_empty() {
        out.push('\n');
    }
    (changes, out)
}

/// `KEY=value` -> (KEY, raw value incl. quotes). Comments and blank lines -> None.
fn parse(line: &str) -> Option<(&str, &str)> {
    let l = line.trim_start();
    let l = l.strip_prefix("export ").unwrap_or(l);
    if l.starts_with('#') {
        return None;
    }
    let (k, v) = l.split_once('=')?;
    let k = k.trim();
    (!k.is_empty() && k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'))
        .then(|| (k, v.trim()))
}

fn unquote(raw: &str) -> String {
    for q in ['"', '\''] {
        if raw.len() >= 2 && raw.starts_with(q) && raw.ends_with(q) {
            return raw[1..raw.len() - 1].to_string();
        }
    }
    // Unquoted values may have a trailing comment.
    raw.split(" #").next().unwrap_or(raw).trim().to_string()
}

/// Apply to `<dir>/.env` (backup to `.env.bocaserv.bak` before the first write). Returns the changes.
pub fn sync(
    dir: &Path,
    url: &str,
    extra: &[(&'static str, String)],
    dry_run: bool,
) -> Result<Vec<Change>> {
    let file = dir.join(".env");
    let Ok(content) = fs::read_to_string(&file) else {
        return Ok(vec![]);
    };
    let (changes, new) = plan_with(&content, url, extra);
    if !dry_run && !changes.is_empty() {
        let backup: PathBuf = dir.join(".env.bocaserv.bak");
        if !backup.exists() {
            fs::write(&backup, &content)?;
        }
        fs::write(&file, new)?;
    }
    Ok(changes)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "APP_NAME=Shop\nAPP_ENV=local\n# where the app lives\nAPP_URL=\"http://localhost\"\n\nSESSION_DOMAIN=old.test # set me\nDB_HOST=127.0.0.1\nexport VITE_APP_URL='${APP_URL}'\n";

    #[test]
    fn updates_in_place_keeping_comments_order_and_quotes() {
        let (changes, out) = plan(SAMPLE, "https://shop.test");
        assert_eq!(
            out,
            "APP_NAME=Shop\nAPP_ENV=local\n# where the app lives\nAPP_URL=\"https://shop.test\"\n\nSESSION_DOMAIN=shop.test # set me\nDB_HOST=127.0.0.1\nexport VITE_APP_URL='https://shop.test'\n"
        );
        let keys: Vec<&str> = changes.iter().map(|c| c.key.as_str()).collect();
        assert_eq!(keys, ["APP_URL", "VITE_APP_URL", "SESSION_DOMAIN"]);
        assert_eq!(changes[2].old.as_deref(), Some("old.test"));
        let (none, _) = plan("SESSION_DOMAIN=null\n", "https://shop.test");
        assert!(
            none.iter().all(|c| c.key != "SESSION_DOMAIN"),
            "null means this host: left alone"
        );
    }

    #[test]
    fn adds_app_url_only_when_missing_and_is_idempotent() {
        let (changes, out) = plan("APP_NAME=x\nDB_HOST=db\n", "https://x.test");
        assert_eq!(out, "APP_NAME=x\nAPP_URL=https://x.test\nDB_HOST=db\n");
        assert_eq!(changes.len(), 1);
        let (again, same) = plan(&out, "https://x.test");
        assert!(again.is_empty());
        assert_eq!(same, out);
    }

    #[test]
    fn host_strips_port() {
        let w = wanted("https://a.test:8443");
        assert_eq!(w[3].1, "a.test");
    }
}

#[cfg(test)]
mod extra_tests {
    use super::*;

    #[test]
    fn sets_db_keys_next_to_their_group() {
        let env = "APP_NAME=x\nAPP_URL=https://x.test\nDB_CONNECTION=sqlite\n# DB_HOST=127.0.0.1\nMAIL_MAILER=log\n";
        let extra = [
            ("DB_CONNECTION", "mysql".to_string()),
            ("DB_PORT", "3306".to_string()),
        ];
        let (changes, out) = plan_with(env, "https://x.test", &extra);
        assert_eq!(
            out,
            "APP_NAME=x\nAPP_URL=https://x.test\nDB_CONNECTION=mysql\nDB_PORT=3306\n# DB_HOST=127.0.0.1\nMAIL_MAILER=log\n"
        );
        assert_eq!(changes.len(), 2);
    }
}
