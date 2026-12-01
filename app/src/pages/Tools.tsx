import { useState } from "react";
import { ask, open } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, LANGUAGES, SERVICES, Tool, TOOL_NAMES } from "../api";
import { Action, Page, Toast, useAction, useLoad } from "../ui";

export default function Tools() {
  const { data: installed, error, reload } = useLoad(api.toolsInstalled);
  const action = useAction();
  const [extFor, setExtFor] = useState<string | null>(null);

  const section = (title: string, tools: Tool[]) => (
    <>
      <h2>{title}</h2>
      <div className="group">
        {tools.map((tool) => (
          <ToolRows key={tool} tool={tool} versions={installed?.[tool] ?? []} action={action} onChange={reload} extFor={extFor} onExtensions={setExtFor} />
        ))}
      </div>
    </>
  );

  return (
    <Page title="Tools">
      <p className="lead">Keep as many versions as you like side by side. Each project uses the one it asks for.</p>
      {section("Languages", LANGUAGES)}
      {section("Databases and mail", SERVICES)}
      {section("Web server", ["caddy"])}
      <Toast busy={action.busy} error={error ?? action.error} onClose={action.clearError} />
    </Page>
  );
}

function ToolRows({
  tool,
  versions,
  action,
  onChange,
  extFor,
  onExtensions,
}: {
  tool: Tool;
  versions: string[];
  action: Action;
  onChange: () => void;
  extFor: string | null;
  onExtensions: (v: string | null) => void;
}) {
  const [available, setAvailable] = useState<string[] | null>(null);
  const [pick, setPick] = useState("");

  const loadAvailable = () =>
    action.run(`Looking up ${TOOL_NAMES[tool]} versions…`, async () => {
      const list = (await api.toolsAvailable(tool)).reverse();
      setAvailable(list);
      setPick(list.find((v) => !versions.includes(v)) ?? "");
    });

  const install = () =>
    action.run(`Installing ${TOOL_NAMES[tool]} ${pick}…${tool === "redis" ? " (built on this Mac, about a minute)" : ""}`, async () => {
      await api.toolInstall(tool, pick);
      setAvailable(null);
      onChange();
    });

  const installFromFile = async () => {
    const file = await open({ filters: [{ name: "MySQL TAR archive", extensions: ["gz"] }] });
    if (typeof file !== "string") return;
    action.run("Installing MySQL from the downloaded file…", async () => (await api.toolInstallFile(tool, file), onChange()));
  };

  const remove = async (v: string) => {
    if (await ask(`Remove ${TOOL_NAMES[tool]} ${v}? Projects that use it will need another version.`, { title: "Remove version", kind: "warning", okLabel: "Remove" }))
      action.run(`Removing ${TOOL_NAMES[tool]} ${v}…`, async () => (await api.toolUninstall(tool, v), onChange()));
  };

  return (
    <>
      <div className="item">
        <div className="grow">
          <div className="title">{TOOL_NAMES[tool]}</div>
          <div className="sub">{versions.length ? `${versions.length} version${versions.length > 1 ? "s" : ""} installed` : "Not installed"}</div>
        </div>
        <div className="end">
          {tool === "mysql" ? (
            // MySQL's site only serves browsers: download there, then pick the file here.
            <>
              <button onClick={() => openUrl("https://dev.mysql.com/downloads/mysql/")}>Open download page</button>
              <button className="primary" onClick={installFromFile} disabled={!!action.busy}>
                Choose downloaded file…
              </button>
            </>
          ) : available == null ? (
            <button onClick={loadAvailable} disabled={!!action.busy}>
              Install a version…
            </button>
          ) : (
            <>
              <label className="sr-only" htmlFor={`pick-${tool}`}>
                {TOOL_NAMES[tool]} version to install
              </label>
              <select id={`pick-${tool}`} value={pick} onChange={(e) => setPick(e.target.value)}>
                {available.map((v) => (
                  <option key={v} disabled={versions.includes(v)}>
                    {v}
                  </option>
                ))}
              </select>
              <button onClick={() => setAvailable(null)}>Cancel</button>
              <button className="primary" onClick={install} disabled={!pick || versions.includes(pick) || !!action.busy}>
                Install
              </button>
            </>
          )}
        </div>
      </div>
      {versions.map((v) => (
        <div key={v}>
          <div className="item nested">
            <span className="grow mono">{v}</span>
            <div className="end">
              {(tool === "php" || tool === "node" || SERVICES.includes(tool)) && versions.length > 1 && (
                <button className="plain" onClick={() => action.run("Saving the default…", () => api.toolDefault(tool, v))}>
                  Use by default
                </button>
              )}
              {tool === "php" && (
                <button className="plain" aria-expanded={extFor === v} onClick={() => onExtensions(extFor === v ? null : v)}>
                  Extensions
                </button>
              )}
              <button className="plain danger" onClick={() => remove(v)} aria-label={`Remove ${TOOL_NAMES[tool]} ${v}`}>
                Remove
              </button>
            </div>
          </div>
          {extFor === v && <Extensions version={v} action={action} onDone={() => (onExtensions(null), onChange())} />}
        </div>
      ))}
    </>
  );
}

function Extensions({ version, action, onDone }: { version: string; action: Action; onDone: () => void }) {
  const { data, error } = useLoad(async () => {
    const [installed, available] = await Promise.all([api.phpExtInstalled(version), api.phpExtAvailable()]);
    return { installed, available: [...new Set([...available, ...installed])].sort() };
  }, [version]);
  const [chosen, setChosen] = useState<Set<string> | null>(null);
  const [filter, setFilter] = useState("");
  const current = chosen ?? new Set(data?.installed ?? []);
  const changed = data != null && (current.size !== data.installed.length || data.installed.some((e) => !current.has(e)));

  const toggle = (ext: string) => {
    const next = new Set(current);
    if (next.has(ext)) next.delete(ext);
    else next.add(ext);
    setChosen(next);
  };

  const rebuild = async () => {
    const ok = await ask(
      `Build PHP ${version} with ${current.size} extensions? It compiles on this Mac and takes several minutes. Sites keep running on the current build until it is ready.`,
      { title: "Build PHP", okLabel: "Build" },
    );
    if (ok) action.run(`Building PHP ${version}… (several minutes)`, async () => (await api.phpExtSet(version, [...current]), onDone()));
  };

  return (
    <div className="item nested" style={{ display: "block" }}>
      <div className="row">
        <input className="grow" placeholder="Filter extensions" aria-label="Filter extensions" value={filter} onChange={(e) => setFilter(e.target.value)} />
        <button className="primary" onClick={rebuild} disabled={!changed || !!action.busy}>
          {data ? `Build with ${current.size} extensions` : "Loading…"}
        </button>
      </div>
      {error && <p className="sub">{error}</p>}
      <div className="ext-grid">
        {data?.available
          .filter((e) => e.includes(filter.toLowerCase()))
          .map((ext) => (
            <label key={ext}>
              <input type="checkbox" checked={current.has(ext)} onChange={() => toggle(ext)} /> {ext}
            </label>
          ))}
      </div>
    </div>
  );
}
