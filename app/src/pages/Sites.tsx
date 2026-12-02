import { useEffect, useRef, useState } from "react";
import { ask, message, open } from "@tauri-apps/plugin-dialog";
import { openUrl, revealItemInDir } from "@tauri-apps/plugin-opener";
import { api, EnvChange, shareApi, Site, Tool, Worker } from "../api";
import { Menu, Modal, Page, StatusPill, Tile, Toast, useAction, useLoad } from "../ui";

const describe = (changes: EnvChange[]) => changes.map((c) => `${c.key}: ${c.old ?? "(not set)"} → ${c.new}`).join("\n");

export default function Sites({ tick }: { tick: number }) {
  const { data: sites, reload } = useLoad(api.sitesList, [tick]);
  const { data: running, reload: reloadRunning } = useLoad(api.sitesRunning, [tick]);
  const { data: php } = useLoad(async () => (await api.toolsInstalled()).php, [tick]);
  const action = useAction();
  const [envFor, setEnvFor] = useState<Site | null>(null);
  const [workersFor, setWorkersFor] = useState<Site | null>(null);
  const [logsFor, setLogsFor] = useState<Site | null>(null);
  const [addingProxy, setAddingProxy] = useState(false);
  const [adding, setAdding] = useState<string | null>(null);
  const [creating, setCreating] = useState(false);
  const [sharing, setSharing] = useState<Site | null>(null);
  const { data: shareData, reload: reloadShares } = useLoad(shareApi.list, [tick]);
  const [shares, shareStatus] = shareData ?? [[], { version: null, token: false }];
  const refresh = () => (reload(), reloadRunning());
  const stopSharing = (site: string) => action.run(`share-${site}`, `Stopping the share of ${site}…`, async () => (await shareApi.stop(site), reloadShares()));

  const pickFolder = async () => {
    const dir = await open({ directory: true });
    return typeof dir === "string" ? dir : null;
  };
  // Pick the folder, then choose its type (Automatic detects it).
  const addProject = async () => {
    const dir = await pickFolder();
    if (dir) setAdding(dir);
  };
  const link = (dir: string, kind: string | null) => {
    setAdding(null);
    action.run("add", "Adding the project…", async () => {
      const changes = await api.siteLink(dir, null, kind);
      refresh();
      if (changes.length) await message(`Its .env now points at the new address:\n\n${describe(changes)}\n\nThe original is saved as .env.bocaserv.bak.`, { title: "Project added" });
    });
  };
  const newLaravel = (parent: string, name: string) => {
    setCreating(false);
    action.run("new", `Creating ${name} with Composer (a minute or two)…`, async () => {
      await api.siteNewLaravel(parent, name);
      refresh();
    });
  };
  const addFolder = async () => {
    const dir = await pickFolder();
    if (dir) action.run("add", "Adding every project in the folder…", async () => (await api.park(dir), refresh()));
  };
  const remove = async (s: Site) => {
    if (await ask(`Stop serving ${s.name}? Your project files stay where they are.`, { title: "Remove site", kind: "warning", okLabel: "Remove" }))
      action.run(s.name, `Removing ${s.name}…`, async () => (await api.siteUnlink(s.name), refresh()));
  };

  return (
    <Page
      title="Sites"
      subtitle={running ? "Every site is live over HTTPS, on its own PHP version." : "The web server is off. Start it from Services to open your sites."}
      actions={
        <>
          <button className="btn lg" onClick={() => setCreating(true)} disabled={!!action.busy}>
            New Laravel project
          </button>
          <button className="btn lg" onClick={() => setAddingProxy(true)} disabled={!!action.busy}>
            Add a proxy
          </button>
          <button className="btn lg" onClick={addFolder} disabled={!!action.busy}>
            Add a folder of projects
          </button>
          <button className="btn lg primary" onClick={addProject} disabled={!!action.busy}>
            Add a project
          </button>
        </>
      }
    >
      {shares.length > 0 && (
        <section className="group">
          <h2 className="group-title">Shared on the internet</h2>
          <div className="list">
            {shares.map((sh) => (
              <div className="svc-row" key={sh.site}>
                <span className="dot on" aria-hidden />
                <div className="grow">
                  <div className="title">{sh.url ?? "Connecting…"}</div>
                  <div className="sub">Anyone with this link sees {sh.local.replace("https://", "")}</div>
                </div>
                {sh.url && (
                  <>
                    <button className="btn ghost sm" onClick={() => navigator.clipboard.writeText(sh.url!)}>
                      Copy link
                    </button>
                    <button className="btn ghost sm" onClick={() => openUrl(sh.url!)}>
                      Open
                    </button>
                  </>
                )}
                <button className="btn sm" disabled={!!action.busy} onClick={() => stopSharing(sh.site)}>
                  Stop sharing
                </button>
              </div>
            ))}
          </div>
        </section>
      )}
      <div className="list">
        {sites?.length === 0 && (
          <div className="empty">
            <h3>No sites yet</h3>
            <span>Add one project, or a folder that holds all of them. Each one opens at https://name.test.</span>
            <button className="btn primary" onClick={addProject}>
              Add a project
            </button>
          </div>
        )}
        {sites?.map((s) => (
          <div className="list-row" key={s.name}>
            <Tile text={s.name.slice(0, 2).toUpperCase()} small />
            <div className="grow">
              <div className="title">{s.url.replace("https://", "")}</div>
              <div className="sub" title={s.driver === "proxy" ? s.proxy ?? "" : s.path}>
                {s.driver === "proxy" ? `Forwards to ${s.proxy}` : s.path}
              </div>
            </div>
            {s.driver === "node" ? (
              <span className="pill">Node.js</span>
            ) : s.driver === "proxy" ? (
              <span className="pill">Proxy</span>
            ) : s.driver === "static" ? (
              <span className="pill">Static</span>
            ) : (
              <>
                <label className="sr-only" htmlFor={`php-${s.name}`}>
                  PHP version for {s.name}
                </label>
                <select
                  id={`php-${s.name}`}
                  className="pill"
                  value={s.php ?? ""}
                  onChange={(e) => action.run(s.name, `Switching ${s.name} to PHP ${e.target.value}…`, async () => (await api.sitePinPhp(s.path, e.target.value), refresh()))}
                >
                  {!s.php && <option value="">No PHP</option>}
                  {php?.map((v) => (
                    <option key={v} value={v}>
                      PHP {v}
                    </option>
                  ))}
                </select>
              </>
            )}
            <button className="btn ghost sm" disabled={!running} onClick={() => openUrl(s.url)}>
              Open
            </button>
            <Menu
              label={`More for ${s.name}`}
              items={s.driver === "proxy" ? [{ label: "Share on the internet…", onSelect: () => setSharing(s) }, { label: "Remove proxy", danger: true, onSelect: () => remove(s) }] : [
                shares.some((x) => x.site === s.name) ? { label: "Stop sharing", onSelect: () => stopSharing(s.name) } : { label: "Share on the internet…", onSelect: () => setSharing(s) },
                { label: "Connect database and mail…", onSelect: () => setEnvFor(s) },
                ...(s.driver === "laravel" ? [{ label: "Workers (queue, scheduler, Horizon, Reverb)…", onSelect: () => setWorkersFor(s) }] : []),
                { label: "Logs…", onSelect: () => setLogsFor(s) },
                { label: "Show in folder", onSelect: () => revealItemInDir(s.path) },
                "divider",
                { label: "Remove site", danger: true, onSelect: () => remove(s) },
              ]}
            />
          </div>
        ))}
      </div>
      {envFor && <EnvModal site={envFor} onClose={() => setEnvFor(null)} action={action} />}
      {workersFor && <WorkersModal site={workersFor} onClose={() => setWorkersFor(null)} />}
      {logsFor && <LogsModal site={logsFor} onClose={() => setLogsFor(null)} />}
      {sharing && (
        <ShareModal
          site={sharing}
          hasToken={shareStatus.token}
          onClose={() => setSharing(null)}
          onShare={(subdomain, token) => {
            const s = sharing;
            setSharing(null);
            action.run(`share-${s.name}`, shareStatus.version ? `Sharing ${s.name}…` : "Downloading Expose, then sharing…", async () => {
              const url = await shareApi.start(s.name, subdomain || null, token || null);
              reloadShares();
              await navigator.clipboard.writeText(url).catch(() => {});
            });
          }}
        />
      )}
      {addingProxy && <ProxyModal onClose={() => setAddingProxy(false)} action={action} onDone={refresh} />}
      {adding && <AddProjectModal dir={adding} onClose={() => setAdding(null)} onAdd={(kind) => link(adding, kind)} />}
      {creating && <NewLaravelModal onClose={() => setCreating(false)} pickFolder={pickFolder} onCreate={newLaravel} />}
      <Toast action={action} />
    </Page>
  );
}

