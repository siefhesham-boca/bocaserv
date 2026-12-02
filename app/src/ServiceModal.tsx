import { useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, IDENTITY, ServiceStatus, Tool, TOOL_NAMES } from "./api";
import { Action, Modal, StatusPill, Tile, useLoad } from "./ui";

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
        <Tile text={IDENTITY[tool].mark} color={IDENTITY[tool].color} />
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
