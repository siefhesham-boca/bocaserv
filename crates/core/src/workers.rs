//! Laravel background processes per site (queue worker, scheduler, Horizon, Reverb) and the logs to read.
//! A worker runs `php artisan …` through the PHP shim, so it uses the site's PHP version. Enabled workers start
//! with the sites and stop with them; `<home>/run/worker-<site>-<kind>.log` holds their output.

use std::collections::BTreeSet;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};

use crate::sites::{self, Config, Driver, Site};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Worker {
    Queue,
    Schedule,
    Horizon,
    Reverb,
}

pub const ALL: [Worker; 4] = [
    Worker::Queue,
    Worker::Schedule,
    Worker::Horizon,
    Worker::Reverb,
];

impl Worker {
    fn name(self) -> &'static str {
        match self {
            Worker::Queue => "queue",
            Worker::Schedule => "schedule",
            Worker::Horizon => "horizon",
            Worker::Reverb => "reverb",
        }
    }

    fn artisan(self) -> &'static [&'static str] {
        match self {
            Worker::Queue => &["queue:work", "--tries=3"],
            Worker::Schedule => &["schedule:work"],
            Worker::Horizon => &["horizon"],
            Worker::Reverb => &["reverb:start"],
        }
    }

    /// The Composer package a project needs for this worker, if any.
    fn package(self) -> Option<&'static str> {
        match self {
            Worker::Horizon => Some("laravel/horizon"),
            Worker::Reverb => Some("laravel/reverb"),
            _ => None,
        }
    }
}

impl std::fmt::Display for Worker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

impl std::str::FromStr for Worker {
    type Err = anyhow::Error;
    fn from_str(s: &str) -> Result<Self> {
        ALL.into_iter()
            .find(|w| w.name() == s.to_lowercase())
            .ok_or_else(|| anyhow!("unknown worker '{s}' (queue, schedule, horizon, reverb)"))
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Status {
    pub worker: Worker,
    /// The project can run it (Laravel, and Horizon/Reverb installed for those two).
    pub available: bool,
    pub enabled: bool,
    pub running: bool,
}

fn pidfile(site: &str, w: Worker) -> PathBuf {
    sites::run_dir().join(format!("worker-{site}-{w}.pid"))
}

pub fn log_file(site: &str, w: Worker) -> PathBuf {
    sites::run_dir().join(format!("worker-{site}-{w}.log"))
}

fn available(site: &Site, w: Worker) -> bool {
    site.driver == Driver::Laravel
        && w.package().is_none_or(|p| {
            fs::read_to_string(site.path.join("composer.json"))
                .is_ok_and(|c| c.contains(&format!("\"{p}\"")))
        })
}

fn find(name: &str) -> Result<Site> {
    sites::list()?
        .into_iter()
        .find(|s| s.name == name)
        .ok_or_else(|| anyhow!("no site named {name}"))
}

/// Every worker of site `name` and whether it is on.
pub fn status(name: &str) -> Result<Vec<Status>> {
    let site = find(name)?;
    let on = sites::load()?.workers.remove(name).unwrap_or_default();
    Ok(ALL
        .into_iter()
        .map(|w| Status {
            worker: w,
            available: available(&site, w),
            enabled: on.contains(&w),
            running: sites::pid_alive(&pidfile(name, w)),
        })
        .collect())
}

/// Turn worker `w` of site `name` on (start it now and with the sites from now on) or off (stop it).
pub fn set(name: &str, w: Worker, on: bool) -> Result<()> {
    let site = find(name)?;
    if on && !available(&site, w) {
        match w.package() {
            Some(p) if site.driver == Driver::Laravel => {
                bail!("{name} doesn't use {p}; add it first: composer require {p}")
            }
            _ => bail!("{name} is not a Laravel project"),
        }
    }
    let mut cfg = sites::load()?;
    let set = cfg.workers.entry(name.to_string()).or_default();
    if on {
        set.insert(w);
    } else {
        set.remove(&w);
    }
    if set.is_empty() {
        cfg.workers.remove(name);
    }
    sites::save(&cfg)?;
    if on {
        start(&site, w)
    } else {
        sites::stop_group(&pidfile(name, w));
        Ok(())
    }
}

/// Restart the running workers of site `name` (after a code change: queue workers keep the old code loaded).
pub fn restart(name: &str) -> Result<()> {
    let site = find(name)?;
    let on = sites::load()?.workers.remove(name).unwrap_or_default();
    for w in on {
        sites::stop_group(&pidfile(name, w));
        start(&site, w)?;
    }
    Ok(())
}

fn start(site: &Site, w: Worker) -> Result<()> {
    let pid = pidfile(&site.name, w);
    if sites::pid_alive(&pid) {
        return Ok(());
    }
    fs::create_dir_all(sites::run_dir())?;
    let php = crate::shims::bin_dir().join(crate::proc::exe("php"));
    let mut cmd = Command::new(&php);
    cmd.arg("artisan").args(w.artisan());
    sites::spawn_group(cmd, &site.path, &pid, &log_file(&site.name, w), None)
        .with_context(|| format!("starting the {w} worker of {}", site.name))
}

/// Start the enabled workers of every site (called when the sites start).
pub(crate) fn start_all(cfg: &Config, all: &[Site]) -> Result<()> {
    for site in all {
        for &w in cfg.workers.get(&site.name).unwrap_or(&BTreeSet::new()) {
            if available(site, w) {
                start(site, w)?;
            }
        }
    }
    Ok(())
}

// ---- logs ----

/// The log files worth reading for site `name`, as (label, path), the ones that exist.
pub fn logs(name: &str) -> Result<Vec<(String, PathBuf)>> {
    let site = find(name)?;
    let run = sites::run_dir();
    let mut out = Vec::new();
    // Laravel's daily driver writes laravel-YYYY-MM-DD.log: take the newest.
    let dir = site.path.join("storage/logs");
    let newest = fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "log"))
        .max_by_key(|p| p.metadata().and_then(|m| m.modified()).ok());
    if let Some(p) = newest {
        let label = p
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        out.push((label, p));
    }
    for w in ALL {
        out.push((format!("{w} worker"), log_file(name, w)));
    }
    out.push(("Node app".into(), run.join(format!("node-{name}.log"))));
    if let Some(v) = &site.php {
        out.push((format!("PHP {v}"), run.join(format!("php-{v}.log"))));
    }
    out.push(("Web server".into(), run.join("caddy.log")));
    out.retain(|(_, p)| p.is_file());
    Ok(out)
}

