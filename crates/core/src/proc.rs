//! Small cross-platform process helpers.

use std::path::Path;
use std::process::Command;

/// `name` plus ".exe" on Windows.
pub fn exe(name: &str) -> String {
    format!("{name}{}", std::env::consts::EXE_SUFFIX)
}

/// Whether process `pid` is running.
pub fn alive(pid: &str) -> bool {
    let pid = pid.trim();
    if pid.is_empty() || !pid.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    if cfg!(windows) {
        Command::new("tasklist")
            .args(["/FI", &format!("PID eq {pid}"), "/NH"])
            .output()
            .is_ok_and(|o| {
                String::from_utf8_lossy(&o.stdout)
                    .split_whitespace()
                    .any(|w| w == pid)
            })
    } else {
        Command::new("kill")
            .args(["-0", pid])
            .status()
            .is_ok_and(|s| s.success())
    }
}

/// Whether the pid stored in `pidfile` is running.
pub fn pidfile_alive(pidfile: &Path) -> bool {
    std::fs::read_to_string(pidfile).is_ok_and(|p| alive(&p))
}

/// Stop process `pid`: SIGTERM (or `signal`, e.g. "QUIT") on Unix, taskkill on Windows.
pub fn stop(pid: &str, signal: Option<&str>) {
    let pid = pid.trim();
    if cfg!(windows) {
        let _ = Command::new("taskkill")
            .args(["/PID", pid, "/T", "/F"])
            .status();
    } else {
        let mut cmd = Command::new("kill");
        if let Some(s) = signal {
            cmd.arg(format!("-{s}"));
        }
        let _ = cmd.arg(pid).stderr(std::process::Stdio::null()).status();
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn rejects_bad_pids_and_sees_itself() {
        assert!(!super::alive(""));
        assert!(!super::alive("12; rm -rf /"));
        assert!(super::alive(&std::process::id().to_string()));
    }
}
