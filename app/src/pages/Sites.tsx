import { useState } from "react";
import { ask, message, open } from "@tauri-apps/plugin-dialog";
import { openUrl, revealItemInDir } from "@tauri-apps/plugin-opener";
import { api, EnvChange, Site, Tool } from "../api";
import { Page, Toast, useAction, useLoad } from "../ui";

const describe = (changes: EnvChange[]) => changes.map((c) => `${c.key}: ${c.old ?? "(not set)"} → ${c.new}`).join("\n");

export default function Sites() {
  const { data: sites, error, reload } = useLoad(api.sitesList);
  const { data: running, reload: reloadRunning } = useLoad(api.sitesRunning);
  const { data: php } = useLoad(async () => (await api.toolsInstalled()).php);
  const action = useAction();
  const [envFor, setEnvFor] = useState<string | null>(null);

  const refresh = () => {
    reload();
    reloadRunning();
  };
  const pickFolder = async () => {
    const dir = await open({ directory: true });
    return typeof dir === "string" ? dir : null;
  };

  const addProject = async () => {
    const dir = await pickFolder();
    if (!dir) return;
    action.run("Adding the project…", async () => {
      const changes = await api.siteLink(dir, null);
      refresh();
      if (changes.length) await message(`BocaServ pointed the project's .env at its new address:\n\n${describe(changes)}\n\nThe original is saved as .env.bocaserv.bak.`, { title: "Project added" });
    });
  };

  const parkFolder = async () => {
    const dir = await pickFolder();
    if (dir) action.run("Adding the folder…", async () => (await api.park(dir), refresh()));
  };

  const remove = async (s: Site) => {
    if (await ask(`Stop serving ${s.name}? Your project files stay where they are.`, { title: "Remove site", kind: "warning", okLabel: "Remove" }))
      action.run(`Removing ${s.name}…`, async () => (await api.siteUnlink(s.name), refresh()));
  };

  return (
    <Page
      title="Sites"
      actions={
        <>
          <button onClick={parkFolder} disabled={!!action.busy}>
            Add a folder of projects…
          </button>
          <button className="primary" onClick={addProject} disabled={!!action.busy}>
            Add a project…
          </button>
        </>
      }
    >
      <p className="lead">
        {running ? "Every site is live over HTTPS on its own PHP version." : "The web server is off; sites open once you switch it on in Overview."}
      </p>
      <div className="group">
        {sites?.length === 0 && <div className="empty">Add a project folder, or a folder that holds all your projects.</div>}
        {sites?.map((s) => (
          <div key={s.name}>
            <div className="item">
              <div className="grow">
                <button className="url" onClick={() => openUrl(s.url)}>
                  {s.url.replace("https://", "")}
                </button>
                <button className="path" title="Show in Finder" onClick={() => revealItemInDir(s.path)}>
                  {s.path}
                </button>
              </div>
              <span className="chip">{s.driver}</span>
              <div className="end">
                {s.driver !== "static" && (
                  <>
                    <label className="sr-only" htmlFor={`php-${s.name}`}>
                      PHP version for {s.name}
                    </label>
                    <select
                      id={`php-${s.name}`}
                      value={s.php ?? ""}
                      onChange={(e) => action.run(`Switching ${s.name} to PHP ${e.target.value}…`, async () => (await api.sitePinPhp(s.path, e.target.value), refresh()))}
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
                <button className="plain" aria-expanded={envFor === s.name} onClick={() => setEnvFor(envFor === s.name ? null : s.name)}>
                  .env
                </button>
                <button className="plain danger" onClick={() => remove(s)}>
                  Remove
                </button>
              </div>
            </div>
            {envFor === s.name && <EnvPanel site={s} action={action} onDone={() => setEnvFor(null)} />}
          </div>
        ))}
      </div>
      <Toast busy={action.busy} error={error ?? action.error} onClose={action.clearError} />
    </Page>
  );
}

/** Preview and apply .env changes: the site URL, plus optionally a BocaServ database and Mailpit. */
function EnvPanel({ site, action, onDone }: { site: Site; action: ReturnType<typeof useAction>; onDone: () => void }) {
  const [db, setDb] = useState<Tool | "">("");
  const [mail, setMail] = useState(false);
  const [preview, setPreview] = useState<EnvChange[] | null>(null);
  const args = [site.path, site.url, db || null, mail] as const;

  return (
    <div className="item nested">
      <div className="grow">
        <div className="row wrap">
          <label className="row">
            Database
            <select value={db} onChange={(e) => (setDb(e.target.value as Tool | ""), setPreview(null))}>
              <option value="">Keep as is</option>
              <option value="mysql">MySQL</option>
              <option value="postgres">PostgreSQL</option>
              <option value="redis">Redis (REDIS_*)</option>
            </select>
          </label>
          <label className="row">
            <input type="checkbox" checked={mail} onChange={(e) => (setMail(e.target.checked), setPreview(null))} /> Send mail to Mailpit
          </label>
        </div>
        {preview && <pre className="sub mono">{preview.length ? describe(preview) : `.env already points at ${site.url}.`}</pre>}
      </div>
      <div className="end">
        <button onClick={() => action.run("Checking .env…", async () => setPreview(await api.siteEnv(...args, true)))}>Preview</button>
        <button
          className="primary"
          disabled={!preview?.length}
          onClick={() => action.run("Updating .env…", async () => (await api.siteEnv(...args, false), onDone()))}
        >
          Update .env
        </button>
      </div>
    </div>
  );
}
