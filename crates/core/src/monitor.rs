//! System monitor: CPU, memory, disks, network, processes (with what BocaServ runs marked), and the AI coding CLIs
//! on this machine (signed in, plan, tokens used in the last day, read from their own local files).

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};

use anyhow::{Result, anyhow, bail};
use serde::Serialize;
use sysinfo::{Disks, Networks, Pid, ProcessesToUpdate, System};

use crate::paths;

#[derive(Debug, Clone, Serialize)]
pub struct Disk {
    pub name: String,
    pub mount: String,
    pub total: u64,
    pub available: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Process {
    pub pid: u32,
    pub name: String,
    /// Percent of one core (can pass 100 on several cores).
    pub cpu: f32,
    pub memory: u64,
    /// The BocaServ tool it belongs to ("mysql", "php", …), when it runs from BocaServ's folder.
    pub bocaserv: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Usage {
    pub cpu: f32,
    pub memory: u64,
    pub processes: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct Snapshot {
    pub cpu: f32,
    pub cores: usize,
    pub memory_used: u64,
    pub memory_total: u64,
    pub swap_used: u64,
    pub swap_total: u64,
    pub uptime: u64,
    pub disks: Vec<Disk>,
    /// Bytes per second since the previous snapshot, all interfaces.
    pub net_rx: u64,
    pub net_tx: u64,
    /// Per BocaServ tool: everything running from its folder, added up.
    pub services: std::collections::BTreeMap<String, Usage>,
    /// The busiest processes first.
    pub processes: Vec<Process>,
}

struct State {
    sys: System,
    nets: Networks,
    at: Instant,
}

/// The monitor's readings, kept between calls so CPU and network rates are measured since the previous one.
fn with_state<T>(f: impl FnOnce(&mut State) -> Result<T>) -> Result<T> {
    static S: OnceLock<Mutex<Option<State>>> = OnceLock::new();
    let mut guard = S
        .get_or_init(|| Mutex::new(None))
        .lock()
        .map_err(|_| anyhow!("monitor state poisoned"))?;
    if guard.is_none() {
        let mut sys = System::new().map_err(|e| anyhow!("reading the system: {e:?}"))?;
        sys.refresh_cpu_usage();
        sys.refresh_processes(ProcessesToUpdate::All, true);
        *guard = Some(State {
            sys,
            nets: Networks::new_with_refreshed_list()
                .map_err(|e| anyhow!("reading the network: {e:?}"))?,
            at: Instant::now(),
        });
    }
    f(guard.as_mut().expect("set above"))
}

/// The tool a program under `<home>/tools/<tool>/…` belongs to.
fn tool_of(exe: &Path, tools: &Path) -> Option<String> {
    let rest = exe.strip_prefix(tools).ok()?;
    Some(
        rest.components()
            .next()?
            .as_os_str()
            .to_string_lossy()
            .into_owned(),
    )
}

/// Usage since the previous call (CPU needs two readings: the first call after start reads ~0).
pub fn snapshot(limit: usize) -> Result<Snapshot> {
    let disks = Disks::new_with_refreshed_list()
        .map_err(|e| anyhow!("reading disks: {e:?}"))?
        .iter()
        .filter(|d| d.total_space() > 0)
        .map(|d| Disk {
            name: d.name().to_string_lossy().into_owned(),
            mount: d.mount_point().display().to_string(),
            total: d.total_space(),
            available: d.available_space(),
        })
        .collect();
    with_state(|st| read(st, limit, disks))
}

fn read(st: &mut State, limit: usize, disks: Vec<Disk>) -> Result<Snapshot> {
    if st.at.elapsed() < sysinfo::MINIMUM_CPU_UPDATE_INTERVAL {
        std::thread::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL);
    }
    let secs = st.at.elapsed().as_secs_f64().max(0.001);
    st.at = Instant::now();
    st.sys.refresh_cpu_usage();
    st.sys.refresh_memory();
    st.sys.refresh_processes(ProcessesToUpdate::All, true);
    st.nets.refresh(true);
    let (rx, tx) = st.nets.iter().fold((0, 0), |(r, t), (_, d)| {
        (r + d.received(), t + d.transmitted())
    });
    let tools = paths::tool_dir("x")
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default();
    let tools = paths::canonical(&tools).unwrap_or(tools);
    let mut processes: Vec<Process> = st
        .sys
        .processes()
        .values()
        .map(|p| Process {
            pid: p.pid().as_u32(),
            name: p.name().to_string_lossy().into_owned(),
            cpu: p.cpu_usage(),
            memory: p.memory(),
            bocaserv: p.exe().and_then(|e| tool_of(e, &tools)),
        })
        .collect();
    processes.sort_by(|a, b| b.cpu.total_cmp(&a.cpu).then(b.memory.cmp(&a.memory)));
    let mut services: std::collections::BTreeMap<String, Usage> = Default::default();
    for p in &processes {
        if let Some(t) = &p.bocaserv {
            let u = services.entry(t.clone()).or_default();
            u.cpu += p.cpu;
            u.memory += p.memory;
            u.processes += 1;
        }
    }
    processes.truncate(limit);
    Ok(Snapshot {
        cpu: st.sys.global_cpu_usage(),
        cores: st.sys.cpus().len(),
        memory_used: st.sys.used_memory(),
        memory_total: st.sys.total_memory(),
        swap_used: st.sys.used_swap(),
        swap_total: st.sys.total_swap(),
        uptime: System::uptime().unwrap_or(0),
        disks,
        net_rx: (rx as f64 / secs) as u64,
        net_tx: (tx as f64 / secs) as u64,
        processes,
        services,
    })
}

/// End process `pid` (the caller asks the user first). Refuses BocaServ itself.
pub fn kill(pid: u32) -> Result<()> {
    if pid == std::process::id() {
        bail!("that is BocaServ itself");
    }
    with_state(|st| {
        let p = st
            .sys
            .process(Pid::from_u32(pid))
            .ok_or_else(|| anyhow!("no process {pid}"))?;
        if !p.kill() {
            bail!(
                "could not end {} ({pid}); it may belong to another user",
                p.name().to_string_lossy()
            );
        }
        Ok(())
    })
}

// ---- AI coding CLIs ----

#[derive(Debug, Clone, Serialize)]
pub struct AiCli {
    pub name: String,
    /// Where the CLI is, if it is installed.
    pub path: Option<String>,
    pub signed_in: bool,
    /// The plan or account kind, as far as the CLI's own files say.
    pub plan: Option<String>,
    /// Input + output tokens in sessions active in the last 24 hours (from its local session logs).
    pub tokens_24h: u64,
}

pub(crate) fn which(name: &str) -> Option<PathBuf> {
    let home = dirs::home_dir()?;
    let extra = [
        home.join(".local/bin"),
        PathBuf::from("/opt/homebrew/bin"),
        PathBuf::from("/usr/local/bin"),
    ];
    std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .chain(extra)
        // Windows: npm installs CLIs (codex, claude) as .cmd launchers next to no .exe.
        .flat_map(|d| {
            [
                d.join(crate::proc::exe(name)),
                d.join(format!("{name}.cmd")),
            ]
        })
        .filter(|p| cfg!(windows) || p.extension().is_none_or(|x| x != "cmd"))
        .find(|p| p.is_file())
}

/// `.jsonl` files under `dir` changed in the last day.
fn recent_logs(dir: &Path, out: &mut Vec<PathBuf>, depth: u8) {
    let day = SystemTime::now() - Duration::from_secs(86_400);
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() && depth > 0 {
            recent_logs(&p, out, depth - 1);
        } else if p.extension().is_some_and(|x| x == "jsonl")
            && e.metadata()
                .and_then(|m| m.modified())
                .is_ok_and(|t| t > day)
        {
            out.push(p);
        }
    }
}

/// Sum of the numbers after `"<key>":` on every line of `files` that contains `marker`.
fn sum_fields(files: &[PathBuf], marker: &str, keys: &[&str]) -> u64 {
    let mut total = 0;
    for f in files {
        let Ok(text) = std::fs::read_to_string(f) else {
            continue;
        };
        for line in text.lines().filter(|l| l.contains(marker)) {
            for k in keys {
                let pat = format!("\"{k}\":");
                if let Some(i) = line.find(&pat) {
                    let n: String = line[i + pat.len()..]
                        .chars()
                        .take_while(|c| c.is_ascii_digit())
                        .collect();
                    total += n.parse::<u64>().unwrap_or(0);
                }
            }
        }
    }
    total
}

fn claude() -> AiCli {
    let home = dirs::home_dir().unwrap_or_default();
    let account: serde_json::Value = std::fs::read_to_string(home.join(".claude.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    let acct = &account["oauthAccount"];
    let plan = acct["organizationRateLimitTier"]
        .as_str()
        .or(acct["organizationType"].as_str())
        .map(|t| t.trim_start_matches("default_").replace('_', " "));
    let mut logs = Vec::new();
    recent_logs(&home.join(".claude/projects"), &mut logs, 2);
    AiCli {
        name: "Claude Code".into(),
        path: which("claude").map(|p| p.display().to_string()),
        signed_in: acct.is_object(),
        plan,
        tokens_24h: sum_fields(&logs, "\"usage\":", &["input_tokens", "output_tokens"]),
    }
}

fn codex() -> AiCli {
    let home = dirs::home_dir().unwrap_or_default();
    let auth: serde_json::Value = std::fs::read_to_string(home.join(".codex/auth.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    // The ChatGPT sign-in's id token carries the plan; read its claims (display only, nothing is verified or sent).
    let plan = auth["tokens"]["id_token"].as_str().and_then(|jwt| {
        use base64::Engine;
        let claims = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(jwt.split('.').nth(1)?)
            .ok()?;
        let v: serde_json::Value = serde_json::from_slice(&claims).ok()?;
        v["https://api.openai.com/auth"]["chatgpt_plan_type"]
            .as_str()
            .map(|p| format!("ChatGPT {p}"))
    });
    let plan = plan.or_else(|| {
        auth["OPENAI_API_KEY"]
            .as_str()
            .map(|_| "API key".to_string())
    });
    let mut logs = Vec::new();
    recent_logs(&home.join(".codex/sessions"), &mut logs, 3);
    AiCli {
        name: "Codex".into(),
        path: which("codex").map(|p| p.display().to_string()),
        signed_in: auth["tokens"].is_object() || auth["OPENAI_API_KEY"].is_string(),
        plan,
        tokens_24h: sum_fields(
            &logs,
            "\"last_token_usage\"",
            &["input_tokens", "output_tokens"],
        ),
    }
}

/// Claude Code and Codex on this machine.
pub fn ai_clis() -> Vec<AiCli> {
    vec![claude(), codex()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_tool_and_sums_fields() {
        let tools = Path::new("/h/tools");
        assert_eq!(
            tool_of(Path::new("/h/tools/mysql/8.4/bin/mysqld"), tools).as_deref(),
            Some("mysql")
        );
        assert_eq!(tool_of(Path::new("/usr/bin/ls"), tools), None);
        let f = std::env::temp_dir().join(format!("boca-mon-{}.jsonl", std::process::id()));
        std::fs::write(
            &f,
            "{\"usage\":{\"input_tokens\":10,\"output_tokens\":5}}\n{\"other\":1}\n",
        )
        .unwrap();
        assert_eq!(
            sum_fields(
                std::slice::from_ref(&f),
                "\"usage\":",
                &["input_tokens", "output_tokens"]
            ),
            15
        );
        std::fs::remove_file(&f).unwrap();
    }
}