/// The last `max` bytes of `path` (from the start of a line), for showing a log.
pub fn tail(path: &Path, max: u64) -> Result<String> {
    let mut f = fs::File::open(path).with_context(|| format!("opening {}", path.display()))?;
    let len = f.metadata()?.len();
    f.seek(SeekFrom::Start(len.saturating_sub(max)))?;
    let mut buf = Vec::new();
    f.read_to_end(&mut buf)?;
    let text = String::from_utf8_lossy(&buf).into_owned();
    Ok(if len > max {
        text.split_once('\n')
            .map(|(_, r)| r.to_string())
            .unwrap_or(text)
    } else {
        text
    })
}

// ---- queues ----

/// A site's queue: its connection, pending jobs per queue, and failed jobs (newest first, at most 200).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Queues {
    pub connection: String,
    /// (queue, pending jobs); -1 when the size can't be read (the queue's server is down).
    pub queues: Vec<(String, i64)>,
    pub failed: Vec<Failed>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Failed {
    pub id: String,
    pub queue: String,
    pub job: String,
    pub error: String,
    pub failed_at: String,
}

/// Boots the Laravel app and prints its queue state as JSON after a marker, so it works for every queue driver.
const QUEUES_PHP: &str = r#"error_reporting(0);
require 'vendor/autoload.php';
$app = require 'bootstrap/app.php';
$app->make(Illuminate\Contracts\Console\Kernel::class)->bootstrap();
$conn = config('queue.default');
$names = [config("queue.connections.$conn.queue") ?: 'default'];
foreach (glob('config/horizon.php') ? (array) config('horizon.defaults') : [] as $s) {
    foreach ((array) ($s['queue'] ?? []) as $q) { $names[] = $q; }
}
$sizes = [];
foreach (array_values(array_unique($names)) as $q) {
    try { $sizes[] = [$q, app('queue')->connection($conn)->size($q)]; } catch (Throwable $e) { $sizes[] = [$q, -1]; }
}
$failed = [];
try {
    foreach (array_slice(app('queue.failer')->all(), 0, 200) as $f) {
        $f = (object) $f;
        $p = json_decode($f->payload ?? '{}', true);
        $failed[] = ['id' => (string) ($f->uuid ?? $f->id), 'queue' => (string) ($f->queue ?? ''),
            'job' => (string) ($p['displayName'] ?? 'job'), 'error' => (string) strtok((string) ($f->exception ?? ''), "\n"),
            'failed_at' => (string) ($f->failed_at ?? '')];
    }
} catch (Throwable $e) {}
echo "\n@@BOCASERV@@", json_encode(['connection' => $conn, 'queues' => $sizes, 'failed' => $failed]);
"#;

