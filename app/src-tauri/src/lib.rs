//! The desktop app: Tauri commands over bocaserv-core. Slow work (downloads, builds, admin prompts)
//! runs on a blocking thread so the window stays responsive.

use std::collections::BTreeMap;
use std::path::PathBuf;

use bocaserv_core::tools::{self, Tool};
use bocaserv_core::{db, doctor, env, php_ext, services, sites, versions, workers};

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
    blocking(move || {
        let v = tools::install(tool, &spec)?;
        bocaserv_core::shims::ensure_if_needed(&exe()?)?;
        Ok(v)
    })
    .await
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
async fn db_list(engine: Tool) -> Res<Vec<String>> {
    blocking(move || db::databases(engine)).await
}

/// `action` is "create" or "drop".
#[tauri::command]
async fn db_admin(engine: Tool, action: String, name: String) -> Res<()> {
    blocking(move || match action.as_str() {
        "create" | "drop" => db::admin(engine, &action, &name),
        _ => Err(anyhow::anyhow!("unknown action {action}")),
    })
    .await
}

/// Export to / import from a file the user picked in a save/open dialog.
#[tauri::command]
async fn db_export(engine: Tool, name: String, path: PathBuf) -> Res<()> {
    blocking(move || db::export(engine, &name, &path)).await
}

#[tauri::command]
async fn db_import(engine: Tool, name: String, path: PathBuf) -> Res<()> {
    blocking(move || db::import(engine, &name, &path)).await
}

#[tauri::command]
async fn db_snapshot(engine: Tool, name: String) -> Res<String> {
    blocking(move || db::snapshot(engine, &name)).await
}

#[tauri::command]
async fn db_snapshots(engine: Tool, name: String) -> Res<Vec<String>> {
    blocking(move || db::snapshots(engine, &name)).await
}

#[tauri::command]
async fn db_restore(engine: Tool, name: String, id: String) -> Res<()> {
    blocking(move || db::restore(engine, &name, &id)).await
}

/// The https://….test address of an installed admin app (Adminer, phpMyAdmin).
#[tauri::command]
async fn tool_url(tool: Tool) -> Res<Option<String>> {
    blocking(move || bocaserv_core::admin_ui::url(tool)).await
}

/// Whether a PHP version has Xdebug, and whether it is on.
#[tauri::command]
fn php_xdebug(version: String) -> (bool, bool) {
    php_ext::xdebug(&version)
}