/** Point the site's .env at its URL, and optionally at a BocaServ database and Mailpit, with a preview. */
function EnvModal({ site, onClose, action }: { site: Site; onClose: () => void; action: ReturnType<typeof useAction> }) {
  const [db, setDb] = useState<Tool | "">("");
  const [mail, setMail] = useState(true);
  const { data: preview, error } = useLoad(() => api.siteEnv(site.path, site.url, db || null, mail, true), [db, mail]);

  return (
    <Modal
      title={`Connect ${site.name}`}
      onClose={onClose}
      footer={
        <>
          <button className="btn" onClick={onClose}>
            Cancel
          </button>
          <button
            className="btn primary"
            disabled={!preview?.length}
            onClick={() => (onClose(), action.run(site.name, "Updating .env…", () => api.siteEnv(site.path, site.url, db || null, mail, false)))}
          >
            Update .env
          </button>
        </>
      }
    >
      <p className="muted">BocaServ edits only these keys and keeps a copy of the original as .env.bocaserv.bak.</p>
      <label className="stack">
        <span className="muted">Database</span>
        <select value={db} onChange={(e) => setDb(e.target.value as Tool | "")}>
          <option value="">Keep what the project uses</option>
          <option value="mysql">MySQL</option>
          <option value="postgres">PostgreSQL</option>
          <option value="redis">Redis (cache and queues)</option>
        </select>
      </label>
      <label className="row">
        <input type="checkbox" checked={mail} onChange={(e) => setMail(e.target.checked)} /> Catch outgoing mail in Mailpit
      </label>
      <div className="list" style={{ padding: "12px 16px" }}>
        {error ? (
          <span className="muted">{error}</span>
        ) : preview == null ? (
          <span className="muted">Checking .env…</span>
        ) : preview.length === 0 ? (
          <span className="muted">.env is already up to date.</span>
        ) : (
          <pre className="mono" style={{ margin: 0, whiteSpace: "pre-wrap" }}>
            {describe(preview)}
          </pre>
        )}
      </div>
    </Modal>
  );
}

