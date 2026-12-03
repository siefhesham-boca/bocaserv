use anyhow::Result;
use bocaserv_core::tools::{self, Tool};
use bocaserv_core::{
    autopilot, db, dns, doctor, env, mcp, pg_ext, php_ext, privileged, services, share, shims,
    sites, versions, workers,
};
use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "boca", version = bocaserv_core::VERSION, about = "BocaServ local development environment")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Check what BocaServ needs; with --fix, install what is missing (asks for your password once if needed)
    Doctor {
        #[arg(long)]
        fix: bool,
    },
    /// Show the detected OS, architecture and data folder
    Info,
    /// Install a tool version: `boca install php 8.4`, `boca install node 22`, `boca install caddy`
    Install {
        tool: Tool,
        #[arg(default_value = "latest")]
        version: String,
        /// Install from a file you downloaded (MySQL: the macOS TAR archive from dev.mysql.com)
        #[arg(long)]
        file: Option<std::path::PathBuf>,
    },
    /// Remove an installed tool version (exact version, see `boca list`)
    Uninstall { tool: Tool, version: String },
    /// List installed versions, or with --available the versions you can install
    List {
        tool: Option<Tool>,
        #[arg(long)]
        available: bool,
    },
    /// Pin a tool version for this project (writes .bocaserv.toml), or with --global the default
    Use {
        tool: Tool,
        version: String,
        #[arg(long)]
        global: bool,
    },
    /// Show which version of a tool this folder uses, and why
    Which { tool: Tool },
    /// Create the php/composer/node/npm/npx shims and show how to add them to PATH
    Shims,
    /// Serve every project folder inside PATH (default: current folder) as <folder>.test
    Park { path: Option<std::path::PathBuf> },
    /// Stop serving the projects inside PATH (default: current folder)
    Unpark { path: Option<std::path::PathBuf> },
    /// Serve the current folder as <name>.test (default: the folder name). The type is detected unless you pass --type
    /// laravel, php, static or node (a Node app BocaServ runs with `npm run dev`/`start` and serves over HTTPS)
    Link {
        name: Option<String>,
        #[arg(long = "type")]
        kind: Option<sites::Driver>,
    },
    /// Point this project's .env (APP_URL, ASSET_URL, SESSION_DOMAIN, …) at its BocaServ URL
    Env {
        /// Only show what would change
        #[arg(long)]
        dry_run: bool,
        /// Also point DB_* (mysql, postgres) or REDIS_* (redis) at a BocaServ service
        #[arg(long)]
        db: Option<Tool>,
        /// Also point MAIL_* at Mailpit
        #[arg(long)]
        mail: bool,
    },
    /// Run SQL on a BocaServ MySQL/PostgreSQL. With no options: an interactive shell on this project's database
    /// (from .env). `boca db -e "select 1"`, `boca db < dump.sql`, `boca db list|create|drop|dump|heidisql`
    Db {
        /// mysql or postgres (default: DB_CONNECTION in .env, else mysql)
        #[arg(long)]
        engine: Option<Tool>,
        /// Database name (default: DB_DATABASE in .env)
        #[arg(long, short = 'd')]
        database: Option<String>,
        /// Run one statement and print the result
        #[arg(long, short = 'e')]
        execute: Option<String>,
        #[command(subcommand)]
        action: Option<DbAction>,
    },
    /// Show MySQL, PostgreSQL, Redis and Mailpit: version, port, running or not
    Services,
    /// Start, stop or restart a service: `boca service start mysql`
    Service { action: String, tool: Tool },
    /// Create a new Laravel project in the current folder and serve it: `boca new laravel shop`
    New {
        /// Only "laravel" for now
        kind: String,
        name: String,
    },
    /// Serve https://<name>.test by forwarding to a server on this machine: `boca proxy api 127.0.0.1:3000`
    Proxy { name: String, target: String },
    /// Choose a tool version for this project inside BocaServ (no file in the project); `--remove` goes back to what the project asks for
    Isolate {
        tool: Tool,
        version: Option<String>,
        #[arg(long)]
        remove: bool,
    },
    /// Share a site on a public https address through Expose (expose.dev): `boca share shop`;
    /// with no site, list what is shared; `--token <token>` saves your Expose token first
    Share {
        site: Option<String>,
        /// A reserved Expose subdomain (Expose Pro)
        #[arg(long)]
        subdomain: Option<String>,
        /// Your Expose token, from expose.dev/dashboard
        #[arg(long)]
        token: Option<String>,
    },
    /// Stop sharing a site
    Unshare { site: String },
    /// Stop serving a linked site or proxy
    Unlink { name: String },
    /// Laravel background processes of a site: `boca worker shop queue on`; with no worker, list them;
    /// `boca worker shop restart` restarts the running ones (queue workers keep old code loaded)
    Worker {
        site: String,
        /// queue, schedule, horizon, reverb, or restart
        worker: Option<String>,
        /// on or off
        state: Option<String>,
    },
    /// MCP servers for Claude Code, Codex and Cursor: `boca mcp` lists them and what is connected where;
    /// `boca mcp add github --to claude,codex`, `boca mcp add database --to claude --site shop`,
    /// `boca mcp add laravel-boost --to project --site shop`, `--key BRAVE_API_KEY=…` for servers that need one,
    /// `boca mcp remove github --from claude` (`--site shop` for a project)
    Mcp {
        /// add or remove
        action: Option<String>,
        /// The server: its catalog id for add, its connected name for remove
        id: Option<String>,
        /// Where to add it: claude, codex, cursor, project (comma-separated)
        #[arg(long, value_delimiter = ',')]
        to: Vec<String>,
        /// Where to remove it from
        #[arg(long)]
        from: Option<String>,
        /// A BocaServ site (Laravel Boost, project files, and the project target)
        #[arg(long)]
        site: Option<String>,
        /// NAME=value for a key the server needs (saved for next time)
        #[arg(long = "key")]
        keys: Vec<String>,
    },
    /// Work your Linear issues with Claude Code or Codex: `boca autopilot` lists issues and runs;
    /// `boca autopilot queue ENG-12`, `stop ENG-12`, `log ENG-12`, `timemator ENG-12` (settings are in the app)
    Autopilot {
        /// queue, stop, log or timemator
        action: Option<String>,
        /// The Linear issue key
        id: Option<String>,
    },
    /// A Laravel site's queue: pending jobs and failed jobs; `boca queue shop retry <id|all>`,
    /// `boca queue shop forget <id|all>`, `boca queue shop clear <queue>`
    Queue {
        site: String,
        /// retry, forget or clear
        action: Option<String>,
        /// A failed job's id, "all", or (for clear) a queue name
        target: Option<String>,
    },
    /// System usage, the busiest processes (BocaServ's marked) and the AI coding CLIs on this machine
    Monitor {
        /// How many processes to list
        #[arg(long, default_value_t = 10)]
        top: usize,
    },
    /// Print the end of a site's logs (Laravel log, workers, PHP, web server); `--file` picks one by label
    Logs {
        site: String,
        #[arg(long)]
        file: Option<String>,
        /// How much to print, in KB
        #[arg(long, default_value_t = 16)]
        kb: u64,
    },
    /// List sites with their URL, type and PHP version
    Sites,
    /// Start (or refresh) the web server and PHP pools
    Start,
    /// Stop the web server and PHP pools
    Stop,
    /// Restart the web server and PHP pools
    Restart,
    /// One-time admin setup (asks for your password): .test DNS and trusting BocaServ's HTTPS certificate
    Setup {
        /// Remove what setup installed
        #[arg(long)]
        undo: bool,
        /// Only print what would run as admin
        #[arg(long)]
        dry_run: bool,
    },
    /// Change a setting: tld, http-port, https-port
    Config { key: String, value: String },
    /// PHP-specific commands
    Php {
        #[command(subcommand)]
        command: PhpCommand,
    },
    /// PostgreSQL-specific commands
    Postgres {
        #[command(subcommand)]
        command: PgCommand,
    },
}

