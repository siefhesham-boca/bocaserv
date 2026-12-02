//! Database and mail services: MySQL, PostgreSQL, Redis, Mailpit.
//! Each runs from its installed version, with data in `<home>/data/<tool>-<major.minor>` and
//! sockets, pids and logs in `<home>/run`. Bound to 127.0.0.1 only.

use std::fs;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result, anyhow, bail};
use serde::Serialize;

use crate::sites::{self, pid_alive, run_dir};
use crate::tools::Tool;
use crate::{paths, versions};

/// The API key the local Typesense runs with.
pub const TYPESENSE_KEY: &str = "bocaserv";
/// The access and secret key of the local RustFS.
pub const RUSTFS_KEYS: (&str, &str) = ("bocaserv", "bocaserv-secret");

pub const SERVICES: [Tool; 15] = [
    Tool::Mysql,
    Tool::Postgres,
    Tool::Redis,
    Tool::Mailpit,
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
];

#[derive(Debug, Clone, Serialize)]
pub struct Status {
    pub tool: Tool,
    /// The version that runs (global default or newest installed); None if not installed.
    pub version: Option<String>,
    pub running: bool,
    pub port: u16,
    /// Extra info: the Mailpit web UI URL.
    pub url: Option<String>,
}

pub(crate) fn port(tool: Tool, cfg: &sites::Config) -> u16 {
    match tool {
        Tool::Mysql => cfg.mysql_port,
        Tool::Postgres => cfg.postgres_port,
        Tool::Redis => cfg.redis_port,
        Tool::Mailpit => cfg.mailpit_smtp_port,
        Tool::Meilisearch => cfg.meilisearch_port,
        Tool::Typesense => cfg.typesense_port,
        Tool::Mongodb => cfg.mongodb_port,
        Tool::Rustfs => cfg.rustfs_port,
        Tool::Elasticsearch => cfg.elasticsearch_port,
        Tool::Opensearch => cfg.opensearch_port,
        Tool::Valkey => cfg.valkey_port,
        Tool::Memcached => cfg.memcached_port,
        Tool::Beanstalkd => cfg.beanstalkd_port,
        Tool::Mariadb => cfg.mariadb_port,
        Tool::Minio => cfg.minio_port,
        _ => 0,
    }
}

fn pidfile(tool: Tool) -> PathBuf {
    run_dir().join(format!("{tool}.pid"))
}

/// The version to run: global default, else newest installed.
pub(crate) fn version(tool: Tool) -> Option<String> {
    versions::resolve(tool, &paths::home())
        .ok()
        .map(|r| r.version)
}

fn data_dir(tool: Tool, version: &str) -> PathBuf {
    let series = version.split('.').take(2).collect::<Vec<_>>().join(".");
    paths::home().join("data").join(format!("{tool}-{series}"))
}

pub(crate) fn bin(tool: Tool, version: &str, name: &str) -> PathBuf {
    let dir = paths::tool_dir(tool.name()).join(version);
    match tool {
        Tool::Mailpit | Tool::Meilisearch | Tool::Typesense | Tool::Rustfs => {
            dir.join(crate::proc::exe(name))
        }
        // The Windows Redis zip is flat.
        Tool::Redis if cfg!(windows) => dir.join(crate::proc::exe(name)),
        _ => dir.join("bin").join(crate::proc::exe(name)),
    }
}

pub fn status() -> Result<Vec<Status>> {
    let cfg = sites::load()?;
    Ok(SERVICES
        .iter()
        .map(|&tool| Status {
            tool,
            version: version(tool),
            running: pid_alive(&pidfile(tool)),
            port: port(tool, &cfg),
            url: match tool {
                Tool::Mailpit => Some(format!("http://127.0.0.1:{}", cfg.mailpit_http_port)),
                Tool::Meilisearch => Some(format!("http://127.0.0.1:{}", cfg.meilisearch_port)),
                Tool::Rustfs => Some(format!("http://127.0.0.1:{}", cfg.rustfs_port + 1)),
                Tool::Minio => Some(format!("http://127.0.0.1:{}", cfg.minio_port + 1)),
                _ => None,
            },
        })
        .collect())
}

