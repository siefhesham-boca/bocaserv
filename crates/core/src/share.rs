//! Share a site on a public https address through Expose (expose.dev), like Herd's Share.
//! BocaServ keeps its own Expose client in `tools/expose`; your Expose token stays in Expose's own config.

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use serde::Serialize;

use crate::{Os, paths, platform, proc, sites, tools};

const DOWNLOADS: &str = "https://assets.beyondco.de/expose/client";

/// A site being shared.
#[derive(Debug, Clone, Serialize)]
pub struct Share {
    pub site: String,
    pub local: String,
    /// The public address, once Expose has printed it.
    pub url: Option<String>,
}

/// What the app needs to know before sharing: the client's version, and whether a token is saved.
#[derive(Debug, Clone, Serialize)]
pub struct Status {
    pub version: Option<String>,
    pub token: bool,
}

fn bin() -> PathBuf {
    paths::tool_dir("expose").join(proc::exe("expose"))
}

fn dir() -> PathBuf {
    paths::home().join("share")
}

fn file(site: &str, ext: &str) -> PathBuf {
    dir().join(format!("{site}.{ext}"))
}

pub fn status() -> Status {
    let version = Command::new(bin())
        .args(["--version", "--no-ansi"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .trim()
                .trim_start_matches("Expose ")
                .to_string()
        });
    Status {
        version,
        token: has_token(),
    }
}

/// Expose 4 keeps the token in ~/.expose/config.yml (Expose 3, as Herd's, in config.php; Expose 4 copies it over).
fn has_token() -> bool {
    let Some(home) = dirs::home_dir() else {
        return false;
    };
    let read = |f: &str| fs::read_to_string(home.join(".expose").join(f)).unwrap_or_default();
    token_in(&read("config.yml")) || token_in(&read("config.php"))
}

fn token_in(config: &str) -> bool {
    config.lines().any(|l| {
        let l = l.trim();
        let rest = l
            .strip_prefix("auth_token:")
            .or_else(|| l.strip_prefix("'auth_token' =>"));
        rest.is_some_and(|v| {
            !v.trim()
                .trim_end_matches(',')
                .trim_matches(['\'', '"', ' '])
                .is_empty()
        })
    })
}

/// Download the latest Expose client, checked against the release's SHA256SUMS.
pub fn install() -> Result<String> {
    let latest = tools::get_text(&format!("{DOWNLOADS}/latest.json"))?;
    let version = serde_json::from_str::<serde_json::Value>(&latest)?["version"]
        .as_str()
        .context("no version in Expose's latest.json")?
        .to_string();
    let p = platform();
    let os = match p.os {
        Os::Macos => "darwin",
        Os::Linux => "linux",
        Os::Windows => "windows",
    };
    let arch = if p.arch == "aarch64" {
        "arm64"
    } else {
        "amd64"
    };
    let ext = if p.os == Os::Windows { "zip" } else { "tar.gz" };
    let archive = format!("expose_{os}_{arch}.{ext}");
    let sums = tools::get_text(&format!("{DOWNLOADS}/{version}/SHA256SUMS"))?;
    let expected = sums
        .lines()
        .find_map(|l| {
            let (sum, name) = l.split_once(char::is_whitespace)?;
            (name.trim().trim_start_matches('*') == archive).then(|| sum.to_string())
        })
        .with_context(|| format!("Expose {version} has no build for {os}/{arch}"))?;
    let tmp = paths::tmp();
    fs::create_dir_all(&tmp)?;
    let dl = tmp.join(&archive);
    let (sha, _) = tools::download(&format!("{DOWNLOADS}/{version}/{archive}"), &dl)?;
    if sha != expected {
        let _ = fs::remove_file(&dl);
        bail!("the checksum of {archive} does not match Expose's SHA256SUMS");
    }
    let dest = paths::tool_dir("expose");
    fs::create_dir_all(&dest)?;
    if ext == "zip" {
        tools::extract_zip(&dl, &dest, 0)?;
    } else {
        tools::extract_tar_gz(&dl, &dest, 0)?;
    }
    let _ = fs::remove_file(&dl);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(bin(), fs::Permissions::from_mode(0o755))?;
    }
    status()
        .version
        .context("the downloaded Expose client does not run")
}

