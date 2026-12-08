//! Sites: parked folders and linked projects, served by Caddy at `https://<name>.<tld>`,
//! PHP through one php-fpm pool per PHP version in use.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};

use crate::tools::{self, Tool};
use crate::{paths, versions};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub tld: String,
    pub http_port: u16,
    pub https_port: u16,
    pub mysql_port: u16,
    pub postgres_port: u16,
    pub redis_port: u16,
    pub mailpit_smtp_port: u16,
    pub mailpit_http_port: u16,
    pub meilisearch_port: u16,
    pub typesense_port: u16,
    pub mongodb_port: u16,
    pub rustfs_port: u16,
    pub elasticsearch_port: u16,
    pub opensearch_port: u16,
    pub valkey_port: u16,
    pub memcached_port: u16,
    pub beanstalkd_port: u16,
    pub mariadb_port: u16,
    pub minio_port: u16,
    /// Every subfolder of a parked folder is a site.
    pub parked: Vec<PathBuf>,
    /// name -> folder
    pub links: BTreeMap<String, PathBuf>,
    /// name -> the type chosen when it was added, instead of detecting it (`boca link --type node`).
    pub kinds: BTreeMap<String, Driver>,
    /// name -> local URL that <name>.<tld> forwards to (Node apps and other servers): `boca proxy`.
    pub proxies: BTreeMap<String, String>,
    /// name -> the Laravel background processes it runs with its site (`boca worker on <site> queue`).
    pub workers: BTreeMap<String, BTreeSet<crate::workers::Worker>>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            tld: "test".into(),
            http_port: 80,
            https_port: 443,
            mysql_port: 3306,
            postgres_port: 5432,
            redis_port: 6379,
            mailpit_smtp_port: 1025,
            mailpit_http_port: 8025,
            meilisearch_port: 7700,
            typesense_port: 8108,
            mongodb_port: 27017,
            rustfs_port: 9950,
            elasticsearch_port: 9200,
            opensearch_port: 9210,
            valkey_port: 6380,
            memcached_port: 11211,
            beanstalkd_port: 11300,
            mariadb_port: 3307,
            minio_port: 9970,
            parked: vec![],
            links: BTreeMap::new(),
            proxies: BTreeMap::new(),
            kinds: BTreeMap::new(),
            workers: BTreeMap::new(),
        }
    }
}

fn config_file() -> PathBuf {
    paths::home().join("sites.toml")
}

pub fn load() -> Result<Config> {
    match fs::read_to_string(config_file()) {
        Ok(s) => toml::from_str(&s).context("parsing sites.toml"),
        Err(_) => Ok(Config::default()),
    }
}

pub(crate) fn save(cfg: &Config) -> Result<()> {
    fs::create_dir_all(paths::home())?;
    fs::write(config_file(), toml::to_string(cfg)?)?;
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Driver {
    Laravel,
    Php,
    Static,
    /// A Node.js app BocaServ runs (`npm run dev` / `start`) and forwards to.
    Node,
    /// Forwards to a local server (`Site::proxy`).
    Proxy,
}

#[derive(Debug, Clone, Serialize)]
pub struct Site {
    pub name: String,
    pub path: PathBuf,
    pub driver: Driver,
    /// Document root Caddy serves.
    pub root: PathBuf,
    /// Exact PHP version for PHP drivers.
    pub php: Option<String>,
    pub url: String,
    /// For proxies: the local URL requests go to.
    pub proxy: Option<String>,
}

/// What kind of project `dir` is, and the folder to serve. None if it is not a web project.
pub fn detect(dir: &Path) -> Option<(Driver, PathBuf)> {
    let public = dir.join("public");
    if dir.join("artisan").is_file() && public.join("index.php").is_file() {
        Some((Driver::Laravel, public))
    } else if public.join("index.php").is_file() {
        Some((Driver::Php, public))
    } else if dir.join("index.php").is_file() {
        Some((Driver::Php, dir.to_path_buf()))
    } else if public.join("index.html").is_file() {
        Some((Driver::Static, public))
    } else if dir.join("index.html").is_file() {
        Some((Driver::Static, dir.to_path_buf()))
    } else if node_script(dir).is_some() {
        Some((Driver::Node, dir.to_path_buf()))
    } else {
        None
    }
}

/// The npm script that runs a Node project: "dev" if it has one, else "start".
pub fn node_script(dir: &Path) -> Option<String> {
    let pkg: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(dir.join("package.json")).ok()?).ok()?;
    let scripts = pkg.get("scripts")?.as_object()?;
    ["dev", "start"]
        .into_iter()
        .find(|s| scripts.contains_key(*s))
        .map(str::to_string)
}

