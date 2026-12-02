import { useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, IDENTITY, ServiceStatus, startAll, stopAll, Tool, TOOL_NAMES } from "../api";
import type { PageKey } from "../App";
import { InstallModal } from "../InstallModal";
import { ServiceModal } from "../ServiceModal";

/** Always on the Dashboard; other services show up there once installed (all of them are in the Marketplace). */
const CORE: Tool[] = ["mysql", "postgres", "redis", "mailpit"];
import { Page, StatusPill, Tile, Toast, useAction, useLoad } from "../ui";

const ABOUT: Partial<Record<Tool, string[]>> = {
  mysql: ["User root, no password"],
  postgres: ["User postgres, no password"],
  redis: ["For cache, sessions and queues"],
  mailpit: ["Catches every email your apps send"],
  meilisearch: ["Search for Laravel Scout", "No master key (development)"],
  typesense: ["Search for Laravel Scout", "API key: bocaserv"],
  mongodb: ["Document database", "No sign-in (development)"],
  rustfs: ["S3-compatible storage (Laravel s3 disk)", "Key bocaserv, secret bocaserv-secret"],
  elasticsearch: ["Search and analytics engine", "Security off (development)"],
  opensearch: ["Search engine (open-source Elasticsearch fork)", "Security off (development)"],
  valkey: ["Open-source Redis (drop-in for cache and queues)", "Port 6380, next to Redis"],
  memcached: ["In-memory cache (Laravel memcached store)", "64 MB"],
  beanstalkd: ["Work queue (Laravel beanstalkd queue driver)"],
  mariadb: ["User root, no password", "Port 3307, next to MySQL"],
  minio: ["S3-compatible storage (Laravel s3 disk)", "Key bocaserv, secret bocaserv-secret"],
};

export default function Dashboard({ tick, go }: { tick: number; go: (p: PageKey) => void }) {
  const { data: services, reload: reloadServices } = useLoad(api.servicesStatus, [tick]);
  const { data: web, reload: reloadWeb } = useLoad(api.sitesRunning, [tick]);
  const { data: installed, reload: reloadInstalled } = useLoad(api.toolsInstalled, [tick]);
  const { data: cfg } = useLoad(api.configGet, [tick]);
  const { data: sites } = useLoad(api.sitesList, [tick]);
  const { data: checks, reload: reloadChecks } = useLoad(api.doctorChecks, [tick]);
  const action = useAction();
  const [installing, setInstalling] = useState<Tool | null>(null);
  const [settings, setSettings] = useState<Tool | null>(null);

  const reload = () => (reloadServices(), reloadWeb(), reloadInstalled(), reloadChecks());
  const run = (key: string, label: string, fn: () => Promise<unknown>) => action.run(key, label, async () => (await fn(), reload()));

  const anyRunning = !!web || !!services?.some((s) => s.running);
  const missing = checks?.filter((c) => !c.ok && c.required) ?? [];
  const php = installed?.php ?? [];
  const caddy = installed?.caddy ?? [];

  return (
    <Page
      title="Dashboard"
      subtitle={anyRunning ? "Your local stack is up." : "Everything is off. Start what your projects need."}
      actions={
        anyRunning ? (
          <button className="btn lg" disabled={!!action.busy} onClick={() => run("all", "Stopping everything…", stopAll)}>
            Stop everything
          </button>
        ) : (
          <button className="btn lg primary" disabled={!!action.busy || !caddy.length} onClick={() => run("all", "Starting everything…", startAll)}>
            Start everything
          </button>
        )
      }
    >
      {missing.length > 0 && (
        <div className="banner">
          <Tile text="!" color="var(--ember)" small />
          <div className="grow">
            <h3>Finish setting up BocaServ</h3>
            <p>{missing.map((c) => c.name).join(", ")} still need{missing.length === 1 ? "s" : ""} attention.</p>
          </div>
          <button className="btn primary" onClick={() => go("settings")}>
            Set up
          </button>
        </div>
      )}

      <div className="cards">
        <article className="card">
          <div className="card-top">
            <Tile text={IDENTITY.web.mark} color={IDENTITY.web.color} />
            <div className="grow">
              <h3>Web server</h3>
              <span className="faint">{caddy.length ? `Caddy ${caddy[caddy.length - 1]}` : "Not installed"}</span>
            </div>
            {caddy.length > 0 && <StatusPill on={!!web} busy={action.busy?.key === "web" || action.busy?.key === "all"} />}
          </div>
          <div className="facts">
            <span>{php.length ? `PHP ${php.join(", ")}` : "No PHP installed yet"}</span>
            <span>
              {sites?.length ?? 0} site{sites?.length === 1 ? "" : "s"} on https://*.{cfg?.tld ?? "test"}
            </span>
          </div>
          <div className="card-foot">
            {!caddy.length ? (
              <button className="btn primary" onClick={() => setInstalling("caddy")}>
                Install
              </button>
            ) : web ? (
              <button className="btn" disabled={!!action.busy} onClick={() => run("web", "Stopping the web server…", api.sitesStop)}>
                Stop
              </button>
            ) : (
              <button className="btn primary" disabled={!!action.busy} onClick={() => run("web", "Starting the web server…", api.sitesStart)}>
                Start
              </button>
            )}
            <button className="link" onClick={() => go("sites")}>
              Sites
            </button>
          </div>
        </article>

        <VersionCard tool="node" versions={installed?.node ?? []} onInstall={() => setInstalling("node")} onManage={() => go("versions")} />

        {services?.filter((s) => s.version || CORE.includes(s.tool)).map((s) => (
          <ServiceCard
            key={s.tool}
            s={s}
            busy={action.busy?.key === s.tool || action.busy?.key === "all"}
            disabled={!!action.busy}
            onInstall={() => setInstalling(s.tool)}
            onStart={() => run(s.tool, `Starting ${TOOL_NAMES[s.tool]}…`, () => api.serviceStart(s.tool))}
            onStop={() => run(s.tool, `Stopping ${TOOL_NAMES[s.tool]}…`, () => api.serviceStop(s.tool))}
            onHeidi={() => run(s.tool, "Opening HeidiSQL…", () => api.openHeidisql(s.tool))}
            onSettings={() => setSettings(s.tool)}
            heidi={!!installed?.heidisql.length}
          />
        ))}
      </div>

      {settings && <ServiceModal tool={settings} status={services?.find((x) => x.tool === settings)} action={action} onClose={() => setSettings(null)} onChanged={reload} />}
      {installing && (
        <InstallModal tool={installing} installed={installed?.[installing] ?? []} action={action} onClose={() => setInstalling(null)} onDone={reload} />
      )}
      <Toast action={action} />
    </Page>
  );
}

