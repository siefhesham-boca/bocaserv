//! Which installed version of a tool a project uses.
//!
//! Order (first hit wins, walking up from the project folder):
//! 1. `.bocaserv.toml` (`php = "8.4"`, `node = "22"`), written by `boca use`
//! 2. ecosystem files: `.php-version`, `.nvmrc` / `.node-version`, `composer.json` `require.php`,
//!    `package.json` `engines.node`
//! 3. the global default (`<home>/defaults.toml`, written by `boca use --global`)
//! 4. the newest installed version

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};

use crate::paths;
use crate::tools::{self, Tool};

pub const PROJECT_FILE: &str = ".bocaserv.toml";

/// A resolved version and why it was picked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    pub version: String,
    pub source: String,
}

/// Resolve `tool` for the project containing `dir`.
pub fn resolve(tool: Tool, dir: &Path) -> Result<Resolved> {
    let installed = tools::installed(tool)?;
    if installed.is_empty() {
        bail!("no {tool} installed (run `boca install {tool}`)");
    }
    for d in dir.ancestors() {
        if let Some((spec, file)) = wanted_in(tool, d)? {
            let version = pick(&spec, &installed).ok_or_else(|| {
                anyhow!("{} asks for {tool} '{spec}', which is not installed (run `boca install {tool} {spec}`)", file.display())
            })?;
            return Ok(Resolved {
                version,
                source: file.display().to_string(),
            });
        }
    }
    let defaults = paths::home().join("defaults.toml");
    if let Some(spec) = read_toml_key(&defaults, tool.name())?
        && let Some(version) = pick(&spec, &installed)
    {
        return Ok(Resolved {
            version,
            source: "global default".into(),
        });
    }
    Ok(Resolved {
        version: installed.last().unwrap().clone(),
        source: "newest installed".into(),
    })
}

/// Pin `tool` to `spec` in the project folder `dir`, or globally when `dir` is None.
pub fn pin(tool: Tool, spec: &str, dir: Option<&Path>) -> Result<PathBuf> {
    let installed = tools::installed(tool)?;
    if pick(spec, &installed).is_none() {
        bail!("{tool} '{spec}' is not installed (run `boca install {tool} {spec}`)");
    }
    let file = match dir {
        Some(d) => d.join(PROJECT_FILE),
        None => paths::home().join("defaults.toml"),
    };
    let mut table: toml::Table = match fs::read_to_string(&file) {
        Ok(s) => s
            .parse()
            .with_context(|| format!("parsing {}", file.display()))?,
        Err(_) => toml::Table::new(),
    };
    table.insert(tool.name().into(), toml::Value::String(spec.into()));
    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&file, toml::to_string(&table)?)?;
    Ok(file)
}

/// The version spec a project folder (not its parents) asks for, and the file that says so.
fn wanted_in(tool: Tool, dir: &Path) -> Result<Option<(String, PathBuf)>> {
    let project = dir.join(PROJECT_FILE);
    if let Some(spec) = read_toml_key(&project, tool.name())? {
        return Ok(Some((spec, project)));
    }
    let plain: &[&str] = match tool {
        Tool::Php => &[".php-version"],
        Tool::Node => &[".nvmrc", ".node-version"],
        _ => &[],
    };
    for name in plain {
        let file = dir.join(name);
        if let Ok(s) = fs::read_to_string(&file) {
            let spec = s.trim().trim_start_matches('v').to_string();
            if !spec.is_empty() {
                return Ok(Some((spec, file)));
            }
        }
    }
    let (json, pointer) = match tool {
        Tool::Php => ("composer.json", "/require/php"),
        Tool::Node => ("package.json", "/engines/node"),
        _ => return Ok(None),
    };
    let file = dir.join(json);
    if let Ok(s) = fs::read_to_string(&file) {
        let v: serde_json::Value =
            serde_json::from_str(&s).with_context(|| format!("parsing {}", file.display()))?;
        if let Some(spec) = v.pointer(pointer).and_then(|c| c.as_str()) {
            return Ok(Some((spec.to_string(), file)));
        }
    }
    Ok(None)
}

fn read_toml_key(file: &Path, key: &str) -> Result<Option<String>> {
    let Ok(s) = fs::read_to_string(file) else {
        return Ok(None);
    };
    let table: toml::Table = s
        .parse()
        .with_context(|| format!("parsing {}", file.display()))?;
    Ok(table.get(key).and_then(|v| v.as_str()).map(str::to_string))
}