/// Turn Xdebug on or off; turning it on adds it first (a rebuild, minutes) if needed. Returns the PHP version,
/// which a rebuild can move to a newer patch.
#[tauri::command]
async fn php_xdebug_set(version: String, on: bool) -> Res<String> {
    blocking(move || {
        let v = if on && !php_ext::xdebug(&version).0 {
            php_ext::add(&version, &["xdebug".into()])?
        } else {
            version
        };
        php_ext::xdebug_set(&v, on)?;
        Ok(v)
    })
    .await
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
async fn site_link(
    path: PathBuf,
    name: Option<String>,
    kind: Option<String>,
) -> Res<Vec<env::Change>> {
    blocking(move || {
        let kind = kind.map(|k| k.parse()).transpose()?;
        let name = sites::link(&path, name.as_deref(), kind)?;
        let site = sites::list()?.into_iter().find(|s| s.name == name);
        match site {
            Some(s) => env::sync(&path, &s.url, &[], false),
            None => Ok(vec![]),
        }
    })
    .await
}

#[tauri::command]
async fn site_new_laravel(parent: PathBuf, name: String) -> Res<Vec<env::Change>> {
    blocking(move || {
        let dir = sites::new_laravel(&parent, &name)?;
        let site = sites::list()?.into_iter().find(|s| s.path == dir);
        match site {
            Some(s) => env::sync(&dir, &s.url, &[], false),
            None => Ok(vec![]),
        }
    })
    .await
}

#[tauri::command]
async fn site_proxy(name: String, target: String) -> Res<String> {
    blocking(move || {
        let name = sites::proxy(&name, &target)?;
        if sites::is_running() {
            sites::start()?;
        }
        Ok(name)
    })
    .await
}

#[tauri::command]
async fn site_unlink(name: String) -> Res<()> {
    blocking(move || sites::unlink(&name)).await
}

#[tauri::command]
async fn site_workers(name: String) -> Res<Vec<workers::Status>> {
    blocking(move || workers::status(&name)).await
}

#[tauri::command]
async fn site_worker_set(name: String, worker: workers::Worker, on: bool) -> Res<()> {
    blocking(move || workers::set(&name, worker, on)).await
}

#[tauri::command]
async fn site_workers_restart(name: String) -> Res<()> {
    blocking(move || workers::restart(&name)).await
}

/// The labels of a site's logs, newest Laravel log first.
#[tauri::command]
async fn site_logs(name: String) -> Res<Vec<String>> {
    blocking(move || Ok(workers::logs(&name)?.into_iter().map(|(l, _)| l).collect())).await
}

/// The end of one of a site's logs, picked by label (never an arbitrary path from the window).
#[tauri::command]
async fn site_log(name: String, label: String) -> Res<String> {
    blocking(move || {
        let (_, path) = workers::logs(&name)?
            .into_iter()
            .find(|(l, _)| *l == label)
            .ok_or_else(|| anyhow::anyhow!("{name} has no log called {label}"))?;
        workers::tail(&path, 64 * 1024)
    })
    .await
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
async fn service_env(tool: Tool) -> Res<Vec<(String, String)>> {
    blocking(move || {
        Ok(services::laravel_env(tool)?
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect())
    })
    .await
}

/// Write `tool`'s connection settings into the .env of the project at `path` (served at `url`).
#[tauri::command]
async fn service_env_apply(path: PathBuf, url: String, tool: Tool) -> Res<Vec<env::Change>> {
    blocking(move || env::sync(&path, &url, &services::laravel_env(tool)?, false)).await
}

#[tauri::command]
async fn db_open_heidisql(engine: Tool) -> Res<()> {
    blocking(move || {
        bocaserv_core::db::open_heidisql(&bocaserv_core::db::Target {
            engine,
            database: None,
        })
    })
    .await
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
        // Chosen inside BocaServ, like `valet isolate`: no file is written into the project.
        versions::isolate(Tool::Php, Some(&spec), &path)?;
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
            php_xdebug,
            php_xdebug_set,
            tool_url,
            db_list,
            db_admin,
            db_export,
            db_import,
            db_snapshot,
            db_snapshots,
            db_restore,
            sites_list,
            sites_running,
            sites_start,
            sites_stop,
            site_link,
            site_unlink,
            site_workers,
            site_worker_set,
            site_workers_restart,
            site_logs,
            site_log,
            site_proxy,
            site_new_laravel,
            service_env,
            service_env_apply,
            site_env,
            db_open_heidisql,
            services_status,
            service_start,
            service_stop,
            site_pin_php,
            park,
            unpark,
            config_get,
            config_set,
            data_dir,
            start_all,
            stop_all,
        ])
        .setup(|app| {
            tray(app)?;
            app_menu(app)?;
            // Every download reports its progress to the window as [file, bytes so far, total bytes].
            let handle = app.handle().clone();
            tools::on_progress(Box::new(move |file, done, total| {
                use tauri::Emitter;
                let _ = handle.emit("download-progress", (file.to_string(), done, total));
            }));
            // Keep php/composer/node/npm/npx working in terminals without any manual step.
            if let Ok(exe) = exe() {
                let _ = bocaserv_core::shims::ensure_if_needed(&exe);
            }
            Ok(())
        })
        // Closing the window keeps BocaServ in the menu bar, like other local-server apps; Quit is in the tray menu.
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running BocaServ");
}

