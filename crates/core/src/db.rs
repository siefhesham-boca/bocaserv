//! `boca db`: talk to a BocaServ MySQL or PostgreSQL without remembering ports or users,
//! and open it in HeidiSQL.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Result, anyhow, bail};

use crate::services::{self, bin, port, version};
use crate::tools::{self, Tool};
use crate::{paths, sites};

/// Which database to talk to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub engine: Tool,
    pub database: Option<String>,
}

/// From explicit options, else the project's `.env` (`DB_CONNECTION`, `DB_DATABASE`), else MySQL.
pub fn target(dir: &Path, engine: Option<Tool>, database: Option<String>) -> Result<Target> {
    let env = read_env(dir);
    let engine = match engine {
        Some(e @ (Tool::Mysql | Tool::Mariadb | Tool::Postgres)) => e,
        Some(other) => bail!("{other} is not a SQL database (use mysql, mariadb or postgres)"),
        None => match env.get("DB_CONNECTION").map(String::as_str) {
            Some("pgsql") => Tool::Postgres,
            _ => Tool::Mysql,
        },
    };
    let database = database
        .or_else(|| env.get("DB_DATABASE").cloned())
        .filter(|d| !d.is_empty());
    Ok(Target { engine, database })
}

/// `KEY=value` pairs of `<dir>/.env` (quotes removed).
pub(crate) fn read_env(dir: &Path) -> BTreeMap<String, String> {
    fs::read_to_string(dir.join(".env"))
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .filter_map(|l| {
            let (k, v) = l.split_once('=')?;
            Some((
                k.trim().to_string(),
                v.trim().trim_matches(['"', '\'']).to_string(),
            ))
        })
        .collect()
}

/// The client command for `t` (mysql or psql), connected over TCP to the BocaServ service.
pub fn client(t: &Target) -> Result<Command> {
    let v = running_version(t.engine)?;
    let cfg = sites::load()?;
    let p = port(t.engine, &cfg).to_string();
    let mut cmd = match t.engine {
        Tool::Mysql | Tool::Mariadb => my_command(
            t.engine,
            &v,
            if t.engine == Tool::Mariadb {
                "mariadb"
            } else {
                "mysql"
            },
            &p,
        ),
        _ => {
            let mut c = Command::new(bin(t.engine, &v, "psql"));
            c.args(["-h", "127.0.0.1", "-p", &p, "-U", "postgres"]);
            c
        }
    };
    if let Some(db) = &t.database {
        cmd.arg(if my(t.engine) { "-D" } else { "-d" }).arg(db);
    }
    Ok(cmd)
}

/// Add the flags that run one SQL statement and print the result as a table.
pub fn execute(t: &Target, sql: &str) -> Result<Command> {
    let mut cmd = client(t)?;
    match t.engine {
        Tool::Mysql | Tool::Mariadb => cmd.args(["--table", "-e", sql]),
        _ => cmd.args(["-c", sql]),
    };
    Ok(cmd)
}