/** Forward https://<name>.test to a server already running on this machine (a Node app, an API, …). */
function ProxyModal({ onClose, action, onDone }: { onClose: () => void; action: ReturnType<typeof useAction>; onDone: () => void }) {
  const [name, setName] = useState("");
  const [target, setTarget] = useState("127.0.0.1:3000");
  const add = () => {
    onClose();
    action.run("proxy", `Adding ${name}.test…`, async () => (await api.siteProxy(name, target), onDone()));
  };
  return (
    <Modal
      title="Add a proxy"
      onClose={onClose}
      footer={
        <>
          <button className="btn" onClick={onClose}>
            Cancel
          </button>
          <button className="btn primary" disabled={!name.trim() || !target.trim()} onClick={add}>
            Add {name.trim() || "site"}.test
          </button>
        </>
      }
    >
      <p className="muted">Open a server that already runs on this machine at its own https://name.test address, with a trusted certificate.</p>
      <label className="stack">
        <span className="muted">Name</span>
        <input autoFocus placeholder="my-app" value={name} onChange={(e) => setName(e.target.value)} />
      </label>
      <label className="stack">
        <span className="muted">Forwards to</span>
        <input placeholder="127.0.0.1:3000" value={target} onChange={(e) => setTarget(e.target.value)} />
      </label>
    </Modal>
  );
}

