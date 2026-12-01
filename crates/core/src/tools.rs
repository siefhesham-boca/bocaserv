//! Tool versions: list what can be installed, download from the official source, verify, extract, remove.
//!
//! Layout: `<home>/tools/<tool>/<version>/` holds one installed version.

use std::fmt;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::str::FromStr;

use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256, Sha512};

use crate::{Os, paths, platform};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tool {
    Php,
    Node,
    Caddy,
    Composer,
}

impl Tool {
    pub const ALL: [Tool; 4] = [Tool::Php, Tool::Node, Tool::Caddy, Tool::Composer];

    pub fn name(self) -> &'static str {
        match self {
            Tool::Php => "php",
            Tool::Node => "node",
            Tool::Caddy => "caddy",
            Tool::Composer => "composer",
        }
    }
}

impl fmt::Display for Tool {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(self.name())
    }
}

impl FromStr for Tool {
    type Err = anyhow::Error;
    fn from_str(s: &str) -> Result<Self> {
        Tool::ALL
            .into_iter()
            .find(|t| t.name() == s)
            .ok_or_else(|| anyhow!("unknown tool '{s}' (known: php, node, caddy, composer)"))
    }
}

/// Versions available to install, oldest first.
pub fn available(tool: Tool) -> Result<Vec<String>> {
    let mut v = match tool {
        Tool::Php => {
            let names: Vec<String> = get_json::<Vec<Listing>>(&format!("{PHP_BASE}/?format=json"))?
                .into_iter()
                .map(|l| l.name)
                .collect();
            php_versions(&names, os_arch(tool)?)
        }
        Tool::Node => {
            // index.json names builds differently from the file names: osx-arm64-tar, linux-x64, ...
            let (os, arch) = os_arch(tool)?;
            let key = match os {
                "darwin" => format!("osx-{arch}-tar"),
                _ => format!("{os}-{arch}"),
            };
            get_json::<Vec<NodeRelease>>("https://nodejs.org/dist/index.json")?
                .into_iter()
                .filter(|r| r.files.contains(&key))
                .map(|r| r.version.trim_start_matches('v').to_string())
                .filter(|v| is_stable(v))
                .collect()
        }
        // Tags, not releases: the releases JSON is over 10 MB.
        Tool::Caddy => get_json::<Vec<GhTag>>(
            "https://api.github.com/repos/caddyserver/caddy/tags?per_page=100",
        )?
        .into_iter()
        .map(|t| t.name.trim_start_matches('v').to_string())
        .filter(|v| is_stable(v))
        .collect(),
        Tool::Composer => get_json::<ComposerVersions>("https://getcomposer.org/versions")?
            .stable
            .into_iter()
            .map(|c| c.version)
            .collect(),
    };
    sort_versions(&mut v);
    v.dedup();
    Ok(v)
}

/// Installed versions, oldest first.
pub fn installed(tool: Tool) -> Result<Vec<String>> {
    let dir = paths::tool_dir(tool.name());
    let mut v = Vec::new();
    if dir.exists() {
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            if entry.file_type()?.is_dir() && !entry.file_name().to_string_lossy().starts_with('.')
            {
                v.push(entry.file_name().to_string_lossy().into_owned());
            }
        }
    }
    sort_versions(&mut v);
    Ok(v)
}

