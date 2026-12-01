use anyhow::Result;
use bocaserv_core::tools::{self, Tool};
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
}

fn main() {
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
    }
    Ok(())
}