/// A stable port per Node site in 41000–41999, away from the ports dev tools usually take.
pub fn node_port(name: &str) -> u16 {
    let h = name
        .bytes()
        .fold(5381u32, |h, b| h.wrapping_mul(33).wrapping_add(b as u32));
    41000 + (h % 1000) as u16
}

impl std::str::FromStr for Driver {
    type Err = anyhow::Error;
    fn from_str(s: &str) -> Result<Self> {
        Ok(match s.to_lowercase().as_str() {
            "laravel" => Driver::Laravel,
            "php" => Driver::Php,
            "static" | "html" => Driver::Static,
            "node" | "nodejs" | "node.js" => Driver::Node,
            _ => bail!("unknown project type '{s}' (laravel, php, static, node)"),
        })
    }
}

/// What `dir` is served as: the chosen type if there is one (with its folder), else what `detect` finds.
fn site_kind(dir: &Path, chosen: Option<Driver>) -> Option<(Driver, PathBuf)> {
    let Some(kind) = chosen else {
        return detect(dir);
    };
    let public = dir.join("public");
    let root = match kind {
        Driver::Laravel | Driver::Php | Driver::Static if public.is_dir() => public,
        _ => dir.to_path_buf(),
    };
    Some((kind, root))
}

/// A valid host label from a folder name: "My App_2" -> "my-app-2".
pub fn site_name(folder: &str) -> String {
    let mut name: String = folder
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    while name.contains("--") {
        name = name.replace("--", "-");
    }
    name.trim_matches('-').to_string()
}

/// All sites: parked subfolders, then links (a link wins over a parked folder of the same name).
pub fn list() -> Result<Vec<Site>> {
    let cfg = load()?;
    let mut found: BTreeMap<String, PathBuf> = BTreeMap::new();
    for dir in &cfg.parked {
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        for e in entries.flatten() {
            if e.path().is_dir() {
                let name = site_name(&e.file_name().to_string_lossy());
                if !name.is_empty() {
                    found.insert(name, e.path());
                }
            }
        }
    }
    found.extend(cfg.links.clone());
    let mut sites = Vec::new();
    for (name, path) in found {
        let Some((driver, root)) = site_kind(&path, cfg.kinds.get(&name).copied()) else {
            continue;
        };
        let php = match driver {
            Driver::Static | Driver::Node | Driver::Proxy => None,
            // None if no matching PHP is installed: the site is still listed, but `start` refuses to serve it.
            _ => versions::resolve(Tool::Php, &path).ok().map(|r| r.version),
        };
        let url = format!(
            "https://{name}.{}{}",
            cfg.tld,
            port_suffix(cfg.https_port, 443)
        );
        let proxy =
            (driver == Driver::Node).then(|| format!("http://127.0.0.1:{}", node_port(&name)));
        sites.push(Site {
            name,
            path,
            driver,
            root,
            php,
            url,
            proxy,
        });
    }
    for (name, target) in &cfg.proxies {
        sites.push(Site {
            name: name.clone(),
            path: PathBuf::new(),
            driver: Driver::Proxy,
            root: PathBuf::new(),
            php: None,
            url: format!(
                "https://{name}.{}{}",
                cfg.tld,
                port_suffix(cfg.https_port, 443)
            ),
            proxy: Some(target.clone()),
        });
    }
    Ok(sites)
}

/// Serve `https://<name>.<tld>` by forwarding to `target` (e.g. http://127.0.0.1:3000).
pub fn proxy(name: &str, target: &str) -> Result<String> {
    let name = site_name(name);
    if name.is_empty() {
        bail!("give the site a name");
    }
    let target = if target.contains("://") {
        target.to_string()
    } else {
        format!("http://{target}")
    };
    // Only local servers: this is a dev proxy, not a way to put remote sites under .test.
    let host = target
        .split("://")
        .nth(1)
        .and_then(|r| r.split(['/', ':']).next())
        .unwrap_or_default();
    if !matches!(host, "127.0.0.1" | "localhost" | "[::1]") {
        bail!("proxy targets must be on this machine (127.0.0.1 or localhost), got {target}");
    }
    let mut cfg = load()?;
    if cfg.links.contains_key(&name) {
        bail!("{name} is already a linked project; unlink it first");
    }
    cfg.proxies.insert(name.clone(), target);
    save(&cfg)?;
    Ok(name)
}

