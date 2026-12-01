//! PHP extensions per installed version.
//!
//! Static PHP has its extensions compiled in, so changing them means rebuilding that version with
//! static-php-cli's builder (`spc`). The list a version was built with lives in
//! `<home>/tools/php/<version>/extensions.json`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, anyhow, bail};
use serde::Deserialize;

use crate::tools::{self, Tool};
use crate::{Os, paths, platform};

pub const LIST_FILE: &str = "extensions.json";
const EXT_CATALOGUE: &str =
    "https://raw.githubusercontent.com/crazywhalecc/static-php-cli/main/config/ext.json";

/// Extensions a custom build can include on this OS, sorted.
pub fn available() -> Result<Vec<String>> {
    if platform().os == Os::Windows {
        // Windows: the php_<name>.dll files that ship in the newest installed PHP's ext folder.
        let v = tools::installed(Tool::Php)?
            .pop()
            .ok_or_else(|| anyhow!("no PHP installed"))?;
        return windows_dlls(&paths::tool_dir("php").join(v));
    }
    let os_key = match platform().os {
        Os::Macos => "Darwin",
        Os::Linux => "Linux",
        Os::Windows => "Windows",
    };
    let catalogue: BTreeMap<String, ExtInfo> = tools::get_json(EXT_CATALOGUE)?;
    Ok(catalogue
        .into_iter()
        .filter(|(_, info)| {
            !matches!(
                info.support.get(os_key).map(String::as_str),
                Some("no" | "wip")
            )
        })
        .map(|(name, _)| name)
        .collect())
}

#[derive(Deserialize)]
struct ExtInfo {
    #[serde(default)]
    support: BTreeMap<String, String>,
}

/// The extensions an installed PHP version was built with.
pub fn installed(version: &str) -> Result<Vec<String>> {
    let file = php_dir(version)?.join(LIST_FILE);
    let text = fs::read_to_string(&file).with_context(|| format!("reading {}", file.display()))?;
    Ok(serde_json::from_str(&text)?)
}

/// Rebuild PHP `version`'s minor line with `exts`. spc only builds the newest patch of a minor,
/// so the result may be a newer patch than `version`: it then replaces `version`. Returns the version built.
/// A running php-fpm keeps the old binary until it restarts.
pub fn rebuild(version: &str, exts: &[String]) -> Result<String> {
    if platform().os == Os::Windows {
        // Windows extensions are DLLs: switching them is a php.ini change, no build. Restart PHP to apply.
        windows_write_ini(&php_dir(version)?, exts)?;
        return Ok(version.to_string());
    }
    if exts.is_empty() {
        bail!("at least one extension is required");
    }
    let minor = version.split('.').take(2).collect::<Vec<_>>().join(".");
    let list = exts.join(",");
    let work = paths::home().join("build");
    let spc = spc_binary(&work)?;

    // Partial reuse of an earlier build (other minor or extension set) breaks linking and sanity checks,
    // so rebuild everything. Keep downloads (sources; avoids GitHub API rate limits) and pkgroot (spc doctor tools).
    for d in ["buildroot", "source"] {
        let _ = fs::remove_dir_all(work.join(d));
    }
    let bin = work.join("buildroot/bin");
    run(
        &work,
        &spc,
        &[
            "download",
            &format!("--with-php={minor}"),
            &format!("--for-extensions={list}"),
            "--prefer-pre-built",
            "--retry=3",
            "--no-motd",
        ],
    )?;
    // spc's prebuilt sqlite lacks SQLITE_ENABLE_COLUMN_METADATA, which its own sanity check requires: build it from source.
    if work.join("downloads").read_dir()?.flatten().any(|e| {
        let n = e.file_name().to_string_lossy().to_string();
        n.starts_with("sqlite-") && n.contains("-darwin")
    }) {
        run(&work, &spc, &["del-download", "sqlite", "--no-motd"])?;
        run(
            &work,
            &spc,
            &[
                "download",
                "sqlite",
                &format!("--with-php={minor}"),
                "--retry=3",
                "--no-motd",
            ],
        )?;
    }
    run(
        &work,
        &spc,
        &["build", &list, "--build-cli", "--build-fpm", "--no-motd"],
    )?;

    let out = Command::new(bin.join("php"))
        .args(["-r", "echo PHP_VERSION;"])
        .output()?;
    let built = String::from_utf8(out.stdout)?.trim().to_string();
    if !built.starts_with(&format!("{minor}.")) {
        bail!("spc built PHP '{built}', expected {minor}.x");
    }

    let staging = paths::tmp().join(format!("php-{built}-build-{}", std::process::id()));
    let _ = fs::remove_dir_all(&staging);
    fs::create_dir_all(&staging)?;
    for f in ["php", "php-fpm"] {
        fs::copy(bin.join(f), staging.join(f))?;
    }
    fs::write(staging.join(LIST_FILE), serde_json::to_string_pretty(exts)?)?;
    swap_in(&staging, &paths::tool_dir("php").join(&built))?;
    if built != version {
        tools::uninstall(Tool::Php, version)?;
    }
    Ok(built)
}