#[derive(Subcommand)]
enum PgCommand {
    /// Add extensions that PostgreSQL doesn't ship, like PostGIS
    Ext {
        #[command(subcommand)]
        command: PgExtCommand,
    },
}

#[derive(Subcommand)]
enum PgExtCommand {
    /// Extensions BocaServ has added to an installed PostgreSQL version
    List {
        /// PostgreSQL version, e.g. 18 (default: newest installed)
        #[arg(long)]
        postgres: Option<String>,
    },
    /// Extensions BocaServ can add
    Available,
    /// Add extensions: `boca postgres ext add postgis` (Windows: official bundle; elsewhere built from source)
    Add {
        #[arg(required = true)]
        names: Vec<String>,
        #[arg(long)]
        postgres: Option<String>,
    },
}

#[derive(Subcommand)]
enum DbAction {
    /// List databases
    List,
    /// Create a database
    Create { name: String },
    /// Delete a database and all its data
    Drop {
        name: String,
        /// Confirm: the data cannot be recovered
        #[arg(long)]
        yes: bool,
    },
    /// Write a SQL dump of a database to stdout: `boca db dump shop > shop.sql`
    Dump { name: String },
    /// Save a snapshot of a database (kept in BocaServ's folder)
    Snapshot { name: String },
    /// List a database's snapshots, newest first
    Snapshots { name: String },
    /// Replace a database with a snapshot (default: the newest)
    Restore {
        name: String,
        id: Option<String>,
        #[arg(long)]
        yes: bool,
    },
    /// Save MySQL's or MariaDB's root password, when root has one (data from another tool): asked without echo
    Password,
    /// Open the database in HeidiSQL
    Heidisql,
}

