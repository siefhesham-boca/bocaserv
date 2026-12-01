import { useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, ServiceStatus, TOOL_NAMES, Tool } from "../api";
import { Led, Page, Switch, Toast, useAction, useLoad } from "../ui";

type Key = "sites" | "tools" | "doctor" | "settings";

export default function Overview({ onOpen }: { onOpen: (page: Key) => void }) {
  const { data: services, reload: reloadServices } = useLoad(api.servicesStatus);
  const { data: webRunning, reload: reloadWeb } = useLoad(api.sitesRunning);
  const { data: cfg } = useLoad(api.configGet);
  const { data: installed } = useLoad(api.toolsInstalled);
  const { data: sites } = useLoad(api.sitesList);
  const action = useAction();
  const [pending, setPending] = useState<string | null>(null);

  const toggle = (key: string, label: string, on: boolean, fn: () => Promise<unknown>) => {
    setPending(key);
    action.run(`${on ? "Starting" : "Stopping"} ${label}…`, async () => {
      try {
        await fn();
      } finally {
        setPending(null);
        reloadServices();
        reloadWeb();
      }
    });
  };

  const caddy = installed?.caddy[installed.caddy.length - 1];
  const running = (services?.filter((s) => s.running).length ?? 0) + (webRunning ? 1 : 0);

  return (
    <Page title="Overview">
      <p className="lead">
        {running === 0 ? "Nothing is running. Switch on what your projects need." : `${running} of 5 running on this Mac.`}
      </p>

      <div className="rack" role="list" aria-label="Services">
        <Unit
          name="Web server"
          version={caddy ? `Caddy ${caddy}` : null}
          meta={caddy ? "Serves every site over HTTPS" : "Needs Caddy"}
          port={cfg ? `:${cfg.https_port}` : ""}
          on={!!webRunning}
          busy={pending === "web"}
          installed={!!caddy}
          onInstall={() => onOpen("tools")}
          onToggle={(on) => toggle("web", "the web server", on, on ? api.sitesStart : api.sitesStop)}
        />
        {services?.map((s) => (
          <ServiceUnit key={s.tool} s={s} pending={pending === s.tool} onInstall={() => onOpen("tools")} onToggle={(on) => toggle(s.tool, TOOL_NAMES[s.tool], on, () => (on ? api.serviceStart(s.tool) : api.serviceStop(s.tool)))} />
        ))}
      </div>

      <h2>Sites</h2>
      <div className="group">
        {sites?.length === 0 && (
          <div className="empty">
            No sites yet. <button className="plain" onClick={() => onOpen("sites")}>Add a project</button>
          </div>
        )}
        {sites?.slice(0, 6).map((site) => (
          <div className="item" key={site.name}>
            <div className="grow">
              <button className="url" onClick={() => openUrl(site.url)}>
                {site.url.replace("https://", "")}
              </button>
              <div className="sub">{site.php ? `PHP ${site.php}` : site.driver === "static" ? "Static files" : "No PHP installed"}</div>
            </div>
            <span className="chip">{site.driver}</span>
          </div>
        ))}
        {sites && sites.length > 6 && (
          <div className="item">
            <button className="plain" onClick={() => onOpen("sites")}>
              Show all {sites.length} sites
            </button>
          </div>
        )}
      </div>
      <Toast busy={action.busy} error={action.error} onClose={action.clearError} />
    </Page>
  );
}

function ServiceUnit({ s, pending, onInstall, onToggle }: { s: ServiceStatus; pending: boolean; onInstall: () => void; onToggle: (on: boolean) => void }) {
  const meta: Partial<Record<Tool, string>> = {
    mysql: "User root, no password",
    postgres: "User postgres, no password",
    redis: "Cache and queues",
    mailpit: "Catches every email your apps send",
  };
  return (
    <Unit
      name={TOOL_NAMES[s.tool]}
      version={s.version}
      meta={s.version ? meta[s.tool]! : "Not installed"}
      port={`:${s.port}`}
      on={s.running}
      busy={pending}
      installed={!!s.version}
      onInstall={onInstall}
      onToggle={onToggle}
      extra={
        s.running && s.url ? (
          <button className="plain" onClick={() => openUrl(s.url!)}>
            Open inbox
          </button>
        ) : null
      }
    />
  );
}

function Unit(props: {
  name: string;
  meta: string;
  version?: string | null;
  port: string;
  on: boolean;
  busy: boolean;
  installed: boolean;
  extra?: React.ReactNode;
  onInstall: () => void;
  onToggle: (on: boolean) => void;
}) {
  return (
    <div className="unit" role="listitem">
      <Led on={props.on} busy={props.busy} />
      <div>
        <div className="row">
          <span className="name">{props.name}</span>
          {props.version && <span className="chip">{props.version}</span>}
        </div>
        <div className="meta">{props.meta}</div>
      </div>
      <div>{props.extra}</div>
      <div className="port">{props.installed ? props.port : ""}</div>
      {props.installed ? (
        <Switch on={props.on} label={`${props.name} ${props.on ? "running" : "stopped"}`} disabled={props.busy} onChange={props.onToggle} />
      ) : (
        <button onClick={props.onInstall}>Install…</button>
      )}
    </div>
  );
}