/// Add extensions to an installed version and rebuild it.
pub fn add(version: &str, names: &[String]) -> Result<String> {
    let known = available()?;
    if let Some(bad) = names.iter().find(|n| !known.contains(n)) {
        bail!("unknown or unsupported extension '{bad}' (see `boca php ext available`)");
    }
    let mut exts = installed(version)?;
    for n in names {
        if !exts.contains(n) {
            exts.push(n.clone());
        }
    }
    rebuild(version, &exts)
}

/// Remove extensions from an installed version and rebuild it.
pub fn remove(version: &str, names: &[String]) -> Result<String> {
    let mut exts = installed(version)?;
    if let Some(missing) = names.iter().find(|n| !exts.contains(n)) {
        bail!("PHP {version} does not have '{missing}'");
    }
    exts.retain(|e| !names.contains(e));
    rebuild(version, &exts)
}

fn php_dir(version: &str) -> Result<PathBuf> {
    let dir = paths::tool_dir("php").join(version);
    if !tools::installed(Tool::Php)?.iter().any(|v| v == version) {
        bail!("PHP {version} is not installed");
    }
    Ok(dir)
}

/// Download static-php-cli's `spc` builder into `work` once.
fn spc_binary(work: &Path) -> Result<PathBuf> {
    let spc = work.join("spc");
    if spc.exists() {
        return Ok(spc);
    }
    let arch = match platform().arch {
        "aarch64" => "aarch64",
        "x86_64" => "x86_64",
        other => bail!("unsupported CPU architecture: {other}"),
    };
    let os = if platform().os == Os::Macos {
        "macos"
    } else {
        "linux"
    };
    fs::create_dir_all(work)?;
    let archive = work.join("spc.tar.gz");
    tools::download(
        &format!("https://dl.static-php.dev/static-php-cli/spc-bin/nightly/spc-{os}-{arch}.tar.gz"),
        &archive,
    )?;
    tools::extract_tar_gz(&archive, work, 0)?;
    fs::remove_file(&archive)?;
    if !spc.exists() {
        return Err(anyhow!("spc archive did not contain the spc binary"));
    }
    Ok(spc)
}

fn run(work: &Path, spc: &Path, args: &[&str]) -> Result<()> {
    let mut cmd = Command::new(spc);
    cmd.args(args).current_dir(work);
    if platform().os == Os::Macos {
        // The build only has to run on this Mac, so target its macOS version: spc's default (12.0)
        // hides newer SDK functions that libraries like PostgreSQL detect and then fail to compile.
        // memset_s is only declared with __STDC_WANT_LIB_EXT1__ on recent SDKs, and PostgreSQL does not set it.
        let target = if platform().arch == "aarch64" {
            "arm64"
        } else {
            "x86_64"
        };
        cmd.env("MACOSX_DEPLOYMENT_TARGET", macos_version()?).env(
            "SPC_DEFAULT_C_FLAGS",
            format!("--target={target}-apple-darwin -Os -D__STDC_WANT_LIB_EXT1__=1"),
        );
    }
    let status = cmd.status()?;
    if !status.success() {
        bail!(
            "spc {} failed ({status}). Build tools may be missing: run `spc doctor` in {}",
            args[0],
            work.display()
        );
    }
    Ok(())
}

