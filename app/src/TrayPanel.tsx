import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import logo from "./logo.svg";
import { api, IDENTITY, ServiceStatus, Tool, TOOL_NAMES } from "./api";

type Row = { key: Tool | "web"; name: string; detail: string; running: boolean };

const Play = () => (
  <svg viewBox="0 0 16 16" aria-hidden>
    <path d="M5 3.5v9l7.5-4.5z" fill="currentColor" />
  </svg>
);
const Stop = () => (
  <svg viewBox="0 0 16 16" aria-hidden>
    <rect x="4" y="4" width="8" height="8" rx="1.5" fill="currentColor" />
  </svg>
);
const Restart = () => (
  <svg viewBox="0 0 16 16" aria-hidden fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round">
    <path d="M12.8 7.2A4.9 4.9 0 1 0 11.4 11" />
    <path d="M13 3.4v3.9H9.1" />
  </svg>
);

/** The menu-bar panel: every installed service with its state and Start / Stop / Restart. */
export default function TrayPanel() {
  const [services, setServices] = useState<ServiceStatus[] | null>(null);
  const [web, setWeb] = useState(false);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const load = () => Promise.all([api.servicesStatus(), api.sitesRunning()]).then(([s, w]) => (setServices(s), setWeb(w)), (e) => setError(String(e)));
  useEffect(() => {
    load();
    const t = setInterval(() => document.visibilityState === "visible" && load(), 3000);
    const off = listen("state-changed", load);
    window.addEventListener("focus", load);
    return () => (clearInterval(t), void off.then((f) => f()), window.removeEventListener("focus", load));
  }, []);

  const run = async (key: string, f: () => Promise<unknown>) => {
    setBusy(key);
    setError(null);
    try {
      await f();
    } catch (e) {
      setError(String(e));
    }
    await load();
    setBusy(null);
  };
  const act = (row: Row, what: "start" | "stop" | "restart") =>
    run(row.key, async () => {
      if (row.key === "web") {
        if (what !== "start") await api.sitesStop();
        if (what !== "stop") await api.sitesStart();
      } else {
        if (what !== "start") await api.serviceStop(row.key);
        if (what !== "stop") await api.serviceStart(row.key);
      }
    });

  const rows: Row[] = [
    { key: "web", name: "Web server", detail: "Sites over HTTP and HTTPS", running: web },
    ...(services ?? [])
      .filter((s) => s.version)
      .map((s) => ({ key: s.tool, name: TOOL_NAMES[s.tool], detail: `${s.version} · port ${s.port}`, running: s.running })),
  ];
  const up = rows.filter((r) => r.running).length;
  const allUp = services != null && up === rows.length;

  return (
    <div className="tray">
      <header className="tray-head">
        <img src={logo} alt="" width={28} height={28} />
        <div className="grow">
          <div className="tray-title">BocaServ</div>
          <div className="tray-sub">{services ? `${up} of ${rows.length} running` : "Checking…"}</div>
        </div>
        <button
          className={`tray-all${allUp ? "" : " go"}`}
          disabled={!!busy || !services}
          onClick={() => run("all", () => (allUp ? invoke("stop_all") : invoke("start_all")))}
        >
          {busy === "all" ? "Working…" : allUp ? "Stop all" : "Start all"}
        </button>
      </header>

      <ul className="tray-list" aria-label="Services">
        {rows.map((r) => (
          <li key={r.key} className={`tray-row${r.running ? " on" : ""}${busy === r.key ? " busy" : ""}`}>
            <span className="tray-mark" aria-hidden>
              {IDENTITY[r.key].mark}
              <i className="tray-dot" />
            </span>
            <div className="grow">
              <div className="tray-name">{r.name}</div>
              <div className="tray-detail">{busy === r.key ? "Working…" : r.running ? r.detail : "Stopped"}</div>
            </div>
            {r.running ? (
              <>
                <button className="tray-icon" title={`Restart ${r.name}`} aria-label={`Restart ${r.name}`} disabled={!!busy} onClick={() => act(r, "restart")}>
                  <Restart />
                </button>
                <button className="tray-icon" title={`Stop ${r.name}`} aria-label={`Stop ${r.name}`} disabled={!!busy} onClick={() => act(r, "stop")}>
                  <Stop />
                </button>
              </>
            ) : (
              <button className="tray-icon go" title={`Start ${r.name}`} aria-label={`Start ${r.name}`} disabled={!!busy} onClick={() => act(r, "start")}>
                <Play />
              </button>
            )}
          </li>
        ))}
      </ul>

      {error && (
        <p className="tray-error" role="alert">
          {error}
        </p>
      )}

      <footer className="tray-foot">
        <button className="tray-open" onClick={() => invoke("open_main")}>
          Open BocaServ
        </button>
        <button className="tray-quit" onClick={() => invoke("quit")}>
          Quit
        </button>
      </footer>
    </div>
  );
}