fn port_suffix(port: u16, default: u16) -> String {
    if port == default {
        String::new()
    } else {
        format!(":{port}")
    }
}

pub fn park(dir: &Path) -> Result<()> {
    let dir = paths::canonical(dir).with_context(|| format!("{} does not exist", dir.display()))?;
    let mut cfg = load()?;
    if !cfg.parked.contains(&dir) {
        cfg.parked.push(dir);
    }
    save(&cfg)?;
    reload_if_running()
}

pub fn unpark(dir: &Path) -> Result<()> {
    let dir = paths::canonical(dir).unwrap_or_else(|_| dir.to_path_buf());
    let mut cfg = load()?;
    let before = cfg.parked.len();
    cfg.parked.retain(|p| p != &dir);
    if cfg.parked.len() == before {
        bail!("{} is not parked", dir.display());
    }
    save(&cfg)?;
    reload_if_running()
}

/// Link `dir` as `name` (default: the folder name). Returns the site name.
/// Create a new Laravel project `name` inside `parent` with Composer (`laravel/laravel`), then serve it.
/// Returns the project folder. Composer and PHP run through BocaServ's shims (the global default versions).
pub fn new_laravel(parent: &Path, name: &str) -> Result<PathBuf> {
    let folder = site_name(name);
    if folder.is_empty() {
        bail!("give the project a name");
    }
    let parent =
        paths::canonical(parent).with_context(|| format!("{} does not exist", parent.display()))?;
    let dir = parent.join(&folder);
    if dir.exists() {
        bail!("{} already exists", dir.display());
    }
    let composer = crate::shims::bin_dir().join(crate::proc::exe("composer"));
    if !composer.exists() {
        bail!("install PHP and Composer first");
    }
    fs::create_dir_all(run_dir())?;
    let log = run_dir().join(format!("new-{folder}.log"));
    let out = fs::File::create(&log)?;
    let status = Command::new(&composer)
        .args([
            "create-project",
            "laravel/laravel",
            &folder,
            "--no-interaction",
            "--prefer-dist",
        ])
        .current_dir(&parent)
        .stdin(std::process::Stdio::null())
        .stdout(out.try_clone()?)
        .stderr(out)
        .status()
        .context("running composer")?;
    if !status.success() {
        let text = fs::read_to_string(&log).unwrap_or_default();
        let tail: Vec<&str> = text.lines().rev().take(8).collect();
        bail!(
            "creating the Laravel project failed:\n{}",
            tail.into_iter().rev().collect::<Vec<_>>().join("\n")
        );
    }
    link(&dir, Some(&folder), Some(Driver::Laravel))?;
    Ok(dir)
}

/// Serve `dir` as <name>.<tld>. `kind` fixes the project type; None detects it.
pub fn link(dir: &Path, name: Option<&str>, kind: Option<Driver>) -> Result<String> {
    let dir = paths::canonical(dir).with_context(|| format!("{} does not exist", dir.display()))?;
    let folder = dir
        .file_name()
        .map(|f| f.to_string_lossy().to_string())
        .unwrap_or_default();
    let name = site_name(name.unwrap_or(&folder));
    if name.is_empty() {
        bail!("cannot make a site name from '{folder}'; pass one: boca link <name>");
    }
    if kind == Some(Driver::Node) && node_script(&dir).is_none() {
        bail!(
            "{} has no package.json with a \"dev\" or \"start\" script",
            dir.display()
        );
    }
    if kind.is_none() && detect(&dir).is_none() {
        bail!(
            "{} has no index.php or index.html (also checked public/) and no package.json with a dev or start script",
            dir.display()
        );
    }
    let mut cfg = load()?;
    cfg.links.insert(name.clone(), dir);
    match kind {
        Some(k) => cfg.kinds.insert(name.clone(), k),
        None => cfg.kinds.remove(&name),
    };
    save(&cfg)?;
    reload_if_running()?;
    Ok(name)
}