/// Start the web server and every installed service.
fn start_everything() -> anyhow::Result<()> {
    sites::start()?;
    for s in services::status()? {
        if s.version.is_some() && !s.running {
            services::start(s.tool)?;
        }
    }
    Ok(())
}

fn stop_everything() -> anyhow::Result<()> {
    sites::stop()?;
    services::stop_all()
}

#[tauri::command]
async fn start_all() -> Res<()> {
    blocking(start_everything).await
}

#[tauri::command]
async fn stop_all() -> Res<()> {
    blocking(stop_everything).await
}

/// Menu-bar icon: open the window, start/stop everything, quit.
fn tray(app: &tauri::App) -> tauri::Result<()> {
    use tauri::menu::{MenuBuilder, MenuItemBuilder, PredefinedMenuItem};
    use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
    use tauri::{Emitter, Manager};

    let show = |app: &tauri::AppHandle| {
        if let Some(w) = app.get_webview_window("main") {
            let _ = w.unminimize();
            let _ = w.show();
            let _ = w.set_focus();
        }
    };
    let menu = MenuBuilder::new(app)
        .items(&[
            &MenuItemBuilder::with_id("open", "Open BocaServ").build(app)?,
            &PredefinedMenuItem::separator(app)?,
            &MenuItemBuilder::with_id("start", "Start everything").build(app)?,
            &MenuItemBuilder::with_id("stop", "Stop everything").build(app)?,
            &PredefinedMenuItem::separator(app)?,
            &MenuItemBuilder::with_id("quit", "Quit BocaServ").build(app)?,
        ])
        .build()?;
    let mut builder = TrayIconBuilder::with_id("main")
        .menu(&menu)
        .show_menu_on_left_click(true)
        .tooltip("BocaServ")
        .on_menu_event(move |app, event| match event.id().as_ref() {
            "open" => show(app),
            id @ ("start" | "stop") => {
                let (app, start) = (app.clone(), id == "start");
                std::thread::spawn(move || {
                    let result = if start {
                        start_everything()
                    } else {
                        stop_everything()
                    };
                    // The window refreshes on this event; errors are shown there.
                    let _ = app.emit("state-changed", result.err().map(|e| format!("{e:#}")));
                });
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(move |tray, event| {
            if let TrayIconEvent::DoubleClick {
                button: MouseButton::Left,
                ..
            }
            | TrayIconEvent::Click {
                button: MouseButton::Right,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

/// The menu bar: the usual app, Edit and Window menus, plus Help → "About BocaServ", which opens the About page
/// (macOS's own About panel can't show the author or project details).
fn app_menu(app: &tauri::App) -> tauri::Result<()> {
    use tauri::menu::{MenuBuilder, SubmenuBuilder};
    use tauri::{Emitter, Manager};

    let about_label = "About BocaServ";
    let app_sub = SubmenuBuilder::new(app, "BocaServ")
        .text("about", about_label)
        .separator()
        .hide()
        .hide_others()
        .show_all()
        .separator()
        .quit()
        .build()?;
    let edit = SubmenuBuilder::new(app, "Edit")
        .undo()
        .redo()
        .separator()
        .cut()
        .copy()
        .paste()
        .select_all()
        .build()?;
    let window = SubmenuBuilder::new(app, "Window")
        .minimize()
        .maximize()
        .separator()
        .close_window()
        .build()?;
    let help = SubmenuBuilder::new(app, "Help")
        .text("about-help", about_label)
        .build()?;
    let menu = MenuBuilder::new(app)
        .items(&[&app_sub, &edit, &window, &help])
        .build()?;
    app.set_menu(menu)?;
    app.on_menu_event(|app, event| {
        if matches!(event.id().as_ref(), "about" | "about-help") {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.show();
                let _ = w.set_focus();
            }
            let _ = app.emit("open-about", ());
        }
    });
    Ok(())
}
