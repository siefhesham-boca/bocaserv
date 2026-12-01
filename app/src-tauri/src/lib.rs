//! The desktop app: Tauri commands over bocaserv-core. Slow work (downloads, builds, admin prompts)
//! runs on a blocking thread so the window stays responsive.

use std::collections::BTreeMap;
use std::path::PathBuf;

use bocaserv_core::tools::{self, Tool};
use bocaserv_core::{doctor, env, php_ext, services, sites, versions};

type Res<T> = Result<T, String>;

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> anyhow::Result<T> + Send + 'static,
) -> Res<T> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| format!("{e:#}"))
}

fn exe() -> anyhow::Result<PathBuf> {
    Ok(std::env::current_exe()?)
}

#[tauri::command]
fn platform() -> bocaserv_core::Platform {
    bocaserv_core::platform()
}

#[tauri::command]
async fn doctor_checks() -> Res<Vec<doctor::Check>> {
    blocking(|| Ok(doctor::checks())).await
}

#[tauri::command]
async fn doctor_fix() -> Res<Vec<String>> {
    blocking(|| doctor::fix_all(&exe()?)).await
}

#[tauri::command]
async fn tools_installed() -> Res<BTreeMap<String, Vec<String>>> {
    blocking(|| {
        Tool::ALL
            .iter()
            .map(|t| Ok((t.name().to_string(), tools::installed(*t)?)))
            .collect()
    })
    .await
}

#[tauri::command]
async fn tools_available(tool: Tool) -> Res<Vec<String>> {
    blocking(move || tools::available(tool)).await
}

#[tauri::command]
async fn tool_install(tool: Tool, spec: String) -> Res<String> {
    blocking(move || tools::install(tool, &spec)).await
}

#[tauri::command]
async fn tool_install_file(tool: Tool, path: PathBuf) -> Res<String> {
    blocking(move || tools::install_from_file(tool, &path)).await
}

#[tauri::command]
async fn tool_uninstall(tool: Tool, version: String) -> Res<()> {
    blocking(move || tools::uninstall(tool, &version)).await
}

#[tauri::command]
async fn tool_default(tool: Tool, spec: String) -> Res<()> {
    blocking(move || versions::pin(tool, &spec, None).map(|_| ())).await
}

#[tauri::command]
async fn php_ext_installed(version: String) -> Res<Vec<String>> {
    blocking(move || php_ext::installed(&version)).await
}

#[tauri::command]
async fn php_ext_available() -> Res<Vec<String>> {
    blocking(php_ext::available).await
}

/// Rebuild a PHP version with exactly `exts` (minutes). Returns the version built.
#[tauri::command]
async fn php_ext_set(version: String, exts: Vec<String>) -> Res<String> {
    blocking(move || php_ext::rebuild(&version, &exts)).await
}

#[tauri::command]
async fn sites_list() -> Res<Vec<sites::Site>> {
    blocking(sites::list).await
}

#[tauri::command]
fn sites_running() -> bool {
    sites::is_running()
}

#[tauri::command]
async fn sites_start() -> Res<()> {
    blocking(|| sites::start().map(|_| ())).await
}

#[tauri::command]
async fn sites_stop() -> Res<()> {
    blocking(sites::stop).await
}

/// Link a folder and point its .env at the new URL. Returns the .env changes.
#[tauri::command]
async fn site_link(path: PathBuf, name: Option<String>) -> Res<Vec<env::Change>> {
    blocking(move || {
        let name = sites::link(&path, name.as_deref())?;
        let site = sites::list()?.into_iter().find(|s| s.name == name);
        match site {
            Some(s) => env::sync(&path, &s.url, &[], false),
            None => Ok(vec![]),
        }
    })
    .await
}

#[tauri::command]
async fn site_unlink(name: String) -> Res<()> {
    blocking(move || sites::unlink(&name)).await
}

#[tauri::command]
async fn site_env(
    path: PathBuf,
    url: String,
    db: Option<Tool>,
    mail: bool,
    dry_run: bool,
) -> Res<Vec<env::Change>> {
    blocking(move || env::sync(&path, &url, &services::env_pairs(db, mail)?, dry_run)).await
}

#[tauri::command]
async fn services_status() -> Res<Vec<services::Status>> {
    blocking(services::status).await
}

#[tauri::command]
async fn service_start(tool: Tool) -> Res<()> {
    blocking(move || services::start(tool)).await
}

#[tauri::command]
async fn service_stop(tool: Tool) -> Res<()> {
    blocking(move || services::stop(tool)).await
}

#[tauri::command]
async fn site_pin_php(path: PathBuf, spec: String) -> Res<()> {
    blocking(move || {
        versions::pin(Tool::Php, &spec, Some(&path))?;
        if sites::is_running() {
            sites::start()?;
        }
        Ok(())
    })
    .await
}

#[tauri::command]
async fn park(path: PathBuf) -> Res<()> {
    blocking(move || sites::park(&path)).await
}

#[tauri::command]
async fn unpark(path: PathBuf) -> Res<()> {
    blocking(move || sites::unpark(&path)).await
}

#[tauri::command]
async fn config_get() -> Res<sites::Config> {
    blocking(sites::load).await
}

#[tauri::command]
async fn config_set(key: String, value: String) -> Res<()> {
    blocking(move || sites::set(&key, &value)).await
}

#[tauri::command]
fn data_dir() -> String {
    bocaserv_core::paths::home().display().to_string()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            platform,
            doctor_checks,
            doctor_fix,
            tools_installed,
            tools_available,
            tool_install,
            tool_install_file,
            tool_uninstall,
            tool_default,
            php_ext_installed,
            php_ext_available,
            php_ext_set,
            sites_list,
            sites_running,
            sites_start,
            sites_stop,
            site_link,
            site_unlink,
            site_env,
            services_status,
            service_start,
            service_stop,
            site_pin_php,
            park,
            unpark,
            config_get,
            config_set,
            data_dir,
        ])
        .run(tauri::generate_context!())
        .expect("error while running BocaServ");
}