/// SQL for listing / creating / dropping databases. `name` is checked to be a plain identifier.
pub fn admin_sql(engine: Tool, action: &str, name: Option<&str>) -> Result<String> {
    if let Some(n) = name
        && (n.is_empty()
            || n.len() > 63
            || !n
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-'))
    {
        bail!("database names may only use letters, digits, _ and -");
    }
    let q = |n: &str| {
        if my(engine) {
            format!("`{n}`")
        } else {
            format!("\"{n}\"")
        }
    };
    Ok(match (action, name) {
        ("list", _) if my(engine) => "SHOW DATABASES".into(),
        ("list", _) => {
            "SELECT datname AS database FROM pg_database WHERE NOT datistemplate ORDER BY 1".into()
        }
        ("create", Some(n)) => format!("CREATE DATABASE {}", q(n)),
        ("drop", Some(n)) => format!("DROP DATABASE {}", q(n)),
        _ => bail!("unknown action '{action}'"),
    })
}

/// mysqldump / pg_dump of one database, written to stdout.
pub fn dump(engine: Tool, database: &str) -> Result<Command> {
    admin_sql(engine, "create", Some(database))?; // validates the name
    let v = running_version(engine)?;
    let p = port(engine, &sites::load()?).to_string();
    let mut cmd = match engine {
        Tool::Mysql | Tool::Mariadb => {
            let mut c = my_command(
                engine,
                &v,
                if engine == Tool::Mariadb {
                    "mariadb-dump"
                } else {
                    "mysqldump"
                },
                &p,
            );
            c.args(["--single-transaction", "--routines", database]);
            c
        }
        _ => {
            let mut c = Command::new(bin(engine, &v, "pg_dump"));
            c.args(["-h", "127.0.0.1", "-p", &p, "-U", "postgres", database]);
            c
        }
    };
    cmd.stdin(std::process::Stdio::null());
    Ok(cmd)
}

fn my(engine: Tool) -> bool {
    engine != Tool::Postgres
}

/// MySQL's option file with root's password, for a server whose root has one (data from another tool, say).
fn option_file(engine: Tool) -> PathBuf {
    paths::home().join(format!("{}-root.cnf", engine.name()))
}

/// A MySQL/MariaDB program (mysql, mysqldump, mysqladmin…) connected as root over TCP, with the saved password.
pub(crate) fn my_command(engine: Tool, version: &str, program: &str, port: &str) -> Command {
    let mut c = Command::new(bin(engine, version, program));
    let f = option_file(engine);
    if f.is_file() {
        // Must come first; the password never shows up in the process list.
        c.arg(format!("--defaults-extra-file={}", f.display()));
    }
    c.args(["-h", "127.0.0.1", "-P", port, "-u", "root"]);
    c
}

/// The root password you saved for `engine`, if any.
pub fn root_password(engine: Tool) -> Option<String> {
    parse_password(&fs::read_to_string(option_file(engine)).ok()?)
}

fn option_text(password: &str) -> String {
    let quoted = password.replace('\\', "\\\\").replace('"', "\\\"");
    format!("[client]\npassword=\"{quoted}\"\n")
}

fn parse_password(text: &str) -> Option<String> {
    let v = text.lines().find_map(|l| l.strip_prefix("password="))?;
    let v = v.strip_prefix('"')?.strip_suffix('"')?;
    let (mut out, mut esc) = (String::new(), false);
    for c in v.chars() {
        if esc || c != '\\' {
            out.push(c);
            esc = false;
        } else {
            esc = true;
        }
    }
    Some(out)
}

/// Save root's password for `engine` (empty: forget it), after checking the server accepts it.
pub fn set_root_password(engine: Tool, password: &str) -> Result<()> {
    if !my(engine) {
        bail!("only MySQL and MariaDB need this");
    }
    let f = option_file(engine);
    let old = fs::read(&f).ok();
    if password.is_empty() {
        let _ = fs::remove_file(&f);
    } else {
        write_private(&f, &option_text(password))?;
    }
    let check = execute(
        &Target {
            engine,
            database: None,
        },
        "SELECT 1",
    )
    .and_then(|c| run(c, "checking the password"));
    if let Err(e) = check {
        match old {
            Some(o) => fs::write(&f, o)?,
            None => {
                let _ = fs::remove_file(&f);
            }
        }
        bail!("{engine} did not accept that password: {e:#}");
    }
    Ok(())
}

/// Write a file only you can read.
fn write_private(path: &Path, text: &str) -> Result<()> {
    let _ = fs::remove_file(path);
    let mut o = fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    std::io::Write::write_all(&mut o.open(path)?, text.as_bytes())?;
    Ok(())
}

/// Run `cmd`, failing with the tail of its error output.
fn run(mut cmd: Command, what: &str) -> Result<String> {
    let out = cmd.output()?;
    if !out.status.success() {
        bail!(
            "{what} failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn server(engine: Tool) -> Target {
    Target {
        engine,
        database: None,
    }
}

/// The user databases on `engine` (system ones left out), sorted.
pub fn databases(engine: Tool) -> Result<Vec<String>> {
    let mut cmd = client(&server(engine))?;
    let sql = admin_sql(engine, "list", None)?;
    if my(engine) {
        cmd.args(["-N", "-B", "-e", &sql]);
    } else {
        cmd.args(["-At", "-c", &sql]);
    }
    const SYSTEM: [&str; 5] = [
        "information_schema",
        "mysql",
        "performance_schema",
        "sys",
        "postgres",
    ];
    let mut out: Vec<String> = run(cmd, "listing databases")?
        .lines()
        .map(str::trim)
        .filter(|d| !d.is_empty() && !SYSTEM.contains(d))
        .map(str::to_string)
        .collect();
    out.sort();
    Ok(out)
}

/// Create (`create`) or drop (`drop`) database `name`.
pub fn admin(engine: Tool, action: &str, name: &str) -> Result<()> {
    let sql = admin_sql(engine, action, Some(name))?;
    let cmd = execute(&server(engine), &sql)?;
    run(cmd, &format!("{action} {name}")).map(|_| ())
}

/// Dump database `name` into `file`.
pub fn export(engine: Tool, name: &str, file: &Path) -> Result<()> {
    let mut cmd = dump(engine, name)?;
    let status = cmd.stdout(fs::File::create(file)?).status()?;
    if !status.success() {
        let _ = fs::remove_file(file);
        bail!("exporting {name} failed ({status})");
    }
    Ok(())
}

/// Run the SQL in `file` against database `name`.
pub fn import(engine: Tool, name: &str, file: &Path) -> Result<()> {
    admin_sql(engine, "create", Some(name))?; // validates the name
    let mut cmd = client(&Target {
        engine,
        database: Some(name.into()),
    })?;
    if !my(engine) {
        cmd.args(["-q", "-v", "ON_ERROR_STOP=1"]);
    }
    cmd.stdin(fs::File::open(file)?);
    run(cmd, &format!("importing into {name}")).map(|_| ())
}

fn snapshot_dir(engine: Tool, name: &str) -> std::path::PathBuf {
    paths::home()
        .join("snapshots")
        .join(engine.name())
        .join(name)
}

/// Save a snapshot of database `name`; returns its id (seconds since 1970, which sort by age).
pub fn snapshot(engine: Tool, name: &str) -> Result<String> {
    admin_sql(engine, "create", Some(name))?;
    let dir = snapshot_dir(engine, name);
    fs::create_dir_all(&dir)?;
    let id = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_secs()
        .to_string();
    export(engine, name, &dir.join(format!("{id}.sql")))?;
    Ok(id)
}

/// Snapshot ids of database `name`, newest first.
pub fn snapshots(engine: Tool, name: &str) -> Result<Vec<String>> {
    admin_sql(engine, "create", Some(name))?;
    let mut ids: Vec<String> = fs::read_dir(snapshot_dir(engine, name))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            e.file_name()
                .to_string_lossy()
                .strip_suffix(".sql")
                .map(str::to_string)
        })
        .filter(|id| id.bytes().all(|b| b.is_ascii_digit()))
        .collect();
    ids.sort_by(|a, b| b.cmp(a));
    Ok(ids)
}

/// Replace database `name` with snapshot `id`.
pub fn restore(engine: Tool, name: &str, id: &str) -> Result<()> {
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
        bail!("bad snapshot id '{id}'");
    }
    let file = snapshot_dir(engine, name).join(format!("{id}.sql"));
    if !file.is_file() {
        bail!("{name} has no snapshot {id}");
    }
    admin(engine, "drop", name)?;
    admin(engine, "create", name)?;
    import(engine, name, &file)
}

