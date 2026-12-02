import { useEffect, useState } from "react";
import { ask } from "@tauri-apps/plugin-dialog";
import { api, Queues as QueueState, Site, WorkerStatus } from "../api";
import { Page, StatusPill, Toast, useAction, useLoad } from "../ui";
import { WorkersModal } from "./Sites";

/** Every Laravel project's workers, pending jobs and failed jobs, refreshed every 10 seconds. */
export default function Queues() {
  const { data: sites, error } = useLoad(api.sitesList, []);
  const [tick, setTick] = useState(0);
  const [workersFor, setWorkersFor] = useState<Site | null>(null);
  useEffect(() => {
    const t = setInterval(() => document.visibilityState === "visible" && setTick((n) => n + 1), 10_000);
    return () => clearInterval(t);
  }, []);
  const laravel = sites?.filter((s) => s.driver === "laravel") ?? [];

  return (
    <Page title="Queues" subtitle="Workers, waiting jobs and failed jobs for each Laravel project.">
      {error && <p className="muted">{error}</p>}
      {sites && laravel.length === 0 && (
        <div className="empty">
          <h3>No Laravel projects yet</h3>
          <p className="muted">Link one on the Sites page and its queue shows up here.</p>
        </div>
      )}
      <div className="stack">
        {laravel.map((s) => (
          <Project key={s.name} site={s} tick={tick} onWorkers={() => setWorkersFor(s)} />
        ))}
      </div>
      {workersFor && <WorkersModal site={workersFor} onClose={() => (setWorkersFor(null), setTick((n) => n + 1))} />}
    </Page>
  );
}

const WORKER_LABELS: Record<string, string> = { queue: "Queue worker", schedule: "Scheduler", horizon: "Horizon", reverb: "Reverb" };

function Project({ site, tick, onWorkers }: { site: Site; tick: number; onWorkers: () => void }) {
  const action = useAction();
  const [n, setN] = useState(0);
  const { data: q, error } = useLoad<QueueState>(() => api.siteQueues(site.name), [site.name, tick, n]);
  const { data: workers } = useLoad<WorkerStatus[]>(() => api.siteWorkers(site.name), [site.name, tick, n]);
  const [open, setOpen] = useState(false);
  const act = (key: string, label: string, kind: "retry" | "forget" | "clear", id: string) => action.run(key, label, async () => (await api.siteQueueAction(site.name, kind, id), setN((x) => x + 1)));
  const forgetAll = async () => {
    if (await ask(`Delete all ${q?.failed.length} failed jobs of ${site.name}? They can't be retried afterwards.`, { title: "Delete failed jobs", kind: "warning", okLabel: "Delete" }))
      act("all", "Deleting failed jobs…", "forget", "all");
  };
  const clear = async (queue: string) => {
    if (await ask(`Delete every waiting job on the "${queue}" queue of ${site.name}?`, { title: "Clear queue", kind: "warning", okLabel: "Clear queue" }))
      act(queue, `Clearing ${queue}…`, "clear", queue);
  };
  const on = workers?.filter((w) => w.enabled) ?? [];
  const pending = q?.queues.reduce((sum, [, c]) => sum + Math.max(c, 0), 0) ?? 0;

  return (
    <article className="card stack">
      <div className="list-row flat">
        <div className="grow">
          <div className="title">{site.name}</div>
          <div className="sub">
            {error ? error.split("\n")[0] : !q ? "Reading the queue…" : `${q.connection} connection · ${pending} waiting · ${q.failed.length} failed`}
          </div>
        </div>
        {on.map((w) => (
          <span key={w.worker} className="row-gap">
            <span className="muted">{WORKER_LABELS[w.worker]}</span> <StatusPill on={w.running} />
          </span>
        ))}
        {workers && on.length === 0 && <span className="muted">No workers on</span>}
        <button className="btn sm" onClick={onWorkers}>
          Workers
        </button>
        <button className="btn sm" disabled={!q?.failed.length} onClick={() => setOpen(!open)} aria-expanded={open}>
          {open ? "Hide failed" : `Failed (${q?.failed.length ?? 0})`}
        </button>
      </div>

      {q && q.queues.some(([, c]) => c !== 0) && (
        <div className="list">
          {q.queues.map(([name, count]) => (
            <div className="list-row" key={name}>
              <div className="grow">
                <div className="title mono">{name}</div>
                <div className="sub">{count < 0 ? "Can't read this queue: is its server running?" : `${count} waiting`}</div>
              </div>
              {count > 0 && (
                <button className="btn sm" disabled={!!action.busy} onClick={() => clear(name)}>
                  Clear
                </button>
              )}
            </div>
          ))}
        </div>
      )}

      {open && q && q.failed.length > 0 && (
        <div className="stack">
          <div className="row-gap">
            <button className="btn sm" disabled={!!action.busy} onClick={() => act("all", "Retrying failed jobs…", "retry", "all")}>
              Retry all
            </button>
            <button className="btn sm danger" disabled={!!action.busy} onClick={forgetAll}>
              Delete all
            </button>
          </div>
          <div className="list queue-failed">
            {q.failed.map((f) => (
              <div className="list-row" key={f.id}>
                <div className="grow">
                  <div className="title mono">{f.job}</div>
                  <div className="sub">
                    {f.queue} · failed {f.failed_at}
                  </div>
                  <div className="sub mono" title={f.error}>
                    {f.error}
                  </div>
                </div>
                <button className="btn sm" disabled={!!action.busy} onClick={() => act(f.id, "Retrying…", "retry", f.id)}>
                  Retry
                </button>
                <button className="btn sm" disabled={!!action.busy} onClick={() => act(f.id, "Deleting…", "forget", f.id)}>
                  Delete
                </button>
              </div>
            ))}
          </div>
        </div>
      )}
      <Toast action={action} />
    </article>
  );
}
