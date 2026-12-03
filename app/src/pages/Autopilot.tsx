import { useEffect, useRef, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, autopilotActivity, autopilotApi, AutopilotActivity, AutopilotRun, AutopilotSettings, AutopilotTask, AUTOPILOT_STAGES, monitorApi } from "../api";
import { Modal, Page, Toast, useAction, useLoad } from "../ui";

const minutes = (r: AutopilotRun) => {
  const end = r.finished || Math.floor(Date.now() / 1000);
  const m = Math.max(0, Math.round((end - r.started) / 60));
  return m < 60 ? `${m} min` : `${Math.floor(m / 60)} h ${m % 60} min`;
};
const STATUS: Record<AutopilotRun["status"], string> = { queued: "Waiting", running: "Working", done: "Done", failed: "Failed", stopped: "Stopped" };
const prLabel = (t: AutopilotTask) => (t.pr ? `PR ${t.pr_status === "inReview" ? "in review" : (t.pr_status ?? "linked")}` : "");
const pct = (n: number) => `${Math.round(n * 100)}%`;
const ago = (secs: number) => {
  const m = Math.max(0, Math.round((Date.now() / 1000 - secs) / 60));
  return m < 1 ? "just now" : m < 60 ? `${m} min ago` : m < 1440 ? `${Math.round(m / 60)} h ago` : `${Math.round(m / 1440)} days ago`;
};

