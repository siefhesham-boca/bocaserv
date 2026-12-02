//! Shims: `<home>/bin/php`, `node`, `npm`, `npx`, `composer` are links to the `boca` binary.
//! When `boca` is started under one of those names it resolves the project's version and runs the real tool.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};

use crate::tools::Tool;
use crate::{paths, versions};

pub const NAMES: [&str; 7] = ["php", "composer", "node", "npm", "npx", "bun", "bunx"];

pub fn bin_dir() -> PathBuf {
    paths::home().join("bin")
}

/// Create (or refresh) the shims, pointing at `boca_exe`.
pub fn install(boca_exe: &Path) -> Result<PathBuf> {
    let dir = bin_dir();
    fs::create_dir_all(&dir)?;
    for name in NAMES {
        let link = dir.join(exe_name(name));
        let _ = fs::remove_file(&link);
        #[cfg(unix)]
        std::os::unix::fs::symlink(boca_exe, &link)?;
        // shortcut: Windows gets copies (symlinks need admin); re-run `boca shims` after updating boca.
        #[cfg(not(unix))]
        fs::copy(boca_exe, &link)?;
    }
    Ok(dir)
}

/// Create the shims and put them on PATH, without asking: done whenever PHP, Node or Composer is installed and
/// when the app starts. Returns where the PATH line was added (empty if it already was).
pub fn ensure(boca_exe: &Path) -> Result<Vec<String>> {
    install(boca_exe)?;
    add_to_path()
}

/// `ensure`, but only once some language is installed (no point otherwise).
pub fn ensure_if_needed(boca_exe: &Path) -> Result<Vec<String>> {
    let any = [
        crate::tools::Tool::Php,
        crate::tools::Tool::Node,
        crate::tools::Tool::Composer,
        crate::tools::Tool::Bun,
    ]
    .iter()
    .any(|t| crate::tools::installed(*t).is_ok_and(|v| !v.is_empty()));
    if any { ensure(boca_exe) } else { Ok(vec![]) }
}

const MARK: &str = "# Added by BocaServ";

/// Shell profiles that get the PATH line: zsh (macOS default) and bash, the ones that exist or are the default.
fn profiles() -> Vec<PathBuf> {
    let Some(home) = dirs::home_dir() else {
        return vec![];
    };
    let default = if cfg!(target_os = "macos") {
        ".zshrc"
    } else {
        ".bashrc"
    };
    [".zshrc", ".bashrc"]
        .iter()
        .map(|f| home.join(f))
        .filter(|p| p.exists() || p.ends_with(default))
        .collect()
}

/// Whether new terminals get the shims: BocaServ's line is in a shell profile (Unix) or the user PATH (Windows).
pub fn on_path() -> bool {
    let dir = bin_dir();
    if std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).any(|p| p == dir) {
        return true;
    }
    if cfg!(windows) {
        return windows_user_path().is_some_and(|p| p.split(';').any(|e| Path::new(e) == dir));
    }
    profiles()
        .iter()
        .any(|p| fs::read_to_string(p).is_ok_and(|s| s.contains(MARK)))
}

fn windows_user_path() -> Option<String> {
    let out = std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-Command",
            "[Environment]::GetEnvironmentVariable('Path','User')",
        ])
        .output()
        .ok()?;
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Put the shims folder first on PATH for new terminals. Returns where it was added (empty if already there).
pub fn add_to_path() -> Result<Vec<String>> {
    if on_path() {
        return Ok(vec![]);
    }
    let dir = bin_dir();
    if cfg!(windows) {
        let d = dir.display().to_string().replace('\'', "''");
        let script = format!(
            "$p = [Environment]::GetEnvironmentVariable('Path','User'); [Environment]::SetEnvironmentVariable('Path', '{d};' + $p, 'User')"
        );
        std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", &script])
            .status()?;
        return Ok(vec!["your user PATH".into()]);
    }
    let line = format!(
        "\nexport PATH=\"{}:$PATH\" {MARK}: php, composer, node, npm, npx\n",
        dir.display()
    );
    let mut done = Vec::new();
    for p in profiles() {
        let mut text = fs::read_to_string(&p).unwrap_or_default();
        if !text.contains(MARK) {
            text.push_str(&line);
            fs::write(&p, text)?;
            done.push(p.display().to_string());
        }
    }
    Ok(done)
}

