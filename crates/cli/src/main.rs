use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "boca", version = bocaserv_core::VERSION, about = "BocaServ local development environment")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Show the detected OS and architecture
    Info,
}

fn main() {
    match Cli::parse().command {
        Command::Info => {
            let p = bocaserv_core::platform();
            println!(
                "BocaServ {}\nOS:   {:?}\nArch: {}",
                bocaserv_core::VERSION,
                p.os,
                p.arch
            );
        }
    }
}