/// Save your Expose token (from expose.dev/dashboard) with Expose's own `expose token`.
pub fn set_token(token: &str) -> Result<()> {
    let token = token.trim();
    if token.is_empty()
        || !token
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    {
        bail!("that does not look like an Expose token");
    }
    let out = Command::new(bin())
        .args(["token", token, "--no-interaction", "--no-ansi"])
        .output()
        .context("running expose token (is Expose installed?)")?;
    if !out.status.success() {
        bail!(
            "expose token failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(())
}

/// Share `site`; returns its public address once Expose prints it.
pub fn start(site: &str, subdomain: Option<&str>) -> Result<String> {
    let s = sites::list()?
        .into_iter()
        .find(|s| s.name == site)
        .with_context(|| format!("no site named {site}"))?;
    if !sites::is_running() {
        bail!("start the web server first");
    }
    if status().version.is_none() {
        install()?;
    }
    if !has_token() {
        bail!("add your Expose token first (expose.dev/dashboard)");
    }
    stop(site);
    fs::create_dir_all(dir())?;
    let mut cmd = Command::new(bin());
    cmd.args(["share", &s.url, "--no-interaction", "--no-ansi"]);
    if let Some(sub) = subdomain.filter(|x| !x.is_empty()) {
        cmd.arg(format!("--subdomain={sub}"));
    }
    let (pid, log) = (file(site, "pid"), file(site, "log"));
    sites::spawn_group(cmd, &dir(), &pid, &log, None)?;
    let until = Instant::now() + Duration::from_secs(30);
    loop {
        let text = fs::read_to_string(&log).unwrap_or_default();
        if let Some(url) = public_url(&text) {
            return Ok(url);
        }
        if !proc::pidfile_alive(&pid) || Instant::now() > until {
            stop(site);
            let text = clean(&text);
            let tail: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
            bail!(
                "Expose did not share {site}: {}",
                tail[tail.len().saturating_sub(4)..].join(" ")
            );
        }
        std::thread::sleep(Duration::from_millis(300));
    }
}

/// Stop sharing `site`.
pub fn stop(site: &str) {
    sites::stop_group(&file(site, "pid"));
    let _ = fs::remove_file(file(site, "log"));
}

/// The sites being shared now.
pub fn list() -> Result<Vec<Share>> {
    let Ok(entries) = fs::read_dir(dir()) else {
        return Ok(vec![]);
    };
    let urls: Vec<(String, String)> = sites::list()?
        .into_iter()
        .map(|s| (s.name, s.url))
        .collect();
    let mut out = vec![];
    for e in entries.flatten() {
        let path = e.path();
        if path.extension().is_none_or(|x| x != "pid") {
            continue;
        }
        let site = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        if !proc::pidfile_alive(&path) {
            stop(&site);
            continue;
        }
        out.push(Share {
            local: urls
                .iter()
                .find(|(n, _)| *n == site)
                .map(|(_, u)| u.clone())
                .unwrap_or_default(),
            url: public_url(&fs::read_to_string(file(&site, "log")).unwrap_or_default()),
            site,
        });
    }
    out.sort_by(|a, b| a.site.cmp(&b.site));
    Ok(out)
}

/// Expose's output without terminal escape codes.
fn clean(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control() || *c == '\n')
        .collect()
}

/// The address on Expose's "Public URL · https://…" line (the last one, after a reconnect).
fn public_url(log: &str) -> Option<String> {
    clean(log)
        .lines()
        .filter(|l| l.contains("Public URL"))
        .filter_map(|l| {
            l.split_whitespace()
                .find(|w| w.starts_with("https://"))
                .map(str::to_string)
        })
        .next_back()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_public_url_and_the_token() {
        let log = "\u{1b}c  > Expose\n\n  Shared site             · shop.test\n  Dashboard               · http://127.0.0.1:4040\n  Public URL              · https://shop.exposed.dev\n";
        assert_eq!(public_url(log).as_deref(), Some("https://shop.exposed.dev"));
        assert_eq!(public_url("  Dashboard · http://127.0.0.1:4040"), None);
        assert!(token_in("servers:\nauth_token: 'abc-123'\n"));
        assert!(!token_in("auth_token: ''\n"));
        assert!(token_in("    'auth_token' => 'abc-123',\n"));
        assert!(!token_in("    'auth_token' => '',\n"));
    }
}
