//! Doctor: everything BocaServ needs, whether it is there, and how to fix it.

use std::net::{TcpListener, ToSocketAddrs};
use std::process::Command;

use serde::Serialize;

use crate::tools::{self, Tool};
use crate::{Os, platform, privileged, shims, sites};

#[derive(Debug, Clone, Serialize)]
pub struct Check {
    pub name: String,
    pub ok: bool,
    /// What was found, or what is wrong.
    pub detail: String,
    pub fix: Option<Fix>,
    /// Optional checks only warn.
    pub required: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "arg", rename_all = "lowercase")]
pub enum Fix {
    /// `tools::install(tool, "latest")`
    Install(Tool),
    /// `shims::install` + add the bin folder to PATH
    Shims,
    /// `boca setup`: needs the admin password
    Setup,
    /// Something the user has to do; the text says what.
    Manual(String),
}

pub fn checks() -> Vec<Check> {
    let mut out = Vec::new();
    let p = platform();
    let supported = matches!(p.os, Os::Macos | Os::Linux) && matches!(p.arch, "aarch64" | "x86_64");
    out.push(Check {
        name: "System".into(),
        ok: supported,
        detail: format!("{} {}", p.os, p.arch),
        fix: (!supported).then(|| {
            Fix::Manual("BocaServ supports macOS and Linux (x86_64, arm64) for now".into())
        }),
        required: true,
    });

    for tool in [Tool::Caddy, Tool::Php, Tool::Composer, Tool::Node] {
        let installed = tools::installed(tool).unwrap_or_default();
        out.push(Check {
            name: tool.label().to_string(),
            ok: !installed.is_empty(),
            detail: if installed.is_empty() {
                "not installed".into()
            } else {
                installed.join(", ")
            },
            fix: installed.is_empty().then_some(Fix::Install(tool)),
            required: tool != Tool::Node,
        });
    }

    let bin = shims::bin_dir();
    let on_path =
        std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).any(|d| d == bin);
    let shims_exist = shims::NAMES.iter().all(|n| bin.join(n).exists());
    out.push(Check {
        name: "Shims on PATH".into(),
        ok: on_path && shims_exist,
        detail: match (shims_exist, on_path) {
            (true, true) => bin.display().to_string(),
            (false, _) => "php/node/composer shims not created".into(),
            (true, false) => format!("{} is not on PATH", bin.display()),
        },
        fix: (!(on_path && shims_exist)).then_some(Fix::Shims),
        required: false,
    });

    let cfg = sites::load().unwrap_or_default();
    let local = |name: &str| {
        format!("{name}:80")
            .to_socket_addrs()
            .is_ok_and(|mut a| a.any(|a| a.ip().is_loopback()))
    };
    let resolves = if p.os == Os::Windows {
        // Windows uses the hosts file, so check every site's name (they are added by the admin setup).
        sites::list()
            .unwrap_or_default()
            .iter()
            .all(|s| local(&format!("{}.{}", s.name, cfg.tld)))
    } else {
        local(&format!("bocaserv-doctor.{}", cfg.tld))
    };
    out.push(Check {
        name: format!(".{} domains", cfg.tld),
        ok: resolves,
        detail: if resolves {
            "resolve to this machine".into()
        } else {
            "do not resolve to 127.0.0.1".into()
        },
        fix: (!resolves).then_some(Fix::Setup),
        required: true,
    });

    let cert = privileged::ca_cert();
    let trusted = cert.is_file() && ca_trusted(&cert);
    out.push(Check {
        name: "HTTPS certificate".into(),
        ok: trusted,
        detail: if !cert.is_file() {
            "not created yet (created on first `boca start`)".into()
        } else if trusted {
            "trusted by the system".into()
        } else {
            "not trusted by the system".into()
        },
        fix: (!trusted).then_some(Fix::Setup),
        required: true,
    });

    for (label, port) in [("HTTP port", cfg.http_port), ("HTTPS port", cfg.https_port)] {
        let ours = sites::is_running();
        let free = ours || TcpListener::bind(("0.0.0.0", port)).is_ok();
        out.push(Check {
            name: format!("{label} {port}"),
            ok: free,
            detail: if ours {
                "used by BocaServ".into()
            } else if free {
                "free".into()
            } else {
                "used by another program".into()
            },
            fix: (!free).then(|| {
                Fix::Manual(format!(
                    "stop the other web server (Valet, nginx, Apache), or `boca config {} <port>`",
                    if label == "HTTP port" {
                        "http-port"
                    } else {
                        "https-port"
                    }
                ))
            }),
            required: true,
        });
    }

    if p.os == Os::Macos {
        let clt = Command::new("xcode-select")
            .arg("-p")
            .output()
            .is_ok_and(|o| o.status.success());
        out.push(Check {
            name: "Build tools (custom PHP extensions)".into(),
            ok: clt,
            detail: if clt {
                "Xcode command line tools found".into()
            } else {
                "missing".into()
            },
            fix: (!clt).then(|| Fix::Manual("run `xcode-select --install`".into())),
            required: false,
        });
    } else {
        // Redis and custom PHP builds compile on this machine.
        let have = |c: &str| {
            Command::new("sh")
                .args(["-c", &format!("command -v {c}")])
                .output()
                .is_ok_and(|o| o.status.success())
        };
        let ok = have("cc") && have("make");
        out.push(Check {
            name: "Build tools (Redis, custom PHP extensions)".into(),
            ok,
            detail: if ok { "cc and make found".into() } else { "cc or make missing".into() },
            fix: (!ok).then(|| Fix::Manual("install them: `sudo apt install build-essential` (Debian/Ubuntu) or `sudo dnf groupinstall \"Development Tools\"` (Fedora)".into())),
            required: false,
        });
    }
    out
}