/// Change a setting: `tld`, `http-port` or `https-port`.
pub fn set(key: &str, value: &str) -> Result<()> {
    let mut cfg = load()?;
    match key {
        "tld" => cfg.tld = site_name(value),
        "http-port" => cfg.http_port = value.parse().context("http-port must be a number")?,
        "https-port" => cfg.https_port = value.parse().context("https-port must be a number")?,
        "mysql-port" => cfg.mysql_port = value.parse().context("mysql-port must be a number")?,
        "postgres-port" => {
            cfg.postgres_port = value.parse().context("postgres-port must be a number")?
        }
        "redis-port" => cfg.redis_port = value.parse().context("redis-port must be a number")?,
        "mailpit-smtp-port" => {
            cfg.mailpit_smtp_port = value
                .parse()
                .context("mailpit-smtp-port must be a number")?
        }
        "rustfs-port" => cfg.rustfs_port = value.parse().context("rustfs-port must be a number")?,
        "valkey-port" => cfg.valkey_port = value.parse().context("valkey-port must be a number")?,
        "mariadb-port" => {
            cfg.mariadb_port = value.parse().context("mariadb-port must be a number")?
        }
        "memcached-port" => {
            cfg.memcached_port = value.parse().context("memcached-port must be a number")?
        }
        "beanstalkd-port" => {
            cfg.beanstalkd_port = value.parse().context("beanstalkd-port must be a number")?
        }
        "elasticsearch-port" => {
            cfg.elasticsearch_port = value
                .parse()
                .context("elasticsearch-port must be a number")?
        }
        "opensearch-port" => {
            cfg.opensearch_port = value.parse().context("opensearch-port must be a number")?
        }
        "mongodb-port" => {
            cfg.mongodb_port = value.parse().context("mongodb-port must be a number")?
        }
        "typesense-port" => {
            cfg.typesense_port = value.parse().context("typesense-port must be a number")?
        }
        "meilisearch-port" => {
            cfg.meilisearch_port = value.parse().context("meilisearch-port must be a number")?
        }
        "mailpit-http-port" => {
            cfg.mailpit_http_port = value
                .parse()
                .context("mailpit-http-port must be a number")?
        }
        "minio-port" => cfg.minio_port = value.parse().context("minio-port must be a number")?,
        _ => bail!(
            "unknown setting '{key}' (tld, http-port, https-port, mysql-port, postgres-port, redis-port, mailpit-smtp-port, mailpit-http-port, meilisearch-port, typesense-port, mongodb-port, rustfs-port, elasticsearch-port, opensearch-port, valkey-port, memcached-port, beanstalkd-port, mariadb-port, minio-port)"
        ),
    }
    save(&cfg)?;
    reload_if_running()
}

/// Stop serving a linked project or a proxy.
pub fn unlink(name: &str) -> Result<()> {
    let mut cfg = load()?;
    if cfg.links.remove(name).is_none() && cfg.proxies.remove(name).is_none() {
        bail!("no linked site or proxy named {name}");
    }
    save(&cfg)?;
    reload_if_running()
}

// ---- serving ----

pub(crate) fn run_dir() -> PathBuf {
    paths::home().join("run")
}

/// Where Caddy reaches a PHP version: a php-fpm unix socket (macOS/Linux) or a php-cgi TCP port (Windows).
fn fastcgi_address(version: &str) -> String {
    if cfg!(windows) {
        format!("127.0.0.1:{}", fastcgi_port(version))
    } else {
        format!(
            "unix/{}",
            run_dir().join(format!("php-{version}.sock")).display()
        )
    }
}

/// A stable port per PHP version in 9000–9899 (Windows php-cgi only).
fn fastcgi_port(version: &str) -> u16 {
    let h = version
        .bytes()
        .fold(2166136261u32, |h, b| (h ^ b as u32).wrapping_mul(16777619));
    9000 + (h % 900) as u16
}

fn admin_address() -> String {
    if cfg!(windows) {
        // No unix sockets for Caddy's admin API on Windows.
        "localhost:2119".into()
    } else {
        format!("unix/{}", run_dir().join("caddy-admin.sock").display())
    }
}