#[derive(Subcommand)]
enum PhpCommand {
    /// Manage the extensions compiled into an installed PHP version
    Ext {
        #[command(subcommand)]
        command: ExtCommand,
    },
    /// php.ini settings of a version: `boca php settings upload_max_filesize=200M post_max_size=200M`;
    /// with none, show them
    Settings {
        values: Vec<String>,
        #[arg(long)]
        php: Option<String>,
    },
    /// Xdebug step debugging (IDE on port 9003): `boca php xdebug on`; with no state, show it.
    /// The first time, add it with `boca php ext add xdebug`
    Xdebug {
        /// on or off
        state: Option<String>,
        #[arg(long)]
        php: Option<String>,
    },
}

#[derive(Subcommand)]
enum ExtCommand {
    /// Extensions in an installed PHP version
    List {
        /// PHP version, e.g. 8.4 (default: newest installed)
        #[arg(long)]
        php: Option<String>,
    },
    /// Extensions a custom build can include
    Available,
    /// Add extensions and rebuild that PHP version (takes minutes)
    Add {
        #[arg(required = true)]
        names: Vec<String>,
        #[arg(long)]
        php: Option<String>,
    },
    /// Remove extensions and rebuild that PHP version (takes minutes)
    Remove {
        #[arg(required = true)]
        names: Vec<String>,
        #[arg(long)]
        php: Option<String>,
    },
}

fn main() {
    // Shim (php, node, …), DNS responder or admin helper: handled by the core.
    if let Some(code) = bocaserv_core::multicall() {
        std::process::exit(code);
    }
    // Downloads show one updating line on the terminal: "  file  45%  74.1/165.4 MB".
    if std::io::IsTerminal::is_terminal(&std::io::stderr()) {
        bocaserv_core::tools::on_progress(Box::new(|file, done, total| {
            let mb = |n: u64| n as f64 / 1_048_576.0;
            match total {
                Some(t) if t > 0 => eprint!(
                    "\r  {file}  {:>3}%  {:.1}/{:.1} MB ",
                    done * 100 / t,
                    mb(done),
                    mb(t)
                ),
                _ => eprint!("\r  {file}  {:.1} MB ", mb(done)),
            }
            if total == Some(done) {
                eprintln!();
            }
        }));
    }
    if let Err(e) = run(Cli::parse().command) {
        eprintln!("error: {e:#}");
        std::process::exit(1);
    }
}

