import { useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, IDENTITY, SERVICES, ServiceStatus, startAll, stopAll, Tool, TOOL_NAMES } from "../api";
import type { PageKey } from "../App";
import { InstallModal } from "../InstallModal";
import { ServiceModal } from "../ServiceModal";
import { Modal, Page, Tile, Toast, useAction, useLoad } from "../ui";

/** PHP web apps BocaServ serves as a site once installed. */
const WEB_APPS: Tool[] = ["adminer", "phpmyadmin"];

/** Everything BocaServ can install, by what it is for. Installed services show in the same groups. */
const CATALOG: { title: string; tools: { tool: Tool; about: string }[] }[] = [
  {
    title: "Databases",
    tools: [
      { tool: "mysql", about: "The most used SQL database for Laravel and PHP apps." },
      { tool: "mariadb", about: "MySQL-compatible database (Linux and Windows; no official macOS build)." },
      { tool: "postgres", about: "SQL database with JSON, full-text search and PostGIS." },
      { tool: "mongodb", about: "Document database for apps that store JSON-like records." },
    ],
  },
  {
    title: "Cache and queues",
    tools: [
      { tool: "redis", about: "Cache, sessions and queues for Laravel (Horizon, rate limits)." },
      { tool: "valkey", about: "The open-source Redis, a drop-in replacement (macOS and Linux)." },
      { tool: "memcached", about: "In-memory cache for Laravel's memcached store (macOS and Linux)." },
      { tool: "beanstalkd", about: "Work queue for Laravel's beanstalkd driver (macOS and Linux)." },
    ],
  },
  {
    title: "Search",
    tools: [
      { tool: "meilisearch", about: "Fast, typo-tolerant search for Laravel Scout." },
      { tool: "typesense", about: "Search engine for Laravel Scout (macOS and Linux)." },
      { tool: "elasticsearch", about: "Full-text search and analytics; its own Java is included." },
      { tool: "opensearch", about: "The open-source Elasticsearch fork (Linux and Windows)." },
    ],
  },
  {
    title: "Storage",
    tools: [
      { tool: "minio", about: "S3-compatible storage with a web console, built from MinIO's official source." },
      { tool: "rustfs", about: "S3-compatible file storage for Laravel's s3 disk, with a web console." },
    ],
  },
  { title: "Mail", tools: [{ tool: "mailpit", about: "Catches every email your apps send, with a web inbox." }] },
  {
    title: "Database admin",
    tools: [
      { tool: "adminer", about: "One-page admin for MySQL, MariaDB, PostgreSQL and SQLite at https://adminer.test." },
      { tool: "phpmyadmin", about: "The classic admin for MySQL and MariaDB at https://phpmyadmin.test." },
    ],
  },
  {
    title: "Languages and tools",
    tools: [
      { tool: "php", about: "Any PHP version, side by side, with the extensions you pick." },
      { tool: "node", about: "Any Node.js version; each project uses the one it asks for." },
      { tool: "bun", about: "Fast JavaScript runtime and package manager." },
      { tool: "composer", about: "PHP's package manager." },
      { tool: "caddy", about: "The web server behind every https://name.test site." },
      { tool: "heidisql", about: "A visual client for MySQL and PostgreSQL (Windows)." },
    ],
  },
];

const OPEN_LABEL: Partial<Record<Tool, string>> = { mailpit: "Open inbox", rustfs: "Open console", minio: "Open console", meilisearch: "Open dashboard" };