/// The Caddyfile for `sites`. Paths are quoted: the macOS data folder has a space in it.
pub fn caddyfile(cfg: &Config, sites: &[Site]) -> String {
    let home = paths::home();
    let run = run_dir();
    let mut out = format!(
        "{{\n\tadmin \"{admin}\"\n\thttp_port {http}\n\thttps_port {https}\n\tlocal_certs\n\tskip_install_trust\n\tgrace_period 3s\n\tstorage file_system \"{storage}\"\n\tlog {{\n\t\toutput file \"{log}\"\n\t}}\n}}\n",
        admin = admin_address(),
        http = cfg.http_port,
        https = cfg.https_port,
        storage = slashes(&home.join("caddy")),
        log = slashes(&run.join("caddy.log")),
    );
    for s in sites {
        if let Some(target) = &s.proxy {
            out += &format!(
                "\n{}.{} {{\n\treverse_proxy {target}\n}}\n",
                s.name, cfg.tld
            );
            continue;
        }
        out += &format!(
            "\n{}.{} {{\n\troot * \"{}\"\n\tencode\n",
            s.name,
            cfg.tld,
            slashes(&s.root)
        );
        if let Some(v) = &s.php {
            out += &format!("\tphp_fastcgi \"{}\"\n", fastcgi_address(v));
        }
        out += "\tfile_server\n}\n";
    }
    out
}

fn fpm_config(version: &str) -> String {
    let run = run_dir();
    format!(
        "[global]\npid = {run}/php-{version}.pid\nerror_log = {run}/php-{version}.log\ndaemonize = yes\n\n\
         [www]\nlisten = {sock}\npm = dynamic\npm.max_children = 8\npm.start_servers = 1\n\
         pm.min_spare_servers = 1\npm.max_spare_servers = 3\nclear_env = no\ncatch_workers_output = yes\n",
        run = run.display(),
        sock = run.join(format!("php-{version}.sock")).display(),
    )
}

pub(crate) fn pid_alive(pidfile: &Path) -> bool {
    crate::proc::pidfile_alive(pidfile)
}

fn caddy_pidfile() -> PathBuf {
    run_dir().join("caddy.pid")
}

pub fn is_running() -> bool {
    pid_alive(&caddy_pidfile())
}

fn caddy_binary() -> Result<PathBuf> {
    let v = tools::installed(Tool::Caddy)?
        .pop()
        .ok_or_else(|| anyhow!("Caddy is not installed (run `boca install caddy`)"))?;
    Ok(paths::tool_dir("caddy")
        .join(v)
        .join(crate::proc::exe("caddy")))
}

