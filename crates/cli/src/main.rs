use anyhow::Result;
use bocaserv_core::tools::{self, Tool};
use bocaserv_core::{dns, doctor, env, php_ext, privileged, shims, sites, versions};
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
    /// Serve the current folder as <name>.test (default: the folder name)
    Link { name: Option<String> },
    /// Point this project's .env (APP_URL, ASSET_URL, SESSION_DOMAIN, …) at its BocaServ URL
    Env {
        /// Only show what would change
        #[arg(long)]
        dry_run: bool,
    },
    /// Stop serving a linked site
    Unlink { name: String },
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
    #[command(hide = true)]
    Privileged {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    #[command(name = "__dns", hide = true)]
    Dns { tld: String, port: u16 },
    /// Change a setting: tld, http-port, https-port
    Config { key: String, value: String },
    /// PHP-specific commands
    Php {
        #[command(subcommand)]
        command: PhpCommand,
    },
}

#[derive(Subcommand)]
enum PhpCommand {
    /// Manage the extensions compiled into an installed PHP version
    Ext {
        #[command(subcommand)]
        command: ExtCommand,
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
    // Started as a shim (php, node, npm, npx, composer): run the project's version of that tool.
    if let Some(name) = shims::invoked_as() {
        match shims::run(name) {
            Ok(code) => std::process::exit(code),
            Err(e) => {
                eprintln!("boca ({name}): {e:#}");
                std::process::exit(127);
            }
        }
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
                let mut setup = false;
                for c in checks.iter().filter(|c| !c.ok) {
                    match &c.fix {
                        Some(doctor::Fix::Install(tool)) => {
                            println!("Installing {tool}…");
                            println!("{tool} {} installed", tools::install(*tool, "latest")?);
                        }
                        Some(doctor::Fix::Shims) => {
                            let dir = shims::install(&std::env::current_exe()?)?;
                            println!(
                                "Shims created. Add to your shell profile: export PATH=\"{}:$PATH\"",
                                dir.display()
                            );
                        }
                        Some(doctor::Fix::Setup) => setup = true,
                        Some(doctor::Fix::Manual(what)) => println!("{}: {what}", c.name),
                        None => {}
                    }
                }
                if setup {
                    run(Command::Setup {
                        undo: false,
                        dry_run: false,
                    })?;
                }
                println!();
                print_checks(&doctor::checks());
            }
        }
        Command::Info => {
            let p = bocaserv_core::platform();
            println!(
                "BocaServ {}\nOS:   {:?}\nArch: {}\nData: {}",
                bocaserv_core::VERSION,
                p.os,
                p.arch,
                bocaserv_core::paths::home().display()
            );
        }
        Command::Install { tool, version } => {
            println!("Installing {tool} {version}…");
            let v = tools::install(tool, &version)?;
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
        Command::Link { name } => {
            let name = sites::link(&std::env::current_dir()?, name.as_deref())?;
            println!("Linked {name}");
            sync_env(false)?;
            print_sites()?;
        }
        Command::Env { dry_run } => sync_env(dry_run)?,
        Command::Unlink { name } => {
            sites::unlink(&name)?;
            println!("Unlinked {name}");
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
        Command::Privileged { args } => privileged::perform(&args)?,
        Command::Dns { tld, port } => dns::serve(&tld, port)?,
        Command::Config { key, value } => {
            sites::set(&key, &value)?;
            println!("{key} = {value}");
        }
        Command::Shims => {
            let dir = shims::install(&std::env::current_exe()?)?;
            println!("Shims created in {}", dir.display());
            if !std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
                .any(|p| p == dir)
            {
                println!("Add them to your PATH (before other php/node), e.g. in ~/.zshrc:");
                println!("  export PATH=\"{}:$PATH\"", dir.display());
            }
        }
        Command::Php {
            command: PhpCommand::Ext { command },
        } => match command {
            ExtCommand::List { php } => {
                println!("{}", php_ext::installed(&installed_php(php)?)?.join("\n"))
            }
            ExtCommand::Available => println!("{}", php_ext::available()?.join("\n")),
            ExtCommand::Add { names, php } => {
                let v = installed_php(php)?;
                println!("Rebuilding PHP {v} with {}…", names.join(", "));
                println!("PHP {} ready", php_ext::add(&v, &names)?);
            }
            ExtCommand::Remove { names, php } => {
                let v = installed_php(php)?;
                println!("Rebuilding PHP {v} without {}…", names.join(", "));
                println!("PHP {} ready", php_ext::remove(&v, &names)?);
            }
        },
    }
    Ok(())
}

/// The installed PHP version matching `spec` ("8.4", "8.4.23"), or the newest installed one.
fn installed_php(spec: Option<String>) -> Result<String> {
    let spec = spec.unwrap_or_else(|| "latest".into());
    tools::resolve(&spec, &tools::installed(Tool::Php)?).ok_or_else(|| {
        anyhow::anyhow!(
            "no installed PHP matches '{spec}' (install one with `boca install php {spec}`)"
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
            s.path.display()
        );
    }
    if !sites::is_running() {
        println!("(not running: `boca start`)");
    }
    Ok(())
}

/// Sync the current folder's .env with its site URL and print what changed.
fn sync_env(dry_run: bool) -> Result<()> {
    let cwd = std::env::current_dir()?.canonicalize()?;
    let site = sites::list()?
        .into_iter()
        .find(|s| s.path.canonicalize().is_ok_and(|p| p == cwd))
        .ok_or_else(|| {
            anyhow::anyhow!("this folder is not a site yet (`boca link` or `boca park` its parent)")
        })?;
    if !cwd.join(".env").is_file() {
        println!("No .env in this folder; nothing to update.");
        return Ok(());
    }
    let changes = env::sync(&cwd, &site.url, dry_run)?;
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
