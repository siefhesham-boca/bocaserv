import { useEffect, useRef, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, autopilotApi, AutopilotRun, AutopilotSettings, monitorApi } from "../api";
import { Modal, Page, Toast, useAction, useLoad } from "../ui";

const minutes = (r: AutopilotRun) => {
  const end = r.finished || Math.floor(Date.now() / 1000);
  const m = Math.max(0, Math.round((end - r.started) / 60));
  return m < 60 ? `${m} min` : `${Math.floor(m / 60)} h ${m % 60} min`;
};
const STATUS: Record<AutopilotRun["status"], string> = { queued: "Waiting", running: "Working", done: "Done", failed: "Failed", stopped: "Stopped" };

/** Your Linear issues, worked one at a time per project by Claude Code or Codex, with run times for Timemator. */
export default function Autopilot() {
  const { data: settings, reload: reloadSettings } = useLoad(autopilotApi.settings, []);
  const { data: tasks, error: tasksError, reload: reloadTasks } = useLoad(async () => ((await autopilotApi.settings()).linear_api_key ? autopilotApi.tasks() : null), [settings]);
  const { data: ai } = useLoad(monitorApi.ai, []);
  const [runs, setRuns] = useState<AutopilotRun[] | null>(null);
  const [timemator, setTimemator] = useState(false);
  const [editing, setEditing] = useState(false);
  const [logFor, setLogFor] = useState<string | null>(null);
  const action = useAction();

  const loadRuns = () => autopilotApi.runs().then(([r, t]) => (setRuns(r), setTimemator(t)), () => {});
  useEffect(() => {
    loadRuns();
    const t = setInterval(() => document.visibilityState === "visible" && loadRuns(), 4000);
    return () => clearInterval(t);
  }, []);
  const act = (kind: "queue" | "stop" | "remove" | "timemator", id: string, label: string) => action.run(id, label, async () => (await autopilotApi.act(kind, id), loadRuns()));

  const agents = ai?.filter((a) => a.path && (a.name.startsWith("Claude") || a.name.startsWith("Codex"))) ?? [];
  const agent = settings?.agent ? agents.find((a) => a.name.toLowerCase().startsWith(settings.agent)) : agents[0];
  const active = new Set(runs?.filter((r) => r.status === "queued" || r.status === "running").map((r) => r.id));

  return (
    <Page
      title="Autopilot"
      subtitle="Works your Linear issues with the AI coding tool on this Mac, one at a time per project. Every run ends in a pull request for you to review."
      actions={
        <button className="btn" onClick={() => setEditing(true)}>
          Settings
        </button>
      }
    >
      {settings && !settings.linear_api_key ? (
        <div className="empty">
          <h3>Connect Linear to start</h3>
          <p className="muted">Add a personal Linear API key and pick the folder for each project. Your key stays on this Mac.</p>
          <button className="btn primary" onClick={() => setEditing(true)}>
            Set up Autopilot
          </button>
        </div>
      ) : (
        <>
          <div className="stats">
            <div className="stat">
              <span className="stat-label">Agent</span>
              <span className="stat-value small">{agent ? `${agent.name}${agent.plan ? ` · ${agent.plan}` : ""}` : "Not installed"}</span>
            </div>
            <div className="stat">
              <span className="stat-label">Working now</span>
              <span className="stat-value">{runs?.filter((r) => r.status === "running").length ?? "…"}</span>
            </div>
            <div className="stat">
              <span className="stat-label">Waiting</span>
              <span className="stat-value">{runs?.filter((r) => r.status === "queued").length ?? "…"}</span>
            </div>
          </div>

          {runs && runs.length > 0 && (
            <section className="group">
              <h2 className="group-title">Runs</h2>
              <div className="list">
                {runs.map((r) => (
                  <div className="svc-row" key={r.id}>
                    <span className={`dot${r.status === "running" ? " busy" : r.status === "done" ? " on" : ""}`} aria-hidden />
                    <div className="grow">
                      <div className="title">
                        <span className="mono">{r.id}</span> {r.title}
                      </div>
                      <div className="sub">
                        {STATUS[r.status]}
                        {r.started > 0 && ` · ${minutes(r)}`} · {r.agent} · {r.folder}
                      </div>
                    </div>
                    <button className="btn ghost sm" onClick={() => setLogFor(r.id)}>
                      Output
                    </button>
                    {r.status === "running" || r.status === "queued" ? (
                      <button className="btn sm" disabled={!!action.busy} onClick={() => act("stop", r.id, `Stopping ${r.id}…`)}>
                        Stop
                      </button>
                    ) : (
                      <>
                        {timemator && r.started > 0 && (
                          <button className="btn sm" disabled={!!action.busy || r.sent_to_timemator} onClick={() => act("timemator", r.id, `Sending ${minutes(r)} to Timemator…`)}>
                            {r.sent_to_timemator ? "In Timemator" : "Send to Timemator"}
                          </button>
                        )}
                        <button className="btn ghost sm" disabled={!!action.busy} onClick={() => act("remove", r.id, `Removing ${r.id}…`)}>
                          Remove
                        </button>
                      </>
                    )}
                  </div>
                ))}
              </div>
            </section>
          )}

          <section className="group">
            <div className="group-head">
              <h2 className="group-title">Your Linear issues</h2>
              <button className="btn ghost sm" onClick={reloadTasks}>
                Refresh
              </button>
            </div>
            {tasksError && <p className="muted">{tasksError}</p>}
            {!tasks && !tasksError && <p className="muted">Reading Linear…</p>}
            {tasks && tasks.length === 0 && <p className="muted">No open issues are assigned to you.</p>}
            {tasks && tasks.length > 0 && (
              <div className="list">
                {tasks.map((t) => (
                  <div className="svc-row" key={t.id}>
                    <div className="grow">
                      <div className="title">
                        <span className="mono">{t.id}</span> {t.title}
                      </div>
                      <div className="sub">
                        {t.state} · {t.project ?? t.team} · {t.folder ?? "no folder picked"}
                      </div>
                    </div>
                    <button className="btn ghost sm" onClick={() => openUrl(t.url)}>
                      Open in Linear
                    </button>
                    {t.folder ? (
                      <button className="btn sm" disabled={!!action.busy || active.has(t.id) || !agent} onClick={() => act("queue", t.id, `Queueing ${t.id}…`)}>
                        {active.has(t.id) ? "Queued" : "Run"}
                      </button>
                    ) : (
                      <button className="btn sm" onClick={() => setEditing(true)}>
                        Pick folder
                      </button>
                    )}
                  </div>
                ))}
              </div>
            )}
          </section>
        </>
      )}

      {editing && settings && (
        <SettingsModal
          settings={settings}
          names={[...new Set((tasks ?? []).map((t) => t.project ?? t.team))].sort()}
          agents={agents.map((a) => a.name)}
          onClose={() => setEditing(false)}
          onSave={(s) => action.run("settings", "Saving Autopilot settings…", async () => (await autopilotApi.saveSettings(s), setEditing(false), reloadSettings()))}
        />
      )}
      {logFor && <LogModal id={logFor} onClose={() => setLogFor(null)} />}
      <Toast action={action} />
    </Page>
  );
}