/// Start one PHP version's FastCGI server: php-fpm (daemonizes itself) or, on Windows, php-cgi.
fn start_php(version: &str, run: &Path) -> Result<()> {
    let pidfile = run.join(format!("php-{version}.pid"));
    if pid_alive(&pidfile) {
        return Ok(());
    }
    let dir = paths::tool_dir("php").join(version);
    let ini_dir = crate::php_ext::ini_dir(version);
    if cfg!(windows) {
        // shortcut: one php-cgi process serves one request at a time; fine for local development.
        let child = Command::new(dir.join("php-cgi.exe"))
            .args(["-b", &fastcgi_address(version)])
            .env("PHP_INI_SCAN_DIR", &ini_dir)
            .env("PHP_FCGI_MAX_REQUESTS", "0")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(fs::File::create(run.join(format!("php-{version}.log")))?)
            .spawn()
            .with_context(|| format!("starting php-cgi {version}"))?;
        fs::write(&pidfile, child.id().to_string())?;
        return Ok(());
    }
    let conf = run.join(format!("php-fpm-{version}.conf"));
    fs::write(&conf, fpm_config(version))?;
    let fpm = dir.join("php-fpm");
    let out = Command::new(&fpm)
        .arg("--fpm-config")
        .arg(&conf)
        .env("PHP_INI_SCAN_DIR", &ini_dir)
        .output()
        .with_context(|| format!("starting {}", fpm.display()))?;
    if !out.status.success() {
        bail!(
            "php-fpm {version} failed to start: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(())
}

/// Restart PHP `version`'s server so it reads its ini files again (only when the sites are running).
pub fn restart_php(version: &str) -> Result<()> {
    let pidfile = run_dir().join(format!("php-{version}.pid"));
    if !is_running() || !pid_alive(&pidfile) {
        return Ok(());
    }
    if let Ok(pid) = fs::read_to_string(&pidfile) {
        crate::proc::stop(&pid, Some("QUIT"));
    }
    // php-fpm removes its pidfile when it has exited; wait for that before starting the new one.
    for _ in 0..50 {
        if !pid_alive(&pidfile) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let _ = fs::remove_file(&pidfile);
    start_php(version, &run_dir())
}

/// Start (or update) Caddy and the PHP servers the sites need.
/// Who else listens on `port`: None when it is free or held by BocaServ's own Caddy, else the program's name.
pub fn port_taken(port: u16) -> Option<String> {
    // Only "in use" counts: binding 80/443 as a normal user can fail with "permission denied" on Linux,
    // where Caddy gets the right through setcap.
    let busy = ["0.0.0.0", "127.0.0.1"].iter().any(|a| {
        matches!(std::net::TcpListener::bind((*a, port)),
            Err(e) if e.kind() == std::io::ErrorKind::AddrInUse)
    });
    if !busy {
        return None;
    }
    let owner = port_owner(port);
    if is_running() && owner.as_deref().is_some_and(|o| o.contains("caddy")) {
        return None;
    }
    Some(owner.unwrap_or_else(|| "another program".into()))
}

/// The name of the program listening on `port`, when the OS tells us.
fn port_owner(port: u16) -> Option<String> {
    let out = if cfg!(windows) {
        Command::new("powershell")
            .args(["-NoProfile", "-Command", &format!(
                "(Get-Process -Id (Get-NetTCPConnection -LocalPort {port} -State Listen | Select-Object -First 1).OwningProcess).ProcessName"
            )])
            .output()
    } else {
        Command::new("lsof")
            .args(["-nP", &format!("-iTCP:{port}"), "-sTCP:LISTEN", "-Fc"])
            .output()
    }
    .ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let name = if cfg!(windows) {
        text.trim().to_string()
    } else {
        text.lines().find_map(|l| l.strip_prefix('c'))?.to_string()
    };
    (!name.is_empty()).then(|| name.to_lowercase())
}

/// The error for a web port another program holds, with what to do about it.
fn port_error(port: u16, owner: &str) -> anyhow::Error {
    let key = if port == load().map(|c| c.http_port).unwrap_or(80) {
        "http-port"
    } else {
        "https-port"
    };
    let valet = if owner == "nginx" {
        " If that is Laravel Valet, stop it with `valet stop`."
    } else {
        ""
    };
    anyhow::anyhow!(
        "Port {port} is already used by {owner}, so BocaServ's web server can't start.{valet} Or give BocaServ other ports in Settings (`boca config {key} <port>`)."
    )
}

pub fn start() -> Result<Vec<Site>> {
    let cfg = load()?;
    let sites = list()?;
    let run = run_dir();
    fs::create_dir_all(&run)?;
    for port in [cfg.http_port, cfg.https_port] {
        if let Some(owner) = port_taken(port) {
            return Err(port_error(port, &owner));
        }
    }

    // Serving a PHP site without PHP would hand out its source code.
    if let Some(s) = sites
        .iter()
        .find(|s| matches!(s.driver, Driver::Laravel | Driver::Php) && s.php.is_none())
    {
        let why = versions::resolve(Tool::Php, &s.path)
            .err()
            .map(|e| format!("{e:#}"))
            .unwrap_or_default();
        bail!("{} needs PHP: {why}", s.name);
    }
    let versions: BTreeSet<&String> = sites.iter().filter_map(|s| s.php.as_ref()).collect();
    for v in &versions {
        start_php(v, &run)?;
    }

    for s in sites.iter().filter(|s| s.driver == Driver::Node) {
        start_node(s, &run)?;
    }
    crate::workers::start_all(&cfg, &sites)?;

    // DNS responder for *.<tld>, a detached `__dns` process of this same binary (CLI or app).
    let dns_pid = run.join("dns.pid");
    if !pid_alive(&dns_pid) {
        let child = Command::new(std::env::current_exe()?)
            .args(["__dns", &cfg.tld, &crate::dns::PORT.to_string()])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(fs::File::create(run.join("dns.log"))?)
            .spawn()
            .context("starting the DNS responder")?;
        fs::write(&dns_pid, child.id().to_string())?;
    }

    let file = paths::home().join("Caddyfile");
    fs::write(&file, caddyfile(&cfg, &sites))?;
    let caddy = caddy_binary()?;
    let mut cmd = Command::new(&caddy);
    if is_running() {
        cmd.args([
            "reload",
            "--adapter",
            "caddyfile",
            "--address",
            &admin_address(),
            "--config",
        ])
        .arg(&file);
    } else {
        cmd.args(["start", "--adapter", "caddyfile", "--pidfile"])
            .arg(caddy_pidfile())
            .arg("--config")
            .arg(&file);
    }
    // Not a pipe: `caddy start` leaves a background process holding it, so reading to EOF would hang.
    let log = run.join("caddy-cmd.log");
    let status = cmd
        .stdin(std::process::Stdio::null())
        .stdout(fs::File::create(&log)?)
        .stderr(fs::File::options().append(true).open(&log)?)
        .status()
        .with_context(|| format!("running {}", caddy.display()))?;
    if !status.success() {
        let text = fs::read_to_string(&log).unwrap_or_default();
        let tail: Vec<&str> = text.lines().rev().take(5).collect();
        bail!(
            "caddy failed: {}",
            tail.into_iter().rev().collect::<Vec<_>>().join("\n")
        );
    }

    // So one site's PHP can call another's https://<site>.<tld>: its curl reads neither the OS's per-TLD resolver nor
    // the keychain. After Caddy, which makes the CA on its first start. Neither stops the sites from being served.
    match crate::php_ext::trust_local_ca() {
        Ok(changed) => {
            for version in changed.iter().filter(|v| versions.contains(v)) {
                restart_php(version)?;
            }
        }
        Err(e) => eprintln!("Note: PHP couldn't be set to trust BocaServ's certificates: {e:#}"),
    }
    let names: Vec<String> = sites
        .iter()
        .map(|s| format!("{}.{}", s.name, cfg.tld))
        .collect();
    if let Err(e) = crate::privileged::sync_hosts(&std::env::current_exe()?, &cfg.tld, &names) {
        eprintln!(
            "Note: new sites weren't added to /etc/hosts, so PHP can't reach them by name: {e:#}"
        );
    }
    Ok(sites)
}

/// Run a Node site's dev/start script on its port, through BocaServ's shims so the project's Node version is used.
/// Output goes to `<run>/node-<name>.log`.
fn start_node(site: &Site, run: &Path) -> Result<()> {
    let pid = run.join(format!("node-{}.pid", site.name));
    if pid_alive(&pid) {
        return Ok(());
    }
    let script = node_script(&site.path)
        .ok_or_else(|| anyhow!("{} has no dev or start script in package.json", site.name))?;
    let port = node_port(&site.name).to_string();
    let npm = crate::shims::bin_dir().join(crate::proc::exe("npm"));
    let mut cmd = Command::new(&npm);
    cmd.args(["run", &script]);
    // Vite ignores PORT, so pass it the port itself; most other dev servers (Next, Nuxt, Express apps) read PORT.
    let pkg = fs::read_to_string(site.path.join("package.json")).unwrap_or_default();
    if pkg.contains("vite") {
        cmd.args(["--", "--port", &port, "--strictPort", "--host", "127.0.0.1"]);
    }
    cmd.env("PORT", &port).env("HOST", "127.0.0.1");
    spawn_group(
        cmd,
        &site.path,
        &pid,
        &run.join(format!("node-{}.log", site.name)),
        None,
    )
    .with_context(|| format!("starting {} ({})", site.name, npm.display()))
}

/// Start `cmd` in `dir` in the background with BocaServ's shims first on PATH, output to `log`, its pid in `pid`.
/// It gets its own process group, so `stop_group` also stops what it started (node, vite, artisan children, …).
/// `input` (a file) becomes its standard input; without it, it reads nothing.
pub(crate) fn spawn_group(
    mut cmd: Command,
    dir: &Path,
    pid: &Path,
    log: &Path,
    input: Option<&Path>,
) -> Result<()> {
    let path = std::env::join_paths([crate::shims::bin_dir()].into_iter().chain(
        std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()),
    ))?;
    let log = fs::File::create(log)?;
    cmd.current_dir(dir)
        .env("PATH", path)
        .stdin(match input {
            Some(f) => fs::File::open(f)?.into(),
            None => std::process::Stdio::null(),
        })
        .stdout(log.try_clone()?)
        .stderr(log);
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
    // No console window for each background program when the app starts it (CREATE_NO_WINDOW).
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x0800_0000);
    let child = cmd.spawn()?;
    fs::write(pid, child.id().to_string())?;
    Ok(())
}

/// Stop the process group started by `spawn_group` and remove its pidfile.
pub(crate) fn stop_group(pidfile: &Path) {
    if let Ok(pid) = fs::read_to_string(pidfile) {
        // The whole group on macOS/Linux (taskkill /T does the tree on Windows).
        let target = if cfg!(windows) {
            pid.trim().to_string()
        } else {
            format!("-{}", pid.trim())
        };
        crate::proc::stop(&target, Some("TERM"));
    }
    let _ = fs::remove_file(pidfile);
}

/// Stop Caddy, the DNS responder, every PHP server and every Node app.
pub fn stop() -> Result<()> {
    let run = run_dir();
    if is_running() {
        let caddy = caddy_binary()?;
        let out = Command::new(&caddy)
            .args(["stop", "--address", &admin_address()])
            .output()?;
        if !out.status.success() {
            bail!(
                "caddy stop failed: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            );
        }
    }
    let _ = fs::remove_file(caddy_pidfile());
    let dns_pid = run.join("dns.pid");
    if let Ok(pid) = fs::read_to_string(&dns_pid) {
        crate::proc::stop(&pid, None);
        let _ = fs::remove_file(&dns_pid);
    }
    if let Ok(entries) = fs::read_dir(&run) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with("php-") && name.ends_with(".pid") {
                if let Ok(pid) = fs::read_to_string(e.path()) {
                    crate::proc::stop(&pid, Some("QUIT"));
                }
                let _ = fs::remove_file(e.path());
            }
            if (name.starts_with("node-") || name.starts_with("worker-")) && name.ends_with(".pid")
            {
                stop_group(&e.path());
            }
        }
    }
    Ok(())
}