const KINDS: { value: string | null; label: string }[] = [
  { value: null, label: "Automatic (detect it)" },
  { value: "laravel", label: "Laravel" },
  { value: "php", label: "PHP" },
  { value: "static", label: "Static site (HTML)" },
  { value: "node", label: "Node.js (BocaServ runs npm run dev / start)" },
];

/** Choose how a picked folder is served. */
function AddProjectModal({ dir, onClose, onAdd }: { dir: string; onClose: () => void; onAdd: (kind: string | null) => void }) {
  const [kind, setKind] = useState("");
  return (
    <Modal
      title="Add a project"
      onClose={onClose}
      footer={
        <>
          <button className="btn" onClick={onClose}>
            Cancel
          </button>
          <button className="btn primary" onClick={() => onAdd(kind || null)}>
            Add project
          </button>
        </>
      }
    >
      <p className="muted">{dir}</p>
      <label className="stack">
        <span className="muted">Project type</span>
        <select value={kind} onChange={(e) => setKind(e.target.value)}>
          {KINDS.map((k) => (
            <option key={k.label} value={k.value ?? ""}>
              {k.label}
            </option>
          ))}
        </select>
      </label>
    </Modal>
  );
}

/** Create a Laravel project with Composer in a folder you pick, then serve it at https://name.test. */
function NewLaravelModal({ onClose, pickFolder, onCreate }: { onClose: () => void; pickFolder: () => Promise<string | null>; onCreate: (parent: string, name: string) => void }) {
  const [name, setName] = useState("");
  const [parent, setParent] = useState<string | null>(null);
  return (
    <Modal
      title="New Laravel project"
      onClose={onClose}
      footer={
        <>
          <button className="btn" onClick={onClose}>
            Cancel
          </button>
          <button className="btn primary" disabled={!name.trim() || !parent} onClick={() => parent && onCreate(parent, name.trim())}>
            Create {name.trim() || "project"}
          </button>
        </>
      }
    >
      <label className="stack">
        <span className="muted">Name (also its address: name.test)</span>
        <input autoFocus placeholder="shop" value={name} onChange={(e) => setName(e.target.value)} />
      </label>
      <div className="stack">
        <span className="muted">Create it in</span>
        <div className="row">
          <span className="grow">{parent ?? "No folder chosen"}</span>
          <button className="btn" onClick={async () => setParent((await pickFolder()) ?? parent)}>
            Choose folder…
          </button>
        </div>
      </div>
    </Modal>
  );
}

const WORKERS: { key: Worker; label: string; about: string }[] = [
  { key: "queue", label: "Queue worker", about: "php artisan queue:work: runs queued jobs." },
  { key: "schedule", label: "Scheduler", about: "php artisan schedule:work: runs scheduled tasks every minute." },
  { key: "horizon", label: "Horizon", about: "php artisan horizon: Redis queues with a dashboard at /horizon." },
  { key: "reverb", label: "Reverb", about: "php artisan reverb:start: the WebSocket server for broadcasting." },
];

/** Laravel background processes that run with the site and stop with it. */
export function WorkersModal({ site, onClose }: { site: Site; onClose: () => void }) {
  const { data, error, reload } = useLoad(() => api.siteWorkers(site.name), [site.name]);
  const [busy, setBusy] = useState<Worker | "restart" | null>(null);
  const [failed, setFailed] = useState<string | null>(null);
  const run = async (key: Worker | "restart", f: () => Promise<void>) => {
    setBusy(key);
    setFailed(null);
    try {
      await f();
    } catch (e) {
      setFailed(String(e));
    }
    setBusy(null);
    reload();
  };
  return (
    <Modal
      title={`Workers for ${site.name}`}
      onClose={onClose}
      footer={
        <>
          <button className="btn" disabled={!!busy || !data?.some((w) => w.running)} onClick={() => run("restart", () => api.siteWorkersRestart(site.name))}>
            Restart workers
          </button>
          <button className="btn primary" onClick={onClose}>
            Done
          </button>
        </>
      }
    >
      <p className="muted">They start now and with your sites from then on, using the site's PHP version. Restart them after changing job code.</p>
      {error && <p className="muted">{error}</p>}
      {failed && <p className="muted">{failed}</p>}
      <div className="list">
        {WORKERS.map(({ key, label, about }) => {
          const w = data?.find((d) => d.worker === key);
          return (
            <label className="list-row" key={key}>
              <input
                type="checkbox"
                checked={!!w?.enabled}
                disabled={!w?.available || !!busy}
                onChange={(e) => run(key, () => api.siteWorkerSet(site.name, key, e.target.checked))}
              />
              <div className="grow">
                <div className="title">{label}</div>
                <div className="sub">{w && !w.available ? (key === "horizon" || key === "reverb" ? `Needs laravel/${key}: composer require laravel/${key}` : "Laravel projects only") : about}</div>
              </div>
              {w?.enabled && <StatusPill on={w.running} busy={busy === key} />}
            </label>
          );
        })}
      </div>
    </Modal>
  );
}