/** What BocaServ runs, grouped by kind: one row each with its version, port and Start / Stop. */
export default function Services({ tick, go }: { tick: number; go: (p: PageKey) => void }) {
  const { data: installed, reload: reloadInstalled } = useLoad(api.toolsInstalled, [tick]);
  const { data: services, reload: reloadServices } = useLoad(api.servicesStatus, [tick]);
  const { data: web, reload: reloadWeb } = useLoad(api.sitesRunning, [tick]);
  const { data: sites } = useLoad(api.sitesList, [tick]);
  const action = useAction();
  const [installing, setInstalling] = useState<Tool | null>(null);
  const [settings, setSettings] = useState<Tool | null>(null);
  const [adding, setAdding] = useState(false);

  const reload = () => (reloadInstalled(), reloadServices(), reloadWeb());
  const run = (key: string, label: string, fn: () => Promise<unknown>) => action.run(key, label, async () => (await fn(), reload()));
  const caddy = installed?.caddy ?? [];
  const status = (t: Tool) => services?.find((s) => s.tool === t);
  const anyRunning = !!web || !!services?.some((s) => s.running);
  const groups = CATALOG.filter((g) => g.title !== "Languages and tools")
    .map((g) => ({ ...g, tools: g.tools.filter(({ tool }) => (installed?.[tool] ?? []).length > 0) }))
    .filter((g) => g.tools.length > 0);

  return (
    <Page
      title="Services"
      subtitle="What BocaServ runs for your projects. Each one listens on 127.0.0.1 only."
      actions={
        <>
          {anyRunning ? (
            <button className="btn" disabled={!!action.busy} onClick={() => run("all", "Stopping everything…", stopAll)}>
              Stop everything
            </button>
          ) : (
            <button className="btn" disabled={!!action.busy || !caddy.length} onClick={() => run("all", "Starting everything…", startAll)}>
              Start everything
            </button>
          )}
          <button className="btn primary" onClick={() => setAdding(true)}>
            Add service
          </button>
        </>
      }
    >
      <section className="group">
        <h2 className="group-title">Web</h2>
        <div className="list">
          <div className="svc-row">
            <span className={`dot${web ? " on" : ""}`} aria-label={web ? "Running" : "Stopped"} />
            <div className="grow">
              <div className="title">Web server</div>
              <div className="sub">
                {caddy.length ? `${sites?.length ?? 0} sites · PHP ${(installed?.php ?? []).join(", ") || "not installed"}` : "Caddy is not installed yet"}
              </div>
            </div>
            <span className="mono muted">{caddy[caddy.length - 1] ?? ""}</span>
            <span className="mono muted port">:443</span>
            <button className="btn ghost sm" onClick={() => go("sites")}>
              Sites
            </button>
            {!caddy.length ? (
              <button className="btn sm primary" onClick={() => setInstalling("caddy")}>
                Install
              </button>
            ) : web ? (
              <button className="btn sm" disabled={!!action.busy} onClick={() => run("web", "Stopping the web server…", api.sitesStop)}>
                Stop
              </button>
            ) : (
              <button className="btn sm" disabled={!!action.busy} onClick={() => run("web", "Starting the web server…", api.sitesStart)}>
                Start
              </button>
            )}
          </div>
        </div>
      </section>

      {groups.map((g) => (
        <section className="group" key={g.title}>
          <h2 className="group-title">{g.title}</h2>
          <div className="list">
            {g.tools.map(({ tool }) =>
              WEB_APPS.includes(tool) ? (
                <div className="svc-row" key={tool}>
                  <span className="dot on" aria-hidden />
                  <div className="grow">
                    <div className="title">{TOOL_NAMES[tool]}</div>
                    <div className="sub">Served as a site</div>
                  </div>
                  <span className="mono muted">{installed?.[tool]?.slice(-1)[0]}</span>
                  <button
                    className="btn sm"
                    onClick={async () => {
                      const url = await api.toolUrl(tool);
                      if (url) openUrl(url);
                    }}
                  >
                    Open
                  </button>
                </div>
              ) : (
                <ServiceRow
                  key={tool}
                  s={status(tool)}
                  tool={tool}
                  busy={action.busy?.key === tool || action.busy?.key === "all"}
                  disabled={!!action.busy}
                  onStart={() => run(tool, `Starting ${TOOL_NAMES[tool]}…`, () => api.serviceStart(tool))}
                  onStop={() => run(tool, `Stopping ${TOOL_NAMES[tool]}…`, () => api.serviceStop(tool))}
                  onSettings={() => setSettings(tool)}
                />
              ),
            )}
          </div>
        </section>
      ))}

      {installed && groups.length === 0 && (
        <div className="empty">
          <h3>Add the services your projects use</h3>
          <p className="muted">Databases, cache, search, storage and mail, one click each. They start as soon as they're installed.</p>
          <button className="btn primary" onClick={() => setAdding(true)}>
            Add service
          </button>
        </div>
      )}

      {adding && (
        <Catalog
          installed={installed ?? {}}
          onClose={() => setAdding(false)}
          onInstall={(t) => (setAdding(false), setInstalling(t))}
        />
      )}
      {settings && <ServiceModal tool={settings} status={status(settings)} action={action} onClose={() => setSettings(null)} onChanged={reload} />}
      {installing && <InstallModal tool={installing} installed={installed?.[installing] ?? []} action={action} onClose={() => setInstalling(null)} onDone={reload} />}
      <Toast action={action} />
    </Page>
  );
}

