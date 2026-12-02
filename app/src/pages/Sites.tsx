import { useState } from "react";
import { ask, message, open } from "@tauri-apps/plugin-dialog";
import { openUrl, revealItemInDir } from "@tauri-apps/plugin-opener";
import { api, EnvChange, Site, Tool } from "../api";
import { Menu, Modal, Page, Tile, Toast, useAction, useLoad } from "../ui";

const describe = (changes: EnvChange[]) => changes.map((c) => `${c.key}: ${c.old ?? "(not set)"} → ${c.new}`).join("\n");
// A stable color per site name, from a small palette that works in light and dark.
const PALETTE = ["#e8562f", "#6e71b8", "#0f7a93", "#3e9a4a", "#b45f9e", "#c2861a", "#3b6ba5"];
const colorOf = (name: string) => PALETTE[[...name].reduce((h, c) => h + c.charCodeAt(0), 0) % PALETTE.length];

export default function Sites({ tick }: { tick: number }) {
  const { data: sites, reload } = useLoad(api.sitesList, [tick]);
  const { data: running, reload: reloadRunning } = useLoad(api.sitesRunning, [tick]);
  const { data: php } = useLoad(async () => (await api.toolsInstalled()).php, [tick]);
  const action = useAction();
  const [envFor, setEnvFor] = useState<Site | null>(null);
  const [addingProxy, setAddingProxy] = useState(false);
  const [adding, setAdding] = useState<string | null>(null);
  const [creating, setCreating] = useState(false);
  const refresh = () => (reload(), reloadRunning());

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
      subtitle={running ? "Every site is live over HTTPS, on its own PHP version." : "The web server is off. Start it from the Dashboard to open your sites."}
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
            <Tile text={s.name.slice(0, 2).toUpperCase()} color={colorOf(s.name)} small />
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
            <button className="btn primary sm" disabled={!running} onClick={() => openUrl(s.url)}>
              Open
            </button>
            <Menu
              label={`More for ${s.name}`}
              items={s.driver === "proxy" ? [{ label: "Remove proxy", danger: true, onSelect: () => remove(s) }] : [
                { label: "Connect database and mail…", onSelect: () => setEnvFor(s) },
                { label: "Show in folder", onSelect: () => revealItemInDir(s.path) },
                "divider",
                { label: "Remove site", danger: true, onSelect: () => remove(s) },
              ]}
            />
          </div>
        ))}
      </div>
      {envFor && <EnvModal site={envFor} onClose={() => setEnvFor(null)} action={action} />}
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