/** The end of a site's logs: the Laravel log, its workers, its PHP version and the web server. */
function LogsModal({ site, onClose }: { site: Site; onClose: () => void }) {
  const { data: labels } = useLoad(() => api.siteLogs(site.name), [site.name]);
  const [picked, setPicked] = useState("");
  const label = picked || labels?.[0] || "";
  const [n, setN] = useState(0);
  const { data: text, error } = useLoad(async () => (label ? api.siteLog(site.name, label) : ""), [label, n]);
  const pre = useRef<HTMLPreElement>(null);
  useEffect(() => {
    if (pre.current) pre.current.scrollTop = pre.current.scrollHeight;
  }, [text]);
  return (
    <Modal
      title={`Logs for ${site.name}`}
      onClose={onClose}
      footer={
        <>
          <button className="btn" disabled={!label} onClick={() => setN(n + 1)}>
            Refresh
          </button>
          <button className="btn primary" onClick={onClose}>
            Done
          </button>
        </>
      }
    >
      {labels?.length === 0 ? (
        <p className="muted">No logs yet. They appear once the site, its workers or Laravel write one.</p>
      ) : (
        <>
          <label className="stack">
            <span className="muted">Log</span>
            <select value={label} onChange={(e) => setPicked(e.target.value)}>
              {labels?.map((l) => (
                <option key={l}>{l}</option>
              ))}
            </select>
          </label>
          <pre ref={pre} className="env-block log-block">
            {error ?? (text === "" ? "(empty)" : text)}
          </pre>
        </>
      )}
    </Modal>
  );
}

function ShareModal(p: { site: Site; hasToken: boolean; onClose: () => void; onShare: (subdomain: string, token: string) => void }) {
  const [token, setToken] = useState("");
  const [subdomain, setSubdomain] = useState("");
  const ready = p.hasToken || token.trim().length > 0;
  return (
    <Modal
      title={`Share ${p.site.name}`}
      onClose={p.onClose}
      footer={
        <>
          <button className="btn" onClick={p.onClose}>
            Cancel
          </button>
          <button className="btn primary" disabled={!ready} onClick={() => p.onShare(subdomain.trim(), token.trim())}>
            Share
          </button>
        </>
      }
    >
      <p className="muted">
        Expose gives {p.site.url.replace("https://", "")} a public https link, for a client, a phone or a webhook. Anyone with the link can open the site
        until you stop sharing. The link is copied when it is ready.
      </p>
      {!p.hasToken && (
        <label className="stack">
          <span className="muted">
            Expose token: sign up free at{" "}
            <a href="#" onClick={(e) => (e.preventDefault(), openUrl("https://expose.dev/dashboard"))}>
              expose.dev
            </a>{" "}
            and copy it from the dashboard
          </span>
          <input type="password" autoComplete="off" value={token} onChange={(e) => setToken(e.target.value)} />
        </label>
      )}
      <label className="stack">
        <span className="muted">Subdomain (optional, Expose Pro)</span>
        <input placeholder={p.site.name} value={subdomain} onChange={(e) => setSubdomain(e.target.value.toLowerCase().replace(/[^a-z0-9-]/g, ""))} />
      </label>
    </Modal>
  );
}
