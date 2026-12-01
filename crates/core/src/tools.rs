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
    Mysql,
    Postgres,
    Redis,
    Mailpit,
    Heidisql,
}

impl Tool {
    pub const ALL: [Tool; 9] = [
        Tool::Php,
        Tool::Node,
        Tool::Caddy,
        Tool::Composer,
        Tool::Mysql,
        Tool::Postgres,
        Tool::Redis,
        Tool::Mailpit,
        Tool::Heidisql,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Tool::Php => "php",
            Tool::Node => "node",
            Tool::Caddy => "caddy",
            Tool::Composer => "composer",
            Tool::Mysql => "mysql",
            Tool::Postgres => "postgres",
            Tool::Redis => "redis",
            Tool::Mailpit => "mailpit",
            Tool::Heidisql => "heidisql",
        }
    }

    /// How people write the name: "PHP", "Node.js", "PostgreSQL".
    pub fn label(self) -> &'static str {
        match self {
            Tool::Php => "PHP",
            Tool::Node => "Node.js",
            Tool::Caddy => "Caddy",
            Tool::Composer => "Composer",
            Tool::Mysql => "MySQL",
            Tool::Postgres => "PostgreSQL",
            Tool::Redis => "Redis",
            Tool::Mailpit => "Mailpit",
            Tool::Heidisql => "HeidiSQL",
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
            .ok_or_else(|| {
                anyhow!("unknown tool '{s}' (known: php, node, caddy, composer, mysql, postgres, redis, mailpit, heidisql)")
            })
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
        Tool::Caddy => gh_tags("caddyserver/caddy", "v", 1)?,
        Tool::Composer => get_json::<ComposerVersions>("https://getcomposer.org/versions")?
            .stable
            .into_iter()
            .map(|c| c.version)
            .collect(),
        Tool::Mailpit => gh_tags("axllent/mailpit", "v", 1)?,
        // Only the version on the download page: that page is where its checksums are published.
        Tool::Heidisql => {
            os_arch(tool)?;
            heidisql_latest()?.into_iter().map(|(v, _)| v).collect()
        }
        Tool::Postgres => gh_tags("theseus-rs/postgresql-binaries", "", 2)?,
        // Server tags look like mysql-8.4.7; the repo also has many mysql-cluster-* tags.
        Tool::Mysql => {
            os_arch(tool)?;
            gh_tags("mysql/mysql-server", "mysql-", 8)?
                .into_iter()
                // x.y.z only: four-part hotfix tags (26.10.0.1) have no macOS build.
                .filter(|v| v.split('.').count() == 3 && version_key(v) >= vec![8, 0, 30])
                .collect()
        }
        // The official hash list doubles as the release list.
        Tool::Redis => get_text(REDIS_HASHES)?
            .lines()
            .filter_map(|l| {
                l.split_whitespace()
                    .nth(1)?
                    .strip_prefix("redis-")?
                    .strip_suffix(".tar.gz")
                    .map(str::to_string)
            })
            .filter(|v| is_stable(v))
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
                Unpack::Source => build_redis(&file, &staging)?,
                Unpack::MacZip => unzip_mac(&file, &staging)?,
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
    TarGz {
        strip: usize,
    },
    File(&'static str),
    /// Redis source: compiled on this machine (no official binaries exist).
    Source,
    /// A macOS .zip holding an .app bundle (extracted with the system's ditto).
    MacZip,
}

/// (version, sha256) of the macOS HeidiSQL build listed on heidisql.com/download.php, which publishes the digest
/// next to each file as `data-digest="sha256:…"`.
fn heidisql_latest() -> Result<Vec<(String, String)>> {
    let page = get_text("https://www.heidisql.com/download.php")?;
    Ok(heidisql_from_page(&page).into_iter().collect())
}

fn heidisql_from_page(page: &str) -> Option<(String, String)> {
    // Anchor on the macOS file name: the page lists other heidisql_* files (Linux .deb, …) first.
    let end = page.find("_macos_app.zip")?;
    let start = page[..end].rfind("heidisql_")? + "heidisql_".len();
    let version = page[start..end].to_string();
    if !is_stable(&version) {
        return None;
    }
    let after = &page[end..];
    let digest = after
        .split("data-digest=\"sha256:")
        .nth(1)?
        .get(..64)?
        .to_lowercase();
    digest
        .bytes()
        .all(|b| b.is_ascii_hexdigit())
        .then_some((version, digest))
}

fn unzip_mac(archive: &Path, dest: &Path) -> Result<()> {
    let out = std::process::Command::new("ditto")
        .arg("-x")
        .arg("-k")
        .arg(archive)
        .arg(dest)
        .output()?;
    if !out.status.success() {
        bail!(
            "unzipping failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(())
}

pub const MYSQL_PAGE: &str = "https://dev.mysql.com/downloads/mysql/";

/// Install MySQL from a "mysql-<version>-macos<NN>-<arch>.tar.gz" the user downloaded from dev.mysql.com.
/// Returns the version installed.
pub fn install_from_file(tool: Tool, file: &Path) -> Result<String> {
    if tool != Tool::Mysql {
        bail!("installing from a file is only needed for MySQL");
    }
    let (_, arch) = os_arch(tool)?;
    let name = file
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let version = name
        .strip_prefix("mysql-")
        .and_then(|r| r.strip_suffix(&format!("-{arch}.tar.gz")))
        .and_then(|r| r.split_once("-macos"))
        .map(|(v, _)| v.to_string())
        .filter(|v| is_stable(v))
        .ok_or_else(|| {
            anyhow!("expected a file named like mysql-8.4.7-macos15-{arch}.tar.gz, got '{name}'")
        })?;
    let dest = paths::tool_dir(tool.name()).join(&version);
    if dest.exists() {
        return Ok(version);
    }
    let staging = paths::tmp().join(format!("{tool}-{version}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&staging);
    fs::create_dir_all(&staging)?;
    let result = extract_tar_gz(file, &staging, 1).and_then(|_| {
        if !staging.join("bin/mysqld").is_file() {
            bail!("{name} does not contain bin/mysqld");
        }
        fs::create_dir_all(dest.parent().unwrap())?;
        fs::rename(&staging, &dest)?;
        Ok(())
    });
    if result.is_err() {
        let _ = fs::remove_dir_all(&staging);
    }
    result.map(|_| version)
}

const REDIS_HASHES: &str = "https://raw.githubusercontent.com/redis/redis-hashes/master/README";

/// Stable versions from a GitHub repo's tags named `<prefix><version>`, reading up to `pages` pages of 100.
fn gh_tags(repo: &str, prefix: &str, pages: u32) -> Result<Vec<String>> {
    let mut out = Vec::new();
    for page in 1..=pages {
        let tags: Vec<GhTag> = get_json(&format!(
            "https://api.github.com/repos/{repo}/tags?per_page=100&page={page}"
        ))?;
        let done = tags.len() < 100;
        out.extend(
            tags.into_iter()
                .filter_map(|t| t.name.strip_prefix(prefix).map(str::to_string))
                .filter(|v| is_stable(v)),
        );
        if done {
            break;
        }
    }
    Ok(out)
}

/// Extract the Redis source tarball, build it, keep only the binaries in `dest/bin`.
fn build_redis(archive: &Path, dest: &Path) -> Result<()> {
    // Redis's Makefiles break on paths with spaces (the macOS data folder has one), so build in the system temp folder.
    let src = std::env::temp_dir().join(format!("bocaserv-redis-{}", std::process::id()));
    let _ = fs::remove_dir_all(&src);
    extract_tar_gz(archive, &src, 1)?;
    let jobs = std::thread::available_parallelism()
        .map_or(4, |n| n.get())
        .to_string();
    // Only the server and CLI: Redis 8's top-level build also compiles optional modules, which fail on macOS.
    let out = std::process::Command::new("make")
        .args([
            "-C",
            "src",
            "-j",
            &jobs,
            "BUILD_TLS=no",
            "MALLOC=libc",
            "redis-server",
            "redis-cli",
        ])
        .current_dir(&src)
        .output()
        .context("running make (needs Xcode command line tools / build-essential)")?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let _ = fs::remove_dir_all(&src);
        bail!(
            "building Redis failed:\n{}",
            err.lines()
                .rev()
                .take(15)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect::<Vec<_>>()
                .join("\n")
        );
    }
    fs::create_dir_all(dest.join("bin"))?;
    for b in ["redis-server", "redis-cli"] {
        fs::copy(src.join("src").join(b), dest.join("bin").join(b))?;
    }
    fs::remove_dir_all(&src)?;
    Ok(())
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
        Tool::Composer | Tool::Redis => ("", ""),
        Tool::Heidisql => {
            if !(mac && arm) {
                // shortcut: HeidiSQL ships macOS for arm64 only; Linux builds come with the Linux phase.
                bail!("HeidiSQL is available here for Apple Silicon Macs only for now");
            }
            ("macos", "arm64")
        }
        Tool::Mailpit => (
            if mac { "darwin" } else { "linux" },
            if arm { "arm64" } else { "amd64" },
        ),
        Tool::Postgres => (
            if mac {
                "apple-darwin"
            } else {
                "unknown-linux-gnu"
            },
            if arm { "aarch64" } else { "x86_64" },
        ),
        Tool::Mysql => {
            if !mac {
                // shortcut: Linux MySQL ships as .tar.xz; added with the Linux phase.
                bail!("installing MySQL on Linux is not supported yet");
            }
            ("macos", if arm { "arm64" } else { "x86_64" })
        }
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
        Tool::Heidisql => {
            let (_, sha) = heidisql_latest()?
                .into_iter()
                .find(|(v, _)| v == version)
                .ok_or_else(|| anyhow!("HeidiSQL {version} is not on the download page; only the latest can be verified"))?;
            vec![Artifact {
                url: format!(
                    "https://github.com/HeidiSQL/HeidiSQL/releases/download/v{version}/heidisql_{version}_macos_app.zip"
                ),
                checksum: Checksum::Sha256(sha),
                unpack: Unpack::MacZip,
            }]
        }
        // shortcut: Mailpit publishes no checksums; HTTPS from GitHub releases only.
        Tool::Mailpit => vec![Artifact {
            url: format!(
                "https://github.com/axllent/mailpit/releases/download/v{version}/mailpit-{os}-{arch}.tar.gz"
            ),
            checksum: Checksum::None,
            unpack: Unpack::TarGz { strip: 0 },
        }],
        Tool::Postgres => {
            let url = format!(
                "https://github.com/theseus-rs/postgresql-binaries/releases/download/{version}/postgresql-{version}-{arch}-{os}.tar.gz"
            );
            let sum = get_text(&format!("{url}.sha256"))?;
            vec![Artifact {
                checksum: Checksum::Sha256(checksum_for(&sum, url.rsplit('/').next().unwrap())?),
                url,
                unpack: Unpack::TarGz { strip: 1 },
            }]
        }
        Tool::Redis => {
            let file = format!("redis-{version}.tar.gz");
            let hashes = get_text(REDIS_HASHES)?;
            let sha = hashes
                .lines()
                .find_map(|l| {
                    let p: Vec<&str> = l.split_whitespace().collect();
                    (p.len() >= 4 && p[1] == file && p[2] == "sha256").then(|| p[3].to_lowercase())
                })
                .ok_or_else(|| anyhow!("no published hash for {file}"))?;
            vec![Artifact {
                url: format!("https://download.redis.io/releases/{file}"),
                checksum: Checksum::Sha256(sha),
                unpack: Unpack::Source,
            }]
        }
        // dev.mysql.com only serves browsers, so MySQL is installed from a file the user downloads there.
        Tool::Mysql => bail!(
            "MySQL's download site only serves web browsers. Download the macOS {} \"Compressed TAR Archive\" of MySQL {version} from {MYSQL_PAGE}, then run `boca install mysql --file <downloaded file>`",
            if arch == "arm64" {
                "ARM 64-bit"
            } else {
                "x86 64-bit"
            }
        ),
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

/// Find `file`'s hash in a `<hex>  <file>` checksums list (or a file holding just the hash).
fn checksum_for(sums: &str, file: &str) -> Result<String> {
    let tokens: Vec<&str> = sums.split_whitespace().collect();
    if tokens.len() == 1 {
        return Ok(tokens[0].to_lowercase());
    }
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

/// GET with GitHub's API token when one is set (60 requests/hour without it).
fn get(url: &str) -> ureq::RequestBuilder<ureq::typestate::WithoutBody> {
    let req = ureq::get(url);
    match std::env::var("GITHUB_TOKEN") {
        Ok(t) if url.starts_with("https://api.github.com/") && !t.is_empty() => {
            req.header("Authorization", format!("Bearer {t}"))
        }
        _ => req,
    }
}

pub(crate) fn get_json<T: serde::de::DeserializeOwned>(url: &str) -> Result<T> {
    get(url)
        .call()
        .with_context(|| format!("GET {url}"))?
        .body_mut()
        .read_json()
        .with_context(|| format!("reading {url}"))
}

fn get_text(url: &str) -> Result<String> {
    get(url)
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
        // Hard links name their target from the archive root, so strip it the same way (PostgreSQL has these).
        if entry.header().entry_type().is_hard_link() {
            let target = entry
                .link_name()?
                .ok_or_else(|| anyhow!("hard link without target in archive"))?
                .into_owned();
            let tparts: Vec<Component> = target.components().skip(strip).collect();
            if tparts.is_empty() || tparts.iter().any(|c| !matches!(c, Component::Normal(_))) {
                bail!("unsafe link in archive: {}", target.display());
            }
            let from = dest.join(tparts.iter().collect::<PathBuf>());
            fs::hard_link(&from, &out).or_else(|_| fs::copy(&from, &out).map(|_| ()))?;
            continue;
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

#[cfg(test)]
mod heidisql_tests {
    #[test]
    fn reads_version_and_digest_from_the_download_page() {
        let page = r#"<a href="https://github.com/HeidiSQL/HeidiSQL/releases/download/v12.22/heidisql_12.22_macos_app.zip">macOS arm64 App bundle</a> <a class="checksum" data-digest="sha256:F93137B1658C17DACB9EEE8ED20FF0BE79578076EE91C6EF140DC9A2BA9617ED">"#;
        let (v, sha) = super::heidisql_from_page(page).unwrap();
        assert_eq!(v, "12.22");
        assert_eq!(
            sha,
            "f93137b1658c17dacb9eee8ed20ff0be79578076ee91c6ef140dc9a2ba9617ed"
        );
        assert!(super::heidisql_from_page("no links here").is_none());
    }
}