function SettingsModal(p: { settings: AutopilotSettings; names: string[]; agents: string[]; onClose: () => void; onSave: (s: AutopilotSettings) => void }) {
  const [s, setS] = useState(p.settings);
  const { data: sites } = useLoad(api.sitesList, []);
  const folders = [...new Set((sites ?? []).filter((x) => x.driver !== "proxy").map((x) => x.path))];
  const names = [...new Set([...p.names, ...Object.keys(s.projects)])].sort();
  const pick = async (name: string) => {
    const dir = await open({ directory: true, title: `Folder for ${name}` });
    if (typeof dir === "string") setS({ ...s, projects: { ...s.projects, [name]: dir } });
  };
  return (
    <Modal
      title="Autopilot settings"
      onClose={p.onClose}
      footer={
        <>
          <button className="btn" onClick={p.onClose}>
            Cancel
          </button>
          <button className="btn primary" onClick={() => p.onSave(s)}>
            Save
          </button>
        </>
      }
    >
      <label className="stack">
        <span className="muted">Linear API key (Linear → Settings → Security and access → Personal API keys)</span>
        <input type="password" autoComplete="off" placeholder="lin_api_…" value={s.linear_api_key} onChange={(e) => setS({ ...s, linear_api_key: e.target.value })} />
      </label>
      <label className="stack">
        <span className="muted">Agent</span>
        <select value={s.agent} onChange={(e) => setS({ ...s, agent: e.target.value })}>
          <option value="">The first one installed ({p.agents[0] ?? "none found"})</option>
          <option value="claude">Claude Code</option>
          <option value="codex">Codex</option>
        </select>
      </label>
      <label className="stack">
        <span className="muted">Your rules for every run (branch names, test commands, review checklist)</span>
        <textarea rows={4} value={s.instructions} placeholder="Branch from develop. Run composer test before committing." onChange={(e) => setS({ ...s, instructions: e.target.value })} />
      </label>
      <div className="stack">
        <span className="muted">Project folders: where each Linear project's (or team's) code is</span>
        {names.length === 0 && <span className="faint">Save your key first; your projects show up here.</span>}
        <div className="list">
          {names.map((n) => (
            <div className="svc-row" key={n}>
              <div className="grow title">{n}</div>
              <select
                aria-label={`Folder for ${n}`}
                value={s.projects[n] ?? ""}
                onChange={(e) => (e.target.value === "…" ? pick(n) : setS({ ...s, projects: { ...s.projects, [n]: e.target.value } }))}
              >
                <option value="">Not set</option>
                {[...new Set([...folders, ...(s.projects[n] ? [s.projects[n]] : [])])].map((f) => (
                  <option key={f} value={f}>
                    {f.split("/").pop()}
                  </option>
                ))}
                <option value="…">Choose a folder…</option>
              </select>
            </div>
          ))}
        </div>
      </div>
    </Modal>
  );
}

function LogModal({ id, onClose }: { id: string; onClose: () => void }) {
  const { data, reload } = useLoad(() => autopilotApi.act("log", id), [id]);
  const pre = useRef<HTMLPreElement>(null);
  useEffect(() => {
    const t = setInterval(reload, 3000);
    return () => clearInterval(t);
  }, [reload]);
  useEffect(() => {
    if (pre.current) pre.current.scrollTop = pre.current.scrollHeight;
  }, [data]);
  return (
    <Modal title={`${id} output`} onClose={onClose}>
      <pre ref={pre} className="log-block">
        {data || "Nothing yet."}
      </pre>
    </Modal>
  );
}