function VersionCard({ tool, versions, onInstall, onManage }: { tool: Tool; versions: string[]; onInstall: () => void; onManage: () => void }) {
  return (
    <article className="card">
      <div className="card-top">
        <Tile text={IDENTITY[tool].mark} color={IDENTITY[tool].color} />
        <div className="grow">
          <h3>{TOOL_NAMES[tool]}</h3>
          <span className="faint">{versions.length ? `${versions.length} version${versions.length > 1 ? "s" : ""}` : "Not installed"}</span>
        </div>
        {versions.length > 0 && <span className="pill on">Ready</span>}
      </div>
      <div className="facts">
        <span>{versions.length ? versions.join(", ") : "Install a version to use node, npm and npx"}</span>
        <span>Each project uses the version it asks for</span>
      </div>
      <div className="card-foot">
        {versions.length ? (
          <button className="btn" onClick={onManage}>
            Manage versions
          </button>
        ) : (
          <button className="btn primary" onClick={onInstall}>
            Install
          </button>
        )}
      </div>
    </article>
  );
}

function ServiceCard(p: {
  s: ServiceStatus;
  busy: boolean;
  disabled: boolean;
  heidi: boolean;
  onInstall: () => void;
  onStart: () => void;
  onSettings: () => void;
  onStop: () => void;
  onHeidi: () => void;
}) {
  const { s } = p;
  const sql = s.tool === "mysql" || s.tool === "postgres";
  return (
    <article className="card">
      <div className="card-top">
        <Tile text={IDENTITY[s.tool].mark} color={IDENTITY[s.tool].color} />
        <div className="grow">
          <h3>{TOOL_NAMES[s.tool]}</h3>
          <span className="faint">{s.version ?? "Not installed"}</span>
        </div>
        {s.version && <StatusPill on={s.running} busy={p.busy} />}
      </div>
      <div className="facts">
        <span>Port {s.port}</span>
        {(ABOUT[s.tool] ?? []).map((line) => (
          <span key={line}>{line}</span>
        ))}
      </div>
      <div className="card-foot">
        {!s.version ? (
          <button className="btn primary" onClick={p.onInstall}>
            Install
          </button>
        ) : s.running ? (
          <button className="btn" disabled={p.disabled} onClick={p.onStop}>
            Stop
          </button>
        ) : (
          <button className="btn primary" disabled={p.disabled} onClick={p.onStart}>
            Start
          </button>
        )}
        {s.running && s.url && (
          <button className="link" onClick={() => openUrl(s.url!)}>
            {s.tool === "mailpit" ? "Open inbox" : s.tool === "rustfs" || s.tool === "minio" ? "Open console" : "Open dashboard"}
          </button>
        )}
        {s.running && sql && p.heidi && (
          <button className="link" onClick={p.onHeidi}>
            Open in HeidiSQL
          </button>
        )}
        {s.version && (
          <button className="link" onClick={p.onSettings}>
            Settings
          </button>
        )}
      </div>
    </article>
  );
}