pub fn start(tool: Tool) -> Result<()> {
    if !SERVICES.contains(&tool) {
        bail!("{tool} is not a service");
    }
    if pid_alive(&pidfile(tool)) {
        return Ok(());
    }
    let cfg = sites::load()?;
    let v = version(tool)
        .ok_or_else(|| anyhow!("{tool} is not installed (run `boca install {tool}`)"))?;
    let port = port(tool, &cfg);
    if TcpListener::bind(("127.0.0.1", port)).is_err() {
        bail!(
            "port {port} is in use by another program; stop it or `boca config {tool}-port <port>`"
        );
    }
    let run = run_dir();
    fs::create_dir_all(&run)?;
    let data = data_dir(tool, &v);
    let log = run.join(format!("{tool}.log"));
    let pid = pidfile(tool);
    match tool {
        Tool::Mysql => {
            let base = paths::tool_dir("mysql").join(&v);
            if !data.exists() {
                fs::create_dir_all(data.parent().unwrap())?;
                // No root password: local development only, bound to 127.0.0.1.
                check(
                    Command::new(bin(tool, &v, "mysqld"))
                        .arg("--initialize-insecure")
                        .arg(format!("--basedir={}", base.display()))
                        .arg(format!("--datadir={}", data.display())),
                    "initializing MySQL",
                )?;
            }
            let mut mysqld = Command::new(bin(tool, &v, "mysqld"));
            mysqld
                .arg(format!("--basedir={}", base.display()))
                .arg(format!("--datadir={}", data.display()))
                .arg(format!("--port={port}"))
                .arg("--bind-address=127.0.0.1")
                .arg("--mysqlx=OFF")
                .arg(format!("--pid-file={}", pid.display()))
                .arg(format!("--log-error={}", log.display()));
            if cfg!(windows) {
                // No --daemonize on Windows: run it in the background ourselves.
                mysqld
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .context("starting MySQL")?;
                wait_for(&pid)?;
            } else {
                mysqld
                    .arg("--daemonize")
                    .arg(format!("--socket={}", run.join("mysql.sock").display()));
                check(&mut mysqld, "starting MySQL")?;
            }
        }
        Tool::Postgres => {
            if !data.exists() {
                fs::create_dir_all(data.parent().unwrap())?;
                check(
                    Command::new(bin(tool, &v, "initdb"))
                        .arg("-D")
                        .arg(&data)
                        .args(["-U", "postgres", "--auth=trust", "-E", "UTF8"]),
                    "initializing PostgreSQL",
                )?;
            }
            check(
                Command::new(bin(tool, &v, "pg_ctl"))
                    .arg("-D")
                    .arg(&data)
                    .arg("-l")
                    .arg(&log)
                    .arg("-o")
                    .arg(if cfg!(windows) {
                        format!("-p {port} -c listen_addresses=127.0.0.1")
                    } else {
                        format!(
                            "-p {port} -c listen_addresses=127.0.0.1 -k '{}'",
                            run.display()
                        )
                    })
                    .args(["-w", "start"]),
                "starting PostgreSQL",
            )?;
            // pg_ctl keeps its own pid in the data folder; mirror it for status checks.
            let pg = fs::read_to_string(data.join("postmaster.pid"))?;
            fs::write(&pid, pg.lines().next().unwrap_or_default())?;
        }
        Tool::Redis if cfg!(windows) => {
            // The Windows build (MSYS2) has no --daemonize, and its own pidfile holds an MSYS pid: run it ourselves.
            fs::create_dir_all(&data)?;
            let slashes = |p: &Path| p.display().to_string().replace('\\', "/");
            let child = Command::new(bin(tool, &v, "redis-server"))
                .args(["--port", &port.to_string(), "--bind", "127.0.0.1"])
                .args(["--dir", &slashes(&data), "--logfile", &slashes(&log)])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .context("starting Redis")?;
            fs::write(&pid, child.id().to_string())?;
        }
        Tool::Redis => {
            fs::create_dir_all(&data)?;
            check(
                Command::new(bin(tool, &v, "redis-server"))
                    .args([
                        "--port",
                        &port.to_string(),
                        "--bind",
                        "127.0.0.1",
                        "--daemonize",
                        "yes",
                    ])
                    .arg("--pidfile")
                    .arg(&pid)
                    .arg("--dir")
                    .arg(&data)
                    .arg("--logfile")
                    .arg(&log),
                "starting Redis",
            )?;
            wait_for(&pid)?;
        }
        Tool::Mariadb => {
            let base = paths::tool_dir("mariadb").join(&v);
            if !data.exists() {
                fs::create_dir_all(&data)?;
                // root without a password, like BocaServ's MySQL: local development only, bound to 127.0.0.1.
                let mut linked = None;
                let mut init = if cfg!(windows) {
                    Command::new(bin(tool, &v, "mariadb-install-db"))
                } else {
                    // mariadb-install-db is a shell script that breaks on spaces in paths: give it absolute paths
                    // through a space-free link to BocaServ's folder.
                    let home = paths::home();
                    let link = std::env::temp_dir()
                        .join(format!("bocaserv-mariadb-{}", std::process::id()));
                    let _ = fs::remove_file(&link);
                    #[cfg(unix)]
                    std::os::unix::fs::symlink(&home, &link)?;
                    let via = |p: &Path| {
                        link.join(p.strip_prefix(&home).unwrap_or(p))
                            .display()
                            .to_string()
                    };
                    let mut c = Command::new(via(&base.join("scripts/mariadb-install-db")));
                    c.arg("--no-defaults")
                        .arg(format!("--basedir={}", via(&base)))
                        .arg(format!("--datadir={}", via(&data)))
                        .args(["--auth-root-authentication-method=normal", "--skip-test-db"]);
                    linked = Some(link);
                    c
                };
                if cfg!(windows) {
                    init.arg(format!("--datadir={}", data.display()));
                }
                let result = check(&mut init, "initializing MariaDB");
                if let Some(link) = linked {
                    let _ = fs::remove_file(link);
                }
                result?;
            }
            let mut cmd = Command::new(bin(tool, &v, "mariadbd"));
            if !cfg!(windows) {
                cmd.arg("--no-defaults")
                    .arg(format!("--basedir={}", base.display()))
                    .arg(format!("--socket={}", run.join("mariadb.sock").display()));
            }
            let child = cmd
                .arg(format!("--datadir={}", data.display()))
                .arg(format!("--port={port}"))
                .arg("--bind-address=127.0.0.1")
                .arg(format!("--log-error={}", log.display()))
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .context("starting MariaDB")?;
            fs::write(&pid, child.id().to_string())?;
        }
        Tool::Valkey | Tool::Memcached | Tool::Beanstalkd => {
            fs::create_dir_all(&data)?;
            let p = port.to_string();
            let mut cmd = match tool {
                Tool::Valkey => {
                    let mut c = Command::new(bin(tool, &v, "valkey-server"));
                    c.args(["--port", &p, "--bind", "127.0.0.1"])
                        .arg("--dir")
                        .arg(&data);
                    c
                }
                Tool::Memcached => {
                    let mut c = Command::new(bin(tool, &v, "memcached"));
                    // 64 MB of cache, TCP only.
                    c.args(["-l", "127.0.0.1", "-p", &p, "-U", "0", "-m", "64"]);
                    c
                }
                _ => {
                    let mut c = Command::new(bin(tool, &v, "beanstalkd"));
                    c.args(["-l", "127.0.0.1", "-p", &p, "-b"]).arg(&data);
                    c
                }
            };
            let child = cmd
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(fs::File::create(&log)?)
                .spawn()
                .with_context(|| format!("starting {}", tool.label()))?;
            fs::write(&pid, child.id().to_string())?;
        }
        Tool::Minio => {
            fs::create_dir_all(&data)?;
            // Same development keys as RustFS (both shown in their settings windows); console on the next port.
            let child = Command::new(bin(tool, &v, "minio"))
                .arg("server")
                .arg(&data)
                .args(["--address", &format!("127.0.0.1:{port}")])
                .arg("--console-address")
                .arg(format!("127.0.0.1:{}", port + 1))
                .env("MINIO_ROOT_USER", RUSTFS_KEYS.0)
                .env("MINIO_ROOT_PASSWORD", RUSTFS_KEYS.1)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(fs::File::create(&log)?)
                .spawn()
                .context("starting MinIO")?;
            fs::write(&pid, child.id().to_string())?;
        }
        Tool::Rustfs => {
            fs::create_dir_all(&data)?;
            // Local S3: fixed development keys (shown on its card), web console on the next port.
            let child = Command::new(bin(tool, &v, "rustfs"))
                .arg("server")
                // RustFS splits its volume list on spaces ("Application Support"), so run it inside the folder.
                .current_dir(&data)
                .arg("./")
                .args(["--address", &format!("127.0.0.1:{port}")])
                .args(["--access-key", RUSTFS_KEYS.0, "--secret-key", RUSTFS_KEYS.1])
                .args(["--console-enable", "--console-address"])
                .arg(format!("127.0.0.1:{}", port + 1))
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(fs::File::create(&log)?)
                .spawn()
                .context("starting RustFS")?;
            fs::write(&pid, child.id().to_string())?;
        }
        Tool::Elasticsearch | Tool::Opensearch => {
            fs::create_dir_all(data.join("logs"))?;
            let name = tool.name();
            let base = paths::tool_dir(name).join(&v).join("bin");
            // Windows starts them through their .bat (Rust quotes arguments for cmd itself; a hand-made `cmd /C`
            // mangles quoted paths with spaces). The process tree is stopped with taskkill /T.
            let mut cmd = if cfg!(windows) {
                Command::new(base.join(format!("{name}.bat")))
            } else {
                Command::new(base.join(name))
            };
            // OpenSearch prefers JAVA_HOME over the Java it ships with, and refuses anything older than 21.
            if tool == Tool::Opensearch
                && let Some(jdk) = base.parent().map(|p| p.join("jdk")).filter(|j| j.is_dir())
            {
                cmd.env("OPENSEARCH_JAVA_HOME", jdk);
            }
            let security = if tool == Tool::Elasticsearch {
                "-Expack.security.enabled=false"
            } else {
                "-Eplugins.security.disabled=true"
            };
            let child = cmd
                .arg(format!("-Ehttp.port={port}"))
                .args(["-Ehttp.host=127.0.0.1", "-Etransport.host=127.0.0.1"])
                .args(["-Ediscovery.type=single-node", security])
                .arg(format!("-Epath.data={}", data.display()))
                .arg(format!("-Epath.logs={}", data.join("logs").display()))
                // A development node does not need half the machine's memory.
                .env(
                    if tool == Tool::Elasticsearch {
                        "ES_JAVA_OPTS"
                    } else {
                        "OPENSEARCH_JAVA_OPTS"
                    },
                    "-Xms512m -Xmx1g",
                )
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(fs::File::create(&log)?)
                .spawn()
                .with_context(|| format!("starting {}", tool.label()))?;
            fs::write(&pid, child.id().to_string())?;
        }
        Tool::Mongodb => {
            fs::create_dir_all(&data)?;
            let child = Command::new(bin(tool, &v, "mongod"))
                .arg("--dbpath")
                .arg(&data)
                .args(["--port", &port.to_string(), "--bind_ip", "127.0.0.1"])
                .stdin(Stdio::null())
                .stdout(fs::File::create(&log)?)
                .stderr(Stdio::null())
                .spawn()
                .context("starting MongoDB")?;
            fs::write(&pid, child.id().to_string())?;
        }
        Tool::Typesense => {
            fs::create_dir_all(&data)?;
            // Typesense needs an API key; locally it is the fixed "bocaserv" (shown on its Dashboard card).
            let child = Command::new(bin(tool, &v, "typesense-server"))
                .arg("--data-dir")
                .arg(&data)
                .args(["--api-key", TYPESENSE_KEY, "--api-address", "127.0.0.1"])
                .args(["--api-port", &port.to_string(), "--enable-cors"])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(fs::File::create(&log)?)
                .spawn()
                .context("starting Typesense")?;
            fs::write(&pid, child.id().to_string())?;
        }
        Tool::Meilisearch => {
            fs::create_dir_all(&data)?;
            // Development mode: no master key needed, only on 127.0.0.1.
            let child = Command::new(bin(tool, &v, "meilisearch"))
                .arg("--http-addr")
                .arg(format!("127.0.0.1:{port}"))
                .arg("--db-path")
                .arg(data.join("data.ms"))
                .arg("--dump-dir")
                .arg(data.join("dumps"))
                .args(["--env", "development", "--no-analytics"])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(fs::File::create(&log)?)
                .spawn()
                .context("starting Meilisearch")?;
            fs::write(&pid, child.id().to_string())?;
        }
        Tool::Mailpit => {
            fs::create_dir_all(&data)?;
            let child = Command::new(bin(tool, &v, "mailpit"))
                .arg("--smtp")
                .arg(format!("127.0.0.1:{port}"))
                .arg("--listen")
                .arg(format!("127.0.0.1:{}", cfg.mailpit_http_port))
                .arg("--database")
                .arg(data.join("mailpit.db"))
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(fs::File::create(&log)?)
                .spawn()
                .context("starting Mailpit")?;
            fs::write(&pid, child.id().to_string())?;
        }
        _ => unreachable!(),
    }
    Ok(())
}

