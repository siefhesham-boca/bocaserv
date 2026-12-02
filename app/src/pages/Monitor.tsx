import { useEffect, useState } from "react";
import { ask, message } from "@tauri-apps/plugin-dialog";
import { monitorApi, Snapshot, Tool, TOOL_NAMES } from "../api";
import { Page, useLoad } from "../ui";

const gb = (b: number) => `${(b / 1e9).toFixed(1)} GB`;
const mb = (b: number) => (b >= 1e9 ? gb(b) : `${Math.round(b / 1e6)} MB`);
const rate = (b: number) => (b >= 1e6 ? `${(b / 1e6).toFixed(1)} MB/s` : `${Math.round(b / 1024)} KB/s`);
const pct = (n: number) => `${n.toFixed(0)}%`;
const label = (t: string) => TOOL_NAMES[t as Tool] ?? t;

/** Live system usage, what BocaServ runs, every process (end one), and the AI coding CLIs on this machine. */
export default function Monitor() {
  const [snap, setSnap] = useState<Snapshot | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [filter, setFilter] = useState("");
  const { data: ai } = useLoad(monitorApi.ai, []);

  useEffect(() => {
    let alive = true;
    const tick = () => document.visibilityState === "visible" && monitorApi.snapshot(300).then((s) => alive && (setSnap(s), setError(null)), (e) => alive && setError(String(e)));
    tick();
    const t = setInterval(tick, 2000);
    return () => ((alive = false), clearInterval(t));
  }, []);

  const end = async (pid: number, name: string) => {
    if (!(await ask(`End ${name} (${pid})? Unsaved work in it is lost.`, { title: "End process", kind: "warning", okLabel: "End process" }))) return;
    monitorApi.kill(pid).catch((e) => message(String(e), { title: "End process", kind: "error" }));
  };
  const disk = snap?.disks.find((d) => d.mount === "/" || /^[A-Z]:\\?$/.test(d.mount)) ?? snap?.disks[0];
  const procs = snap?.processes.filter((p) => !filter || p.name.toLowerCase().includes(filter.toLowerCase()) || String(p.pid) === filter) ?? [];

  return (
    <Page title="Monitor" subtitle="This computer right now, refreshed every 2 seconds.">
      {error && <p className="muted">{error}</p>}
      <div className="meters">
        <Meter title="CPU" value={snap ? pct(snap.cpu) : "…"} sub={snap ? `${snap.cores} cores` : ""} fill={snap?.cpu} />
        <Meter title="Memory" value={snap ? gb(snap.memory_used) : "…"} sub={snap ? `of ${gb(snap.memory_total)}` : ""} fill={snap ? (snap.memory_used / snap.memory_total) * 100 : undefined} />
        <Meter title="Disk" value={disk ? `${gb(disk.available)} free` : "…"} sub={disk ? `of ${gb(disk.total)}` : ""} fill={disk ? (1 - disk.available / disk.total) * 100 : undefined} />
        <Meter title="Network" value={snap ? `↓ ${rate(snap.net_rx)}` : "…"} sub={snap ? `↑ ${rate(snap.net_tx)}` : ""} />
      </div>

      <section className="stack">
        <h2 className="section-title">AI coding tools</h2>
        <div className="cards">
          {ai?.map((a) => (
            <article className="card" key={a.name}>
              <div className="title">{a.name}</div>
              <div className="sub">{!a.path ? "Not installed" : !a.signed_in ? "Installed, not signed in" : `Signed in${a.plan ? ` · ${a.plan}` : ""}`}</div>
              {a.path && <p className="muted">{a.tokens_24h.toLocaleString()} tokens in sessions of the last 24 hours</p>}
            </article>
          ))}
        </div>
      </section>

      <section className="stack">
        <h2 className="section-title">BocaServ</h2>
        <div className="list">
          {snap && Object.keys(snap.services).length === 0 && <span className="muted">Nothing BocaServ runs is active.</span>}
          {snap &&
            Object.entries(snap.services)
              .sort((a, b) => b[1].memory - a[1].memory)
              .map(([t, u]) => (
                <div className="list-row" key={t}>
                  <span className="grow title">{label(t)}</span>
                  <span className="muted">{u.processes} process{u.processes === 1 ? "" : "es"}</span>
                  <span className="mono num">{pct(u.cpu)}</span>
                  <span className="mono num">{mb(u.memory)}</span>
                </div>
              ))}
        </div>
      </section>

      <section className="stack">
        <div className="row">
          <h2 className="section-title grow">Processes</h2>
          <input placeholder="Search by name or pid" aria-label="Search processes" value={filter} onChange={(e) => setFilter(e.target.value)} />
        </div>
        <div className="list proc-list">
          {procs.map((p) => (
            <div className="list-row" key={p.pid}>
              <span className="mono num">{p.pid}</span>
              <span className="grow">
                {p.name}
                {p.bocaserv && <span className="pill">{label(p.bocaserv)}</span>}
              </span>
              <span className="mono num">{p.cpu.toFixed(1)}%</span>
              <span className="mono num">{mb(p.memory)}</span>
              <button className="btn sm" onClick={() => end(p.pid, p.name)}>
                End
              </button>
            </div>
          ))}
        </div>
      </section>
    </Page>
  );
}

function Meter({ title, value, sub, fill }: { title: string; value: string; sub: string; fill?: number }) {
  return (
    <article className="card meter">
      <span className="muted">{title}</span>
      <span className="meter-value">{value}</span>
      <span className="sub">{sub}</span>
      {fill != null && (
        <div className="bar" role="meter" aria-label={title} aria-valuenow={Math.round(fill)} aria-valuemin={0} aria-valuemax={100}>
          <div style={{ width: `${Math.min(100, Math.max(0, fill))}%` }} />
        </div>
      )}
    </article>
  );
}
