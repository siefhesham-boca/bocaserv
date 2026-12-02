import { useState } from "react";
import { ask } from "@tauri-apps/plugin-dialog";
import { api, IDENTITY, phpApi, Tool, TOOL_NAMES } from "../api";
import { InstallModal } from "../InstallModal";
import { Action, Menu, Modal, Page, Tile, Toast, useAction, useLoad } from "../ui";

const TABS: Tool[] = ["php", "node", "composer"];

export default function Versions() {
  const { data: installed, reload } = useLoad(api.toolsInstalled);
  const action = useAction();
  const [tab, setTab] = useState<Tool>("php");
  const [installing, setInstalling] = useState(false);
  const [extFor, setExtFor] = useState<string | null>(null);
  const [settingsFor, setSettingsFor] = useState<string | null>(null);
  const { data: def, reload: reloadDefault } = useLoad(() => phpApi.defaultVersion(tab), [tab, installed]);
  const versions = installed?.[tab] ?? [];
  const name = TOOL_NAMES[tab];

  const { data: xdebug, reload: reloadXdebug } = useLoad(
    async () => Object.fromEntries(await Promise.all((installed?.php ?? []).map(async (v) => [v, await api.phpXdebug(v)] as const))),
    [installed],
  );
  const toggleXdebug = (v: string) => {
    const [has, on] = xdebug?.[v] ?? [false, false];
    const msg = on ? `Turning Xdebug off for PHP ${v}…` : has ? `Turning Xdebug on for PHP ${v}…` : `Adding Xdebug to PHP ${v} (a rebuild, several minutes)…`;
    action.run(v, msg, async () => (await api.phpXdebugSet(v, !on), reload(), reloadXdebug()));
  };

  const remove = async (v: string) => {
    if (await ask(`Remove ${name} ${v}? Projects that use it will switch to another installed version.`, { title: "Remove version", kind: "warning", okLabel: "Remove" }))
      action.run(v, `Removing ${name} ${v}…`, async () => (await api.toolUninstall(tab, v), reload()));
  };

  return (
    <Page
      title="PHP & Node"
      subtitle="Keep as many versions as you like. Each project uses the one it asks for."
      actions={
        <button className="btn lg primary" onClick={() => setInstalling(true)}>
          Install {name}
        </button>
      }
    >
      <div className="tabs" role="tablist" aria-label="Language">
        {TABS.map((t) => (
          <button key={t} role="tab" aria-selected={tab === t} onClick={() => setTab(t)}>
            {TOOL_NAMES[t]}
          </button>
        ))}
      </div>

      <div className="list">
        {versions.length === 0 && (
          <div className="empty">
            <h3>No {name} yet</h3>
            <button className="btn primary" onClick={() => setInstalling(true)}>
              Install {name}
            </button>
          </div>
        )}
        {[...versions].reverse().map((v, i) => (
          <div className="list-row" key={v}>
            <Tile text={IDENTITY[tab].mark} color={IDENTITY[tab].color} small />
            <div className="grow">
              <div className="title">
                {name} {v}
              </div>
              <div className="sub">{i === 0 ? "Newest installed" : "Installed"}</div>
            </div>
            {tab !== "composer" &&
              (def === v ? (
                <span className="pill">Default</span>
              ) : (
                <button className="btn sm" disabled={!!action.busy} onClick={() => action.run(v, `Making ${name} ${v} the default…`, async () => (await api.toolDefault(tab, v), reloadDefault()))}>
                  Make default
                </button>
              ))}
            {tab === "php" && (
              <button className="btn sm" onClick={() => setSettingsFor(v)}>
                Settings
              </button>
            )}
            {tab === "php" && (
              <>
                <button
                  className={`btn sm${xdebug?.[v]?.[1] ? " primary" : ""}`}
                  title="Step debugging from your IDE on port 9003, for every request and CLI run"
                  disabled={!!action.busy}
                  onClick={() => toggleXdebug(v)}
                >
                  {xdebug?.[v]?.[1] ? "Xdebug on" : "Xdebug off"}
                </button>
                <button className="btn sm" onClick={() => setExtFor(v)}>
                  Extensions
                </button>
              </>
            )}
            <Menu
              label={`More for ${name} ${v}`}
              items={[
                { label: "Remove", danger: true, onSelect: () => remove(v) },
              ]}
            />
          </div>
        ))}
      </div>

      {installing && <InstallModal tool={tab} installed={versions} action={action} onClose={() => setInstalling(false)} onDone={reload} />}
      {settingsFor && <PhpSettings version={settingsFor} action={action} onClose={() => setSettingsFor(null)} />}
      {extFor && <Extensions version={extFor} action={action} onClose={() => setExtFor(null)} onDone={reload} />}
      <Toast action={action} />
    </Page>
  );
}

