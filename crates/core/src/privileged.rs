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
            // Root is only needed for /etc/resolver/<tld>, and only when it has to change: skip it when the file is
            // already ours, or belongs to another tool (Valet's dnsmasq) that already sends .<tld> here.
            let file = resolver_file(tld);
            let need_root = if action == "setup" {
                !file.exists()
            } else {
                resolver_installed(tld, port) || !hosts_in_sync(&[])
            };
            if need_root {
                let shell = args
                    .iter()
                    .map(|a| sh_quote(a))
                    .collect::<Vec<_>>()
                    .join(" ");
                let script = format!(
                    "do shell script \"{}\" with prompt \"BocaServ needs your password to set up .{tld} domains.\" with administrator privileges",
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
            // Trust is set from the user's own session: macOS shows its password dialog for it. Done as root
            // (no window to show the dialog), macOS refuses with "no user interaction was possible".
            mac_trust(action)?;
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
        Os::Windows => windows::run_elevated(&args)?,
    }
    Ok(())
}

// ---- /etc/hosts ----
//
// PHP's curl (static-php-cli builds it with c-ares) reads only /etc/hosts and /etc/resolv.conf, not
// /etc/resolver/<tld>, so one app calling another's .test URL can't find it. A marked block in /etc/hosts lists
// every site for it; browsers keep using the DNS responder.

const HOSTS: &str = "/etc/hosts";
const HOSTS_START: &str = "# BocaServ sites (managed by BocaServ, edits here are replaced)";
const HOSTS_END: &str = "# BocaServ sites end";

/// `current` with BocaServ's block replaced by one for `names` (no block when there are none).
pub fn with_hosts_block(current: &str, names: &[String]) -> String {
    let mut out = Vec::new();
    let mut inside = false;
    for line in current.lines() {
        if line == HOSTS_START {
            inside = true;
        } else if line == HOSTS_END {
            inside = false;
        } else if !inside {
            out.push(line.to_string());
        }
    }
    while out.last().is_some_and(|l| l.trim().is_empty()) {
        out.pop();
    }
    if !names.is_empty() {
        out.push(String::new());
        out.push(HOSTS_START.into());
        // A few names per line: some resolvers cap the line length.
        for chunk in names.chunks(8) {
            out.push(format!("127.0.0.1 {}", chunk.join(" ")));
            out.push(format!("::1 {}", chunk.join(" ")));
        }
        out.push(HOSTS_END.into());
    }
    out.join("\n") + "\n"
}

/// Whether /etc/hosts already lists exactly `names` in BocaServ's block (it is readable without root).
pub fn hosts_in_sync(names: &[String]) -> bool {
    fs::read_to_string(HOSTS).is_ok_and(|current| with_hosts_block(&current, names) == current)
}