fn run(command: Command) -> Result<()> {
    match command {
        Command::Doctor { fix } => {
            let checks = doctor::checks();
            print_checks(&checks);
            if fix {
                println!(
                    "Fixing (this can take a few minutes; you may be asked for your password)…"
                );
                for line in doctor::fix_all(&std::env::current_exe()?)? {
                    println!("{line}");
                }
                println!();
                print_checks(&doctor::checks());
            }
        }
        Command::Info => {
            let p = bocaserv_core::platform();
            println!(
                "BocaServ {}\nOS:   {}\nArch: {}\nData: {}",
                bocaserv_core::VERSION,
                p.os,
                p.arch,
                bocaserv_core::paths::home().display()
            );
        }
        Command::Install {
            tool,
            version,
            file,
        } => {
            if let Some(file) = file {
                println!(
                    "{tool} {} installed",
                    tools::install_from_file(tool, &file)?
                );
                return Ok(());
            }
            println!("Installing {tool} {version}…");
            let v = tools::install(tool, &version)?;
            for where_ in shims::ensure_if_needed(&std::env::current_exe()?)? {
                println!(
                    "php, composer, node, npm and npx added to {where_} (open a new terminal)"
                );
            }
            println!("{tool} {v} installed");
        }
        Command::Uninstall { tool, version } => {
            tools::uninstall(tool, &version)?;
            println!("{tool} {version} removed");
        }
        Command::List { tool, available } => {
            let list: Vec<Tool> = tool.map_or(Tool::ALL.to_vec(), |t| vec![t]);
            for t in list {
                let versions = if available {
                    tools::available(t)?
                } else {
                    tools::installed(t)?
                };
                let shown = if versions.is_empty() {
                    "-".to_string()
                } else {
                    versions.join(", ")
                };
                println!("{t:<9} {shown}");
            }
        }
        Command::Use {
            tool,
            version,
            global,
        } => {
            let cwd = std::env::current_dir()?;
            let file = versions::pin(tool, &version, (!global).then_some(cwd.as_path()))?;
            let v = versions::resolve(tool, &cwd)?;
            println!(
                "{tool} {version} pinned in {} (this folder now uses {})",
                file.display(),
                v.version
            );
        }
        Command::Which { tool } => {
            let v = versions::resolve(tool, &std::env::current_dir()?)?;
            println!("{tool} {} (from {})", v.version, v.source);
        }
        Command::Park { path } => {
            let dir = path.unwrap_or(std::env::current_dir()?);
            sites::park(&dir)?;
            println!("Parked {}", dir.display());
            print_sites()?;
        }
        Command::Unpark { path } => {
            let dir = path.unwrap_or(std::env::current_dir()?);
            sites::unpark(&dir)?;
            println!("Unparked {}", dir.display());
        }
        Command::Link { name, kind } => {
            let name = sites::link(&std::env::current_dir()?, name.as_deref(), kind)?;
            println!("Linked {name}");
            sync_env(false, None, false)?;
            print_sites()?;
        }
        Command::Env { dry_run, db, mail } => sync_env(dry_run, db, mail)?,
        Command::Db {
            engine,
            database,
            execute,
            action,
        } => {
            let t = db::target(&std::env::current_dir()?, engine, database)?;
            let mut cmd = match (&action, &execute) {
                (Some(DbAction::List), _) => db::execute(
                    &db::Target {
                        database: None,
                        ..t.clone()
                    },
                    &db::admin_sql(t.engine, "list", None)?,
                )?,
                (Some(DbAction::Create { name }), _) => db::execute(
                    &db::Target {
                        database: None,
                        ..t.clone()
                    },
                    &db::admin_sql(t.engine, "create", Some(name))?,
                )?,
                (Some(DbAction::Drop { name, yes }), _) => {
                    if !yes {
                        anyhow::bail!(
                            "this deletes {name} and all its data; run again with --yes to confirm"
                        );
                    }
                    db::execute(
                        &db::Target {
                            database: None,
                            ..t.clone()
                        },
                        &db::admin_sql(t.engine, "drop", Some(name))?,
                    )?
                }
                (Some(DbAction::Dump { name }), _) => db::dump(t.engine, name)?,
                (Some(DbAction::Snapshot { name }), _) => {
                    println!("Snapshot {} of {name} saved", db::snapshot(t.engine, name)?);
                    return Ok(());
                }
                (Some(DbAction::Snapshots { name }), _) => {
                    for id in db::snapshots(t.engine, name)? {
                        println!("{id}");
                    }
                    return Ok(());
                }
                (Some(DbAction::Restore { name, id, yes }), _) => {
                    let id = match id {
                        Some(id) => id.clone(),
                        None => db::snapshots(t.engine, name)?
                            .into_iter()
                            .next()
                            .ok_or_else(|| anyhow::anyhow!("{name} has no snapshots"))?,
                    };
                    if !yes {
                        anyhow::bail!(
                            "this replaces {name} with snapshot {id}; run again with --yes to confirm"
                        );
                    }
                    db::restore(t.engine, name, &id)?;
                    println!("{name} restored from snapshot {id}");
                    return Ok(());
                }
                (Some(DbAction::Password), _) => {
                    let pw = rpassword::prompt_password(format!(
                        "{}'s root password (empty: forget the saved one): ",
                        t.engine
                    ))?;
                    db::set_root_password(t.engine, &pw)?;
                    println!(
                        "{}",
                        if pw.is_empty() {
                            "Forgot the saved password"
                        } else {
                            "Saved; boca db, snapshots and Connect database now use it"
                        }
                    );
                    return Ok(());
                }
                (Some(DbAction::Heidisql), _) => {
                    db::open_heidisql(&t)?;
                    return Ok(());
                }
                (None, Some(sql)) => db::execute(&t, sql)?,
                (None, None) => db::client(&t)?,
            };
            let code = cmd.status()?.code().unwrap_or(1);
            if code != 0 {
                std::process::exit(code);
            }
        }
        Command::Services => {
            for s in services::status()? {
                let state = if s.running { "running" } else { "stopped" };
                let v = s.version.unwrap_or_else(|| "not installed".into());
                let extra = s.url.map(|u| format!("  web: {u}")).unwrap_or_default();
                println!("{:<9} {:<15} port {:<6} {state}{extra}", s.tool, v, s.port);
            }
        }
        Command::Service { action, tool } => {
            match action.as_str() {
                "start" => services::start(tool)?,
                "stop" => services::stop(tool)?,
                "restart" => {
                    services::stop(tool)?;
                    services::start(tool)?;
                }
                _ => anyhow::bail!("action must be start, stop or restart"),
            }
            println!("{tool}: {action} done");
        }
        Command::New { kind, name } => {
            if kind != "laravel" {
                anyhow::bail!("`boca new` creates Laravel projects: `boca new laravel <name>`");
            }
            println!("Creating {name} with Composer (a minute or two)…");
            let dir = sites::new_laravel(&std::env::current_dir()?, &name)?;
            std::env::set_current_dir(&dir)?;
            sync_env(false, None, false)?;
            println!("Created {}", dir.display());
            print_sites()?;
        }
        Command::Proxy { name, target } => {
            let name = sites::proxy(&name, &target)?;
            if sites::is_running() {
                sites::start()?;
            }
            println!("https://{name}.{} -> {target}", sites::load()?.tld);
        }
        Command::Isolate {
            tool,
            version,
            remove,
        } => {
            let dir = std::env::current_dir()?;
            match (version, remove) {
                (Some(v), false) => versions::isolate(tool, Some(&v), &dir)?,
                (None, true) => versions::isolate(tool, None, &dir)?,
                _ => anyhow::bail!("give a version, or --remove"),
            }
            let r = versions::resolve(tool, &dir)?;
            println!("{tool} {} here ({})", r.version, r.source);
            if sites::is_running() {
                sites::start()?;
            }
        }
        Command::Share {
            site,
            subdomain,
            token,
        } => {
            if let Some(t) = token {
                if share::status().version.is_none() {
                    println!("Installing Expose {}", share::install()?);
                }
                share::set_token(&t)?;
                println!("Saved your Expose token");
            }
            match site {
                Some(site) => {
                    let url = share::start(&site, subdomain.as_deref())?;
                    println!("{site} is shared at {url}\nStop it with: boca unshare {site}");
                }
                None => {
                    let list = share::list()?;
                    if list.is_empty() {
                        println!("Nothing is shared. Share a site with: boca share <site>");
                    }
                    for s in list {
                        let url = s.url.unwrap_or_else(|| "connecting…".into());
                        println!("{:<22} {url}  →  {}", s.site, s.local);
                    }
                }
            }
        }
        Command::Unshare { site } => {
            share::stop(&site);
            println!("Stopped sharing {site}");
        }
        Command::Unlink { name } => {
            sites::unlink(&name)?;
            println!("Unlinked {name}");
        }
        Command::Worker {
            site,
            worker,
            state,
        } => match (worker.as_deref(), state.as_deref()) {
            (None, _) => {
                for s in workers::status(&site)? {
                    let what = match (s.available, s.enabled, s.running) {
                        (false, _, _) => "not available",
                        (_, true, true) => "on, running",
                        (_, true, false) => "on, not running",
                        _ => "off",
                    };
                    println!("{:<10} {what}", s.worker.to_string());
                }
            }
            (Some("restart"), None) => {
                workers::restart(&site)?;
                println!("Restarted the workers of {site}");
            }
            (Some(w), Some(st @ ("on" | "off"))) => {
                workers::set(&site, w.parse()?, st == "on")?;
                println!("{w} worker of {site}: {st}");
            }
            _ => anyhow::bail!(
                "usage: boca worker <site> [queue|schedule|horizon|reverb on|off | restart]"
            ),
        },
        Command::Mcp {
            action,
            id,
            to,
            from,
            site,
            keys,
        } => match (action.as_deref(), id) {
            (None, _) => {
                let connected = mcp::connected();
                let mut group = String::new();
                for s in mcp::catalog() {
                    if s.group != group {
                        println!("\n{}", s.group);
                        group.clone_from(&s.group);
                    }
                    println!("  {:<22} {}", s.id, s.about);
                }
                println!("\nConnected");
                for c in &connected {
                    println!(
                        "  {:<28} {}{}",
                        c.name,
                        c.target,
                        c.site
                            .as_ref()
                            .map(|s| format!(" ({s})"))
                            .unwrap_or_default()
                    );
                }
            }
            (Some("add"), Some(id)) => {
                let keys = keys
                    .iter()
                    .map(|k| {
                        k.split_once('=')
                            .map(|(a, b)| (a.to_string(), b.to_string()))
                            .ok_or_else(|| anyhow::anyhow!("--key takes NAME=value"))
                    })
                    .collect::<Result<_>>()?;
                let name = mcp::connect(&mcp::Request {
                    id,
                    targets: to,
                    site: site.unwrap_or_default(),
                    keys,
                })?;
                println!("{name}: connected");
            }
            (Some("remove"), Some(name)) => {
                let from = from.ok_or_else(|| {
                    anyhow::anyhow!("say where: --from claude, codex, cursor or project")
                })?;
                mcp::disconnect(&name, &from, site.as_deref())?;
                println!("{name}: removed from {from}");
            }
            _ => anyhow::bail!(
                "usage: boca mcp [add <id> --to claude,codex,cursor,project | remove <name> --from <place>]"
            ),
        },
        Command::Autopilot { action, id } => match (action.as_deref(), id.as_deref()) {
            (None, _) => {
                autopilot::tick()?;
                if let Some(l) = autopilot::claude_limits() {
                    println!(
                        "Claude plan: {:.0}% of 5 hours, {:.0}% of the week",
                        l.five_hour * 100.0,
                        l.seven_day * 100.0
                    );
                }
                for r in autopilot::runs()? {
                    println!("{:<10} {:<8} {}  ({})", r.id, r.status, r.title, r.folder);
                }
                for t in autopilot::tasks()? {
                    let folder = t.folder.as_deref().unwrap_or("no folder set");
                    let pr =
                        t.pr.map(|u| format!("  PR {}: {u}", t.pr_status.unwrap_or_default()))
                            .unwrap_or_default();
                    println!("{:<10} {:<12} {}  [{folder}]{pr}", t.id, t.state, t.title);
                }
            }
            (Some("queue"), Some(id)) => println!("{id}: queued in {}", autopilot::queue(id)?),
            (Some("stop"), Some(id)) => {
                autopilot::stop(id)?;
                println!("{id}: stopped");
            }
            (Some("log"), Some(id)) => {
                let a = autopilot::activity(id)?;
                for (kind, text) in &a.events {
                    let mark = match kind.as_str() {
                        "tool" => "▸ ",
                        "error" => "✗ ",
                        _ => "",
                    };
                    println!("{mark}{text}");
                }
                if !a.now.is_empty() {
                    println!("\nNow: {}", a.now);
                }
                if !a.pr.is_empty() {
                    println!("Pull request: {}", a.pr);
                }
            }
            (Some("timemator"), Some(id)) => {
                autopilot::send_to_timemator(id)?;
                println!("{id}: sent to Timemator");
            }
            _ => anyhow::bail!("usage: boca autopilot [queue|stop|log|timemator <ISSUE>]"),
        },
        Command::Queue {
            site,
            action,
            target,
        } => match (action.as_deref(), target.as_deref()) {
            (None, _) => {
                let q = workers::queues(&site)?;
                println!("connection {}", q.connection);
                for (name, n) in &q.queues {
                    let n = if *n < 0 {
                        "unreadable".to_string()
                    } else {
                        format!("{n} pending")
                    };
                    println!("{name:<20} {n}");
                }
                println!("{} failed", q.failed.len());
                for f in &q.failed {
                    println!(
                        "{}  {}  {}  {}\n    {}",
                        f.id, f.failed_at, f.queue, f.job, f.error
                    );
                }
            }
            (Some(a), Some(t)) => {
                workers::queue_action(&site, a, t)?;
                println!("{a} {t}: done");
            }
            _ => anyhow::bail!("usage: boca queue <site> [retry|forget <id|all> | clear <queue>]"),
        },
        Command::Monitor { top } => {
            let gb = |b: u64| b as f64 / 1e9;
            bocaserv_core::monitor::snapshot(top)?; // first reading sets the baseline for CPU and network
            let s = bocaserv_core::monitor::snapshot(top)?;
            println!(
                "CPU {:.0}% of {} cores   memory {:.1}/{:.1} GB   network ↓{} KB/s ↑{} KB/s",
                s.cpu,
                s.cores,
                gb(s.memory_used),
                gb(s.memory_total),
                s.net_rx / 1024,
                s.net_tx / 1024
            );
            for d in &s.disks {
                println!(
                    "disk {:<24} {:.0} GB free of {:.0}",
                    d.mount,
                    gb(d.available),
                    gb(d.total)
                );
            }
            for p in &s.processes {
                let tag = p
                    .bocaserv
                    .as_deref()
                    .map(|t| format!(" [{t}]"))
                    .unwrap_or_default();
                println!(
                    "{:>7} {:>5.1}% {:>7.0} MB  {}{tag}",
                    p.pid,
                    p.cpu,
                    p.memory as f64 / 1e6,
                    p.name
                );
            }
            for a in bocaserv_core::monitor::ai_clis() {
                println!(
                    "{}: {}{}, {} tokens in the last 24 h",
                    a.name,
                    match (&a.path, a.signed_in) {
                        (None, _) => "not installed",
                        (_, false) => "not signed in",
                        _ => "signed in",
                    },
                    a.plan.map(|p| format!(" ({p})")).unwrap_or_default(),
                    a.tokens_24h
                );
            }
        }
        Command::Logs { site, file, kb } => {
            let all = workers::logs(&site)?;
            let picked: Vec<_> = match &file {
                Some(f) => all.iter().filter(|(l, _)| l.contains(f.as_str())).collect(),
                None => all.iter().take(1).collect(),
            };
            if picked.is_empty() {
                let labels: Vec<&str> = all.iter().map(|(l, _)| l.as_str()).collect();
                anyhow::bail!("no such log for {site}; there are: {}", labels.join(", "));
            }
            for (label, path) in picked {
                println!("==> {label} ({})", path.display());
                print!("{}", workers::tail(path, kb * 1024)?);
            }
        }
        Command::Sites => print_sites()?,
        Command::Start => {
            sites::start()?;
            println!("Started");
            print_sites()?;
        }
        Command::Stop => {
            sites::stop()?;
            println!("Stopped");
        }
        Command::Restart => {
            sites::stop()?;
            sites::start()?;
            println!("Restarted");
        }
        Command::Setup { undo, dry_run } => {
            let cfg = sites::load()?;
            let action = if undo { "undo" } else { "setup" };
            if dry_run {
                println!("Would run as admin:");
                for line in privileged::describe(action, &cfg.tld, dns::PORT) {
                    println!("  {line}");
                }
                return Ok(());
            }
            if !undo && !privileged::ca_cert().is_file() {
                // Caddy creates its CA when it issues the first certificate.
                sites::start()?;
                for _ in 0..50 {
                    if privileged::ca_cert().is_file() {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
            }
            privileged::run_as_root(&std::env::current_exe()?, action, &cfg.tld, dns::PORT)?;
            println!(
                "{}",
                if undo {
                    "Removed BocaServ's DNS and certificate trust"
                } else {
                    "Done: .test domains resolve and HTTPS is trusted"
                }
            );
        }
        Command::Config { key, value } => {
            sites::set(&key, &value)?;
            println!("{key} = {value}");
        }
        Command::Shims => {
            let added = shims::ensure(&std::env::current_exe()?)?;
            println!("Shims ready in {}", shims::bin_dir().display());
            for where_ in added {
                println!("Added to {where_}; open a new terminal to use them");
            }
        }
        Command::Php {
            command: PhpCommand::Ext { command },
        } => match command {
            ExtCommand::List { php } => {
                println!(
                    "{}",
                    php_ext::installed(&installed_version(Tool::Php, php)?)?.join("\n")
                )
            }
            ExtCommand::Available => println!("{}", php_ext::available()?.join("\n")),
            ExtCommand::Add { names, php } => {
                let v = installed_version(Tool::Php, php)?;
                println!("Rebuilding PHP {v} with {}…", names.join(", "));
                println!("PHP {} ready", php_ext::add(&v, &names)?);
            }
            ExtCommand::Remove { names, php } => {
                let v = installed_version(Tool::Php, php)?;
                println!("Rebuilding PHP {v} without {}…", names.join(", "));
                println!("PHP {} ready", php_ext::remove(&v, &names)?);
            }
        },
        Command::Php {
            command: PhpCommand::Settings { values, php },
        } => {
            let v = installed_version(Tool::Php, php)?;
            if !values.is_empty() {
                let mut all: std::collections::BTreeMap<String, String> =
                    php_ext::settings(&v).into_iter().collect();
                for kv in &values {
                    let (k, val) = kv
                        .split_once('=')
                        .ok_or_else(|| anyhow::anyhow!("'{kv}': use key=value"))?;
                    all.insert(k.into(), val.into());
                }
                php_ext::set_settings(&v, &all)?;
            }
            for (k, val) in php_ext::settings(&v) {
                println!("{k:<22} {val}");
            }
        }
        Command::Php {
            command: PhpCommand::Xdebug { state, php },
        } => {
            let v = installed_version(Tool::Php, php)?;
            match state.as_deref() {
                None => {}
                Some(s @ ("on" | "off")) => php_ext::xdebug_set(&v, s == "on")?,
                Some(other) => anyhow::bail!("'{other}': use on or off"),
            }
            println!(
                "Xdebug for PHP {v}: {}",
                match php_ext::xdebug(&v) {
                    (false, _) => "not added (boca php ext add xdebug)",
                    (true, true) => "on",
                    (true, false) => "off",
                }
            );
        }
        Command::Postgres {
            command: PgCommand::Ext { command },
        } => match command {
            PgExtCommand::List { postgres } => {
                let v = installed_version(Tool::Postgres, postgres)?;
                println!("{}", pg_ext::installed(&v)?.join("\n"))
            }
            PgExtCommand::Available => println!("{}", pg_ext::AVAILABLE.join("\n")),
            PgExtCommand::Add { names, postgres } => {
                let v = installed_version(Tool::Postgres, postgres)?;
                println!(
                    "Adding {} to PostgreSQL {v} (building takes several minutes)…",
                    names.join(", ")
                );
                pg_ext::add(&v, &names)?;
                println!(
                    "Done: `create extension postgis;` (and postgis_topology) now works in PostgreSQL {v}"
                );
            }
        },
    }
    Ok(())
}

/// The installed version of `tool` matching `spec` ("8.4", "8.4.23"), or the newest installed one.
fn installed_version(tool: Tool, spec: Option<String>) -> Result<String> {
    let spec = spec.unwrap_or_else(|| "latest".into());
    tools::resolve(&spec, &tools::installed(tool)?).ok_or_else(|| {
        anyhow::anyhow!(
            "no installed {tool} matches '{spec}' (install one with `boca install {} {spec}`)",
            tool.name()
        )
    })
}

fn print_sites() -> Result<()> {
    let list = sites::list()?;
    if list.is_empty() {
        println!("No sites yet: `boca park` a folder of projects or `boca link` one project.");
    }
    for s in list {
        let php = s.php.map(|v| format!("PHP {v}")).unwrap_or_else(|| {
            if s.driver == sites::Driver::Static {
                "static".into()
            } else {
                "no PHP".into()
            }
        });
        println!(
            "{:<32} {:<8} {:<10} {}",
            s.url,
            format!("{:?}", s.driver).to_lowercase(),
            php,
            s.proxy
                .clone()
                .unwrap_or_else(|| s.path.display().to_string())
        );
    }
    if !sites::is_running() {
        println!("(not running: `boca start`)");
    }
    Ok(())
}

/// Sync the current folder's .env with its site URL and print what changed.
fn sync_env(dry_run: bool, db: Option<Tool>, mail: bool) -> Result<()> {
    let cwd = bocaserv_core::paths::canonical(&std::env::current_dir()?)?;
    let site = sites::list()?
        .into_iter()
        .find(|s| bocaserv_core::paths::canonical(&s.path).is_ok_and(|p| p == cwd))
        .ok_or_else(|| {
            anyhow::anyhow!("this folder is not a site yet (`boca link` or `boca park` its parent)")
        })?;
    if !cwd.join(".env").is_file() {
        println!("No .env in this folder; nothing to update.");
        return Ok(());
    }
    let changes = env::sync(&cwd, &site.url, &services::env_pairs(db, mail)?, dry_run)?;
    if changes.is_empty() {
        println!(".env already points at {}", site.url);
    }
    for c in &changes {
        let old = c.old.as_deref().unwrap_or("(missing)");
        println!(
            "{} {}: {old} -> {}",
            if dry_run { "would set" } else { "set" },
            c.key,
            c.new
        );
    }
    if !dry_run && !changes.is_empty() {
        println!("Backup of the original: .env.bocaserv.bak");
    }
    Ok(())
}

fn print_checks(checks: &[doctor::Check]) {
    for c in checks {
        let mark = if c.ok {
            "✓"
        } else if c.required {
            "✗"
        } else {
            "!"
        };
        println!("{mark} {:<38} {}", c.name, c.detail);
    }
    let missing = checks.iter().filter(|c| !c.ok && c.required).count();
    if missing == 0 {
        println!("All required checks pass.");
    } else {
        println!("{missing} required item(s) missing: run `boca doctor --fix`.");
    }
}