fn reload_if_running() -> Result<()> {
    if is_running() {
        start()?;
    }
    Ok(())
}

/// Paths in the Caddyfile use `/`: a `\` there could be read as an escape, and Windows accepts `/` everywhere.
fn slashes(p: &Path) -> String {
    p.display().to_string().replace('\\', "/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_from_folders() {
        assert_eq!(site_name("My App_2"), "my-app-2");
        assert_eq!(site_name("--x--"), "x");
        assert_eq!(site_name("HBB-Dashboard"), "hbb-dashboard");
    }

    #[test]
    fn detects_drivers() {
        let dir = std::env::temp_dir().join(format!("boca-detect-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("public")).unwrap();
        assert!(detect(&dir).is_none());
        fs::write(dir.join("public/index.html"), "").unwrap();
        assert_eq!(detect(&dir).unwrap().0, Driver::Static);
        fs::write(dir.join("public/index.php"), "").unwrap();
        assert_eq!(detect(&dir).unwrap().0, Driver::Php);
        fs::write(dir.join("artisan"), "").unwrap();
        assert_eq!(detect(&dir).unwrap(), (Driver::Laravel, dir.join("public")));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn caddyfile_quotes_paths_and_routes_php() {
        let cfg = Config {
            https_port: 8443,
            ..Config::default()
        };
        let sites = vec![
            Site {
                name: "app".into(),
                path: "/x/app".into(),
                driver: Driver::Laravel,
                root: "/x/my app/public".into(),
                php: Some("8.4.1".into()),
                url: String::new(),
                proxy: None,
            },
            Site {
                name: "docs".into(),
                path: "/x/docs".into(),
                driver: Driver::Static,
                root: "/x/docs".into(),
                php: None,
                url: String::new(),
                proxy: None,
            },
            Site {
                name: "api".into(),
                path: PathBuf::new(),
                driver: Driver::Proxy,
                root: PathBuf::new(),
                php: None,
                url: String::new(),
                proxy: Some("http://127.0.0.1:3000".into()),
            },
        ];
        let c = caddyfile(&cfg, &sites);
        assert!(c.contains("https_port 8443"));
        assert!(c.contains("app.test {\n\troot * \"/x/my app/public\""));
        let addr = if cfg!(windows) {
            "php_fastcgi \"127.0.0.1:".to_string()
        } else {
            "php-8.4.1.sock\"".to_string()
        };
        assert!(c.contains(&addr), "PHP route in:\n{c}");
        let docs = &c[c.find("docs.test").unwrap()..];
        assert!(!docs.contains("php_fastcgi"));
        assert!(c.contains("api.test {\n\treverse_proxy http://127.0.0.1:3000\n}"));
    }
}