/// Open HeidiSQL connected to `t`.
pub fn open_heidisql(t: &Target) -> Result<()> {
    let hv = tools::installed(Tool::Heidisql)?
        .pop()
        .ok_or_else(|| anyhow!("HeidiSQL is not installed (run `boca install heidisql`)"))?;
    running_version(t.engine)?;
    // macOS: an .app bundle whose name has varied in case (heidisql.app / HeidiSQL.app). Windows: heidisql.exe.
    let dir = paths::tool_dir("heidisql").join(hv);
    let wanted = if cfg!(windows) { "exe" } else { "app" };
    let app = fs::read_dir(&dir)?
        .flatten()
        .map(|e| e.path())
        .find(|p| {
            p.extension()
                .is_some_and(|x| x.eq_ignore_ascii_case(wanted))
                && p.to_string_lossy().to_lowercase().contains("heidisql")
        })
        .ok_or_else(|| anyhow!("HeidiSQL not found in {}", dir.display()))?;
    let cfg = sites::load()?;
    let (nettype, user) = if t.engine == Tool::Mysql {
        ("0", "root")
    } else {
        ("8", "postgres")
    };
    let mut args = vec![
        format!("--description=BocaServ {}", t.engine),
        format!("--nettype={nettype}"),
        "--host=127.0.0.1".into(),
        format!("--user={user}"),
        format!("--port={}", port(t.engine, &cfg)),
    ];
    if let Some(db) = &t.database {
        args.push(format!("--databases={db}"));
    }
    if cfg!(windows) {
        Command::new(&app).args(&args).spawn()?;
        return Ok(());
    }
    let status = Command::new("open")
        .arg("-n")
        .arg("-a")
        .arg(&app)
        .arg("--args")
        .args(&args)
        .status()?;
    if !status.success() {
        bail!("could not open {}", app.display());
    }
    Ok(())
}

