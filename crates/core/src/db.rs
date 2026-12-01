//! `boca db`: talk to a BocaServ MySQL or PostgreSQL without remembering ports or users,
//! and open it in HeidiSQL.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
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
        Some(e @ (Tool::Mysql | Tool::Postgres)) => e,
        Some(other) => bail!("{other} is not a SQL database (use mysql or postgres)"),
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
fn read_env(dir: &Path) -> BTreeMap<String, String> {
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
        Tool::Mysql => {
            let mut c = Command::new(bin(t.engine, &v, "mysql"));
            c.args(["-h", "127.0.0.1", "-P", &p, "-u", "root"]);
            c
        }
        _ => {
            let mut c = Command::new(bin(t.engine, &v, "psql"));
            c.args(["-h", "127.0.0.1", "-p", &p, "-U", "postgres"]);
            c
        }
    };
    if let Some(db) = &t.database {
        cmd.arg(if t.engine == Tool::Mysql { "-D" } else { "-d" })
            .arg(db);
    }
    Ok(cmd)
}

/// Add the flags that run one SQL statement and print the result as a table.
pub fn execute(t: &Target, sql: &str) -> Result<Command> {
    let mut cmd = client(t)?;
    match t.engine {
        Tool::Mysql => cmd.args(["--table", "-e", sql]),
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
        if engine == Tool::Mysql {
            format!("`{n}`")
        } else {
            format!("\"{n}\"")
        }
    };
    Ok(match (action, name) {
        ("list", _) if engine == Tool::Mysql => "SHOW DATABASES".into(),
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
        Tool::Mysql => {
            let mut c = Command::new(bin(engine, &v, "mysqldump"));
            c.args([
                "-h",
                "127.0.0.1",
                "-P",
                &p,
                "-u",
                "root",
                "--single-transaction",
                "--routines",
                database,
            ]);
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