pub fn stop(tool: Tool) -> Result<()> {
    let pid = pidfile(tool);
    if !pid_alive(&pid) {
        let _ = fs::remove_file(&pid);
        return Ok(());
    }
    if tool == Tool::Postgres
        && let Some(v) = version(tool)
    {
        check(
            Command::new(bin(tool, &v, "pg_ctl"))
                .arg("-D")
                .arg(data_dir(tool, &v))
                .args(["-m", "fast", "-w", "stop"]),
            "stopping PostgreSQL",
        )?;
    } else {
        let id = fs::read_to_string(&pid)?;
        let mysql_shutdown = tool == Tool::Mysql
            && version(tool).is_some_and(|v| {
                // Clean shutdown through the server itself (works the same on Windows, where there are no signals).
                let p = port(tool, &sites::load().unwrap_or_default()).to_string();
                crate::db::my_command(tool, &v, "mysqladmin", &p)
                    .arg("shutdown")
                    .stdin(Stdio::null())
                    .output()
                    .is_ok_and(|o| o.status.success())
            });
        if !mysql_shutdown {
            crate::proc::stop(&id, None);
        }
        // Wait for a clean shutdown (MySQL flushes its data first).
        for _ in 0..100 {
            if !pid_alive(&pid) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }
    let _ = fs::remove_file(&pid);
    Ok(())
}

pub fn stop_all() -> Result<()> {
    for t in SERVICES {
        stop(t)?;
    }
    Ok(())
}

fn check(cmd: &mut Command, what: &str) -> Result<()> {
    // Output goes to a file, not a pipe: servers these commands start (pg_ctl -> postgres on Windows) inherit the
    // handles, and a pipe would then never close.
    fs::create_dir_all(paths::tmp())?;
    let out_path = paths::tmp().join("service-command.log");
    let file = fs::File::create(&out_path)?;
    let status = cmd
        .stdin(Stdio::null())
        .stdout(file.try_clone()?)
        .stderr(file)
        .status()
        .with_context(|| what.to_string())?;
    if !status.success() {
        let text = fs::read_to_string(&out_path).unwrap_or_default();
        let tail: Vec<&str> = text.lines().rev().take(25).collect();
        bail!(
            "{what} failed:\n{}",
            tail.into_iter().rev().collect::<Vec<_>>().join("\n")
        );
    }
    Ok(())
}

fn wait_for(pidfile: &Path) -> Result<()> {
    for _ in 0..50 {
        if pid_alive(pidfile) {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    bail!(
        "did not start; see {}",
        pidfile.with_extension("log").display()
    )
}

/// `.env` values that point a Laravel app at a running BocaServ database / mail catcher.
/// The Laravel `.env` lines that connect an app to `tool` as BocaServ runs it (shown in its settings window, and
/// written into a project's .env on request).
pub fn laravel_env(tool: Tool) -> Result<Vec<(&'static str, String)>> {
    let cfg = sites::load()?;
    let local = |port: u16| format!("http://127.0.0.1:{port}");
    Ok(match tool {
        Tool::Mysql | Tool::Postgres | Tool::Redis => env_pairs(Some(tool), false)?,
        Tool::Mailpit => env_pairs(None, true)?,
        Tool::Valkey => vec![
            ("REDIS_CLIENT", "phpredis".into()),
            ("REDIS_HOST", "127.0.0.1".into()),
            ("REDIS_PORT", cfg.valkey_port.to_string()),
        ],
        Tool::Mariadb => vec![
            ("DB_CONNECTION", "mariadb".into()),
            ("DB_HOST", "127.0.0.1".into()),
            ("DB_PORT", cfg.mariadb_port.to_string()),
            ("DB_USERNAME", "root".into()),
            (
                "DB_PASSWORD",
                crate::db::root_password(Tool::Mariadb).unwrap_or_default(),
            ),
        ],
        Tool::Mongodb => vec![
            ("DB_CONNECTION", "mongodb".into()),
            (
                "MONGODB_URI",
                format!("mongodb://127.0.0.1:{}", cfg.mongodb_port),
            ),
        ],
        Tool::Meilisearch => vec![
            ("SCOUT_DRIVER", "meilisearch".into()),
            ("MEILISEARCH_HOST", local(cfg.meilisearch_port)),
            ("MEILISEARCH_KEY", String::new()),
        ],
        Tool::Typesense => vec![
            ("SCOUT_DRIVER", "typesense".into()),
            ("TYPESENSE_HOST", "127.0.0.1".into()),
            ("TYPESENSE_PORT", cfg.typesense_port.to_string()),
            ("TYPESENSE_PROTOCOL", "http".into()),
            ("TYPESENSE_API_KEY", TYPESENSE_KEY.into()),
        ],
        Tool::Rustfs => vec![
            ("FILESYSTEM_DISK", "s3".into()),
            ("AWS_ACCESS_KEY_ID", RUSTFS_KEYS.0.into()),
            ("AWS_SECRET_ACCESS_KEY", RUSTFS_KEYS.1.into()),
            ("AWS_DEFAULT_REGION", "us-east-1".into()),
            ("AWS_BUCKET", "laravel".into()),
            ("AWS_ENDPOINT", local(cfg.rustfs_port)),
            ("AWS_USE_PATH_STYLE_ENDPOINT", "true".into()),
        ],
        Tool::Minio => vec![
            ("FILESYSTEM_DISK", "s3".into()),
            ("AWS_ACCESS_KEY_ID", RUSTFS_KEYS.0.into()),
            ("AWS_SECRET_ACCESS_KEY", RUSTFS_KEYS.1.into()),
            ("AWS_DEFAULT_REGION", "us-east-1".into()),
            ("AWS_BUCKET", "laravel".into()),
            ("AWS_ENDPOINT", local(cfg.minio_port)),
            ("AWS_USE_PATH_STYLE_ENDPOINT", "true".into()),
        ],
        Tool::Elasticsearch => vec![("ELASTICSEARCH_HOST", local(cfg.elasticsearch_port))],
        Tool::Opensearch => vec![("OPENSEARCH_HOST", local(cfg.opensearch_port))],
        Tool::Memcached => vec![
            ("CACHE_STORE", "memcached".into()),
            ("MEMCACHED_HOST", "127.0.0.1".into()),
            ("MEMCACHED_PORT", cfg.memcached_port.to_string()),
        ],
        // Laravel's beanstalkd queue reads only the host; the port is BocaServ's default 11300.
        Tool::Beanstalkd => vec![
            ("QUEUE_CONNECTION", "beanstalkd".into()),
            ("BEANSTALKD_QUEUE_HOST", "127.0.0.1".into()),
        ],
        _ => bail!("{tool} is not a service"),
    })
}

pub fn env_pairs(db: Option<Tool>, mail: bool) -> Result<Vec<(&'static str, String)>> {
    let cfg = sites::load()?;
    let mut out = Vec::new();
    match db {
        Some(Tool::Mysql) => out.extend([
            ("DB_CONNECTION", "mysql".to_string()),
            ("DB_HOST", "127.0.0.1".into()),
            ("DB_PORT", cfg.mysql_port.to_string()),
            ("DB_USERNAME", "root".into()),
            (
                "DB_PASSWORD",
                crate::db::root_password(Tool::Mysql).unwrap_or_default(),
            ),
        ]),
        Some(Tool::Postgres) => out.extend([
            ("DB_CONNECTION", "pgsql".to_string()),
            ("DB_HOST", "127.0.0.1".into()),
            ("DB_PORT", cfg.postgres_port.to_string()),
            ("DB_USERNAME", "postgres".into()),
            ("DB_PASSWORD", String::new()),
        ]),
        Some(Tool::Redis) => out.extend([
            ("REDIS_HOST", "127.0.0.1".to_string()),
            ("REDIS_PORT", cfg.redis_port.to_string()),
        ]),
        Some(t) => bail!("{t} is not a database"),
        None => {}
    }
    if mail {
        out.extend([
            ("MAIL_MAILER", "smtp".to_string()),
            ("MAIL_HOST", "127.0.0.1".into()),
            ("MAIL_PORT", cfg.mailpit_smtp_port.to_string()),
        ]);
    }
    Ok(out)
}
