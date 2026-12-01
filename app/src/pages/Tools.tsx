import { useState } from "react";
import { ask } from "@tauri-apps/plugin-dialog";
import { api, Tool, TOOLS } from "../api";
import { Notice, Page, useAction, useLoad } from "../ui";

export default function Tools() {
  const { data: installed, error, reload } = useLoad(api.toolsInstalled);
  const action = useAction();
  const [extFor, setExtFor] = useState<string | null>(null);

  return (
    <Page title="Tools">
      <p className="lead">Install any version of each tool; several versions live side by side. Projects pick theirs.</p>
      <Notice error={error ?? action.error} busy={action.busy} />
      <div className="cards">
        {TOOLS.map((tool) => (
          <ToolCard
            key={tool}
            tool={tool}
            versions={installed?.[tool] ?? []}
            action={action}
            onChange={reload}
            onExtensions={tool === "php" ? setExtFor : undefined}
          />
        ))}
      </div>
      {extFor && (
        <Extensions
          version={extFor}
          action={action}
          onClose={() => setExtFor(null)}
          onRebuilt={() => {
            setExtFor(null);
            reload();
          }}
        />
      )}
    </Page>
  );
}

function ToolCard({
  tool,
  versions,
  action,
  onChange,
  onExtensions,
}: {
  tool: Tool;
  versions: string[];
  action: ReturnType<typeof useAction>;
  onChange: () => void;
  onExtensions?: (v: string) => void;
}) {
  const [available, setAvailable] = useState<string[] | null>(null);
  const [pick, setPick] = useState("");

  const loadAvailable = () =>
    action.run(`Loading ${tool} versions…`, async () => {
      const list = (await api.toolsAvailable(tool)).reverse();
      setAvailable(list);
      setPick(list[0] ?? "");
    });

  const install = () =>
    action.run(`Installing ${tool} ${pick}… (large download, can take a few minutes)`, async () => {
      await api.toolInstall(tool, pick);
      onChange();
    });

  const remove = async (v: string) => {
    if (!(await ask(`Remove ${tool} ${v}?`, { title: "Remove version", kind: "warning" }))) return;
    action.run(`Removing ${tool} ${v}…`, async () => {
      await api.toolUninstall(tool, v);
      onChange();
    });
  };

  return (
    <article className="card">
      <h2>{tool === "php" ? "PHP" : tool[0].toUpperCase() + tool.slice(1)}</h2>
      {versions.length === 0 ? (
        <p className="muted">Not installed</p>
      ) : (
        <ul className="versions">
          {versions.map((v) => (
            <li key={v}>
              <span className="chip">{v}</span>
              {(tool === "php" || tool === "node") && (
                <button className="link" onClick={() => action.run(`Setting default ${tool}…`, () => api.toolDefault(tool, v))}>
                  Make default
                </button>
              )}
              {onExtensions && (
                <button className="link" onClick={() => onExtensions(v)}>
                  Extensions
                </button>
              )}
              <button className="link danger" onClick={() => remove(v)} aria-label={`Remove ${tool} ${v}`}>
                Remove
              </button>
            </li>
          ))}
        </ul>
      )}
      <div className="row">
        {available == null ? (
          <button onClick={loadAvailable} disabled={!!action.busy}>
            Install a version…
          </button>
        ) : (
          <>
            <label className="sr-only" htmlFor={`pick-${tool}`}>
              {tool} version
            </label>
            <select id={`pick-${tool}`} value={pick} onChange={(e) => setPick(e.target.value)}>
              {available.map((v) => (
                <option key={v} disabled={versions.includes(v)}>
                  {v}
                </option>
              ))}
            </select>
            <button className="primary" onClick={install} disabled={!pick || versions.includes(pick) || !!action.busy}>
              Install
            </button>
          </>
        )}
      </div>
    </article>
  );
}

function Extensions({
  version,
  action,
  onClose,
  onRebuilt,
}: {
  version: string;
  action: ReturnType<typeof useAction>;
  onClose: () => void;
  onRebuilt: () => void;
}) {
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
      `Rebuild PHP ${version} with ${current.size} extensions? This compiles PHP on your Mac and takes several minutes. Your sites keep running on the current build until it finishes.`,
      { title: "Rebuild PHP", kind: "info" },
    );
    if (!ok) return;
    action.run(`Building PHP ${version}… (several minutes)`, async () => {
      await api.phpExtSet(version, [...current]);
      onRebuilt();
    });
  };

  return (
    <div className="sheet" role="dialog" aria-label={`PHP ${version} extensions`}>
      <header className="page-head">
        <h2>PHP {version} extensions</h2>
        <div className="row">
          <button onClick={onClose}>Close</button>
          <button className="primary" onClick={rebuild} disabled={!changed || !!action.busy}>
            {data ? `Rebuild with ${current.size} extensions` : "Loading…"}
          </button>
        </div>
      </header>
      <Notice error={error} />
      <input
        className="search"
        placeholder="Filter extensions"
        aria-label="Filter extensions"
        value={filter}
        onChange={(e) => setFilter(e.target.value)}
      />
      <div className="ext-grid">
        {data?.available
          .filter((e) => e.includes(filter.toLowerCase()))
          .map((ext) => (
            <label key={ext} className={current.has(ext) ? "on" : ""}>
              <input type="checkbox" checked={current.has(ext)} onChange={() => toggle(ext)} /> {ext}
            </label>
          ))}
      </div>
    </div>
  );
}
