//! BocaServ core. The CLI and the desktop app are thin layers over this crate.

use serde::Serialize;

pub mod admin_ui;
pub mod autopilot;
pub mod db;
pub mod dns;
pub mod doctor;
pub mod env;
pub mod mcp;
pub mod monitor;
pub mod paths;
pub mod pg_ext;
pub mod php_ext;
pub mod privileged;
pub mod proc;
pub mod services;
pub mod share;
pub mod shims;
pub mod sites;
pub mod tools;
pub mod versions;
pub mod workers;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The CLI and the app binary also play these roles, so either one works alone:
/// a shim (started as php/node/…), the DNS responder (`__dns`) and the admin helper (`privileged`).
/// Returns the exit code when this process was one of those, None for a normal start.
pub fn multicall() -> Option<i32> {
    let report = |name: &str, r: anyhow::Result<()>| match r {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("boca ({name}): {e:#}");
            1
        }
    };
    if let Some(name) = shims::invoked_as() {
        return Some(match shims::run(name) {
            Ok(code) => code,
            Err(e) => {
                eprintln!("boca ({name}): {e:#}");
                127
            }
        });
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("__dns") => {
            let (tld, port) = (args.get(1)?.clone(), args.get(2)?.parse().ok()?);
            Some(report("dns", dns::serve(&tld, port)))
        }
        Some("privileged") => Some(report("privileged", privileged::perform(&args[1..]))),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Os {
    Macos,
    Linux,
    Windows,
}

impl std::fmt::Display for Os {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Os::Macos => "macOS",
            Os::Linux => "Linux",
            Os::Windows => "Windows",
        })
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Platform {
    pub os: Os,
    pub arch: &'static str,
}

/// The OS and CPU architecture BocaServ is running on.
pub fn platform() -> Platform {
    let os = match std::env::consts::OS {
        "macos" => Os::Macos,
        "linux" => Os::Linux,
        "windows" => Os::Windows,
        other => panic!("unsupported OS: {other}"),
    };
    Platform {
        os,
        arch: std::env::consts::ARCH,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_the_current_platform() {
        let p = platform();
        #[cfg(target_os = "macos")]
        assert_eq!(p.os, Os::Macos);
        #[cfg(target_os = "linux")]
        assert_eq!(p.os, Os::Linux);
        #[cfg(target_os = "windows")]
        assert_eq!(p.os, Os::Windows);
        assert!(!p.arch.is_empty());
    }
}
