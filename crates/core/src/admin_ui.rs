//! Database admin web apps (Adminer, phpMyAdmin): installed like any tool, then served as a PHP site at
//! https://adminer.test / https://phpmyadmin.test and set up for BocaServ's passwordless local databases.

use std::fs;
use std::path::Path;

use anyhow::Result;

use crate::paths;
use crate::sites::{self, Driver};
use crate::tools::Tool;

/// Files BocaServ adds to a freshly unpacked app in `staging` (it will live at `dest`).
pub(crate) fn prepare(tool: Tool, staging: &Path, _dest: &Path) -> Result<()> {
    match tool {
        Tool::Adminer => fs::write(staging.join("index.php"), ADMINER_INDEX)?,
        _ => {
            fs::create_dir_all(staging.join("tmp"))?;
            let toml = paths::home().join("sites.toml");
            fs::write(
                staging.join("config.inc.php"),
                PMA_CONFIG.replace(
                    "{SITES_TOML}",
                    &toml.display().to_string().replace('\'', "\\'"),
                ),
            )?
        }
    }
    Ok(())
}

/// The site name for `tool`: its own name, unless one of your sites already uses it.
fn site_name(tool: Tool) -> Result<String> {
    let taken = sites::list()?
        .into_iter()
        .any(|s| s.name == tool.name() && !s.path.starts_with(app_dir(tool)));
    Ok(if taken {
        format!("{}-boca", tool.name())
    } else {
        tool.name().to_string()
    })
}

/// Serve the installed app at https://<name>.test.
pub(crate) fn serve(tool: Tool, dest: &Path) -> Result<()> {
    let name = site_name(tool)?;
    sites::link(dest, Some(&name), Some(Driver::Php))?;
    Ok(())
}

/// Stop serving `tool`'s site (before it is uninstalled).
pub(crate) fn unserve(tool: Tool) -> Result<()> {
    let dir = app_dir(tool);
    for s in sites::list()?
        .into_iter()
        .filter(|s| s.path.starts_with(&dir))
    {
        sites::unlink(&s.name)?;
    }
    Ok(())
}

/// The address `tool` is served at, when it is installed.
pub fn url(tool: Tool) -> Result<Option<String>> {
    let dir = app_dir(tool);
    Ok(sites::list()?
        .into_iter()
        .find(|s| s.path.starts_with(&dir))
        .map(|s| s.url))
}

/// Adminer refuses empty passwords; BocaServ's MySQL, MariaDB and PostgreSQL have none (local only).
const ADMINER_INDEX: &str = r#"<?php
// Written by BocaServ: lets Adminer sign in to BocaServ's local databases, which have no password.
function adminer_object() {
    class BocaServAdminer extends \Adminer\Adminer {
        function login($login, $password) { return true; }
        function loginFormField($name, $heading, $value) {
            if ($name == 'server') $value = str_replace("value=''", "value='127.0.0.1'", $value);
            if ($name == 'username') $value = str_replace('value=""', 'value="root"', $value);
            return $heading . $value . "\n";
        }
    }
    return new BocaServAdminer;
}
include __DIR__ . '/adminer.php';
"#;

/// phpMyAdmin for MySQL and MariaDB on the ports BocaServ is set to (read on every request). Its sign-in page
/// accepts an empty password (BocaServ's databases: root, no password) as well as yours.
const PMA_CONFIG: &str = r#"<?php
// Written by BocaServ. Local development only: allows root without a password.
$toml = @file_get_contents('{SITES_TOML}') ?: '';
$port = function ($key, $default) use ($toml) {
    return preg_match('/^' . $key . ' = (\d+)/m', $toml, $m) ? $m[1] : $default;
};
$secret = __DIR__ . '/tmp/blowfish';
if (!is_file($secret)) file_put_contents($secret, random_bytes(32));
$cfg['blowfish_secret'] = file_get_contents($secret);
$cfg['TempDir'] = __DIR__ . '/tmp';
$cfg['VersionCheck'] = false;
$i = 0;
foreach ([['MySQL', 'mysql_port', 3306], ['MariaDB', 'mariadb_port', 3307]] as [$label, $key, $default]) {
    $i++;
    $cfg['Servers'][$i] = [
        'verbose' => $label, 'host' => '127.0.0.1', 'port' => $port($key, $default),
        'auth_type' => 'cookie', 'AllowNoPassword' => true,
    ];
}
"#;

/// `<home>/tools/<tool>` as site paths spell it (resolved, like /tmp -> /private/tmp on macOS).
fn app_dir(tool: Tool) -> std::path::PathBuf {
    let dir = paths::tool_dir(tool.name());
    paths::canonical(&dir).unwrap_or(dir)
}