/** Your Linear issues, worked one at a time per project by Claude Code or Codex, with run times for Timemator. */
export default function Autopilot() {
  const { data: settings, reload: reloadSettings } = useLoad(autopilotApi.settings, []);
  const { data: tasks, error: tasksError, reload: reloadTasks } = useLoad(async () => ((await autopilotApi.settings()).linear_api_key ? autopilotApi.tasks() : null), [settings]);
  const { data: ai } = useLoad(monitorApi.ai, []);
  const [runs, setRuns] = useState<AutopilotRun[] | null>(null);
  const [timemator, setTimemator] = useState(false);
  const [editing, setEditing] = useState(false);
  const [logFor, setLogFor] = useState<string | null>(null);
  const [openId, setOpenId] = useState<string | null>(null);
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
  const { data: limits } = useLoad(autopilotApi.limits, [runs?.map((r) => r.status).join()]);
  const byId = new Map(tasks?.map((t) => [t.id, t]));
  const open = tasks?.filter((t) => !t.done) ?? [];
  const finished = tasks?.filter((t) => t.done) ?? [];

  if (openId) {
    return (
      <>
        <TaskPage
          id={openId}
          run={runs?.find((r) => r.id === openId)}
          task={tasks?.find((t) => t.id === openId)}
          timemator={timemator}
          canRun={!!agent && !action.busy}
          busy={!!action.busy}
          onBack={() => setOpenId(null)}
          onAct={(kind, label) => act(kind, openId, label)}
          onRaw={() => setLogFor(openId)}
          onPickFolder={() => setEditing(true)}
        />
        {editing && settings && (
          <SettingsModal
            settings={settings}
            names={[...new Set((tasks ?? []).map((t) => t.project ?? t.team))].sort()}
            agents={agents.map((a) => a.name)}
            onClose={() => setEditing(false)}
            onSave={(s) => action.run("settings", "Saving Autopilot settings…", async () => (await autopilotApi.saveSettings(s), setEditing(false), reloadSettings(), reloadTasks()))}
          />
        )}
        {logFor && <LogModal id={logFor} onClose={() => setLogFor(null)} />}
        <Toast action={action} />
      </>
    );
  }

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
            {limits && (
              <div className="stat" title={`5 hours resets ${startedAt(limits.five_hour_resets)}, the week ${startedAt(limits.seven_day_resets)}`}>
                <span className="stat-label">Claude plan</span>
                <span className="stat-value small">
                  {pct(limits.five_hour)} of 5 hours · {pct(limits.seven_day)} of the week
                  <span className="faint"> · read {ago(limits.at)}</span>
                </span>
              </div>
            )}
          </div>

          {runs && runs.length > 0 && (
            <section className="group">
              <h2 className="group-title">Runs</h2>
              <div className="list">
                {runs.map((r) => (
                  <div className="svc-row" key={r.id}>
                    <span className={`dot${r.status === "running" ? " busy" : r.status === "done" ? " on" : ""}`} aria-hidden />
                    <button className="row-open grow" onClick={() => setOpenId(r.id)}>
                      <div className="title">
                        <span className="mono">{r.id}</span> {r.title}
                      </div>
                      <div className="sub">
                        {STATUS[r.status]}
                        {r.started > 0 && ` · ${minutes(r)}`} · {r.agent} · {r.folder}
                        {byId.get(r.id) && ` · Linear: ${byId.get(r.id)!.state}`}
                        {byId.get(r.id)?.pr && ` · ${prLabel(byId.get(r.id)!)}`}
                      </div>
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
            {tasks && open.length === 0 && <p className="muted">No open issues are assigned to you.</p>}
            {open.length > 0 && (
              <div className="list">
                {open.map((t) => (
                  <div className="svc-row" key={t.id}>
                    <button className="row-open grow" onClick={() => setOpenId(t.id)}>
                      <div className="title">
                        <span className="mono">{t.id}</span> {t.title}
                      </div>
                      <div className="sub">
                        {t.state} · {t.project ?? t.team} · {t.folder ?? "no folder picked"}
                        {t.pr && ` · ${prLabel(t)}`}
                      </div>
                    </button>
                    {t.pr && (
                      <button className="btn ghost sm" onClick={() => openUrl(t.pr!)}>
                        Open PR
                      </button>
                    )}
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

          {finished.length > 0 && (
            <section className="group">
              <h2 className="group-title">Finished in the last 14 days</h2>
              <div className="list">
                {finished.map((t) => (
                  <div className="svc-row" key={t.id}>
                    <button className="row-open grow" onClick={() => setOpenId(t.id)}>
                      <div className="title">
                        <span className="mono">{t.id}</span> {t.title}
                      </div>
                      <div className="sub">
                        {t.state} · {t.project ?? t.team}
                        {t.pr ? ` · ${prLabel(t)}` : " · no pull request linked"}
                      </div>
                    </button>
                    {t.pr && (
                      <button className="btn ghost sm" onClick={() => openUrl(t.pr!)}>
                        Open PR
                      </button>
                    )}
                  </div>
                ))}
              </div>
            </section>
          )}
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

/** **bold** and `code` from the agent's and Linear's markdown; everything else stays as written. */
function Md({ text }: { text: string }) {
  return (
    <>
      {text.split(/(\*\*[^*\n]+\*\*|`[^`\n]+`)/).map((part, i) =>
        part.startsWith("**") && part.endsWith("**") && part.length > 4 ? (
          <strong key={i}>{part.slice(2, -2)}</strong>
        ) : part.startsWith("`") && part.endsWith("`") && part.length > 2 ? (
          <code key={i}>{part.slice(1, -1)}</code>
        ) : (
          part
        ),
      )}
    </>
  );
}

const startedAt = (secs: number) => new Date(secs * 1000).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });

/** One issue: where its run is, what the agent is doing now, its checklist, everything it did, and the issue text. */
function TaskPage(p: {
  id: string;
  run?: AutopilotRun;
  task?: AutopilotTask;
  timemator: boolean;
  canRun: boolean;
  busy: boolean;
  onBack: () => void;
  onAct: (kind: "queue" | "stop" | "remove" | "timemator", label: string) => void;
  onRaw: () => void;
  onPickFolder: () => void;
}) {
  const { id, run, task } = p;
  const [act, setAct] = useState<AutopilotActivity | null>(null);
  const live = run?.status === "running";
  const feed = useRef<HTMLDivElement>(null);
  const pinned = useRef(true); // follow new lines unless you scrolled up to read

  useEffect(() => {
    if (!run || run.status === "queued") {
      setAct(null);
      return;
    }
    let gone = false;
    const load = () => autopilotActivity(id).then((a) => !gone && setAct(a), () => {});
    load();
    const t = live ? setInterval(() => document.visibilityState === "visible" && load(), 3000) : undefined;
    return () => {
      gone = true;
      clearInterval(t);
    };
  }, [id, run?.status, live]);
  useEffect(() => {
    if (feed.current && pinned.current) feed.current.scrollTop = feed.current.scrollHeight;
  }, [act?.events.length]);

  const title = run?.title || task?.title || id;
  const url = run?.url || task?.url || "";
  const description = task?.description || run?.description || "";
  const folder = run?.folder || task?.folder;
  const noPr = run?.status === "done" && !!act && !act.pr && !task?.pr;
  const status = noPr ? "Ended without a pull request" : run ? STATUS[run.status] : "Not run yet";
  const reached = act?.reached ?? -1;
  const failed = run?.status === "failed" || run?.status === "stopped" || !!act?.failed;
  const last = AUTOPILOT_STAGES.length - 1;

  return (
    <Page
      title={title}
      subtitle={[id, task?.state, task?.project ?? task?.team, folder].filter(Boolean).join(" · ")}
      actions={
        <>
          <button className="btn ghost" onClick={p.onBack}>
            Back to Autopilot
          </button>
          {url && (
            <button className="btn" onClick={() => openUrl(url)}>
              Open in Linear
            </button>
          )}
          {(act?.pr || task?.pr) && (
            <button className="btn" onClick={() => openUrl((act?.pr || task?.pr)!)}>
              Open pull request{task?.pr_status ? ` (${prLabel(task).slice(3)})` : ""}
            </button>
          )}
          {run?.status === "running" || run?.status === "queued" ? (
            <button className="btn" disabled={p.busy} onClick={() => p.onAct("stop", `Stopping ${id}…`)}>
              Stop
            </button>
          ) : folder ? (
            <button className="btn primary" disabled={!p.canRun} onClick={() => p.onAct("queue", `Queueing ${id}…`)}>
              {run ? "Run again" : "Run"}
            </button>
          ) : (
            <button className="btn primary" onClick={p.onPickFolder}>
              Pick folder
            </button>
          )}
        </>
      }
    >
      <ol className={`stages${failed ? " failed" : ""}${live ? " live" : ""}`} aria-label={`${status}${reached >= 0 ? `: ${AUTOPILOT_STAGES[reached]}` : ""}`}>
        {AUTOPILOT_STAGES.map((s, i) => (
          <li key={s} className={i < reached || (i === reached && i === last) ? "done" : i === reached ? "cur" : ""}>
            <i aria-hidden />
            <span>{s}</span>
          </li>
        ))}
      </ol>

      {live && act?.now && (
        <div className="now">
          <span className="dot busy" aria-hidden />
          <span className="grow">{act.now}</span>
        </div>
      )}
      {!run && <p className="muted">Not run yet. Running it reads the issue, makes a branch, changes the code, runs the tests, commits and opens a pull request for you to review.</p>}
      {run?.status === "queued" && <p className="muted">Waiting for the run before it in {folder} to finish.</p>}

      {run && run.status !== "queued" && (
        <div className="stats">
          <div className="stat">
            <span className="stat-label">Status</span>
            <span className="stat-value small">{status}</span>
          </div>
          <div className="stat">
            <span className="stat-label">Time</span>
            <span className="stat-value small">
              {minutes(run)}
              <span className="faint"> · from {startedAt(run.started)}</span>
            </span>
          </div>
          <div className="stat">
            <span className="stat-label">Agent</span>
            <span className="stat-value small">{act?.model || run.agent}</span>
          </div>
          <div className="stat">
            <span className="stat-label">Branch</span>
            <span className="stat-value small mono">{act?.branch || "Not made yet"}</span>
          </div>
          {(act?.cost != null || !!act?.tokens) && (
            <div className="stat">
              <span className="stat-label">Usage</span>
              <span className="stat-value small">
                {act?.cost != null ? `$${act.cost.toFixed(2)}` : ""}
                <span className="faint">{act?.tokens ? ` ${Math.round(act.tokens / 1000)}k tokens` : ""}</span>
              </span>
            </div>
          )}
        </div>
      )}

      {run && !live && run.status !== "queued" && (
        <div className="row-actions">
          {p.timemator && run.started > 0 && (
            <button className="btn" disabled={p.busy || run.sent_to_timemator} onClick={() => p.onAct("timemator", `Sending ${minutes(run)} to Timemator…`)}>
              {run.sent_to_timemator ? "Sent to Timemator" : `Send ${minutes(run)} to Timemator`}
            </button>
          )}
          <button
            className="btn ghost"
            disabled={p.busy}
            onClick={() => {
              p.onAct("remove", `Removing ${id}…`);
              p.onBack();
            }}
          >
            Remove this run
          </button>
        </div>
      )}

      {noPr && <div className="banner">The agent stopped before opening a pull request. Its last messages say why and what it needs from you.</div>}
      {act?.summary && !live && (
        <section className="group">
          <h2 className="group-title">Summary</h2>
          <div className="card prose">
            <Md text={act.summary} />
          </div>
        </section>
      )}

      <div className="task-cols">
        {run && run.status !== "queued" && (
          <section className="group">
            <div className="group-head">
              <h2 className="group-title">Activity{act ? ` · ${act.events.length} steps` : ""}</h2>
              <button className="btn ghost sm" onClick={p.onRaw}>
                Raw output
              </button>
            </div>
            <div
              className="feed"
              ref={feed}
              onScroll={(e) => {
                const f = e.currentTarget;
                pinned.current = f.scrollHeight - f.scrollTop - f.clientHeight < 40;
              }}
            >
              {!act && <p className="faint">Reading…</p>}
              {act?.events.length === 0 && <p className="faint">Nothing yet.</p>}
              {act?.events.map(([kind, text], i) => (
                <div key={i} className={`ev ${kind}`}>
                  {kind === "say" || kind === "info" ? <Md text={text} /> : text}
                </div>
              ))}
            </div>
          </section>
        )}
        <div className="task-side">
          {!!act?.todos.length && (
            <section className="group">
              <h2 className="group-title">Plan</h2>
              <ul className="todos">
                {act.todos.map(([text, st], i) => (
                  <li key={i} className={st} aria-label={`${text}${st === "done" ? ", done" : st === "doing" ? ", in progress" : ""}`}>
                    <i aria-hidden />
                    <span>{text}</span>
                  </li>
                ))}
              </ul>
            </section>
          )}
          <section className="group">
            <h2 className="group-title">Issue</h2>
            <div className="card prose">{description.trim() ? <Md text={description.trim()} /> : <span className="faint">No description in Linear.</span>}</div>
          </section>
        </div>
      </div>
    </Page>
  );
}