function ServiceRow(p: { s?: ServiceStatus; tool: Tool; busy: boolean; disabled: boolean; onStart: () => void; onStop: () => void; onSettings: () => void }) {
  const { s, tool } = p;
  const running = !!s?.running;
  return (
    <div className="svc-row">
      <span className={`dot${p.busy ? " busy" : running ? " on" : ""}`} aria-label={p.busy ? "Working" : running ? "Running" : "Stopped"} />
      <div className="grow">
        <div className="title">{TOOL_NAMES[tool]}</div>
        <div className="sub">{p.busy ? "Working…" : running ? "Running" : "Stopped"}</div>
      </div>
      <span className="mono muted">{s?.version}</span>
      <span className="mono muted port">:{s?.port}</span>
      {running && s?.url && (
        <button className="btn ghost sm" onClick={() => openUrl(s.url!)}>
          {OPEN_LABEL[tool] ?? "Open"}
        </button>
      )}
      <button className="btn ghost sm" onClick={p.onSettings}>
        Settings
      </button>
      {running ? (
        <button className="btn sm" disabled={p.disabled} onClick={p.onStop}>
          Stop
        </button>
      ) : (
        <button className="btn sm" disabled={p.disabled} onClick={p.onStart}>
          Start
        </button>
      )}
    </div>
  );
}

/** Everything BocaServ can install, grouped; installed ones can take another version. */
function Catalog({ installed, onClose, onInstall }: { installed: Partial<Record<Tool, string[]>>; onClose: () => void; onInstall: (t: Tool) => void }) {
  const [filter, setFilter] = useState("");
  const q = filter.trim().toLowerCase();
  return (
    <Modal title="Add a service" onClose={onClose}>
      <input placeholder="Search: redis, search, s3…" aria-label="Search services" value={filter} onChange={(e) => setFilter(e.target.value)} autoFocus />
      {CATALOG.map((g) => {
        const tools = g.tools.filter(({ tool, about }) => !q || TOOL_NAMES[tool].toLowerCase().includes(q) || about.toLowerCase().includes(q) || g.title.toLowerCase().includes(q));
        if (!tools.length) return null;
        return (
          <section className="group" key={g.title}>
            <h2 className="group-title">{g.title}</h2>
            <div className="list">
              {tools.map(({ tool, about }) => {
                const versions = installed[tool] ?? [];
                return (
                  <div className="svc-row" key={tool}>
                    <Tile text={IDENTITY[tool].mark} small />
                    <div className="grow">
                      <div className="title">
                        {TOOL_NAMES[tool]} {versions.length > 0 && <span className="faint">· installed {versions.slice(-1)[0]}</span>}
                      </div>
                      <div className="sub wraps">{about}</div>
                    </div>
                    <button className={`btn sm${versions.length ? "" : " primary"}`} onClick={() => onInstall(tool)}>
                      {versions.length ? (SERVICES.includes(tool) || tool === "php" || tool === "node" ? "Add version" : "Update") : "Install"}
                    </button>
                  </div>
                );
              })}
            </div>
          </section>
        );
      })}
    </Modal>
  );
}
