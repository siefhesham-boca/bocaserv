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
/// Built as a loadable module next to php (macOS), never compiled in.
const SHARED: [&str; 1] = ["xdebug"];
const EXT_CATALOGUE: &str =
    "https://raw.githubusercontent.com/crazywhalecc/static-php-cli/main/config/ext.json";

/// Extensions a custom build can include on this OS, sorted.
pub fn available() -> Result<Vec<String>> {
    if platform().os == Os::Windows {
        // Windows: the php_<name>.dll files in the newest installed PHP's ext folder, plus PECL's Windows builds.
        let v = tools::installed(Tool::Php)?
            .pop()
            .ok_or_else(|| anyhow!("no PHP installed"))?;
        let mut all = windows_dlls(&paths::tool_dir("php").join(v))?;
        all.extend(pecl_names().unwrap_or_default());
        all.sort();
        all.dedup();
        return Ok(all);
    }
    let os_key = match platform().os {
        Os::Macos => "Darwin",
        Os::Linux => "Linux",
        Os::Windows => "Windows",
    };
    let catalogue: BTreeMap<String, ExtInfo> = tools::get_json(EXT_CATALOGUE)?;
    Ok(catalogue
        .into_iter()
        .filter(|(name, info)| {
            !matches!(
                info.support.get(os_key).map(String::as_str),
                Some("no" | "wip")
            ) && !(os_key == "Linux" && SHARED.contains(&name.as_str()))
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
    let dir = php_dir(version)?;
    let file = dir.join(LIST_FILE);
    let text = fs::read_to_string(&file).with_context(|| format!("reading {}", file.display()))?;
    let mut exts: Vec<String> = serde_json::from_str(&text)?;
    // The downloaded builds have more than their build-extensions.json says (pdo_sqlite, mbregex…), and a rebuild
    // from that list alone drops them: add what the binary really has. Windows' list comes from its own php.ini.
    if platform().os != Os::Windows
        && let Ok(out) = Command::new(dir.join("php"))
            .args(["-n", "-r", LOADED])
            .output()
        && out.status.success()
    {
        exts.extend(loaded_names(&String::from_utf8_lossy(&out.stdout)));
        exts.sort();
        exts.dedup();
    }
    Ok(exts)
}

/// Prints the loaded extensions, one per line, and `mbregex` (part of mbstring, not listed on its own) when present.
const LOADED: &str = r#"echo implode("\n", get_loaded_extensions()), function_exists("mb_ereg") ? "\nmbregex" : "";"#;

/// The extension names spc knows, from PHP's list of loaded extensions. Parts of every build are left out.
fn loaded_names(list: &str) -> Vec<String> {
    const ALWAYS: [&str; 11] = [
        "core",
        "date",
        "hash",
        "json",
        "pcre",
        "random",
        "reflection",
        "spl",
        "standard",
        "lexbor",
        "uri",
    ];
    list.lines()
        .map(|l| l.trim().to_ascii_lowercase())
        .map(|l| {
            if l == "zend opcache" {
                "opcache".into()
            } else {
                l
            }
        })
        .filter(|l| !l.is_empty() && !ALWAYS.contains(&l.as_str()))
        .collect()
}

/// Rebuild PHP `version`'s minor line with `exts`. spc only builds the newest patch of a minor,
/// so the result may be a newer patch than `version`: it then replaces `version`. Returns the version built.
/// A running php-fpm keeps the old binary until it restarts.
pub fn rebuild(version: &str, exts: &[String]) -> Result<String> {
    if platform().os == Os::Windows {
        // Windows extensions are DLLs: ones PHP doesn't ship come from PECL, then switching them is a php.ini change,
        // no build. Restart PHP to apply.
        let dir = php_dir(version)?;
        let have = windows_dlls(&dir).unwrap_or_default();
        for e in exts.iter().filter(|e| !have.contains(e)) {
            pecl_fetch(&dir, version, e)?;
        }
        windows_write_ini(&dir, exts)?;
        return Ok(version.to_string());
    }
    if exts.is_empty() {
        bail!("at least one extension is required");
    }
    let minor = version.split('.').take(2).collect::<Vec<_>>().join(".");
    let mut exts = exts.to_vec();
    // A name read from the binary that spc doesn't know (a part of every build in a newer PHP) would stop the build.
    if let Ok(known) = available() {
        exts.retain(|e| {
            known.contains(e) || {
                eprintln!("note: leaving out '{e}': static-php-cli can't build it (it is part of PHP itself or unknown)");
                false
            }
        });
    }
    if tools::version_key(&minor) >= vec![8, 4] && exts.iter().any(|e| e == "imap") {
        // The downloaded 8.4+ builds carry imap from PECL; it can't be built in, so a rebuild goes on without it.
        // Asking for it anew is still an error.
        if installed(version).is_ok_and(|have| have.iter().any(|e| e == "imap")) {
            eprintln!(
                "note: imap can't be built into PHP {minor} (it moved to PECL), so the rebuilt PHP won't have it"
            );
            exts.retain(|e| e != "imap");
        } else {
            bail!(
                "imap is no longer part of PHP since 8.4 (it moved to PECL), so it can't be built into PHP {minor}; remove it from the list"
            );
        }
    }
    let list = exts.join(",");
    // Zend extensions like xdebug can't be compiled in: spc builds them as a .so that the BocaServ ini loads.
    let (shared, statics): (Vec<&String>, Vec<&String>) =
        exts.iter().partition(|e| SHARED.contains(&e.as_str()));
    if !shared.is_empty() && platform().os == Os::Linux {
        bail!(
            "xdebug needs a PHP that can load extensions; BocaServ's Linux PHP is fully static, so it can't have xdebug yet"
        );
    }
    let build_list = statics
        .iter()
        .map(|s| s.as_str())
        .collect::<Vec<_>>()
        .join(",");
    let shared_list = shared
        .iter()
        .map(|s| s.as_str())
        .collect::<Vec<_>>()
        .join(",");
    let work = build_dir();
    let spc = spc_binary(&work)?;

    // Partial reuse of an earlier build (other minor or extension set) breaks linking and sanity checks,
    // so rebuild everything. Keep downloads (sources; avoids GitHub API rate limits) and pkgroot (spc doctor tools).
    for d in ["buildroot", "source"] {
        let _ = fs::remove_dir_all(work.join(d));
    }
    let bin = work.join("buildroot/bin");
    // spc builds its own helpers (pkg-config, …) into pkgroot; without them the build stops and asks the user to run
    // `spc doctor`. Do it here so adding an extension never needs a manual step (fast when they already exist).
    run(&work, &spc, &["doctor", "--auto-fix", "--no-motd"])?;
    // spc keeps a downloaded PHP source and ignores --with-php when one is there, so a different minor would build
    // the old one: drop it (fails harmlessly when there is none).
    let _ = run(&work, &spc, &["del-download", "php-src", "--no-motd"]);
    let mut download = vec![
        "download".to_string(),
        format!("--with-php={minor}"),
        format!("--for-extensions={list}"),
        "--prefer-pre-built".into(),
        "--retry=3".into(),
        "--no-motd".into(),
    ];
    if shared.iter().any(|s| *s == "xdebug") {
        // spc takes Xdebug's newest tag, which can be an alpha: use the newest stable release from xdebug.org.
        let _ = run(&work, &spc, &["del-download", "xdebug", "--no-motd"]);
        let mut tags: Vec<String> = tools::gh_tags("xdebug/xdebug", "", 1)?
            .into_iter()
            .filter(|t| tools::is_stable(t))
            .collect();
        tags.sort_by_key(|t| tools::version_key(t));
        let v = tags
            .pop()
            .ok_or_else(|| anyhow!("no stable Xdebug release found"))?;
        download.push(format!(
            "--custom-url=xdebug:https://xdebug.org/files/xdebug-{v}.tgz"
        ));
    }
    let download: Vec<&str> = download.iter().map(String::as_str).collect();
    run(&work, &spc, &download)?;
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
    let shared_arg = format!("--build-shared={shared_list}");
    let mut build = vec![
        "build",
        &build_list,
        "--build-cli",
        "--build-fpm",
        "--no-motd",
    ];
    if !shared.is_empty() {
        build.push(&shared_arg);
    }
    run(&work, &spc, &build)?;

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
    for s in &shared {
        let so = work.join("buildroot/modules").join(format!("{s}.so"));
        fs::copy(&so, staging.join(format!("{s}.so")))
            .with_context(|| format!("spc did not build {}", so.display()))?;
    }
    fs::write(
        staging.join(LIST_FILE),
        serde_json::to_string_pretty(&exts)?,
    )?;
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

// ---- Xdebug ----

/// The folder of extra .ini files for PHP `version` (PHP_INI_SCAN_DIR for its CLI, shims and FPM/CGI).
pub fn ini_dir(version: &str) -> PathBuf {
    paths::home().join("php-ini").join(version)
}

// ---- trusting BocaServ's local CA ----

const CA_INI: &str = "bocaserv-ca.ini";

/// The system's CA bundle. Static PHP's OpenSSL reads a file, not the macOS keychain where BocaServ's CA is trusted.
fn system_ca_bundle() -> Option<&'static Path> {
    [
        "/etc/ssl/cert.pem",
        "/etc/ssl/certs/ca-certificates.crt",
        "/etc/pki/tls/certs/ca-bundle.crt",
    ]
    .into_iter()
    .map(Path::new)
    .find(|p| p.is_file())
}

/// Make every installed PHP trust BocaServ's CA (the system's CAs plus Caddy's root), so one local app can call
/// another's https://<site>.test URL. Returns the versions whose ini changed, which need their PHP server restarted.
/// Does nothing until Caddy has made its CA, and on Windows (its PHP uses the Windows certificate store).
pub fn trust_local_ca() -> Result<Vec<String>> {
    let cert = crate::privileged::ca_cert();
    let (Some(system), true, false) = (system_ca_bundle(), cert.is_file(), cfg!(windows)) else {
        return Ok(Vec::new());
    };
    let bundle = paths::home().join("ca-bundle.pem");
    let contents = fs::read_to_string(system)? + "\n" + &fs::read_to_string(&cert)?;
    if fs::read_to_string(&bundle).ok().as_deref() != Some(contents.as_str()) {
        fs::write(&bundle, &contents)?;
    }
    let ini = format!(
        "; Written by BocaServ: trust its local CA for https://<site>.test calls.\nopenssl.cafile=\"{0}\"\ncurl.cainfo=\"{0}\"\n",
        bundle.display()
    );
    let mut changed = Vec::new();
    let installed = fs::read_dir(paths::tool_dir("php"))
        .into_iter()
        .flatten()
        .flatten();
    for entry in installed.filter(|e| e.path().is_dir()) {
        let version = entry.file_name().to_string_lossy().to_string();
        let dir = ini_dir(&version);
        let file = dir.join(CA_INI);
        if fs::read_to_string(&file).ok().as_deref() != Some(ini.as_str()) {
            fs::create_dir_all(&dir)?;
            fs::write(&file, &ini)?;
            changed.push(version);
        }
    }
    Ok(changed)
}

/// Whether PHP `version` has Xdebug, and whether it is on.
pub fn xdebug(version: &str) -> (bool, bool) {
    let dir = paths::tool_dir("php").join(version);
    let has = if cfg!(windows) {
        dir.join("ext/php_xdebug.dll").is_file()
            && installed(version).is_ok_and(|e| e.iter().any(|x| x == "xdebug"))
    } else {
        dir.join("xdebug.so").is_file()
    };
    let ini = fs::read_to_string(ini_dir(version).join("xdebug.ini")).unwrap_or_default();
    (has, has && ini.contains("xdebug.mode=debug"))
}

/// Turn Xdebug on (step debugging on every request and CLI run, connecting to an IDE on port 9003) or off, then
/// restart that version's PHP server if the sites are running.
pub fn xdebug_set(version: &str, on: bool) -> Result<()> {
    if on && !xdebug(version).0 {
        bail!("PHP {version} doesn't have Xdebug yet: add the xdebug extension first");
    }
    let dir = ini_dir(version);
    fs::create_dir_all(&dir)?;
    // Windows' php.ini loads the DLL already (windows_write_ini); elsewhere this file is the only thing that loads it,
    // so off removes the module completely.
    let load = if cfg!(windows) {
        String::new()
    } else {
        let so = paths::tool_dir("php").join(version).join("xdebug.so");
        format!("zend_extension=\"{}\"\n", so.display())
    };
    let ini = match (on, cfg!(windows)) {
        (true, _) => format!(
            "; Written by BocaServ (Xdebug on)\n{load}xdebug.mode=debug,develop\nxdebug.start_with_request=yes\nxdebug.client_host=127.0.0.1\nxdebug.client_port=9003\nxdebug.log_level=0\n"
        ),
        (false, true) => "; Written by BocaServ (Xdebug off)\nxdebug.mode=off\n".into(),
        (false, false) => String::new(),
    };
    let file = dir.join("xdebug.ini");
    if ini.is_empty() {
        let _ = fs::remove_file(&file);
    } else {
        fs::write(&file, ini)?;
    }
    crate::sites::restart_php(version)
}

/// spc's work folder. spc's own tools break on paths with spaces (macOS's "Application Support"), so it lives in the
/// user cache folder; an older build folder inside BocaServ's data is moved there once, keeping its downloads.
fn build_dir() -> PathBuf {
    let old = paths::home().join("build");
    let Some(cache) = dirs::cache_dir().filter(|c| !c.to_string_lossy().contains(' ')) else {
        return old;
    };
    let dir = cache.join("bocaserv-build");
    if !dir.exists() && old.exists() {
        let _ = fs::create_dir_all(&cache);
        let _ = fs::rename(&old, &dir);
    }
    dir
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

/// The official PECL builds for Windows (one folder per extension, then per version).
const PECL_WINDOWS: &str = "https://downloads.php.net/~windows/pecl/releases";

/// The `href="<name>/"` folder names in a PECL directory listing.
fn listing_dirs(html: &str) -> Vec<String> {
    html.split("href=\"")
        .skip(1)
        .filter_map(|s| s.split('"').next()?.strip_suffix('/'))
        .filter(|n| !n.is_empty() && !n.starts_with('.') && !n.contains('/'))
        .map(str::to_string)
        .collect()
}

/// The PECL zip for PHP `php_version` (NTS x64): PHP 8.4+ is built with Visual Studio 2022 (vs17), 8.0–8.3 with vs16.
fn pecl_zip_name(ext: &str, ext_version: &str, php_version: &str) -> String {
    let minor: Vec<u64> = tools::version_key(php_version)
        .into_iter()
        .take(2)
        .collect();
    let vs = if minor >= vec![8, 4] { "vs17" } else { "vs16" };
    format!(
        "php_{ext}-{ext_version}-{}.{}-nts-{vs}-x64.zip",
        minor[0], minor[1]
    )
}

/// Extensions with Windows builds on PECL (whether one exists for a given PHP is checked when it is added).
fn pecl_names() -> Result<Vec<String>> {
    Ok(listing_dirs(&tools::get_text(&format!("{PECL_WINDOWS}/"))?))
}

/// Download the newest stable PECL build of `ext` for this PHP into `php_dir`: php_<ext>.dll into `ext/`,
/// any DLLs it depends on next to php.exe (where Windows looks for them).
// shortcut: PECL publishes no checksums for these zips; HTTPS from downloads.php.net only.
pub fn pecl_fetch(php_dir: &Path, php_version: &str, ext: &str) -> Result<()> {
    let base = format!("{PECL_WINDOWS}/{ext}");
    let mut versions: Vec<String> = listing_dirs(&tools::get_text(&format!("{base}/"))?)
        .into_iter()
        .filter(|v| tools::is_stable(v))
        .collect();
    versions.sort_by_key(|v| std::cmp::Reverse(tools::version_key(v)));
    for v in versions.iter().take(5) {
        let file = pecl_zip_name(ext, v, php_version);
        if !tools::get_text(&format!("{base}/{v}/"))?.contains(&file) {
            continue;
        }
        let work = paths::tmp().join(format!("pecl-{ext}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&work);
        fs::create_dir_all(&work)?;
        let zip = work.join(&file);
        tools::download(&format!("{base}/{v}/{file}"), &zip)?;
        let unpacked = work.join("files");
        tools::extract_zip(&zip, &unpacked, 0)?;
        for e in fs::read_dir(&unpacked)?.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if !name.to_lowercase().ends_with(".dll") {
                continue;
            }
            let dest = if name.starts_with("php_") {
                php_dir.join("ext").join(&name)
            } else {
                php_dir.join(&name)
            };
            fs::copy(e.path(), dest)?;
        }
        let _ = fs::remove_dir_all(&work);
        if !php_dir.join("ext").join(format!("php_{ext}.dll")).is_file() {
            bail!("the PECL build of {ext} {v} has no php_{ext}.dll");
        }
        return Ok(());
    }
    bail!("no Windows build of '{ext}' for PHP {php_version} on PECL")
}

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
        // xdebug hooks into the engine, so it loads as a zend_extension.
        let kind = if e.as_str() == "xdebug" {
            "zend_extension"
        } else {
            "extension"
        };
        ini += &format!("{kind}={e}\n");
    }
    // opcache is a zend_extension and in every build.
    ini += "zend_extension=opcache\n";
    fs::write(php_dir.join("php.ini"), ini)?;
    fs::write(php_dir.join(LIST_FILE), serde_json::to_string_pretty(&on)?)?;
    Ok(())
}

// ---- php.ini settings ----

/// The php.ini settings BocaServ lets you change per version, with the value used when you haven't.
pub const SETTINGS: [(&str, &str); 9] = [
    ("memory_limit", "512M"),
    ("upload_max_filesize", "100M"),
    ("post_max_size", "100M"),
    ("max_execution_time", "60"),
    ("max_input_time", "60"),
    ("max_input_vars", "5000"),
    ("max_file_uploads", "20"),
    ("display_errors", "On"),
    ("date.timezone", "UTC"),
];

const SETTINGS_FILE: &str = "bocaserv.ini";

/// PHP `version`'s settings: every key in `SETTINGS`, with your value or the default.
pub fn settings(version: &str) -> Vec<(String, String)> {
    let text = fs::read_to_string(ini_dir(version).join(SETTINGS_FILE)).unwrap_or_default();
    let mine: BTreeMap<&str, &str> = text
        .lines()
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.trim(), v.trim().trim_matches('"')))
        .collect();
    SETTINGS
        .iter()
        .map(|(k, d)| (k.to_string(), mine.get(k).copied().unwrap_or(d).to_string()))
        .collect()
}

/// Save PHP `version`'s settings (only the known keys, plain values) and restart its server if the sites run.
pub fn set_settings(version: &str, values: &BTreeMap<String, String>) -> Result<()> {
    php_dir(version)?;
    let mut ini = String::from("; Written by BocaServ (PHP settings). Change them in BocaServ.\n");
    for (k, v) in values {
        if !SETTINGS.iter().any(|(s, _)| s == k) {
            bail!("'{k}' is not a setting BocaServ manages");
        }
        let v = v.trim();
        if v.is_empty()
            || !v
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "_./:+-".contains(c))
        {
            bail!("'{v}' is not a valid value for {k}");
        }
        ini += &format!("{k}={v}\n");
    }
    // A post bigger than post_max_size is dropped whole, so uploads need post_max_size >= upload_max_filesize.
    let bytes = |s: &str| -> Option<u64> {
        let (n, m) = match s.to_uppercase().chars().last()? {
            'K' => (&s[..s.len() - 1], 1 << 10),
            'M' => (&s[..s.len() - 1], 1 << 20),
            'G' => (&s[..s.len() - 1], 1 << 30),
            _ => (s, 1),
        };
        n.parse::<u64>().ok().map(|n| n * m)
    };
    if let (Some(up), Some(post)) = (
        values.get("upload_max_filesize").and_then(|v| bytes(v)),
        values.get("post_max_size").and_then(|v| bytes(v)),
    ) && post < up
    {
        bail!("post_max_size must be at least upload_max_filesize, or uploads that size fail");
    }
    let dir = ini_dir(version);
    fs::create_dir_all(&dir)?;
    fs::write(dir.join(SETTINGS_FILE), ini)?;
    crate::sites::restart_php(version)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loaded_extensions_become_spc_names() {
        let list = "Core\ndate\nlibxml\nPDO\npdo_sqlite\nZend OPcache\nmbstring\nSPL\nstandard\nuri\nmbregex";
        assert_eq!(
            loaded_names(list),
            [
                "libxml",
                "pdo",
                "pdo_sqlite",
                "opcache",
                "mbstring",
                "mbregex"
            ]
        );
    }

    #[test]
    fn pecl_listing_and_zip_names() {
        let html = r#"<a href="../">..</a> <a href="6.2.0/">6.2.0/</a> <a href="6.4.0RC1/">x</a> <a href="php_redis-6.2.0-8.4-nts-vs17-x64.zip">z</a>"#;
        assert_eq!(listing_dirs(html), ["6.2.0", "6.4.0RC1"]);
        assert_eq!(
            pecl_zip_name("redis", "6.3.0", "8.4.23"),
            "php_redis-6.3.0-8.4-nts-vs17-x64.zip"
        );
        assert_eq!(
            pecl_zip_name("xdebug", "3.4.0", "8.3.30"),
            "php_xdebug-3.4.0-8.3-nts-vs16-x64.zip"
        );
    }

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
