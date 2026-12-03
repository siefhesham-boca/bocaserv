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
    Bun,
    Meilisearch,
    Typesense,
    Mongodb,
    Rustfs,
    Elasticsearch,
    Opensearch,
    Valkey,
    Memcached,
    Beanstalkd,
    Mariadb,
    Minio,
    Adminer,
    Phpmyadmin,
}

impl Tool {
    pub const ALL: [Tool; 23] = [
        Tool::Php,
        Tool::Node,
        Tool::Caddy,
        Tool::Composer,
        Tool::Mysql,
        Tool::Postgres,
        Tool::Redis,
        Tool::Mailpit,
        Tool::Heidisql,
        Tool::Bun,
        Tool::Meilisearch,
        Tool::Typesense,
        Tool::Mongodb,
        Tool::Rustfs,
        Tool::Elasticsearch,
        Tool::Opensearch,
        Tool::Valkey,
        Tool::Memcached,
        Tool::Beanstalkd,
        Tool::Mariadb,
        Tool::Minio,
        Tool::Adminer,
        Tool::Phpmyadmin,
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
            Tool::Bun => "bun",
            Tool::Meilisearch => "meilisearch",
            Tool::Typesense => "typesense",
            Tool::Mongodb => "mongodb",
            Tool::Rustfs => "rustfs",
            Tool::Elasticsearch => "elasticsearch",
            Tool::Opensearch => "opensearch",
            Tool::Valkey => "valkey",
            Tool::Memcached => "memcached",
            Tool::Beanstalkd => "beanstalkd",
            Tool::Mariadb => "mariadb",
            Tool::Minio => "minio",
            Tool::Adminer => "adminer",
            Tool::Phpmyadmin => "phpmyadmin",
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
            Tool::Bun => "Bun",
            Tool::Meilisearch => "Meilisearch",
            Tool::Typesense => "Typesense",
            Tool::Mongodb => "MongoDB",
            Tool::Rustfs => "RustFS",
            Tool::Elasticsearch => "Elasticsearch",
            Tool::Opensearch => "OpenSearch",
            Tool::Valkey => "Valkey",
            Tool::Memcached => "Memcached",
            Tool::Beanstalkd => "Beanstalkd",
            Tool::Mariadb => "MariaDB",
            Tool::Minio => "MinIO",
            Tool::Adminer => "Adminer",
            Tool::Phpmyadmin => "phpMyAdmin",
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
        Tool::Php if platform().os == Os::Windows => windows_php_releases()?
            .into_iter()
            .map(|(v, _, _)| v)
            .collect(),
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
                "win" => format!("win-{arch}-zip"),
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
        Tool::Adminer => gh_tags("vrana/adminer", "v", 1)?,
        Tool::Phpmyadmin => {
            let v: serde_json::Value =
                get_json("https://www.phpmyadmin.net/home_page/version.json")?;
            v["releases"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|r| r["version"].as_str().map(str::to_string))
                .collect()
        }
        Tool::Bun => gh_tags("oven-sh/bun", "bun-v", 2)?,
        Tool::Meilisearch => gh_tags("meilisearch/meilisearch", "v", 1)?,
        Tool::Mongodb => mongodb_versions()?,
        Tool::Mariadb => mariadb_versions()?,
        // MinIO tags are RELEASE.<date>; versions are the date part. The tags feed has no API limit.
        Tool::Minio => feed_tags(&get_text("https://github.com/minio/minio/tags.atom")?)
            .into_iter()
            .filter_map(|t| t.strip_prefix("RELEASE.").map(str::to_string))
            .collect(),
        Tool::Rustfs => {
            os_arch(tool)?;
            gh_tags("rustfs/rustfs", "", 1)?
        }
        Tool::Elasticsearch => {
            let mut tags = gh_tags("elastic/elasticsearch", "v", 2)?;
            // Elastic's last Intel Mac build is 9.5.4 (9.5.5 and later have none).
            if platform().os == Os::Macos && platform().arch == "x86_64" {
                const LAST: &str = "9.5.4";
                tags.retain(|t| version_key(t) <= version_key(LAST));
                if tags.is_empty() {
                    tags.push(LAST.into());
                }
            }
            tags
        }
        Tool::Valkey | Tool::Memcached | Tool::Beanstalkd => {
            os_arch(tool)?;
            match tool {
                Tool::Valkey => gh_tags("valkey-io/valkey", "", 1)?,
                Tool::Memcached => gh_tags("memcached/memcached", "", 1)?,
                _ => gh_tags("beanstalkd/beanstalkd", "v", 1)?,
            }
        }
        Tool::Opensearch => {
            os_arch(tool)?;
            gh_tags("opensearch-project/OpenSearch", "", 1)?
        }
        Tool::Typesense => {
            os_arch(tool)?;
            gh_tags("typesense/typesense", "v", 1)?
        }
        // Only the version on the download page: that page is where its checksums are published.
        Tool::Heidisql if platform().os == Os::Windows => {
            let page = get_text("https://www.heidisql.com/download.php")?;
            let end = page
                .find("_64_Portable.zip")
                .ok_or_else(|| anyhow!("no Windows build on heidisql.com"))?;
            let start = page[..end]
                .rfind("HeidiSQL_")
                .map(|i| i + "HeidiSQL_".len())
                .unwrap_or(end);
            vec![page[start..end].to_string()]
                .into_iter()
                .filter(|v| is_stable(v))
                .collect()
        }
        Tool::Heidisql => {
            os_arch(tool)?;
            heidisql_latest()?.into_iter().map(|(v, _)| v).collect()
        }
        Tool::Postgres => gh_tags("theseus-rs/postgresql-binaries", "", 2)?,
        // Server tags look like mysql-8.4.7 (the repo also has mysql-cluster-* tags). MySQL's CDN keeps only the
        // newest patch of each series, so offer just that one per series.
        Tool::Mysql => {
            os_arch(tool)?;
            let mut newest: std::collections::BTreeMap<String, String> = Default::default();
            for v in gh_tags("mysql/mysql-server", "mysql-", 8)? {
                if v.split('.').count() != 3 || version_key(&v) < vec![8, 0, 30] {
                    continue;
                }
                let series = v.split('.').take(2).collect::<Vec<_>>().join(".");
                let e = newest.entry(series).or_default();
                if version_key(&v) > version_key(e) {
                    *e = v;
                }
            }
            // Retired innovation series (8.1, 9.3, …) are gone from the CDN: keep only what can be installed.
            std::thread::scope(|s| {
                let checks: Vec<_> = newest
                    .into_values()
                    .map(|v| s.spawn(move || mysql_published(&v).map(|_| v)))
                    .collect();
                checks
                    .into_iter()
                    .filter_map(|h| h.join().ok().flatten())
                    .collect()
            })
        }
        Tool::Redis if platform().os == Os::Windows => {
            os_arch(tool)?;
            gh_tags(REDIS_WINDOWS, "", 1)?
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
    if tool == Tool::Mysql {
        return install_mysql(&version);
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
                Checksum::Sha1(want) => {
                    let mut h = sha1::Sha1::new();
                    io::copy(&mut File::open(&file)?, &mut h)?;
                    verify(&a.url, want, &hex::encode(h.finalize()))?
                }
                Checksum::None => {}
            }
            match a.unpack {
                Unpack::TarGz { strip } => extract_tar_gz(&file, &staging, strip)?,
                Unpack::File(name) => {
                    fs::rename(&file, staging.join(name))?;
                    // Single-file downloads are programs (or a .phar run by php): make them runnable.
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::PermissionsExt;
                        fs::set_permissions(staging.join(name), fs::Permissions::from_mode(0o755))?;
                    }
                }
                Unpack::Source => build_redis(&file, &staging)?,
                Unpack::PostgresSource => build_postgres(&file, &staging)?,
                Unpack::Build => build_source(tool, &file, &staging)?,
                Unpack::MacZip => unzip_mac(&file, &staging)?,
                Unpack::Zip { strip } => extract_zip(&file, &staging, strip)?,
            }
            let _ = fs::remove_file(&file);
        }
        // Meilisearch's Linux builds track new glibc releases: refuse one this system can't run, with a clear reason.
        if tool == Tool::Meilisearch
            && platform().os == Os::Linux
            && let Some((maj, min)) = glibc_needed(&fs::read(staging.join("meilisearch"))?)
            && !glibc_at_least(maj, min)
        {
            bail!(
                "Meilisearch {version}'s Linux build needs glibc {maj}.{min} or newer (Ubuntu 24.04+, Debian 13+); Typesense also works for Laravel Scout"
            );
        }
        if tool == Tool::Php && platform().os == Os::Windows {
            // Windows PHP ships its extensions as DLLs, all off: write a php.ini that turns on the common ones.
            // redis isn't shipped with PHP: fetch it from PECL like the other platforms' builds include it
            // (best effort: without it PHP still installs, and it can be added later).
            if let Err(e) = crate::php_ext::pecl_fetch(&staging, &version, "redis") {
                eprintln!("note: the redis extension was not added ({e:#})");
            }
            let mut exts = crate::php_ext::WINDOWS_DEFAULT_EXTS
                .map(String::from)
                .to_vec();
            exts.push("redis".into());
            crate::php_ext::windows_write_ini(&staging, &exts)?;
        } else if tool == Tool::Php {
            // Record what the prebuilt "common" build contains, so extensions can be added/removed later.
            let exts: Vec<String> = get_json(&format!("{PHP_BASE}/build-extensions.json"))?;
            fs::write(
                staging.join(crate::php_ext::LIST_FILE),
                serde_json::to_string_pretty(&exts)?,
            )?;
        }
        if matches!(tool, Tool::Adminer | Tool::Phpmyadmin) {
            crate::admin_ui::prepare(tool, &staging, &dest)?;
        }
        fs::create_dir_all(dest.parent().unwrap())?;
        fs::rename(&staging, &dest)?;
        if matches!(tool, Tool::Adminer | Tool::Phpmyadmin) {
            crate::admin_ui::serve(tool, &dest)?;
        }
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
    if matches!(tool, Tool::Adminer | Tool::Phpmyadmin) {
        crate::admin_ui::unserve(tool)?;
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

/// Sortable key: every run of digits, so "8.4.13" -> [8, 4, 13] and MinIO's "2025-10-15T17-29-55Z" -> [2025, 10, 15, …].
pub(crate) fn version_key(v: &str) -> Vec<u64> {
    v.split(|c: char| !c.is_ascii_digit())
        .filter(|p| !p.is_empty())
        .map(|p| p.parse().unwrap_or(0))
        .collect()
}

fn sort_versions(v: &mut [String]) {
    v.sort_by_key(|a| version_key(a));
}

pub(crate) fn is_stable(v: &str) -> bool {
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
    /// Memcached publishes only a SHA-1.
    Sha1(String),
    None,
}

enum Unpack {
    TarGz {
        strip: usize,
    },
    File(&'static str),
    /// Redis source: compiled on this machine (no official binaries exist).
    Source,
    /// Valkey, Memcached or Beanstalkd source: compiled on this machine (`build_source`).
    Build,
    /// PostgreSQL source: compiled on Linux systems too old for the prebuilt binaries.
    PostgresSource,
    /// A macOS .zip holding an .app bundle (extracted with the system's ditto).
    MacZip,
    /// A .zip (Windows builds), dropping the first `strip` path components.
    Zip {
        strip: usize,
    },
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

/// MariaDB's download API: release series, their releases and files with sha256s.
const MARIADB_API: &str = "https://downloads.mariadb.org/rest-api/mariadb";

/// The server archive name for this OS: mariadb-11.8.10-linux-systemd-x86_64.tar.gz / mariadb-11.8.10-winx64.zip.
fn mariadb_file(version: &str) -> Result<String> {
    let (_, arch) = os_arch(Tool::Mariadb)?;
    let ext = if platform().os == Os::Windows {
        "zip"
    } else {
        "tar.gz"
    };
    Ok(format!("mariadb-{version}-{arch}.{ext}"))
}

/// The newest release of each stable MariaDB series that has a build for this system.
fn mariadb_versions() -> Result<Vec<String>> {
    os_arch(Tool::Mariadb)?;
    let index: serde_json::Value = get_json(&format!("{MARIADB_API}/"))?;
    let series: Vec<String> = index["major_releases"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| r["release_status"] == "Stable")
        .filter_map(|r| r["release_id"].as_str().map(str::to_string))
        .collect();
    let mut out: Vec<String> = std::thread::scope(|s| {
        let checks: Vec<_> = series
            .iter()
            .map(|m| {
                s.spawn(move || -> Option<String> {
                    let latest: serde_json::Value =
                        get_json(&format!("{MARIADB_API}/{m}/latest/")).ok()?;
                    let (v, release) = latest["releases"].as_object()?.iter().next()?;
                    let file = mariadb_file(v).ok()?;
                    release["files"]
                        .as_array()?
                        .iter()
                        .any(|f| f["file_name"] == file)
                        .then(|| v.clone())
                })
            })
            .collect();
        checks
            .into_iter()
            .filter_map(|h| h.join().ok().flatten())
            .collect()
    });
    out.retain(|v| is_stable(v));
    Ok(out)
}

fn mariadb_artifacts(version: &str) -> Result<Vec<Artifact>> {
    let file = mariadb_file(version)?;
    let release: serde_json::Value = get_json(&format!("{MARIADB_API}/{version}/"))?;
    let entry = release["release_data"][version]["files"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|f| f["file_name"] == file)
        .ok_or_else(|| anyhow!("no {file} on MariaDB's download site"))?;
    let (Some(url), Some(sha)) = (
        entry["file_download_url"].as_str(),
        entry["checksum"]["sha256sum"].as_str(),
    ) else {
        bail!("MariaDB's download site lists no link or checksum for {file}");
    };
    Ok(vec![Artifact {
        // The API's link redirects to a mirror; the sha256 is checked either way.
        url: url.replacen("http://", "https://", 1),
        checksum: Checksum::Sha256(sha.to_lowercase()),
        unpack: if file.ends_with(".zip") {
            Unpack::Zip { strip: 1 }
        } else {
            Unpack::TarGz { strip: 1 }
        },
    }])
}

/// MongoDB's official list of every release and download, with sha256s.
const MONGODB_JSON: &str = "https://downloads.mongodb.org/full.json";

/// Build targets to look for, best first. Linux builds are per distribution: this one (from /etc/os-release),
/// then older builds of the same family, then Ubuntu 22.04 (a common glibc baseline) for others.
fn mongodb_targets() -> Vec<String> {
    match platform().os {
        Os::Macos => vec!["macos".into()],
        Os::Windows => vec!["windows".into()],
        Os::Linux => {
            let release = fs::read_to_string("/etc/os-release").unwrap_or_default();
            let get = |k: &str| {
                release
                    .lines()
                    .find_map(|l| l.strip_prefix(&format!("{k}=")))
                    .map(|v| v.trim_matches('"').to_string())
                    .unwrap_or_default()
            };
            let (id, version) = (get("ID"), get("VERSION_ID"));
            let major = version.split('.').next().unwrap_or_default().to_string();
            let mut out = match id.as_str() {
                "ubuntu" => vec![
                    format!("ubuntu{}", version.replace('.', "")),
                    "ubuntu2404".into(),
                ],
                "debian" => vec![format!("debian{major}"), "debian12".into()],
                "rhel" | "rocky" | "almalinux" | "centos" | "ol" => vec![format!("rhel{major}")],
                "amzn" => vec!["amazon2023".into()],
                _ => vec![],
            };
            out.push("ubuntu2204".into());
            out
        }
    }
}

/// (url, sha256) of the community server build of one release entry for this OS/CPU.
fn mongodb_pick(release: &serde_json::Value) -> Option<(String, String)> {
    let (_, arch) = os_arch(Tool::Mongodb).ok()?;
    let downloads = release["downloads"].as_array()?;
    mongodb_targets().iter().find_map(|t| {
        downloads.iter().find_map(|d| {
            let target = d["target"].as_str()?;
            // "rhel9" matches the "rhel93" builds.
            let ok = (target == t || target.starts_with(t.as_str()))
                && d["arch"] == arch
                && matches!(d["edition"].as_str(), Some("targeted" | "base"));
            ok.then(|| {
                Some((
                    d["archive"]["url"].as_str()?.to_string(),
                    d["archive"]["sha256"].as_str()?.to_lowercase(),
                ))
            })?
        })
    })
}

/// The newest production release of each MongoDB series that has a build for this system.
fn mongodb_versions() -> Result<Vec<String>> {
    let json: serde_json::Value = get_json(MONGODB_JSON)?;
    let mut newest: std::collections::BTreeMap<String, String> = Default::default();
    for r in json["versions"].as_array().into_iter().flatten() {
        let Some(v) = r["version"].as_str() else {
            continue;
        };
        if r["production_release"] != true || !is_stable(v) || mongodb_pick(r).is_none() {
            continue;
        }
        let series = v.split('.').take(2).collect::<Vec<_>>().join(".");
        let e = newest.entry(series).or_default();
        if version_key(v) > version_key(e) {
            *e = v.to_string();
        }
    }
    Ok(newest.into_values().collect())
}

fn mongodb_artifacts(version: &str) -> Result<Vec<Artifact>> {
    let json: serde_json::Value = get_json(MONGODB_JSON)?;
    let (url, sha) = json["versions"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|r| r["version"] == version)
        .and_then(mongodb_pick)
        .ok_or_else(|| anyhow!("no MongoDB {version} build for this system"))?;
    let unpack = if url.ends_with(".zip") {
        Unpack::Zip { strip: 1 }
    } else {
        Unpack::TarGz { strip: 1 }
    };
    Ok(vec![Artifact {
        url,
        checksum: Checksum::Sha256(sha),
        unpack,
    }])
}

/// The CDN folder for MySQL `version`'s series.
fn mysql_cdn(version: &str) -> String {
    let series = version.split('.').take(2).collect::<Vec<_>>().join(".");
    format!("https://cdn.mysql.com/Downloads/MySQL-{series}")
}

/// File names MySQL may use for `version` on this OS/CPU, most likely first.
fn mysql_candidates(version: &str) -> Result<Vec<String>> {
    let (os, arch) = os_arch(Tool::Mysql)?;
    Ok(match os {
        "macos" => ["macos26", "macos15", "macos14"]
            .iter()
            .map(|m| format!("mysql-{version}-{m}-{arch}.tar.gz"))
            .collect(),
        "linux" => ["glibc2.28", "glibc2.17"]
            .iter()
            .map(|g| format!("mysql-{version}-linux-{g}-{arch}.tar.xz"))
            .collect(),
        _ => vec![format!("mysql-{version}-winx64.zip")],
    })
}

/// Download MySQL `version` from MySQL's CDN, check it against the `.md5` the CDN publishes next to it, then
/// install that archive like one the user picked.
/// (file, md5) of MySQL `version` for this OS/CPU on MySQL's CDN, if it is published there. The `.md5` file
/// exists only for the file names MySQL actually published, so it also finds the right one.
fn mysql_published(version: &str) -> Option<(String, String)> {
    let base = mysql_cdn(version);
    mysql_candidates(version).ok()?.into_iter().find_map(|f| {
        let sum = get_text(&format!("{base}/{f}.md5")).ok()?;
        let md5 = sum.split_whitespace().next()?.to_lowercase();
        (md5.len() == 32).then_some((f, md5))
    })
}

fn install_mysql(version: &str) -> Result<String> {
    let base = mysql_cdn(version);
    let (file, md5) = mysql_published(version).ok_or_else(|| {
        anyhow!("MySQL {version} for this system is not on MySQL's download server")
    })?;
    let dir = paths::tmp().join(format!("mysql-download-{}", std::process::id()));
    fs::create_dir_all(&dir)?;
    let path = dir.join(&file);
    let result = (|| {
        download(&format!("{base}/{file}"), &path)?;
        let mut hasher = md5::Md5::new();
        io::copy(&mut File::open(&path)?, &mut hasher)?;
        verify(&file, &md5, &hex::encode(hasher.finalize()))?;
        install_from_file(Tool::Mysql, &path)
    })();
    let _ = fs::remove_dir_all(&dir);
    result
}

/// Install MySQL from a "mysql-<version>-macos<NN>-<arch>.tar.gz" the user downloaded from dev.mysql.com.
/// Returns the version installed.
pub fn install_from_file(tool: Tool, file: &Path) -> Result<String> {
    if tool != Tool::Mysql {
        bail!("installing from a file is only needed for MySQL");
    }
    let (os, arch) = os_arch(tool)?;
    let name = file
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    // macOS: mysql-8.4.8-macos15-arm64.tar.gz; Linux: mysql-8.4.8-linux-glibc2.28-x86_64.tar.xz
    let (ext, marker, example) = if os == "winx64" {
        // Windows: mysql-8.4.8-winx64.zip
        ("zip", "-", "mysql-8.4.8-winx64.zip".to_string())
    } else if os == "macos" {
        (
            "tar.gz",
            "-macos",
            format!("mysql-8.4.8-macos15-{arch}.tar.gz"),
        )
    } else {
        (
            "tar.xz",
            "-linux-glibc",
            format!("mysql-8.4.8-linux-glibc2.28-{arch}.tar.xz"),
        )
    };
    let version = name
        .strip_prefix("mysql-")
        .and_then(|r| {
            if ext == "zip" {
                r.strip_suffix("-winx64.zip").map(|v| (v, ""))
            } else {
                r.strip_suffix(&format!("-{arch}.{ext}"))
                    .and_then(|r| r.split_once(marker))
            }
        })
        .map(|(v, _)| v.to_string())
        .filter(|v| is_stable(v))
        .ok_or_else(|| anyhow!("expected a file named like {example}, got '{name}'"))?;
    let dest = paths::tool_dir(tool.name()).join(&version);
    if dest.exists() {
        return Ok(version);
    }
    let staging = paths::tmp().join(format!("{tool}-{version}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&staging);
    fs::create_dir_all(&staging)?;
    let extracted = if ext == "zip" {
        extract_zip(file, &staging, 1)
    } else if ext == "tar.gz" {
        extract_tar_gz(file, &staging, 1)
    } else {
        // .tar.xz: every Linux has tar with xz support, so use it rather than adding a decompressor.
        let ok = std::process::Command::new("tar")
            .arg("-xJf")
            .arg(file)
            .arg("-C")
            .arg(&staging)
            .arg("--strip-components=1")
            .status()?
            .success();
        if ok {
            Ok(())
        } else {
            Err(anyhow!("extracting {name} failed"))
        }
    };
    let result = extracted.and_then(|_| {
        if !staging
            .join("bin")
            .join(crate::proc::exe("mysqld"))
            .is_file()
        {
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
pub(crate) fn gh_tags(repo: &str, prefix: &str, pages: u32) -> Result<Vec<String>> {
    gh_tags_api(repo, prefix, pages).or_else(|api_err| {
        // The API allows 60 requests an hour per network without a token; the public tags feed has no such
        // limit and lists the newest tags, which is what the install list shows first anyway.
        gh_tags_feed(repo, prefix).map_err(|_| api_err)
    })
}

/// Tag names from `https://github.com/<repo>/tags.atom` (the newest ten).
fn gh_tags_feed(repo: &str, prefix: &str) -> Result<Vec<String>> {
    let feed = get_text(&format!("https://github.com/{repo}/tags.atom"))?;
    let tags: Vec<String> = feed_tags(&feed)
        .into_iter()
        .filter_map(|t| t.strip_prefix(prefix).map(str::to_string))
        .filter(|v| is_stable(v))
        .collect();
    if tags.is_empty() {
        bail!("no tags in {repo}'s feed");
    }
    Ok(tags)
}

/// The tag name of every `<entry>` in a GitHub tags feed: the end of its `<id>` (titles can be release names
/// like "Bun v1.4.5").
fn feed_tags(feed: &str) -> Vec<String> {
    feed.split("<entry>")
        .skip(1)
        .filter_map(|e| {
            let id = e.split("<id>").nth(1)?.split("</id>").next()?;
            Some(id.rsplit('/').next()?.trim().to_string())
        })
        .collect()
}

fn gh_tags_api(repo: &str, prefix: &str, pages: u32) -> Result<Vec<String>> {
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
/// Build PostgreSQL from its source tarball into `dest` (bin, lib, share: a relocatable install).
/// Built without ICU, readline and zlib so it only needs a C compiler and make (build-essential).
fn build_postgres(archive: &Path, dest: &Path) -> Result<()> {
    let src = std::env::temp_dir().join(format!("bocaserv-postgres-{}", std::process::id()));
    let _ = fs::remove_dir_all(&src);
    extract_tar_gz(archive, &src, 1)?;
    let prefix = src.join("install");
    let jobs = std::thread::available_parallelism()
        .map_or(4, |n| n.get())
        .to_string();
    let prefix_arg = format!("--prefix={}", prefix.display());
    let steps: [(&str, Vec<&str>); 3] = [
        (
            "./configure",
            vec![
                &prefix_arg,
                "--without-icu",
                "--without-readline",
                "--without-zlib",
            ],
        ),
        ("make", vec!["-j", &jobs]),
        ("make", vec!["install"]),
    ];
    for (program, args) in steps {
        let out = std::process::Command::new(program)
            .args(&args)
            .current_dir(&src)
            .output()
            .context("building PostgreSQL (needs build-essential: a C compiler and make)")?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).to_string();
            let _ = fs::remove_dir_all(&src);
            let tail: Vec<&str> = err.lines().rev().take(15).collect();
            bail!(
                "building PostgreSQL failed at `{program} {}`:\n{}",
                args.join(" "),
                tail.into_iter().rev().collect::<Vec<_>>().join("\n")
            );
        }
    }
    fs::create_dir_all(dest)?;
    let status = std::process::Command::new("cp")
        .arg("-a")
        .arg(prefix.join("."))
        .arg(dest)
        .status()?;
    if !status.success() {
        bail!("copying the PostgreSQL build failed");
    }
    fs::remove_dir_all(&src)?;
    Ok(())
}

/// Run one build step in `dir`; on failure, the last lines of its output.
fn build_step(dir: &Path, program: &str, args: &[&str], what: &str) -> Result<()> {
    let out = std::process::Command::new(program)
        .args(args)
        .current_dir(dir)
        .output()
        .with_context(|| {
            format!("building {what} (needs Xcode command line tools / build-essential)")
        })?;
    if !out.status.success() {
        let err = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let tail: Vec<&str> = err.lines().rev().take(15).collect();
        bail!(
            "building {what} failed at `{program} {}`:\n{}",
            args.join(" "),
            tail.into_iter().rev().collect::<Vec<_>>().join("\n")
        );
    }
    Ok(())
}

/// The newest stable Go from go.dev for this OS/CPU, checksum-checked, unpacked into `work/go`. Returns its folder.
fn go_toolchain(work: &Path) -> Result<PathBuf> {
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
    let releases: serde_json::Value = get_json("https://go.dev/dl/?mode=json")?;
    let file = releases
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| r["stable"] == true)
        .flat_map(|r| r["files"].as_array().cloned().unwrap_or_default())
        .find(|f| f["os"] == os && f["arch"] == arch && f["kind"] == "archive")
        .ok_or_else(|| anyhow!("no Go toolchain on go.dev for {os}/{arch}"))?;
    let (Some(name), Some(sha)) = (file["filename"].as_str(), file["sha256"].as_str()) else {
        bail!("go.dev lists no file name or checksum");
    };
    let url = format!("https://go.dev/dl/{name}");
    let archive = work.join(name);
    let (sha256, _) = download(&url, &archive)?;
    verify(&url, sha, &sha256)?;
    let dir = work.join("go");
    if name.ends_with(".zip") {
        extract_zip(&archive, &dir, 1)?;
    } else {
        extract_tar_gz(&archive, &dir, 1)?;
    }
    Ok(dir)
}

const LIBEVENT_URL: &str = "https://github.com/libevent/libevent/releases/download/release-2.1.12-stable/libevent-2.1.12-stable.tar.gz";
const LIBEVENT_SHA256: &str = "92e6de1be9ec176428fd2367677e61ceffc2ee1cb119035037a27d346b0403bb";

/// Build Valkey, Memcached or Beanstalkd from `archive` in the system temp folder (their makefiles break on paths
/// with spaces) and keep only their programs in `dest/bin`.
fn build_source(tool: Tool, archive: &Path, dest: &Path) -> Result<()> {
    let src = std::env::temp_dir().join(format!("bocaserv-{}-{}", tool.name(), std::process::id()));
    let _ = fs::remove_dir_all(&src);
    let result = (|| -> Result<Vec<PathBuf>> {
        extract_tar_gz(archive, &src, 1)?;
        let jobs = std::thread::available_parallelism()
            .map_or(4, |n| n.get())
            .to_string();
        let what = tool.label();
        Ok(match tool {
            Tool::Valkey => {
                // Only the server and CLI, without TLS: like Redis, nothing else to install.
                let args = [
                    "-C",
                    "src",
                    "-j",
                    &jobs,
                    "BUILD_TLS=no",
                    "MALLOC=libc",
                    "valkey-server",
                    "valkey-cli",
                ];
                build_step(&src, "make", &args, what)?;
                vec![src.join("src/valkey-server"), src.join("src/valkey-cli")]
            }
            Tool::Beanstalkd => {
                build_step(&src, "make", &["-j", &jobs], what)?;
                vec![src.join("beanstalkd")]
            }
            Tool::Memcached => {
                // Memcached needs libevent: build it as a static library first, so memcached depends on nothing.
                let ev_src = src.join("libevent-src");
                let ev = src.join("libevent");
                let tgz = src.join("libevent.tar.gz");
                let (sha256, _) = download(LIBEVENT_URL, &tgz)?;
                verify(LIBEVENT_URL, LIBEVENT_SHA256, &sha256)?;
                extract_tar_gz(&tgz, &ev_src, 1)?;
                let prefix = format!("--prefix={}", ev.display());
                let conf = [
                    prefix.as_str(),
                    "--disable-shared",
                    "--enable-static",
                    "--disable-openssl",
                ];
                build_step(&ev_src, "./configure", &conf, "libevent")?;
                build_step(&ev_src, "make", &["-j", &jobs, "install"], "libevent")?;
                let with = format!("--with-libevent={}", ev.display());
                // macOS 26 dropped a constant memcached's optional macOS sandbox code uses; build without that part.
                build_step(
                    &src,
                    "./configure",
                    &[with.as_str(), "ac_cv_func_sandbox_init=no"],
                    what,
                )?;
                build_step(&src, "make", &["-j", &jobs], what)?;
                vec![src.join("memcached")]
            }
            Tool::Minio => {
                let go = go_toolchain(&src)?;
                let out = format!("minio{}", std::env::consts::EXE_SUFFIX);
                let status =
                    std::process::Command::new(go.join("bin").join(crate::proc::exe("go")))
                        .args(["build", "-trimpath", "-ldflags", "-s -w", "-o", &out, "."])
                        .current_dir(&src)
                        // Pure Go (no C compiler needed), this exact toolchain, caches inside the build folder.
                        .env("CGO_ENABLED", "0")
                        .env("GOTOOLCHAIN", "local")
                        .env("GOPATH", src.join("gopath"))
                        .env("GOCACHE", src.join("gocache"))
                        .stdin(std::process::Stdio::null())
                        .output()
                        .context("running go build")?;
                if !status.status.success() {
                    let err = String::from_utf8_lossy(&status.stderr);
                    let tail: Vec<&str> = err.lines().rev().take(15).collect();
                    bail!(
                        "building MinIO failed:\n{}",
                        tail.into_iter().rev().collect::<Vec<_>>().join("\n")
                    );
                }
                vec![src.join(out)]
            }
            _ => bail!("{what} is not built from source"),
        })
    })();
    let bins = match result {
        Ok(b) => b,
        Err(e) => {
            let _ = fs::remove_dir_all(&src);
            return Err(e);
        }
    };
    fs::create_dir_all(dest.join("bin"))?;
    for b in &bins {
        fs::copy(b, dest.join("bin").join(b.file_name().unwrap_or_default()))?;
    }
    let _ = fs::remove_dir_all(&src);
    Ok(())
}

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
    let arm = match p.arch {
        "aarch64" => true,
        "x86_64" => false,
        other => bail!("unsupported CPU architecture: {other}"),
    };
    if p.os == Os::Windows {
        return Ok(match tool {
            Tool::Php => ("win", "x64"),
            Tool::Node => ("win", if arm { "arm64" } else { "x64" }),
            Tool::Caddy => ("windows", if arm { "arm64" } else { "amd64" }),
            Tool::Mailpit => ("windows", if arm { "arm64" } else { "amd64" }),
            Tool::Bun => ("windows", if arm { "aarch64" } else { "x64" }),
            Tool::Meilisearch => ("windows", "amd64"),
            Tool::Typesense => bail!("Typesense publishes no Windows build"),
            Tool::Mongodb => ("windows", "x86_64"),
            Tool::Mariadb => ("windows", "winx64"),
            Tool::Minio => ("", ""),
            Tool::Rustfs | Tool::Elasticsearch => ("windows", "x86_64"),
            Tool::Opensearch => ("windows", "x64"),
            Tool::Valkey | Tool::Memcached | Tool::Beanstalkd => {
                bail!(
                    "{} has no Windows build; it is offered on macOS and Linux",
                    tool.label()
                )
            }
            Tool::Postgres => ("pc-windows-msvc", if arm { "aarch64" } else { "x86_64" }),
            Tool::Mysql => ("winx64", "x64"),
            Tool::Heidisql => ("win64", "x64"),
            Tool::Composer | Tool::Adminer | Tool::Phpmyadmin => ("", ""),
            Tool::Redis if arm => bail!("Redis for Windows is built for x64 only"),
            Tool::Redis => ("Windows", "x64"),
        });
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
        Tool::Composer
        | Tool::Adminer
        | Tool::Phpmyadmin
        | Tool::Redis
        | Tool::Valkey
        | Tool::Memcached
        | Tool::Beanstalkd
        | Tool::Minio => ("", ""),
        Tool::Heidisql => {
            if !(mac && arm) {
                // shortcut: HeidiSQL ships macOS for arm64 only; Linux builds come with the Linux phase.
                bail!("HeidiSQL is available here for Apple Silicon Macs only for now");
            }
            ("macos", "arm64")
        }
        Tool::Rustfs if mac && !arm => {
            bail!("RustFS publishes macOS builds for Apple Silicon only")
        }
        // The musl build is fully static, so it runs on any Linux whatever its glibc.
        Tool::Rustfs => (
            if mac { "macos" } else { "linux" },
            match (mac, arm) {
                (true, _) => "aarch64",
                (false, true) => "aarch64-musl",
                (false, false) => "x86_64-musl",
            },
        ),
        Tool::Elasticsearch => (
            if mac { "darwin" } else { "linux" },
            if arm { "aarch64" } else { "x86_64" },
        ),
        Tool::Opensearch if mac => {
            bail!("OpenSearch publishes no macOS build; Elasticsearch works on macOS")
        }
        Tool::Opensearch => ("linux", if arm { "arm64" } else { "x64" }),
        Tool::Mariadb if mac => bail!(
            "MariaDB publishes no macOS build; it is offered on Linux and Windows (MySQL works on macOS)"
        ),
        Tool::Mariadb if arm => bail!("MariaDB publishes Linux builds for x86_64 only"),
        Tool::Mariadb => ("linux", "linux-systemd-x86_64"),
        Tool::Mongodb => (
            if mac { "macos" } else { "linux" },
            match (mac, arm) {
                (true, true) => "arm64",
                (false, true) => "aarch64",
                _ => "x86_64",
            },
        ),
        Tool::Typesense => (
            if mac { "darwin" } else { "linux" },
            if arm { "arm64" } else { "amd64" },
        ),
        Tool::Meilisearch => (
            if mac { "macos" } else { "linux" },
            match (mac, arm) {
                (true, true) => "apple-silicon",
                (false, true) => "aarch64",
                _ => "amd64",
            },
        ),
        Tool::Bun => (
            if mac { "darwin" } else { "linux" },
            if arm { "aarch64" } else { "x64" },
        ),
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
        Tool::Mysql if mac => ("macos", if arm { "arm64" } else { "x86_64" }),
        Tool::Mysql => ("linux", if arm { "aarch64" } else { "x86_64" }),
    })
}

/// Windows builds: zips from the same official sources (PHP from windows.php.net).
fn windows_artifacts(tool: Tool, version: &str) -> Result<Vec<Artifact>> {
    let (os, arch) = os_arch(tool)?;
    Ok(match tool {
        Tool::Php => {
            let (path, sha) = windows_php_releases()?
                .into_iter()
                .find(|(v, _, _)| v == version)
                .map(|(_, p, s)| (p, s))
                .ok_or_else(|| anyhow!("PHP {version} is not on windows.php.net (only the newest patch of each line is)"))?;
            vec![Artifact {
                url: format!("https://windows.php.net/downloads/releases/{path}"),
                checksum: Checksum::Sha256(sha),
                unpack: Unpack::Zip { strip: 0 },
            }]
        }
        Tool::Node => {
            let base = format!("https://nodejs.org/dist/v{version}");
            let file = format!("node-v{version}-{os}-{arch}.zip");
            let sums = get_text(&format!("{base}/SHASUMS256.txt"))?;
            vec![Artifact {
                checksum: Checksum::Sha256(checksum_for(&sums, &file)?),
                url: format!("{base}/{file}"),
                unpack: Unpack::Zip { strip: 1 },
            }]
        }
        Tool::Caddy => {
            let base = format!("https://github.com/caddyserver/caddy/releases/download/v{version}");
            let file = format!("caddy_{version}_{os}_{arch}.zip");
            let sums = get_text(&format!("{base}/caddy_{version}_checksums.txt"))?;
            vec![Artifact {
                checksum: Checksum::Sha512(checksum_for(&sums, &file)?),
                url: format!("{base}/{file}"),
                unpack: Unpack::Zip { strip: 0 },
            }]
        }
        // One binary per system. GitHub records its sha256; when the API limit is used up we fall back to HTTPS only.
        Tool::Meilisearch => {
            let ext = if os == "windows" { ".exe" } else { "" };
            let file = format!("meilisearch-{os}-{arch}{ext}");
            let checksum =
                gh_asset_sha256("meilisearch/meilisearch", &format!("v{version}"), &file)
                    .map(Checksum::Sha256)
                    .unwrap_or(Checksum::None);
            vec![Artifact {
                checksum,
                url: format!(
                    "https://github.com/meilisearch/meilisearch/releases/download/v{version}/{file}"
                ),
                unpack: Unpack::File(if ext.is_empty() {
                    "meilisearch"
                } else {
                    "meilisearch.exe"
                }),
            }]
        }
        // Bun's release zips (one folder inside) with the release's SHASUMS256.txt.
        Tool::Bun => {
            let base = format!("https://github.com/oven-sh/bun/releases/download/bun-v{version}");
            let file = format!("bun-{os}-{arch}.zip");
            let sums = get_text(&format!("{base}/SHASUMS256.txt"))?;
            vec![Artifact {
                checksum: Checksum::Sha256(checksum_for(&sums, &file)?),
                url: format!("{base}/{file}"),
                unpack: Unpack::Zip { strip: 1 },
            }]
        }
        // shortcut: Mailpit publishes no checksums; HTTPS from GitHub releases only.
        Tool::Mailpit => vec![Artifact {
            url: format!(
                "https://github.com/axllent/mailpit/releases/download/v{version}/mailpit-{os}-{arch}.zip"
            ),
            checksum: Checksum::None,
            unpack: Unpack::Zip { strip: 0 },
        }],
        Tool::Heidisql => {
            let file = format!("HeidiSQL_{version}_64_Portable.zip");
            let sha =
                digest_on_heidisql_page(&get_text("https://www.heidisql.com/download.php")?, &file)
                    .ok_or_else(|| anyhow!("no checksum published for {file}"))?;
            vec![Artifact {
                url: format!(
                    "https://github.com/HeidiSQL/HeidiSQL/releases/download/v{version}/{file}"
                ),
                checksum: Checksum::Sha256(sha),
                unpack: Unpack::Zip { strip: 0 },
            }]
        }
        Tool::Mysql => unreachable!("MySQL is installed by install_mysql"),
        // Redis has no official Windows binaries; redis-windows builds the official source in GitHub Actions
        // and GitHub records each file's sha256.
        Tool::Redis => {
            let file = format!("Redis-{version}-{os}-{arch}-msys2.zip");
            vec![Artifact {
                checksum: Checksum::Sha256(gh_asset_sha256(REDIS_WINDOWS, version, &file)?),
                url: format!(
                    "https://github.com/{REDIS_WINDOWS}/releases/download/{version}/{file}"
                ),
                unpack: Unpack::Zip { strip: 1 },
            }]
        }
        // Composer and PostgreSQL (tar.gz) use the same artifacts as macOS/Linux.
        _ => return artifacts_unix(tool, version),
    })
}

/// (version, file path, sha256) of the NTS x64 builds listed in windows.php.net's releases.json.
fn windows_php_releases() -> Result<Vec<(String, String, String)>> {
    let json: serde_json::Value =
        get_json("https://windows.php.net/downloads/releases/releases.json")?;
    let mut out = Vec::new();
    for (_, line) in json.as_object().into_iter().flatten() {
        let Some(version) = line.get("version").and_then(|v| v.as_str()) else {
            continue;
        };
        let build = line
            .as_object()
            .into_iter()
            .flatten()
            .find(|(k, _)| k.starts_with("nts-") && k.ends_with("-x64"));
        if let Some((_, b)) = build
            && let (Some(path), Some(sha)) = (
                b.pointer("/zip/path").and_then(|p| p.as_str()),
                b.pointer("/zip/sha256").and_then(|s| s.as_str()),
            )
        {
            out.push((version.to_string(), path.to_string(), sha.to_lowercase()));
        }
    }
    Ok(out)
}

/// The sha256 heidisql.com publishes next to `file` (`data-digest="sha256:…"`).
fn digest_on_heidisql_page(page: &str, file: &str) -> Option<String> {
    let after = &page[page.find(file)?..];
    let digest = after
        .split("data-digest=\"sha256:")
        .nth(1)?
        .get(..64)?
        .to_lowercase();
    digest
        .bytes()
        .all(|b| b.is_ascii_hexdigit())
        .then_some(digest)
}

fn artifacts(tool: Tool, version: &str) -> Result<Vec<Artifact>> {
    // PHP apps: the same files on every system.
    match tool {
        // One PHP file; GitHub records its sha256 (HTTPS only when the API limit is used up).
        Tool::Adminer => {
            let file = format!("adminer-{version}.php");
            return Ok(vec![Artifact {
                checksum: gh_asset_sha256("vrana/adminer", &format!("v{version}"), &file)
                    .map(Checksum::Sha256)
                    .unwrap_or(Checksum::None),
                url: format!(
                    "https://github.com/vrana/adminer/releases/download/v{version}/{file}"
                ),
                unpack: Unpack::File("adminer.php"),
            }]);
        }
        // The official zip with the .sha256 published next to it.
        Tool::Phpmyadmin => {
            let url = format!(
                "https://files.phpmyadmin.net/phpMyAdmin/{version}/phpMyAdmin-{version}-all-languages.zip"
            );
            let sum = get_text(&format!("{url}.sha256"))?;
            return Ok(vec![Artifact {
                checksum: Checksum::Sha256(
                    sum.split_whitespace()
                        .next()
                        .unwrap_or_default()
                        .to_lowercase(),
                ),
                url,
                unpack: Unpack::Zip { strip: 1 },
            }]);
        }
        _ => {}
    }
    if platform().os == Os::Windows {
        return windows_artifacts(tool, version);
    }
    artifacts_unix(tool, version)
}

fn artifacts_unix(tool: Tool, version: &str) -> Result<Vec<Artifact>> {
    let (os, arch) = os_arch(tool)?;
    Ok(match tool {
        Tool::Adminer | Tool::Phpmyadmin => unreachable!("artifacts() handles the PHP apps"),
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
        Tool::Mongodb => mongodb_artifacts(version)?,
        Tool::Mariadb => mariadb_artifacts(version)?,
        // MinIO no longer publishes free builds (dl.min.io answers 410): build its official source with the official
        // Go toolchain. shortcut: GitHub source archives have no published checksum; HTTPS only (Go itself is checked).
        Tool::Minio => vec![Artifact {
            url: format!(
                "https://github.com/minio/minio/archive/refs/tags/RELEASE.{version}.tar.gz"
            ),
            checksum: Checksum::None,
            unpack: Unpack::Build,
        }],
        // Built from source here (no official macOS/Linux binaries for these). shortcut: GitHub source archives
        // have no published checksum; HTTPS only. Memcached's own download has a SHA-1.
        Tool::Valkey => vec![Artifact {
            url: format!("https://github.com/valkey-io/valkey/archive/refs/tags/{version}.tar.gz"),
            checksum: Checksum::None,
            unpack: Unpack::Build,
        }],
        Tool::Beanstalkd => vec![Artifact {
            url: format!(
                "https://github.com/beanstalkd/beanstalkd/archive/refs/tags/v{version}.tar.gz"
            ),
            checksum: Checksum::None,
            unpack: Unpack::Build,
        }],
        Tool::Memcached => {
            let url = format!("https://memcached.org/files/memcached-{version}.tar.gz");
            let sum = get_text(&format!("{url}.sha1"))?;
            vec![Artifact {
                checksum: Checksum::Sha1(
                    sum.split_whitespace()
                        .next()
                        .unwrap_or_default()
                        .to_lowercase(),
                ),
                url,
                unpack: Unpack::Build,
            }]
        }
        // RustFS (S3-compatible storage, what Lerd uses instead of MinIO): zip + the release's SHA256SUMS.
        Tool::Rustfs => {
            let base = format!("https://github.com/rustfs/rustfs/releases/download/{version}");
            let file = format!("rustfs-{os}-{arch}-v{version}.zip");
            let sums = get_text(&format!("{base}/SHA256SUMS"))?;
            vec![Artifact {
                checksum: Checksum::Sha256(checksum_for(&sums, &file)?),
                url: format!("{base}/{file}"),
                unpack: Unpack::Zip { strip: 0 },
            }]
        }
        // Elasticsearch and OpenSearch: official archives (with their own Java) and a .sha512 next to each.
        Tool::Elasticsearch | Tool::Opensearch => {
            let windows = platform().os == Os::Windows;
            let ext = if windows { "zip" } else { "tar.gz" };
            let url = if tool == Tool::Elasticsearch {
                format!(
                    "https://artifacts.elastic.co/downloads/elasticsearch/elasticsearch-{version}-{os}-{arch}.{ext}"
                )
            } else {
                format!(
                    "https://artifacts.opensearch.org/releases/bundle/opensearch/{version}/opensearch-{version}-{os}-{arch}.{ext}"
                )
            };
            let sum = get_text(&format!("{url}.sha512"))?;
            let sha = sum
                .split_whitespace()
                .next()
                .unwrap_or_default()
                .to_lowercase();
            vec![Artifact {
                checksum: Checksum::Sha512(sha),
                url,
                unpack: if windows {
                    Unpack::Zip { strip: 1 }
                } else {
                    Unpack::TarGz { strip: 1 }
                },
            }]
        }
        // shortcut: Typesense publishes no checksum outside the archive; HTTPS from dl.typesense.org only.
        Tool::Typesense => vec![Artifact {
            url: format!(
                "https://dl.typesense.org/releases/{version}/typesense-server-{version}-{os}-{arch}.tar.gz"
            ),
            checksum: Checksum::None,
            unpack: Unpack::TarGz { strip: 0 },
        }],
        // One binary per system. GitHub records its sha256; when the API limit is used up we fall back to HTTPS only.
        Tool::Meilisearch => {
            let ext = if os == "windows" { ".exe" } else { "" };
            let file = format!("meilisearch-{os}-{arch}{ext}");
            let checksum =
                gh_asset_sha256("meilisearch/meilisearch", &format!("v{version}"), &file)
                    .map(Checksum::Sha256)
                    .unwrap_or(Checksum::None);
            vec![Artifact {
                checksum,
                url: format!(
                    "https://github.com/meilisearch/meilisearch/releases/download/v{version}/{file}"
                ),
                unpack: Unpack::File(if ext.is_empty() {
                    "meilisearch"
                } else {
                    "meilisearch.exe"
                }),
            }]
        }
        // Bun's release zips (one folder inside) with the release's SHASUMS256.txt.
        Tool::Bun => {
            let base = format!("https://github.com/oven-sh/bun/releases/download/bun-v{version}");
            let file = format!("bun-{os}-{arch}.zip");
            let sums = get_text(&format!("{base}/SHASUMS256.txt"))?;
            vec![Artifact {
                checksum: Checksum::Sha256(checksum_for(&sums, &file)?),
                url: format!("{base}/{file}"),
                unpack: Unpack::Zip { strip: 1 },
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
        // theseus's Linux builds need glibc 2.36; older systems (Ubuntu 22.04, Debian 11, RHEL 9) build the official source.
        Tool::Postgres if os == "unknown-linux-gnu" && !glibc_at_least(2, 36) => {
            let pg = version.split('.').take(2).collect::<Vec<_>>().join(".");
            let file = format!("postgresql-{pg}.tar.gz");
            let url = format!("https://ftp.postgresql.org/pub/source/v{pg}/{file}");
            let sum = get_text(&format!("{url}.sha256"))?;
            vec![Artifact {
                checksum: Checksum::Sha256(checksum_for(&sum, &file)?),
                url,
                unpack: Unpack::PostgresSource,
            }]
        }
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
        Tool::Mysql => unreachable!("MySQL is installed by install_mysql"),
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

const REDIS_WINDOWS: &str = "redis-windows/redis-windows";

/// The sha256 GitHub records for release asset `file` (the API's `digest`, "sha256:<hex>").
fn gh_asset_sha256(repo: &str, tag: &str, file: &str) -> Result<String> {
    let release: serde_json::Value = get_json(&format!(
        "https://api.github.com/repos/{repo}/releases/tags/{tag}"
    ))?;
    release["assets"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|a| a["name"] == file)
        .and_then(|a| a["digest"].as_str()?.strip_prefix("sha256:"))
        .map(str::to_lowercase)
        .ok_or_else(|| anyhow!("no checksum recorded for {file} in {repo} {tag}"))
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
        .ok_or_else(|| {
            let head: String = sums.chars().take(120).collect();
            anyhow!("no checksum published for {file} (the checksum list starts with {head:?})")
        })
}

fn verify(url: &str, want: &str, got: &str) -> Result<()> {
    if want != got {
        bail!("checksum mismatch for {url}: expected {want}, got {got}");
    }
    Ok(())
}

// ---- http + files ----

/// The HTTP client for every request BocaServ makes. A mirror that doesn't answer (cloud machines often can't reach
/// some, or only over IPv6) fails within a minute and the next one is tried, instead of hanging for many minutes.
pub(crate) fn http() -> &'static ureq::Agent {
    static AGENT: std::sync::OnceLock<ureq::Agent> = std::sync::OnceLock::new();
    AGENT.get_or_init(|| {
        let secs = |s| Some(std::time::Duration::from_secs(s));
        ureq::Agent::config_builder()
            .timeout_connect(secs(30))
            .timeout_recv_response(secs(60))
            // Per read, so big downloads take as long as they need while data keeps coming.
            .timeout_per_read(secs(60))
            .build()
            .into()
    })
}

/// GET with GitHub's API token when one is set (60 requests/hour without it).
fn get(url: &str) -> ureq::RequestBuilder<ureq::typestate::WithoutBody> {
    let req = http().get(url);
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
        .with_config()
        // Release lists can be large (MongoDB's is over 10 MB, ureq's default limit).
        .limit(64 * 1024 * 1024)
        .read_json()
        .with_context(|| format!("reading {url}"))
}

/// GET a small text file; one retry, since a dropped or odd response would otherwise fail a whole install.
/// Prebuilt Linux binaries that need a newer glibc fail only when run; say so before downloading.
/// The newest glibc symbol version a Linux binary asks for ("GLIBC_2.39" -> (2, 39)).
fn glibc_needed(binary: &[u8]) -> Option<(u32, u32)> {
    let needle = b"GLIBC_2.";
    binary
        .windows(needle.len())
        .enumerate()
        .filter(|(_, w)| *w == needle)
        .filter_map(|(i, _)| {
            let digits: String = binary[i + needle.len()..]
                .iter()
                .take_while(|b| b.is_ascii_digit())
                .map(|&b| b as char)
                .collect();
            Some((2, digits.parse().ok()?))
        })
        .max()
}

fn glibc_at_least(major: u32, minor: u32) -> bool {
    let text = std::process::Command::new("getconf")
        .arg("GNU_LIBC_VERSION")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
        .unwrap_or_default();
    // Not glibc, or unknown: assume new enough.
    glibc_version(&text).is_none_or(|v| v >= (major, minor))
}

/// "glibc 2.35" -> (2, 35)
fn glibc_version(text: &str) -> Option<(u32, u32)> {
    let (maj, min) = text.trim().strip_prefix("glibc ")?.split_once('.')?;
    let min = min.split('.').next()?;
    Some((maj.parse().ok()?, min.parse().ok()?))
}

pub(crate) fn get_text(url: &str) -> Result<String> {
    let once = || -> Result<String> {
        get(url)
            .call()
            .with_context(|| format!("GET {url}"))?
            .body_mut()
            .read_to_string()
            .with_context(|| format!("reading {url}"))
    };
    once().or_else(|_| once())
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

/// Download progress: (file name, bytes so far, total bytes if the server says). The app shows a bar, the CLI a percentage.
pub type ProgressFn = dyn Fn(&str, u64, Option<u64>) + Send + Sync;
static PROGRESS: std::sync::RwLock<Option<Box<ProgressFn>>> = std::sync::RwLock::new(None);

/// Report every download's progress to `f` (set once by the app or the CLI).
pub fn on_progress(f: Box<ProgressFn>) {
    *PROGRESS.write().unwrap() = Some(f);
}

fn download_once(url: &str, dest: &Path) -> Result<(String, String)> {
    let body = http()
        .get(url)
        .call()
        .with_context(|| format!("GET {url}"))?
        .into_body();
    let total = body.content_length();
    let mut reader = body.into_reader();
    let name = url.rsplit('/').next().unwrap_or(url);
    let mut out = File::create(dest)?;
    let (mut s256, mut s512) = (Sha256::new(), Sha512::new());
    let mut buf = vec![0; 64 * 1024];
    let (mut done, mut reported) = (0u64, 0u64);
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
        done += n as u64;
        // Report about every 256 KB, not every chunk.
        if done - reported >= 256 * 1024 || Some(done) == total {
            reported = done;
            if let Some(f) = PROGRESS.read().unwrap().as_ref() {
                f(name, done, total);
            }
        }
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

    #[test]
    fn version_keys_sort_dates_too() {
        assert_eq!(version_key("8.4.13"), [8, 4, 13]);
        assert!(version_key("2025-10-15T17-29-55Z") > version_key("2025-04-03T14-56-28Z"));
    }

    #[test]
    fn reads_tag_feed() {
        let feed = "<feed><title>Tags</title><entry><id>tag:github.com,2008:Repository/1/bun-v1.4.5</id>\
                    <title>Bun v1.4.5</title></entry><entry><id>tag:github.com,2008:Repository/1/v1.59.0</id>\
                    <title>v1.59.0 x</title></entry></feed>";
        assert_eq!(feed_tags(feed), ["bun-v1.4.5", "v1.59.0"]);
    }

    #[test]
    fn mysql_file_names() {
        let names = mysql_candidates("8.4.13").unwrap();
        assert!(names.iter().all(|n| n.starts_with("mysql-8.4.13-")));
        assert_eq!(
            mysql_cdn("8.4.13"),
            "https://cdn.mysql.com/Downloads/MySQL-8.4"
        );
    }

    #[test]
    fn reads_glibc_need_of_a_binary() {
        let bin = b"\x7fELF..GLIBC_2.17\0GLIBC_2.39\0GLIBC_2.4\0libc.so.6";
        assert_eq!(glibc_needed(bin), Some((2, 39)));
        assert_eq!(glibc_needed(b"static binary"), None);
    }

    #[test]
    fn reads_glibc_version() {
        assert_eq!(glibc_version("glibc 2.35\n"), Some((2, 35)));
        assert_eq!(glibc_version("glibc 2.39.1"), Some((2, 39)));
        assert!(glibc_version("2.35").is_none());
        assert!(glibc_version("").is_none());
    }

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

/// Extract a .zip into `dest`, dropping the first `strip` path components. Rejects paths that escape `dest`.
pub(crate) fn extract_zip(archive: &Path, dest: &Path, strip: usize) -> Result<()> {
    let mut zip = zip::ZipArchive::new(File::open(archive)?)?;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i)?;
        let Some(path) = entry.enclosed_name() else {
            bail!("unsafe path in archive: {}", entry.name());
        };
        let parts: Vec<Component> = path.components().skip(strip).collect();
        if parts.is_empty() {
            continue;
        }
        let out = dest.join(parts.iter().collect::<PathBuf>());
        if entry.is_dir() {
            fs::create_dir_all(&out)?;
            continue;
        }
        if let Some(parent) = out.parent() {
            fs::create_dir_all(parent)?;
        }
        io::copy(&mut entry, &mut File::create(&out)?)?;
        #[cfg(unix)]
        if let Some(mode) = entry.unix_mode() {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&out, fs::Permissions::from_mode(mode))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod zip_tests {
    use super::*;

    #[test]
    fn extracts_zip_with_strip() {
        let dir = std::env::temp_dir().join(format!("boca-zip-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let archive = dir.join("a.zip");
        {
            let mut w = zip::ZipWriter::new(File::create(&archive).unwrap());
            w.start_file(
                "node-v1-win-x64/node.exe",
                zip::write::SimpleFileOptions::default(),
            )
            .unwrap();
            w.write_all(b"MZ").unwrap();
            w.finish().unwrap();
        }
        extract_zip(&archive, &dir.join("out"), 1).unwrap();
        assert_eq!(fs::read(dir.join("out/node.exe")).unwrap(), b"MZ");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn reads_windows_heidisql_digest() {
        let page = r#"<a href="x/HeidiSQL_12.22_64_Portable.zip">Portable</a> <a data-digest="sha256:ABCDEF0123456789ABCDEF0123456789ABCDEF0123456789ABCDEF0123456789">"#;
        assert_eq!(
            digest_on_heidisql_page(page, "HeidiSQL_12.22_64_Portable.zip").unwrap(),
            "abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789"
        );
    }
}