fn running_version(engine: Tool) -> Result<String> {
    let v = version(engine)
        .ok_or_else(|| anyhow!("{engine} is not installed (run `boca install {engine}`)"))?;
    let running = services::status()?
        .into_iter()
        .any(|s| s.tool == engine && s.running);
    if !running {
        bail!("{engine} is not running (run `boca service start {engine}`)");
    }
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_engine_and_database_from_env() {
        let dir = std::env::temp_dir().join(format!("boca-db-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join(".env"),
            "DB_CONNECTION=pgsql\n# DB_DATABASE=old\nDB_DATABASE=\"shop\"\n",
        )
        .unwrap();
        assert_eq!(
            target(&dir, None, None).unwrap(),
            Target {
                engine: Tool::Postgres,
                database: Some("shop".into())
            }
        );
        assert_eq!(
            target(&dir, Some(Tool::Mysql), Some("x".into()))
                .unwrap()
                .engine,
            Tool::Mysql
        );
        assert!(target(&dir, Some(Tool::Redis), None).is_err());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn root_password_round_trips_through_the_option_file() {
        for pw in ["s3cret", r#"a"b\c"#, r"ends\", "with = and # and 'quotes'"] {
            assert_eq!(parse_password(&option_text(pw)).as_deref(), Some(pw));
        }
        assert_eq!(parse_password("[client]\n"), None);
    }

    #[test]
    fn admin_sql_quotes_and_validates_names() {
        assert_eq!(
            admin_sql(Tool::Mysql, "create", Some("shop_1")).unwrap(),
            "CREATE DATABASE `shop_1`"
        );
        assert_eq!(
            admin_sql(Tool::Postgres, "drop", Some("shop")).unwrap(),
            "DROP DATABASE \"shop\""
        );
        assert!(admin_sql(Tool::Mysql, "create", Some("x`; DROP")).is_err());
        assert!(admin_sql(Tool::Mysql, "drop", None).is_err());
    }
}