/// Make BocaServ's /etc/hosts block list `names` (full host names under `tld`), asking for the admin password only
/// when it has to change. macOS only: on Linux and Windows the OS resolver setup already reaches curl.
/// Only after `boca setup`: without it nobody agreed to admin prompts, and a headless start (CI, SSH) would hang
/// on the password dialog.
pub fn sync_hosts(boca_exe: &Path, tld: &str, names: &[String]) -> Result<()> {
    if platform().os != Os::Macos
        || !resolver_installed(tld, crate::dns::PORT)
        || hosts_in_sync(names)
    {
        return Ok(());
    }
    validate_hosts(tld, names)?;
    let shell = [
        boca_exe.display().to_string(),
        "privileged".into(),
        "hosts".into(),
        tld.into(),
    ]
    .into_iter()
    .chain(names.iter().cloned())
    .map(|a| sh_quote(&a))
    .collect::<Vec<_>>()
    .join(" ");
    let script = format!(
        "do shell script \"{}\" with prompt \"BocaServ needs your password to add your .{tld} sites to /etc/hosts.\" with administrator privileges",
        applescript_escape(&shell)
    );
    let out = Command::new("osascript").arg("-e").arg(script).output()?;
    if !out.status.success() {
        bail!(
            "updating /etc/hosts failed or was cancelled: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(())
}

/// Only plain host names under the TLD, so the root step can't write anything else into /etc/hosts.
fn validate_hosts(tld: &str, names: &[String]) -> Result<()> {
    validate("setup", tld, &ca_cert())?;
    for name in names {
        let ok = name.len() <= 253
            && name.ends_with(&format!(".{tld}"))
            && name.split('.').all(|label| {
                !label.is_empty()
                    && label.len() <= 63
                    && label
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            });
        if !ok {
            bail!("invalid site name '{name}'");
        }
    }
    Ok(())
}

fn write_hosts(names: &[String]) -> Result<()> {
    let current = fs::read_to_string(HOSTS).context("reading /etc/hosts")?;
    let next = with_hosts_block(&current, names);
    if next != current {
        fs::write(HOSTS, next).context("writing /etc/hosts")?;
    }
    Ok(())
}

/// Entry point of `boca privileged …` (already running as root).
pub fn perform(args: &[String]) -> Result<()> {
    if let [action, tld, names @ ..] = args
        && action == "hosts"
    {
        validate_hosts(tld, names)?;
        return write_hosts(names);
    }
    let [action, tld, port, cert] = args else {
        bail!("usage: boca privileged <setup|undo> <tld> <port> <cert>");
    };
    let port: u16 = port.parse().context("port must be a number")?;
    let cert = PathBuf::from(cert);
    validate(action, tld, &cert)?;
    match platform().os {
        Os::Linux => return linux::perform(action, tld, port, &cert),
        Os::Windows => return windows::perform(action, tld, &cert),
        Os::Macos => {}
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
        }
        "undo" => {
            if fs::read_to_string(&file).is_ok_and(|s| s == ours) {
                fs::remove_file(&file)?;
            }
            write_hosts(&[])?;
        }
        _ => unreachable!(),
    }
    Ok(())
}

/// macOS: trust (or stop trusting) BocaServ's CA for this user. Runs as the user, not root, so macOS can show
/// its own password dialog; Safari, Chrome and Edge all honour the user's trust settings.
fn mac_trust(action: &str) -> Result<()> {
    let cert = ca_cert();
    if !cert.is_file() {
        if action == "undo" {
            return Ok(());
        }
        bail!(
            "{} does not exist yet (start the web server once first)",
            cert.display()
        );
    }
    let keychain = dirs::home_dir()
        .unwrap_or_default()
        .join("Library/Keychains/login.keychain-db");
    let mut cmd = Command::new("security");
    if action == "setup" {
        cmd.args(["add-trusted-cert", "-r", "trustRoot", "-k"])
            .arg(&keychain)
            .arg(&cert);
    } else {
        cmd.arg("remove-trusted-cert").arg(&cert);
    }
    let out = cmd.output()?;
    if !out.status.success() && action == "setup" {
        bail!(
            "trusting the certificate failed or was cancelled: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(())
}

/// Windows: UAC prompt via PowerShell, an NRPT rule sending .test to the DNS responder, the CA in the machine's Root store.
mod windows {
    use super::*;

    const HOSTS: &str = r"C:\Windows\System32\drivers\etc\hosts";
    const BEGIN: &str = "# BocaServ start (managed by BocaServ; do not edit)";
    const END: &str = "# BocaServ end";

    fn ps_quote(s: &str) -> String {
        format!("'{}'", s.replace('\'', "''"))
    }

    /// Run `args` (exe first) elevated and wait for it; the UAC prompt is Windows' own.
    pub fn run_elevated(args: &[String]) -> Result<()> {
        // ArgumentList is one string: wrap each argument in double quotes (none of ours contain any).
        let list = args[1..]
            .iter()
            .map(|a| format!("\"{a}\""))
            .collect::<Vec<_>>()
            .join(" ");
        let script = format!(
            "$p = Start-Process -FilePath {} -ArgumentList {} -Verb RunAs -Wait -PassThru -WindowStyle Hidden; exit $p.ExitCode",
            ps_quote(&args[0]),
            ps_quote(&list)
        );
        let status = Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .status()?;
        if !status.success() {
            bail!("admin step failed or was cancelled");
        }
        Ok(())
    }

    /// `hosts` with BocaServ's block replaced by `names` (removed when empty).
    pub fn hosts_with(hosts: &str, names: &[String]) -> String {
        let mut out = Vec::new();
        let mut inside = false;
        for line in hosts.lines() {
            if line.trim() == BEGIN {
                inside = true;
            } else if line.trim() == END {
                inside = false;
            } else if !inside {
                out.push(line.to_string());
            }
        }
        while out.last().is_some_and(|l| l.trim().is_empty()) {
            out.pop();
        }
        if !names.is_empty() {
            out.push(String::new());
            out.push(BEGIN.into());
            for n in names {
                out.push(format!("127.0.0.1 {n}"));
                out.push(format!("::1 {n}"));
            }
            out.push(END.into());
        }
        out.join("\r\n") + "\r\n"
    }

    /// PowerShell that removes BocaServ's NRPT rules and, for setup, sends `.<tld>` to the DNS responder.
    pub fn nrpt_script(action: &str, tld: &str) -> String {
        let mut s = format!(
            "Get-DnsClientNrptRule | Where-Object Comment -eq '{NRPT_COMMENT}' | Remove-DnsClientNrptRule -Force; "
        );
        if action == "setup" {
            s += &format!(
                "Add-DnsClientNrptRule -Namespace '.{tld}' -NameServers '127.0.0.1' -Comment '{NRPT_COMMENT}' | Out-Null; "
            );
        }
        s + "Clear-DnsClientCache"
    }

    const NRPT_COMMENT: &str = "BocaServ";

    pub fn perform(action: &str, tld: &str, cert: &Path) -> Result<()> {
        // .test names now come from the DNS responder; drop the hosts block older versions wrote.
        if let Ok(hosts) = fs::read_to_string(HOSTS)
            && hosts.contains(BEGIN)
        {
            fs::write(HOSTS, hosts_with(&hosts, &[]))?;
        }
        let status = Command::new("powershell")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                &nrpt_script(action, tld),
            ])
            .status()?;
        if !status.success() && action == "setup" {
            bail!("pointing .{tld} at BocaServ's DNS failed");
        }
        if action == "setup" {
            if !cert.is_file() {
                bail!(
                    "{} does not exist yet (run `boca start` once first)",
                    cert.display()
                );
            }
            let status = Command::new("certutil")
                .args(["-addstore", "-f", "Root"])
                .arg(cert)
                .status()?;
            if !status.success() {
                bail!("trusting the certificate failed");
            }
        } else if cert.is_file() {
            let script = format!(
                "$c = New-Object System.Security.Cryptography.X509Certificates.X509Certificate2({}); Get-ChildItem \"Cert:\\LocalMachine\\Root\\$($c.Thumbprint)\" -ErrorAction SilentlyContinue | Remove-Item",
                ps_quote(&cert.to_string_lossy())
            );
            let _ = Command::new("powershell")
                .args(["-NoProfile", "-NonInteractive", "-Command", &script])
                .status();
        }
        Ok(())
    }

    pub fn describe(action: &str) -> Vec<String> {
        if action == "setup" {
            vec![
                "add a DNS rule (NRPT) sending .test to BocaServ's DNS on 127.0.0.1".into(),
                format!("certutil -addstore -f Root \"{}\"", ca_cert().display()),
            ]
        } else {
            vec![
                "remove BocaServ's DNS rule (NRPT)".into(),
                "remove BocaServ's certificate from the Root store".into(),
            ]
        }
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn hosts_block_is_replaced_not_duplicated() {
            let base = "127.0.0.1 localhost\r\n";
            let once = super::hosts_with(base, &["shop.test".into()]);
            assert!(
                once.contains("127.0.0.1 shop.test") && once.starts_with("127.0.0.1 localhost")
            );
            let twice = super::hosts_with(&once, &["blog.test".into()]);
            assert!(!twice.contains("shop.test") && twice.contains("blog.test"));
            assert_eq!(twice.matches(super::BEGIN).count(), 1);
            assert_eq!(super::hosts_with(&twice, &[]), "127.0.0.1 localhost\r\n");
        }

        #[test]
        fn nrpt_rule_is_replaced_on_setup_and_only_removed_on_undo() {
            let setup = super::nrpt_script("setup", "test");
            assert!(setup.contains("Remove-DnsClientNrptRule"));
            assert!(setup.contains("-Namespace '.test' -NameServers '127.0.0.1'"));
            let undo = super::nrpt_script("undo", "test");
            assert!(undo.contains("Remove-DnsClientNrptRule") && !undo.contains("Add-"));
        }
    }
}

/// Linux: systemd-resolved for DNS, the distro CA store for HTTPS, and setcap so Caddy can bind 80/443.
mod linux {
    use super::*;

    const RESOLVED_DIR: &str = "/etc/systemd/resolved.conf.d";
    const DEBIAN_CA: &str = "/usr/local/share/ca-certificates/bocaserv-root.crt";
    const FEDORA_CA: &str = "/etc/pki/ca-trust/source/anchors/bocaserv-root.crt";

    pub fn resolved_conf(tld: &str, port: u16) -> String {
        format!("# Added by BocaServ\n[Resolve]\nDNS=127.0.0.1:{port}\nDomains=~{tld}\n")
    }

    fn resolved_file() -> PathBuf {
        Path::new(RESOLVED_DIR).join("bocaserv.conf")
    }

    /// Caddy binaries next to the certificate's BocaServ folder: <home>/tools/caddy/<version>/caddy.
    fn caddy_binaries(cert: &Path) -> Vec<PathBuf> {
        let home = PathBuf::from(cert.to_string_lossy().trim_end_matches(CERT_SUFFIX));
        fs::read_dir(home.join("tools/caddy"))
            .map(|d| {
                d.flatten()
                    .map(|e| e.path().join("caddy"))
                    .filter(|p| p.is_file())
                    .collect()
            })
            .unwrap_or_default()
    }

    fn run(cmd: &str, args: &[&str]) -> Result<()> {
        let status = Command::new(cmd)
            .args(args)
            .status()
            .with_context(|| format!("running {cmd}"))?;
        if !status.success() {
            bail!("{cmd} {} failed", args.join(" "));
        }
        Ok(())
    }

    pub fn perform(action: &str, tld: &str, port: u16, cert: &Path) -> Result<()> {
        let conf = resolved_file();
        let ours = resolved_conf(tld, port);
        let has_resolved = run("systemctl", &["is-active", "--quiet", "systemd-resolved"]).is_ok();
        let (ca_copy, ca_update): (&str, &[&str]) =
            if Path::new("/usr/local/share/ca-certificates").is_dir() {
                (DEBIAN_CA, &["update-ca-certificates"])
            } else {
                (FEDORA_CA, &["update-ca-trust", "extract"])
            };
        if action == "setup" {
            if has_resolved {
                fs::create_dir_all(RESOLVED_DIR)?;
                fs::write(&conf, &ours)?;
                run("systemctl", &["restart", "systemd-resolved"])?;
            } else {
                // shortcut: without systemd-resolved .test names need /etc/hosts entries; manage them when a user asks.
                eprintln!(
                    "Note: systemd-resolved is not running, so .{tld} names were not set up; add them to /etc/hosts."
                );
            }
            if !cert.is_file() {
                bail!(
                    "{} does not exist yet (run `boca start` once first)",
                    cert.display()
                );
            }
            fs::copy(cert, ca_copy)?;
            run(ca_update[0], &ca_update[1..])?;
            for caddy in caddy_binaries(cert) {
                run(
                    "setcap",
                    &["cap_net_bind_service=+ep", &caddy.to_string_lossy()],
                )?;
            }
        } else {
            if fs::read_to_string(&conf).is_ok_and(|s| s == ours) {
                fs::remove_file(&conf)?;
                let _ = run("systemctl", &["restart", "systemd-resolved"]);
            }
            if Path::new(ca_copy).is_file() {
                fs::remove_file(ca_copy)?;
                let _ = run(ca_update[0], &ca_update[1..]);
            }
            for caddy in caddy_binaries(cert) {
                let _ = run("setcap", &["-r", &caddy.to_string_lossy()]);
            }
        }
        Ok(())
    }

    pub fn describe(action: &str, tld: &str, port: u16) -> Vec<String> {
        let cert = ca_cert();
        if action == "setup" {
            vec![
                format!(
                    "write {} (DNS=127.0.0.1:{port}, Domains=~{tld}) and restart systemd-resolved",
                    resolved_file().display()
                ),
                format!(
                    "copy \"{}\" into the system CA store and update it",
                    cert.display()
                ),
                "setcap cap_net_bind_service=+ep on BocaServ's Caddy, so it can use ports 80/443"
                    .into(),
            ]
        } else {
            vec![
                format!("remove {} if BocaServ wrote it", resolved_file().display()),
                "remove BocaServ's certificate from the system CA store".into(),
                "remove the port capability from BocaServ's Caddy".into(),
            ]
        }
    }
}

/// The root steps for `action`, for `--dry-run` and for review.
pub fn describe(action: &str, tld: &str, port: u16) -> Vec<String> {
    if platform().os == Os::Linux {
        return linux::describe(action, tld, port);
    }
    if platform().os == Os::Windows {
        return windows::describe(action);
    }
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
                "as you (macOS asks for your password): security add-trusted-cert -r trustRoot -k ~/Library/Keychains/login.keychain-db \"{}\"",
                cert.display()
            ),
        ],
        _ => vec![
            format!(
                "remove {} if BocaServ wrote it",
                resolver_file(tld).display()
            ),
            format!(
                "as you: security remove-trusted-cert \"{}\"",
                cert.display()
            ),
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
    let c = cert.to_string_lossy().replace('\\', "/");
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
    fn hosts_block_is_replaced_and_removed_without_touching_other_lines() {
        let names: Vec<String> = (1..=9).map(|i| format!("s{i}.test")).collect();
        let base = "127.0.0.1\tlocalhost\n127.0.0.1 mine.test\n";
        let with = with_hosts_block(base, &names);
        assert!(with.starts_with(base));
        assert!(with.contains(
            "127.0.0.1 s1.test s2.test s3.test s4.test s5.test s6.test s7.test s8.test\n"
        ));
        assert!(with.contains("::1 s9.test\n"));
        assert_eq!(with_hosts_block(&with, &names), with, "already in sync");
        let fewer = with_hosts_block(&with, &names[..1]);
        assert!(!fewer.contains("s2.test") && fewer.contains("127.0.0.1 s1.test\n"));
        assert_eq!(with_hosts_block(&with, &[]), base);
    }

    #[test]
    fn hosts_names_must_be_plain_names_under_the_tld() {
        let ok = |n: &str| validate_hosts("test", &[n.to_string()]).is_ok();
        assert!(ok("pcrm-e2e.test") && ok("a.b.test"));
        assert!(
            !ok("evil.com") && !ok("x.test\n1.2.3.4 bank.com") && !ok("x test") && !ok(".test")
        );
        assert!(!ok("UPPER.test") && !ok("a..test"));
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