fn php_in(site: &Site) -> Command {
    let mut cmd = Command::new(crate::shims::bin_dir().join(crate::proc::exe("php")));
    cmd.current_dir(&site.path);
    cmd
}

fn laravel(name: &str) -> Result<Site> {
    let site = find(name)?;
    if site.driver != Driver::Laravel {
        bail!("{name} is not a Laravel project");
    }
    Ok(site)
}

fn parse_queues(stdout: &str) -> Result<Queues> {
    let json = stdout
        .rsplit_once("@@BOCASERV@@")
        .map(|(_, j)| j)
        .ok_or_else(|| anyhow!("the app did not boot: {}", stdout.trim()))?;
    serde_json::from_str(json.trim()).context("reading the queue state")
}

/// The queue state of Laravel site `name`.
pub fn queues(name: &str) -> Result<Queues> {
    let site = laravel(name)?;
    let out = php_in(&site)
        .args(["-r", QUEUES_PHP])
        .output()
        .context("running PHP")?;
    parse_queues(&String::from_utf8_lossy(&out.stdout)).map_err(|e| {
        let err = String::from_utf8_lossy(&out.stderr);
        if err.trim().is_empty() {
            e
        } else {
            anyhow!("{e}\n{}", err.trim())
        }
    })
}

/// Retry or delete a failed job (`id` "all" for every one), or clear the pending jobs of `queue`.
pub fn queue_action(name: &str, action: &str, id: &str) -> Result<()> {
    let site = laravel(name)?;
    let args: Vec<&str> = match action {
        "retry" => vec!["queue:retry", id],
        "forget" if id == "all" => vec!["queue:flush"],
        "forget" => vec!["queue:forget", id],
        "clear" => vec!["queue:clear", "--force", "--queue", id],
        _ => bail!("unknown queue action {action} (retry, forget, clear)"),
    };
    let out = php_in(&site)
        .arg("artisan")
        .args(&args)
        .output()
        .context("running artisan")?;
    if !out.status.success() {
        bail!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout).trim(),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_names_and_tails_whole_lines() {
        assert_eq!("Queue".parse::<Worker>().unwrap(), Worker::Queue);
        assert!("cron".parse::<Worker>().is_err());
        let q = parse_queues(
            "warning\n@@BOCASERV@@{\"connection\":\"database\",\"queues\":[[\"default\",3]],\"failed\":[{\"id\":\"a1\",\"queue\":\"default\",\"job\":\"App\\\\Jobs\\\\Send\",\"error\":\"boom\",\"failed_at\":\"now\"}]}",
        )
        .unwrap();
        assert_eq!(q.queues, vec![("default".to_string(), 3)]);
        assert_eq!(q.failed[0].job, "App\\Jobs\\Send");
        assert!(parse_queues("Fatal error").is_err());
        let f = std::env::temp_dir().join(format!("boca-tail-{}", std::process::id()));
        fs::write(&f, "one\ntwo\nthree\n").unwrap();
        assert_eq!(tail(&f, 100).unwrap(), "one\ntwo\nthree\n");
        assert_eq!(tail(&f, 8).unwrap(), "three\n");
        fs::remove_file(&f).unwrap();
    }
}