/// Apply every automatic fix (installs, shims, then the admin setup with one password prompt).
/// `exe` is the running binary (CLI or app), used for shims and the admin helper.
/// Returns one line per action, including the manual steps left to the user.
pub fn fix_all(exe: &std::path::Path) -> anyhow::Result<Vec<String>> {
    let mut log = Vec::new();
    let mut setup = false;
    for c in checks().into_iter().filter(|c| !c.ok) {
        match c.fix {
            Some(Fix::Install(tool)) => log.push(format!(
                "{tool} {} installed",
                tools::install(tool, "latest")?
            )),
            Some(Fix::Shims) => {
                let dir = shims::install(exe)?;
                log.push(format!(
                    "Shims created; add to your shell profile: export PATH=\"{}:$PATH\"",
                    dir.display()
                ));
            }
            Some(Fix::Setup) => setup = true,
            Some(Fix::Manual(what)) => log.push(format!("{}: {what}", c.name)),
            None => {}
        }
    }
    if setup {
        let cfg = sites::load()?;
        if !privileged::ca_cert().is_file() {
            // Caddy creates its CA when it issues the first certificate.
            sites::start()?;
            for _ in 0..50 {
                if privileged::ca_cert().is_file() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
        }
        privileged::run_as_root(exe, "setup", &cfg.tld, crate::dns::PORT)?;
        log.push(format!(".{} DNS and HTTPS certificate set up", cfg.tld));
    }
    Ok(log)
}

#[cfg(target_os = "macos")]
fn ca_trusted(cert: &std::path::Path) -> bool {
    Command::new("security")
        .args(["verify-cert", "-q", "-c"])
        .arg(cert)
        .output()
        .is_ok_and(|o| o.status.success())
}

#[cfg(windows)]
fn ca_trusted(cert: &std::path::Path) -> bool {
    // certutil -verify fails with an untrusted root; it succeeds once the root is in the machine's store.
    Command::new("certutil")
        .args(["-verify", "-urlfetch"])
        .arg(cert)
        .output()
        .is_ok_and(|o| {
            o.status.success()
                && !String::from_utf8_lossy(&o.stdout).contains("CERT_TRUST_IS_UNTRUSTED_ROOT")
        })
}

#[cfg(all(unix, not(target_os = "macos")))]
fn ca_trusted(cert: &std::path::Path) -> bool {
    // The combined bundle on Debian/Ubuntu, or Fedora/RHEL's.
    let Ok(ours) = std::fs::read_to_string(cert) else {
        return false;
    };
    [
        "/etc/ssl/certs/ca-certificates.crt",
        "/etc/pki/tls/certs/ca-bundle.crt",
    ]
    .iter()
    .any(|b| std::fs::read_to_string(b).is_ok_and(|b| b.contains(ours.trim())))
}