fn macos_version() -> Result<String> {
    let out = Command::new("sw_vers").arg("-productVersion").output()?;
    Ok(String::from_utf8(out.stdout)?.trim().to_string())
}

/// Replace `dest` with `staging` so that `dest` is never missing for long.
fn swap_in(staging: &Path, dest: &Path) -> Result<()> {
    let old = old_path(dest);
    let _ = fs::remove_dir_all(&old);
    if dest.exists() {
        fs::rename(dest, &old)?;
    }
    fs::create_dir_all(dest.parent().unwrap())?;
    if let Err(e) = fs::rename(staging, dest) {
        if old.exists() {
            fs::rename(&old, dest)?;
        }
        return Err(e.into());
    }
    let _ = fs::remove_dir_all(&old);
    Ok(())
}

/// Hidden sibling (`.8.4.1.old`) so `tools::installed` never lists it.
fn old_path(dest: &Path) -> PathBuf {
    let name = dest.file_name().unwrap_or_default().to_string_lossy();
    dest.with_file_name(format!(".{name}.old"))
}

/// Extensions turned on in a fresh Windows PHP: what Laravel and most PHP apps expect.
pub const WINDOWS_DEFAULT_EXTS: [&str; 15] = [
    "curl",
    "exif",
    "fileinfo",
    "gd",
    "intl",
    "mbstring",
    "mysqli",
    "openssl",
    "pdo_mysql",
    "pdo_pgsql",
    "pdo_sqlite",
    "pgsql",
    "sodium",
    "sqlite3",
    "zip",
];

/// Names of the php_<name>.dll files in `<php dir>/ext`.
fn windows_dlls(php_dir: &Path) -> Result<Vec<String>> {
    let mut out: Vec<String> = fs::read_dir(php_dir.join("ext"))?
        .flatten()
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().to_string();
            Some(n.strip_prefix("php_")?.strip_suffix(".dll")?.to_string())
        })
        .collect();
    out.sort();
    Ok(out)
}

/// Write `<php dir>/php.ini` from php.ini-development with `exts` switched on (those whose DLL exists),
/// and record them in extensions.json.
pub fn windows_write_ini(php_dir: &Path, exts: &[String]) -> Result<()> {
    let have = windows_dlls(php_dir).unwrap_or_default();
    let on: Vec<&String> = exts.iter().filter(|e| have.contains(e)).collect();
    let base = fs::read_to_string(php_dir.join("php.ini-development")).unwrap_or_default();
    let mut ini = String::from(
        "; Written by BocaServ. Change extensions in BocaServ, not here: this file is rewritten.\n",
    );
    ini += &base;
    ini += "\n\n[BocaServ]\nextension_dir = \"ext\"\n";
    for e in &on {
        ini += &format!("extension={e}\n");
    }
    // opcache is a zend_extension and in every build.
    ini += "zend_extension=opcache\n";
    fs::write(php_dir.join("php.ini"), ini)?;
    fs::write(php_dir.join(LIST_FILE), serde_json::to_string_pretty(&on)?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swap_replaces_and_cleans_up() {
        let root = std::env::temp_dir().join(format!("boca-swap-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let (staging, dest) = (root.join("new"), root.join("tools/8.4.1"));
        fs::create_dir_all(&staging).unwrap();
        fs::create_dir_all(&dest).unwrap();
        fs::write(staging.join("php"), "new").unwrap();
        fs::write(dest.join("php"), "old").unwrap();
        swap_in(&staging, &dest).unwrap();
        assert_eq!(fs::read_to_string(dest.join("php")).unwrap(), "new");
        assert!(!old_path(&dest).exists());
        assert!(!staging.exists());
        fs::remove_dir_all(&root).unwrap();
    }
}