fn exe_name(name: &str) -> String {
    format!("{name}{}", std::env::consts::EXE_SUFFIX)
}

/// If this process was started as a shim (argv[0] is php/node/…), the tool name.
pub fn invoked_as() -> Option<&'static str> {
    let arg0 = std::env::args_os().next()?;
    let stem = Path::new(&arg0).file_stem()?.to_string_lossy().to_string();
    NAMES.into_iter().find(|n| *n == stem)
}

/// The real program and leading arguments for shim `name` in folder `cwd`.
pub fn target(name: &str, cwd: &Path) -> Result<(PathBuf, Vec<OsString>, PathBuf)> {
    let (tool, rel) = match name {
        "php" => (Tool::Php, "php"),
        "composer" => (Tool::Php, "php"),
        "node" => (Tool::Node, "bin/node"),
        "npm" => (Tool::Node, "bin/npm"),
        "npx" => (Tool::Node, "bin/npx"),
        "bun" | "bunx" => (Tool::Bun, "bun"),
        _ => bail!("not a shim: {name}"),
    };
    let v = versions::resolve(tool, cwd)?;
    let dir = paths::tool_dir(tool.name()).join(&v.version);
    let mut args = Vec::new();
    // Windows layouts: php.exe and node.exe at the top; npm/npx are .cmd wrappers, so run their JS with node.
    // bunx is `bun x`.
    if name == "bunx" {
        args.push("x".into());
    }
    let program = if tool == Tool::Bun {
        dir.join(crate::proc::exe("bun"))
    } else if cfg!(windows) {
        if tool == Tool::Node && name != "node" {
            args.push(
                dir.join(format!("node_modules/npm/bin/{name}-cli.js"))
                    .into_os_string(),
            );
        }
        dir.join(crate::proc::exe(if tool == Tool::Php {
            "php"
        } else {
            "node"
        }))
    } else {
        dir.join(rel)
    };
    if name == "composer" {
        let composer = versions::resolve(Tool::Composer, cwd)?;
        args.push(
            paths::tool_dir("composer")
                .join(composer.version)
                .join("composer.phar")
                .into_os_string(),
        );
    }
    // Put the tool's own bin first so `npm` (a node script) and composer scripts find the same node/php.
    Ok((program, args, program_dir(&dir, tool)))
}

fn program_dir(dir: &Path, tool: Tool) -> PathBuf {
    if tool == Tool::Node && !cfg!(windows) {
        dir.join("bin")
    } else {
        dir.to_path_buf()
    }
}

/// Run shim `name` with the process's arguments; never returns on unix (exec).
pub fn run(name: &str) -> Result<i32> {
    let cwd = std::env::current_dir()?;
    let (program, mut args, extra_path) = target(name, &cwd)?;
    args.extend(std::env::args_os().skip(1));
    let path = std::env::join_paths([extra_path, bin_dir()].into_iter().chain(
        std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()),
    ))?;
    let mut cmd = Command::new(&program);
    cmd.args(&args).env("PATH", path);
    // Extra ini files BocaServ manages per PHP version (Xdebug on/off).
    if let Some(v) = program
        .parent()
        .filter(|_| matches!(name, "php" | "composer"))
        .and_then(|d| d.file_name())
    {
        cmd.env(
            "PHP_INI_SCAN_DIR",
            crate::php_ext::ini_dir(&v.to_string_lossy()),
        );
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        let err = cmd.exec();
        Err(err).with_context(|| format!("running {}", program.display()))
    }
    #[cfg(not(unix))]
    {
        let status = cmd
            .status()
            .with_context(|| format!("running {}", program.display()))?;
        Ok(status.code().unwrap_or(1))
    }
}
