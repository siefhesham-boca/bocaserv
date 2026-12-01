//! Where BocaServ keeps its files.

use std::path::PathBuf;

use crate::{Os, platform};

/// BocaServ's data dir. `BOCASERV_HOME` overrides it (used by tests).
pub fn home() -> PathBuf {
    if let Some(dir) = std::env::var_os("BOCASERV_HOME") {
        return PathBuf::from(dir);
    }
    let base = dirs::data_local_dir().expect("no local data directory for this user");
    base.join(match platform().os {
        Os::Linux => "bocaserv",
        _ => "BocaServ",
    })
}

/// `<home>/tools/<tool>`
pub fn tool_dir(tool: &str) -> PathBuf {
    home().join("tools").join(tool)
}

/// Scratch space for downloads, on the same disk as `tools/` so finished installs can be renamed into place.
pub fn tmp() -> PathBuf {
    home().join("tmp")
}

/// `path.canonicalize()` without Windows' `\\?\` prefix, which Caddy, PHP and most tools do not understand.
pub fn canonical(path: &std::path::Path) -> std::io::Result<PathBuf> {
    let p = path.canonicalize()?;
    let s = p.to_string_lossy();
    Ok(match s.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC\\") => PathBuf::from(rest),
        _ => p,
    })
}