/// Install the newest version matching `spec` ("8.4", "22", "2.11.9" or "latest"). Returns the version installed.
pub fn install(tool: Tool, spec: &str) -> Result<String> {
    let version = resolve(spec, &available(tool)?)
        .ok_or_else(|| anyhow!("no {tool} version matches '{spec}'"))?;
    let dest = paths::tool_dir(tool.name()).join(&version);
    if dest.exists() {
        return Ok(version);
    }

    let staging = paths::tmp().join(format!("{tool}-{version}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&staging);
    fs::create_dir_all(&staging)?;
    let result = (|| -> Result<()> {
        for a in artifacts(tool, &version)? {
            let file = staging.join(".download");
            let (sha256, sha512) = download(&a.url, &file)?;
            match &a.checksum {
                Checksum::Sha256(want) => verify(&a.url, want, &sha256)?,
                Checksum::Sha512(want) => verify(&a.url, want, &sha512)?,
                Checksum::None => {}
            }
            match a.unpack {
                Unpack::TarGz { strip } => extract_tar_gz(&file, &staging, strip)?,
                Unpack::File(name) => fs::rename(&file, staging.join(name))?,
            }
            let _ = fs::remove_file(&file);
        }
        if tool == Tool::Php {
            // Record what the prebuilt "common" build contains, so extensions can be added/removed later.
            let exts: Vec<String> = get_json(&format!("{PHP_BASE}/build-extensions.json"))?;
            fs::write(
                staging.join(crate::php_ext::LIST_FILE),
                serde_json::to_string_pretty(&exts)?,
            )?;
        }
        fs::create_dir_all(dest.parent().unwrap())?;
        fs::rename(&staging, &dest)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(&staging);
    }
    result.map(|_| version)
}

pub fn uninstall(tool: Tool, version: &str) -> Result<()> {
    let dir = paths::tool_dir(tool.name()).join(version);
    if !dir.is_dir() || version.contains(['/', '\\']) || version.starts_with('.') {
        bail!("{tool} {version} is not installed");
    }
    fs::remove_dir_all(dir)?;
    Ok(())
}

/// Newest of `versions` matching `spec`: "latest", an exact version, or a prefix like "8.4" / "22".
pub fn resolve(spec: &str, versions: &[String]) -> Option<String> {
    let spec = spec.trim_start_matches('v');
    versions
        .iter()
        .filter(|v| spec == "latest" || *v == spec || v.starts_with(&format!("{spec}.")))
        .max_by(|a, b| version_key(a).cmp(&version_key(b)))
        .cloned()
}

fn version_key(v: &str) -> Vec<u64> {
    v.split('.').map(|p| p.parse().unwrap_or(0)).collect()
}

fn sort_versions(v: &mut [String]) {
    v.sort_by_key(|a| version_key(a));
}

fn is_stable(v: &str) -> bool {
    !v.is_empty()
        && v.split('.')
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

// ---- sources ----

// static-php-cli "common" set: has pdo_sqlite and pdo_pgsql, which Laravel apps need.
const PHP_BASE: &str = "https://dl.static-php.dev/static-php-cli/common";

enum Checksum {
    Sha256(String),
    Sha512(String),
    None,
}

enum Unpack {
    TarGz { strip: usize },
    File(&'static str),
}

struct Artifact {
    url: String,
    checksum: Checksum,
    unpack: Unpack,
}

/// The (os, arch) names each source uses in its file names.
fn os_arch(tool: Tool) -> Result<(&'static str, &'static str)> {
    let p = platform();
    if p.os == Os::Windows && tool != Tool::Composer {
        bail!("installing {tool} on Windows is not supported yet");
    }
    let arm = match p.arch {
        "aarch64" => true,
        "x86_64" => false,
        other => bail!("unsupported CPU architecture: {other}"),
    };
    let mac = p.os == Os::Macos;
    Ok(match tool {
        Tool::Php => (
            if mac { "macos" } else { "linux" },
            if arm { "aarch64" } else { "x86_64" },
        ),
        Tool::Node => (
            if mac { "darwin" } else { "linux" },
            if arm { "arm64" } else { "x64" },
        ),
        Tool::Caddy => (
            if mac { "mac" } else { "linux" },
            if arm { "arm64" } else { "amd64" },
        ),
        Tool::Composer => ("", ""),
    })
}

fn artifacts(tool: Tool, version: &str) -> Result<Vec<Artifact>> {
    let (os, arch) = os_arch(tool)?;
    Ok(match tool {
        // shortcut: static-php-cli publishes no checksums; we rely on HTTPS only. Verify signatures if they start publishing them.
        Tool::Php => ["cli", "fpm"]
            .into_iter()
            .map(|sapi| Artifact {
                url: format!("{PHP_BASE}/php-{version}-{sapi}-{os}-{arch}.tar.gz"),
                checksum: Checksum::None,
                unpack: Unpack::TarGz { strip: 0 },
            })
            .collect(),
        Tool::Node => {
            let base = format!("https://nodejs.org/dist/v{version}");
            let file = format!("node-v{version}-{os}-{arch}.tar.gz");
            let sums = get_text(&format!("{base}/SHASUMS256.txt"))?;
            vec![Artifact {
                checksum: Checksum::Sha256(checksum_for(&sums, &file)?),
                url: format!("{base}/{file}"),
                unpack: Unpack::TarGz { strip: 1 },
            }]
        }
        Tool::Caddy => {
            let base = format!("https://github.com/caddyserver/caddy/releases/download/v{version}");
            let file = format!("caddy_{version}_{os}_{arch}.tar.gz");
            let sums = get_text(&format!("{base}/caddy_{version}_checksums.txt"))?;
            vec![Artifact {
                checksum: Checksum::Sha512(checksum_for(&sums, &file)?),
                url: format!("{base}/{file}"),
                unpack: Unpack::TarGz { strip: 0 },
            }]
        }
        Tool::Composer => {
            let base = format!("https://getcomposer.org/download/{version}");
            let sum = get_text(&format!("{base}/composer.phar.sha256sum"))?;
            vec![Artifact {
                checksum: Checksum::Sha256(checksum_for(&sum, "composer.phar")?),
                url: format!("{base}/composer.phar"),
                unpack: Unpack::File("composer.phar"),
            }]
        }
    })
}

#[derive(Deserialize)]
struct Listing {
    name: String,
}

#[derive(Deserialize)]
struct NodeRelease {
    version: String,
    files: Vec<String>,
}

#[derive(Deserialize)]
struct GhTag {
    name: String,
}

#[derive(Deserialize)]
struct ComposerVersions {
    stable: Vec<ComposerVersion>,
}

#[derive(Deserialize)]
struct ComposerVersion {
    version: String,
}

/// PHP versions that have both a cli and an fpm build for this os/arch.
fn php_versions(names: &[String], (os, arch): (&str, &str)) -> Vec<String> {
    let version_of = |sapi: &str| {
        let suffix = format!("-{sapi}-{os}-{arch}.tar.gz");
        names
            .iter()
            .filter_map(move |n| {
                n.strip_prefix("php-")?
                    .strip_suffix(&suffix)
                    .map(str::to_string)
            })
            .filter(|v| is_stable(v))
    };
    let fpm: Vec<String> = version_of("fpm").collect();
    version_of("cli").filter(|v| fpm.contains(v)).collect()
}

/// Find `file`'s hash in a `<hex>  <file>` checksums list.
fn checksum_for(sums: &str, file: &str) -> Result<String> {
    sums.lines()
        .find_map(|l| {
            let mut parts = l.split_whitespace();
            let hash = parts.next()?;
            (parts.next()?.trim_start_matches('*') == file).then(|| hash.to_lowercase())
        })
        .ok_or_else(|| anyhow!("no checksum published for {file}"))
}

fn verify(url: &str, want: &str, got: &str) -> Result<()> {
    if want != got {
        bail!("checksum mismatch for {url}: expected {want}, got {got}");
    }
    Ok(())
}

// ---- http + files ----

pub(crate) fn get_json<T: serde::de::DeserializeOwned>(url: &str) -> Result<T> {
    ureq::get(url)
        .call()
        .with_context(|| format!("GET {url}"))?
        .body_mut()
        .read_json()
        .with_context(|| format!("reading {url}"))
}

fn get_text(url: &str) -> Result<String> {
    ureq::get(url)
        .call()
        .with_context(|| format!("GET {url}"))?
        .body_mut()
        .read_to_string()
        .with_context(|| format!("reading {url}"))
}

/// Stream `url` into `dest`, returning its (sha256, sha512) hex digests. Retries dropped connections.
pub(crate) fn download(url: &str, dest: &Path) -> Result<(String, String)> {
    let mut attempt = 1;
    loop {
        match download_once(url, dest) {
            Err(e) if attempt < 3 => {
                eprintln!("download failed ({e:#}), retrying…");
                attempt += 1;
            }
            result => return result,
        }
    }
}

fn download_once(url: &str, dest: &Path) -> Result<(String, String)> {
    let mut reader = ureq::get(url)
        .call()
        .with_context(|| format!("GET {url}"))?
        .into_body()
        .into_reader();
    let mut out = File::create(dest)?;
    let (mut s256, mut s512) = (Sha256::new(), Sha512::new());
    let mut buf = vec![0; 64 * 1024];
    loop {
        let n = reader
            .read(&mut buf)
            .with_context(|| format!("downloading {url}"))?;
        if n == 0 {
            break;
        }
        s256.update(&buf[..n]);
        s512.update(&buf[..n]);
        out.write_all(&buf[..n])?;
    }
    out.flush()?;
    Ok((hex::encode(s256.finalize()), hex::encode(s512.finalize())))
}

/// Extract a .tar.gz into `dest`, dropping the first `strip` path components. Rejects paths that escape `dest`.
/// shortcut: symlink targets are not checked (Node ships relative ones); fine for checksum-verified official archives, revisit before accepting untrusted ones.
pub(crate) fn extract_tar_gz(archive: &Path, dest: &Path, strip: usize) -> Result<()> {
    let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(File::open(archive)?));
    for entry in tar.entries()? {
        let mut entry = entry?;
        let path = entry.path()?.into_owned();
        let parts: Vec<Component> = path.components().skip(strip).collect();
        if parts.is_empty() {
            continue;
        }
        if parts.iter().any(|c| !matches!(c, Component::Normal(_))) {
            bail!("unsafe path in archive: {}", path.display());
        }
        let out: PathBuf = dest.join(parts.iter().collect::<PathBuf>());
        if let Some(parent) = out.parent() {
            fs::create_dir_all(parent)?;
        }
        entry
            .unpack(&out)
            .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", out.display())))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn resolves_prefix_exact_and_latest() {
        let v = s(&["8.3.9", "8.3.32", "8.4.1", "8.10.0"]);
        assert_eq!(resolve("8.3", &v).as_deref(), Some("8.3.32"));
        assert_eq!(resolve("8.4.1", &v).as_deref(), Some("8.4.1"));
        assert_eq!(resolve("latest", &v).as_deref(), Some("8.10.0"));
        assert_eq!(resolve("8.1", &v), None);
        assert_eq!(resolve("8.3.3", &v), None, "8.3.3 must not match 8.3.32");
    }

    #[test]
    fn php_needs_both_cli_and_fpm() {
        let names = s(&[
            "php-8.4.23-cli-macos-aarch64.tar.gz",
            "php-8.4.23-fpm-macos-aarch64.tar.gz",
            "php-8.4.22-cli-macos-aarch64.tar.gz",
            "php-8.4.23-cli-linux-x86_64.tar.gz",
            "php-8.4.23-micro-macos-aarch64.tar.gz",
        ]);
        assert_eq!(php_versions(&names, ("macos", "aarch64")), s(&["8.4.23"]));
    }

    #[test]
    fn finds_checksums() {
        let sums = "abc  node-v22.1.0-darwin-arm64.tar.gz\nDEF *other.tar.gz\n";
        assert_eq!(
            checksum_for(sums, "node-v22.1.0-darwin-arm64.tar.gz").unwrap(),
            "abc"
        );
        assert_eq!(checksum_for(sums, "other.tar.gz").unwrap(), "def");
        assert!(checksum_for(sums, "missing").is_err());
    }

    #[test]
    fn stable_versions_only() {
        assert!(is_stable("22.1.0"));
        assert!(!is_stable("27.0.0-alpha.0"));
        assert!(!is_stable("2.11.0-beta.1"));
    }

    #[test]
    fn extracts_with_strip() {
        let dir = std::env::temp_dir().join(format!("boca-tar-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let archive = dir.join("a.tar.gz");
        {
            let gz =
                flate2::write::GzEncoder::new(File::create(&archive).unwrap(), Default::default());
            let mut b = tar::Builder::new(gz);
            let data = b"hello";
            let mut h = tar::Header::new_gnu();
            h.set_size(data.len() as u64);
            h.set_mode(0o755);
            h.set_cksum();
            b.append_data(&mut h, "node-v1/bin/node", &data[..])
                .unwrap();
            b.into_inner().unwrap().finish().unwrap();
        }
        let out = dir.join("out");
        extract_tar_gz(&archive, &out, 1).unwrap();
        assert_eq!(fs::read(out.join("bin/node")).unwrap(), b"hello");
        fs::remove_dir_all(&dir).unwrap();
    }
}
