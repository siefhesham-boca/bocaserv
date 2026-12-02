import { openUrl } from "@tauri-apps/plugin-opener";
import { api, startAll, stopAll, TOOL_NAMES } from "../api";
import type { PageKey } from "../App";
import { Page, Toast, useAction, useLoad } from "../ui";

/** At a glance: is the stack up, what is stopped, and your sites. Details live on their own pages. */
export default function Overview({ tick, go }: { tick: number; go: (p: PageKey) => void }) {
  const { data: services, reload: reloadServices } = useLoad(api.servicesStatus, [tick]);
  const { data: web, reload: reloadWeb } = useLoad(api.sitesRunning, [tick]);
  const { data: installed } = useLoad(api.toolsInstalled, [tick]);
  const { data: sites } = useLoad(api.sitesList, [tick]);
  const { data: checks } = useLoad(api.doctorChecks, [tick]);
  const action = useAction();
  const reload = () => (reloadServices(), reloadWeb());
  const run = (key: string, label: string, fn: () => Promise<unknown>) => action.run(key, label, async () => (await fn(), reload()));

  const mine = services?.filter((s) => s.version) ?? [];
  const up = mine.filter((s) => s.running).length;
  const stopped = mine.filter((s) => !s.running);
  const anyRunning = !!web || up > 0;
  const missing = checks?.filter((c) => !c.ok && c.required) ?? [];
  const php = installed?.php ?? [];
  const node = installed?.node ?? [];

  return (
    <Page
      title="Overview"
      subtitle={!services ? "Checking…" : anyRunning ? "Your local stack is up." : "Everything is off. Start what your projects need."}
      actions={
        anyRunning ? (
          <button className="btn" disabled={!!action.busy} onClick={() => run("all", "Stopping everything…", stopAll)}>
            Stop everything
          </button>
        ) : (
          <button className="btn primary" disabled={!!action.busy || !installed?.caddy.length} onClick={() => run("all", "Starting everything…", startAll)}>
            Start everything
          </button>
        )
      }
    >
      {missing.length > 0 && (
        <div className="banner">
          <div className="grow">
            <h3>Finish setting up BocaServ</h3>
            <p className="muted">
              {missing.map((c) => c.name).join(", ")} still need{missing.length === 1 ? "s" : ""} attention.
            </p>
          </div>
          <button className="btn primary" onClick={() => go("settings")}>
            Set up
          </button>
        </div>
      )}

      <div className="stats">
        <button className="stat" onClick={() => go("services")}>
          <span className="stat-label">
            <span className={`dot${web ? " on" : ""}`} aria-hidden /> Web server
          </span>
          <span className="stat-value">{web == null ? "…" : web ? "Running" : "Stopped"}</span>
        </button>
        <button className="stat" onClick={() => go("services")}>
          <span className="stat-label">Services</span>
          <span className="stat-value">
            {up}
            <span className="faint"> of {mine.length} running</span>
          </span>
        </button>
        <button className="stat" onClick={() => go("sites")}>
          <span className="stat-label">Sites</span>
          <span className="stat-value">{sites?.length ?? "…"}</span>
        </button>
        <button className="stat" onClick={() => go("versions")}>
          <span className="stat-label">PHP and Node</span>
          <span className="stat-value small">
            {php.length ? `PHP ${php[php.length - 1]}` : "No PHP"}
            <span className="faint">{node.length ? ` · Node ${node[node.length - 1].split(".")[0]}` : ""}</span>
          </span>
        </button>
      </div>

      {stopped.length > 0 && (
        <section className="group">
          <h2 className="group-title">Stopped</h2>
          <div className="list">
            {stopped.map((s) => (
              <div className="svc-row" key={s.tool}>
                <span className={`dot${action.busy?.key === s.tool ? " busy" : ""}`} aria-hidden />
                <div className="grow title">{TOOL_NAMES[s.tool]}</div>
                <span className="mono muted">{s.version}</span>
                <span className="mono muted port">:{s.port}</span>
                <button className="btn sm" disabled={!!action.busy} onClick={() => run(s.tool, `Starting ${TOOL_NAMES[s.tool]}…`, () => api.serviceStart(s.tool))}>
                  Start
                </button>
              </div>
            ))}
          </div>
        </section>
      )}

      <section className="group">
        <div className="group-head">
          <h2 className="group-title">Sites</h2>
          <button className="btn ghost sm" onClick={() => go("sites")}>
            All sites
          </button>
        </div>
        {sites && sites.length === 0 ? (
          <div className="empty">
            <h3>Add your first project</h3>
            <p className="muted">Point BocaServ at a folder and it's served at https://name.test.</p>
            <button className="btn primary" onClick={() => go("sites")}>
              Add a project
            </button>
          </div>
        ) : (
          <div className="list">
            {sites?.slice(0, 8).map((s) => (
              <div className="svc-row" key={s.name}>
                <div className="grow">
                  <div className="title">{s.name}</div>
                  <div className="sub mono">{s.url}</div>
                </div>
                <span className="muted">{s.driver === "proxy" ? "Proxy" : s.php ? `${s.driver} · PHP ${s.php}` : s.driver}</span>
                <button className="btn ghost sm" onClick={() => openUrl(s.url)}>
                  Open
                </button>
              </div>
            ))}
          </div>
        )}
      </section>
      <Toast action={action} />
    </Page>
  );
}