function Extensions({ version, action, onClose, onDone }: { version: string; action: Action; onClose: () => void; onDone: () => void }) {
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

  return (
    <Modal
      title={`PHP ${version} extensions`}
      onClose={onClose}
      footer={
        <>
          <button className="btn" onClick={onClose}>
            Cancel
          </button>
          <button
            className="btn primary"
            disabled={!changed}
            onClick={() => (onClose(), action.run(version, `Building PHP ${version} with ${current.size} extensions… (several minutes)`, async () => (await api.phpExtSet(version, [...current]), onDone())))}
          >
            Build PHP with {current.size} extensions
          </button>
        </>
      }
    >
      <p className="muted">Changing extensions rebuilds this PHP version on your Mac (a few minutes). Sites keep running on the current build until it is ready.</p>
      <input placeholder="Search extensions" aria-label="Search extensions" value={filter} onChange={(e) => setFilter(e.target.value)} />
      {error && <p className="muted">{error}</p>}
      {!data && !error && <p className="muted">Loading the extension list…</p>}
      <div className="ext-grid">
        {data?.available
          .filter((e) => e.includes(filter.toLowerCase()))
          .map((ext) => (
            <label key={ext}>
              <input type="checkbox" checked={current.has(ext)} onChange={() => toggle(ext)} /> {ext}
            </label>
          ))}
      </div>
    </Modal>
  );
}

const SETTING_LABELS: Record<string, string> = {
  memory_limit: "Memory limit",
  upload_max_filesize: "Max upload size",
  post_max_size: "Max post size",
  max_execution_time: "Max execution time (seconds)",
  max_input_time: "Max input time (seconds)",
  max_input_vars: "Max input vars",
  max_file_uploads: "Max files per upload",
  display_errors: "Display errors (On / Off)",
  "date.timezone": "Timezone",
};

/** php.ini values for one PHP version: sites, the CLI and workers all use them. */
function PhpSettings({ version, action, onClose }: { version: string; action: Action; onClose: () => void }) {
  const { data } = useLoad(() => phpApi.settings(version), [version]);
  const [values, setValues] = useState<Record<string, string> | null>(null);
  const current = values ?? Object.fromEntries(data ?? []);
  return (
    <Modal
      title={`PHP ${version} settings`}
      onClose={onClose}
      footer={
        <>
          <button className="btn" onClick={onClose}>
            Cancel
          </button>
          <button
            className="btn primary"
            disabled={!values}
            onClick={() => (onClose(), action.run(version, `Saving PHP ${version} settings…`, () => phpApi.setSettings(version, current)))}
          >
            Save
          </button>
        </>
      }
    >
      <p className="muted">Sizes take K, M or G (100M). Sites pick up changes at once; restart workers to apply them there.</p>
      <div className="settings-grid">
        {data?.map(([k]) => (
          <label className="stack" key={k}>
            <span className="muted">{SETTING_LABELS[k] ?? k}</span>
            <input className="mono" value={current[k] ?? ""} onChange={(e) => setValues({ ...current, [k]: e.target.value })} />
          </label>
        ))}
      </div>
    </Modal>
  );
}
