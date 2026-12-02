import { useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { ask, message, open, save } from "@tauri-apps/plugin-dialog";
import { api, dbApi, IDENTITY, ServiceStatus, SQL_ENGINES, Tool, TOOL_NAMES } from "./api";
import { Action, Menu, Modal, StatusPill, Tile, useLoad } from "./ui";

/** A service's settings, like Herd's: how to connect a Laravel app (host, port, user, password, keys), copy them,
 *  or write them into a project's .env; plus start/stop and its web page. */
export function ServiceModal({ tool, status, action, onClose, onChanged }: { tool: Tool; status?: ServiceStatus; action: Action; onClose: () => void; onChanged: () => void }) {
  const { data: env, error } = useLoad(() => api.serviceEnv(tool), [tool]);
  const { data: sites } = useLoad(api.sitesList, []);
  const projects = sites?.filter((s) => s.driver !== "proxy" && s.driver !== "static") ?? [];
  const [site, setSite] = useState("");
  const [copied, setCopied] = useState(false);
  const text = env?.map(([k, v]) => `${k}=${v}`).join("\n") ?? "";
  const name = TOOL_NAMES[tool];

  const copy = async () => {
    await navigator.clipboard.writeText(text);
    setCopied(true);
    setTimeout(() => setCopied(false), 1500);
  };
  const apply = () => {
    const s = projects.find((p) => p.name === site);
    if (!s) return;
    onClose();
    action.run(tool, `Adding ${name} to ${s.name}'s .env…`, async () => {
      await api.serviceEnvApply(s.path, s.url, tool);
      onChanged();
    });
  };
  const toggle = () => {
    onClose();
    action.run(tool, `${status?.running ? "Stopping" : "Starting"} ${name}…`, async () => {
      await (status?.running ? api.serviceStop(tool) : api.serviceStart(tool));
      onChanged();
    });
  };

  return (
    <Modal
      title={name}
      onClose={onClose}
      footer={
        <>
          {status?.url && status.running && (
            <button className="btn" onClick={() => openUrl(status.url!)}>
              Open web page
            </button>
          )}
          {status?.version && (
            <button className={`btn${status.running ? "" : " primary"}`} onClick={toggle}>
              {status.running ? "Stop" : "Start"}
            </button>
          )}
        </>
      }
    >
      <div className="row">
        <Tile text={IDENTITY[tool].mark} />
        <div className="grow">
          <div className="title">{status?.version ? `${name} ${status.version}` : `${name} is not installed`}</div>
          <div className="sub">
            127.0.0.1, port {status?.port ?? "—"}
          </div>
        </div>
        {status?.version && <StatusPill on={status.running} />}
      </div>

      <div className="stack">
        <div className="row">
          <span className="muted grow">Laravel .env</span>
          <button className="btn sm" onClick={copy} disabled={!text}>
            {copied ? "Copied" : "Copy"}
          </button>
        </div>
        {error && <p className="muted">{error}</p>}
        <pre className="env-block">{text}</pre>
      </div>

      {SQL_ENGINES.includes(tool) && status?.running && <Databases engine={tool} action={action} />}

      {(tool === "rustfs" || tool === "minio") && (
        <div className="stack">
          <span className="muted">Web console sign-in (Open web page)</span>
          <pre className="env-block">{`Account / Username: bocaserv\nKey / Password:     bocaserv-secret`}</pre>
        </div>
      )}

      {projects.length > 0 && (
        <div className="row">
          <label className="sr-only" htmlFor="env-site">
            Project
          </label>
          <select id="env-site" className="grow" value={site} onChange={(e) => setSite(e.target.value)}>
            <option value="">Choose a project…</option>
            {projects.map((p) => (
              <option key={p.name} value={p.name}>
                {p.name}
              </option>
            ))}
          </select>
          <button className="btn" disabled={!site} onClick={apply}>
            Add to its .env
          </button>
        </div>
      )}
    </Modal>
  );
}

/** Databases on a running MySQL, MariaDB or PostgreSQL: create, export, import, snapshot and restore, drop. */
function Databases({ engine, action }: { engine: Tool; action: Action }) {
  const { data: dbs, error, reload } = useLoad(() => dbApi.list(engine), [engine]);
  const [name, setName] = useState("");
  const [testing, setTesting] = useState(true);
  const run = (label: string, f: () => Promise<unknown>) => action.run(`db-${engine}`, label, async () => (await f(), reload()));
  const create = () => {
    const n = name.trim();
    setName("");
    run(`Creating ${n}…`, async () => {
      await dbApi.admin(engine, "create", n);
      if (testing) await dbApi.admin(engine, "create", `${n}_testing`);
    });
  };
  const exportDb = async (db: string) => {
    const path = await save({ defaultPath: `${db}.sql`, filters: [{ name: "SQL", extensions: ["sql"] }] });
    if (path) run(`Exporting ${db}…`, () => dbApi.export(engine, db, path));
  };
  const importDb = async (db: string) => {
    const path = await open({ filters: [{ name: "SQL", extensions: ["sql"] }] });
    if (typeof path === "string") run(`Importing into ${db}…`, () => dbApi.import(engine, db, path));
  };
  const restore = async (db: string) => {
    const ids = await dbApi.snapshots(engine, db);
    if (!ids.length) return message(`${db} has no snapshots yet. Use Snapshot first.`, { title: "Restore" });
    const when = new Date(Number(ids[0]) * 1000).toLocaleString();
    if (await ask(`Replace ${db} with its snapshot from ${when}? Changes since then are lost.`, { title: "Restore snapshot", kind: "warning", okLabel: "Restore" }))
      run(`Restoring ${db}…`, () => dbApi.restore(engine, db, ids[0]));
  };
  const drop = async (db: string) => {
    if (await ask(`Delete ${db} and all its data? This can't be undone (snapshots are kept).`, { title: "Delete database", kind: "warning", okLabel: "Delete" }))
      run(`Deleting ${db}…`, () => dbApi.admin(engine, "drop", db));
  };

  return (
    <div className="stack">
      <span className="muted">Databases</span>
      {error ? (
        error.includes("1045") && engine !== "postgres" ? (
          <RootPassword engine={engine} action={action} onSaved={reload} />
        ) : (
          <p className="muted">{error}</p>
        )
      ) : (
        <div className="list db-list">
          {dbs?.length === 0 && <span className="muted">No databases yet.</span>}
          {dbs?.map((db) => (
            <div className="list-row" key={db}>
              <span className="grow mono">{db}</span>
              <Menu
                label={`Actions for ${db}`}
                items={[
                  { label: "Snapshot now", onSelect: () => run(`Saving a snapshot of ${db}…`, () => dbApi.snapshot(engine, db)) },
                  { label: "Restore latest snapshot…", onSelect: () => restore(db) },
                  { label: "Export to a file…", onSelect: () => exportDb(db) },
                  { label: "Import a .sql file…", onSelect: () => importDb(db) },
                  "divider",
                  { label: "Delete", danger: true, onSelect: () => drop(db) },
                ]}
              />
            </div>
          ))}
        </div>
      )}
      <div className="row">
        <input className="grow" placeholder="new_database" aria-label="New database name" value={name} onChange={(e) => setName(e.target.value)} />
        <label className="row">
          <input type="checkbox" checked={testing} onChange={(e) => setTesting(e.target.checked)} /> + _testing
        </label>
        <button className="btn" disabled={!/^[A-Za-z0-9_-]+$/.test(name.trim()) || !!action.busy} onClick={create}>
          Create
        </button>
      </div>
    </div>
  );
}

/** MySQL/MariaDB data whose root already has a password (made by another tool): save it once. */
function RootPassword({ engine, action, onSaved }: { engine: Tool; action: Action; onSaved: () => void }) {
  const [pw, setPw] = useState("");
  const save = () => action.run(`db-${engine}`, "Checking the password…", async () => (await dbApi.setRootPassword(engine, pw), setPw(""), onSaved()));
  return (
    <form className="stack" onSubmit={(e) => (e.preventDefault(), save())}>
      <p className="muted">
        {TOOL_NAMES[engine]}'s root user has a password, so BocaServ can't sign in. Enter it once: it is kept in a file only you can read, and used for
        databases, snapshots and the .env of projects you connect.
      </p>
      <div className="row-fields">
        <input className="grow" type="password" autoComplete="off" aria-label={`${TOOL_NAMES[engine]} root password`} value={pw} onChange={(e) => setPw(e.target.value)} />
        <button className="btn primary" disabled={!pw || !!action.busy}>
          Save password
        </button>
      </div>
    </form>
  );
}
