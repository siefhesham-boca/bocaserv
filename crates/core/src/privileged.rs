//! The one-time admin steps, run through the OS password prompt (BocaServ never sees the password):
//! point the OS at BocaServ's DNS for the site TLD, and trust BocaServ's local certificate authority.
//!
//! The app re-runs itself as `boca privileged <setup|undo> <tld> <port> <cert>` as root. That entry point
//! validates every argument and only does these fixed steps; it never runs a caller-supplied command.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};

use crate::{Os, paths, platform};

const CERT_SUFFIX: &str = "/caddy/pki/authorities/local/root.crt";

/// BocaServ's local CA certificate (exists once Caddy has issued its first certificate).
pub fn ca_cert() -> PathBuf {
    paths::home().join("caddy/pki/authorities/local/root.crt")
}

fn resolver_file(tld: &str) -> PathBuf {
    PathBuf::from(format!("/etc/resolver/{tld}"))
}

fn resolver_contents(port: u16) -> String {
    format!("# Added by BocaServ\nnameserver 127.0.0.1\nport {port}\n")
}

/// Whether the OS already sends `tld` to BocaServ's DNS on `port`.
pub fn resolver_installed(tld: &str, port: u16) -> bool {
    fs::read_to_string(resolver_file(tld)).is_ok_and(|s| s == resolver_contents(port))
}

/// Ask for the admin password once and run `action` ("setup" or "undo") as root.
pub fn run_as_root(boca_exe: &Path, action: &str, tld: &str, port: u16) -> Result<()> {
    let args = [
        boca_exe.display().to_string(),
        "privileged".into(),
        action.into(),
        tld.into(),
        port.to_string(),
        ca_cert().display().to_string(),
    ];
    validate(action, tld, &ca_cert())?;
    match platform().os {
        Os::Macos => {
            let shell = args
                .iter()
                .map(|a| sh_quote(a))
                .collect::<Vec<_>>()
                .join(" ");
            let script = format!(
                "do shell script \"{}\" with prompt \"BocaServ needs your password to set up .{tld} domains and trust its HTTPS certificate.\" with administrator privileges",
                applescript_escape(&shell)
            );
            let out = Command::new("osascript").arg("-e").arg(script).output()?;
            if !out.status.success() {
                bail!(
                    "admin step failed or was cancelled: {}",
                    String::from_utf8_lossy(&out.stderr).trim()
                );
            }
        }
        Os::Linux => {
            let status = Command::new("pkexec")
                .args(&args)
                .status()
                .context("running pkexec")?;
            if !status.success() {
                bail!("admin step failed or was cancelled");
            }
        }
        Os::Windows => bail!("admin steps on Windows are not supported yet"),
    }
    Ok(())
}

/// Entry point of `boca privileged …` (already running as root).
pub fn perform(args: &[String]) -> Result<()> {
    let [action, tld, port, cert] = args else {
        bail!("usage: boca privileged <setup|undo> <tld> <port> <cert>");
    };
    let port: u16 = port.parse().context("port must be a number")?;
    let cert = PathBuf::from(cert);
    validate(action, tld, &cert)?;
    if platform().os != Os::Macos {
        bail!("only macOS is supported for now");
    }
    let file = resolver_file(tld);
    let ours = resolver_contents(port);
    match action.as_str() {
        "setup" => {
            match fs::read_to_string(&file) {
                // Another tool (Valet's dnsmasq, …) already resolves this TLD locally: leave its file alone.
                Ok(existing) if existing != ours => eprintln!(
                    "Note: {} belongs to another tool; leaving it as is (it already sends .{tld} to this machine).",
                    file.display()
                ),
                _ => {
                    fs::create_dir_all("/etc/resolver")?;
                    fs::write(&file, &ours)?;
                }
            }
            if !cert.is_file() {
                bail!(
                    "{} does not exist yet (run `boca start` once first)",
                    cert.display()
                );
            }
            let status = Command::new("security")
                .args([
                    "add-trusted-cert",
                    "-d",
                    "-r",
                    "trustRoot",
                    "-k",
                    "/Library/Keychains/System.keychain",
                ])
                .arg(&cert)
                .status()?;
            if !status.success() {
                bail!("trusting the certificate failed");
            }
        }
        "undo" => {
            if fs::read_to_string(&file).is_ok_and(|s| s == ours) {
                fs::remove_file(&file)?;
            }
            if cert.is_file() {
                let _ = Command::new("security")
                    .arg("remove-trusted-cert")
                    .arg("-d")
                    .arg(&cert)
                    .status();
            }
        }
        _ => unreachable!(),
    }
    Ok(())
}

/// The root steps for `action`, for `--dry-run` and for review.
pub fn describe(action: &str, tld: &str, port: u16) -> Vec<String> {
    let cert = ca_cert();
    match action {
        "setup" => vec![
            format!(
                "write {} ({}), unless another tool already owns that file",
                resolver_file(tld).display(),
                resolver_contents(port)
                    .lines()
                    .skip(1)
                    .collect::<Vec<_>>()
                    .join("; ")
            ),
            format!(
                "security add-trusted-cert -d -r trustRoot -k /Library/Keychains/System.keychain \"{}\"",
                cert.display()
            ),
        ],
        _ => vec![
            format!(
                "remove {} if BocaServ wrote it",
                resolver_file(tld).display()
            ),
            format!("security remove-trusted-cert -d \"{}\"", cert.display()),
        ],
    }
}

fn validate(action: &str, tld: &str, cert: &Path) -> Result<()> {
    if !matches!(action, "setup" | "undo") {
        bail!("unknown action '{action}'");
    }
    if tld.is_empty()
        || tld.len() > 63
        || !tld
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        bail!("invalid TLD '{tld}'");
    }
    let c = cert.to_string_lossy();
    if !cert.is_absolute() || !c.ends_with(CERT_SUFFIX) || c.contains("..") {
        bail!("refusing certificate path {c}");
    }
    Ok(())
}

fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

fn applescript_escape(s: &str) -> String {
    s.replace('\\', r"\\").replace('"', "\\\"")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(unix)] // Unix paths; the admin steps are macOS/Linux only for now
    fn validates_inputs() {
        let cert = Path::new(
            "/Users/me/Library/Application Support/BocaServ/caddy/pki/authorities/local/root.crt",
        );
        assert!(validate("setup", "test", cert).is_ok());
        assert!(validate("rm", "test", cert).is_err());
        assert!(validate("setup", "te st", cert).is_err());
        assert!(validate("setup", "test;rm", cert).is_err());
        assert!(validate("setup", "test", Path::new("/etc/passwd")).is_err());
        assert!(
            validate(
                "setup",
                "test",
                Path::new("/x/../caddy/pki/authorities/local/root.crt")
            )
            .is_err()
        );
    }

    #[test]
    fn quoting_survives_spaces_and_quotes() {
        assert_eq!(sh_quote("/a b/it's"), r"'/a b/it'\''s'");
        assert_eq!(
            applescript_escape(r#"say "hi" \ ok"#),
            r#"say \"hi\" \\ ok"#
        );
    }
}