/// Newest installed version matching `spec`: a plain version or prefix ("8.4", "22", "8.4.1"),
/// or a composer/npm constraint ("^8.2", "~8.1", ">=18", "20.x", "8.2.*", "^8.2 || ^8.3").
pub fn pick(spec: &str, installed: &[String]) -> Option<String> {
    let spec = spec.trim();
    if spec == "*" || spec == "latest" {
        return tools::resolve("latest", installed);
    }
    let mut best: Option<&String> = None;
    for alt in spec.split('|').map(str::trim).filter(|a| !a.is_empty()) {
        for v in installed {
            if alt
                .split([' ', ','])
                .filter(|p| !p.is_empty())
                .all(|part| matches(part, v))
                && best.is_none_or(|b| key(v) > key(b))
            {
                best = Some(v);
            }
        }
    }
    best.cloned()
}

fn key(v: &str) -> Vec<u64> {
    v.split('.').map(|p| p.parse().unwrap_or(0)).collect()
}

/// One constraint part against one version.
fn matches(part: &str, v: &str) -> bool {
    let (op, rest) = match part {
        p if p.starts_with(">=") => (">=", &p[2..]),
        p if p.starts_with("<=") => ("<=", &p[2..]),
        p if p.starts_with('>') => (">", &p[1..]),
        p if p.starts_with('<') => ("<", &p[1..]),
        p if p.starts_with('^') => ("^", &p[1..]),
        p if p.starts_with('~') => ("~", &p[1..]),
        p if p.starts_with('=') => ("=", &p[1..]),
        p => ("=", p),
    };
    let rest = rest.trim().trim_start_matches('v');
    let want: Vec<u64> = rest
        .split('.')
        .take_while(|p| !matches!(*p, "*" | "x" | "X"))
        .map(|p| p.parse().unwrap_or(0))
        .collect();
    if want.is_empty() {
        return true;
    }
    let have = key(v);
    let cmp = |n: usize| have[..n.min(have.len())].cmp(&want[..n.min(want.len())]);
    let full = || {
        let mut w = want.clone();
        w.resize(have.len().max(w.len()), 0);
        have.cmp(&w)
    };
    use std::cmp::Ordering::*;
    match op {
        ">=" => full() != Less,
        ">" => full() == Greater,
        "<=" => full() != Greater,
        "<" => full() == Less,
        // ^8.2 and ~8.2 (composer): >=8.2 within major 8. ~8.2.1: >=8.2.1 within 8.2.
        "^" => have.first() == want.first() && full() != Less,
        "~" if want.len() >= 3 => cmp(2) == Equal && full() != Less,
        "~" => have.first() == want.first() && full() != Less,
        _ => cmp(want.len()) == Equal,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn picks_from_constraints() {
        let php = s(&["8.1.30", "8.2.10", "8.3.32", "8.4.23"]);
        assert_eq!(pick("8.3", &php).as_deref(), Some("8.3.32"));
        assert_eq!(pick("^8.2", &php).as_deref(), Some("8.4.23"));
        assert_eq!(pick("~8.2.0", &php).as_deref(), Some("8.2.10"));
        assert_eq!(pick(">=8.1 <8.3", &php).as_deref(), Some("8.2.10"));
        assert_eq!(pick("^8.1 || ^9.0", &php).as_deref(), Some("8.4.23"));
        assert_eq!(pick("8.2.*", &php).as_deref(), Some("8.2.10"));
        assert_eq!(pick("^7.4", &php), None);
        let node = s(&["18.20.0", "20.11.1", "22.23.5"]);
        assert_eq!(pick("20.x", &node).as_deref(), Some("20.11.1"));
        assert_eq!(pick(">=18", &node).as_deref(), Some("22.23.5"));
        assert_eq!(pick("lts/*", &node), None);
    }

    #[test]
    fn project_file_beats_ecosystem_files() {
        let dir = std::env::temp_dir().join(format!("boca-ver-{}", std::process::id()));
        let sub = dir.join("app/src");
        fs::create_dir_all(&sub).unwrap();
        fs::write(
            dir.join("app/composer.json"),
            r#"{"require":{"php":"^8.2"}}"#,
        )
        .unwrap();
        let (spec, file) = wanted_in(Tool::Php, &dir.join("app")).unwrap().unwrap();
        assert_eq!(
            (spec.as_str(), file.ends_with("composer.json")),
            ("^8.2", true)
        );
        fs::write(dir.join("app/.bocaserv.toml"), "php = \"8.3\"\n").unwrap();
        let (spec, _) = wanted_in(Tool::Php, &dir.join("app")).unwrap().unwrap();
        assert_eq!(spec, "8.3");
        assert!(
            wanted_in(Tool::Php, &sub).unwrap().is_none(),
            "only looks in the given folder"
        );
        fs::remove_dir_all(&dir).unwrap();
    }
}
