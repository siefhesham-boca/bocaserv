use anyhow::Result;
use bocaserv_core::tools::{self, Tool};
use bocaserv_core::{php_ext, shims, versions};
use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "boca", version = bocaserv_core::VERSION, about = "BocaServ local development environment")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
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
