//! BocaServ core. The CLI and the desktop app are thin layers over this crate.

use serde::Serialize;

pub mod dns;
pub mod doctor;
pub mod env;
pub mod paths;
pub mod php_ext;
pub mod privileged;
pub mod shims;
pub mod sites;
pub mod tools;
pub mod versions;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Os {
    Macos,
    Linux,
    Windows,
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
