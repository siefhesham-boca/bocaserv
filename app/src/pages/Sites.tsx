import { useState } from "react";
import { ask, open, message } from "@tauri-apps/plugin-dialog";
import { openUrl, revealItemInDir } from "@tauri-apps/plugin-opener";
import { api, EnvChange, Site } from "../api";
import { Notice, Page, useAction, useLoad } from "../ui";

const describe = (changes: EnvChange[]) =>
  changes.map((c) => `${c.key}: ${c.old ?? "(missing)"} → ${c.new}`).join("\n");

export default function Sites() {
  const { data: sites, error, reload } = useLoad(api.sitesList);
  const { data: running, reload: reloadRunning } = useLoad(api.sitesRunning);
  const { data: php } = useLoad(async () => (await api.toolsInstalled()).php);
  const action = useAction();
  const [name, setName] = useState("");

  const refresh = () => {
    reload();
    reloadRunning();
  };

  const pickFolder = async () => {
    const dir = await open({ directory: true });
    return typeof dir === "string" ? dir : null;
  };

  const link = async () => {
    const dir = await pickFolder();
    if (!dir) return;
    action.run("Adding site…", async () => {
      const changes = await api.siteLink(dir, name.trim() || null);
      setName("");
      refresh();
      if (changes.length) await message(`Updated .env:\n${describe(changes)}\n\nBackup: .env.bocaserv.bak`, { title: "Site added" });
    });
  };

  const parkFolder = async () => {
    const dir = await pickFolder();
    if (dir) action.run("Parking folder…", async () => (await api.park(dir), refresh()));
  };

  const syncEnv = async (s: Site) => {
    const preview = await api.siteEnv(s.path, s.url, true);
    if (preview.length === 0) return message(`.env already points at ${s.url}`, { title: s.name });
    if (await ask(`Update ${s.name}'s .env?\n\n${describe(preview)}`, { title: "Update .env" }))
      action.run("Updating .env…", () => api.siteEnv(s.path, s.url, false));
  };

  const unlink = async (s: Site) => {
    if (await ask(`Stop serving ${s.name}? The project folder is not touched.`, { title: "Remove site", kind: "warning" }))
      action.run(`Removing ${s.name}…`, async () => (await api.siteUnlink(s.name), refresh()));
  };

  return (
    <Page
      title="Sites"
      actions={
        running ? (
          <button onClick={() => action.run("Stopping…", async () => (await api.sitesStop(), refresh()))} disabled={!!action.busy}>
            Stop server
          </button>
        ) : (
          <button className="primary" onClick={() => action.run("Starting…", async () => (await api.sitesStart(), refresh()))} disabled={!!action.busy}>
            Start server
          </button>
        )
      }
    >
      <p className="lead">
        <span className={`dot ${running ? "on" : ""}`} aria-hidden /> Server {running ? "running" : "stopped"}. Every site gets
        HTTPS and runs on its project's PHP version.
      </p>
      <div className="row add">
        <label className="sr-only" htmlFor="site-name">
          Site name (optional)
        </label>
        <input id="site-name" placeholder="name (optional)" value={name} onChange={(e) => setName(e.target.value)} />
        <button className="primary" onClick={link} disabled={!!action.busy}>
          Add a project…
        </button>
        <button onClick={parkFolder} disabled={!!action.busy}>
          Park a folder of projects…
        </button>
      </div>
      <Notice error={error ?? action.error} busy={action.busy} />
      {sites?.length === 0 && <p className="muted">No sites yet. Add a project, or park a folder that holds your projects.</p>}
      <table className="sites">
        <tbody>
          {sites?.map((s) => (
            <tr key={s.name}>
              <td>
                <button className="link url" onClick={() => openUrl(s.url)}>
                  {s.url.replace("https://", "")}
                </button>
                <div className="muted small">
                  <button className="link path" title={s.path} onClick={() => revealItemInDir(s.path)}>
                    {s.path}
                  </button>
                </div>
              </td>
              <td>
                <span className="chip">{s.driver}</span>
              </td>
              <td>
                {s.driver === "static" ? (
                  <span className="muted">static</span>
                ) : (
                  <>
                    <label className="sr-only" htmlFor={`php-${s.name}`}>
                      PHP version for {s.name}
                    </label>
                    <select
                      id={`php-${s.name}`}
                      value={s.php ?? ""}
                      onChange={(e) => action.run(`Switching ${s.name} to PHP ${e.target.value}…`, async () => (await api.sitePinPhp(s.path, e.target.value), refresh()))}
                    >
                      {!s.php && <option value="">no PHP</option>}
                      {php?.map((v) => (
                        <option key={v} value={v}>
                          PHP {v}
                        </option>
                      ))}
                    </select>
                  </>
                )}
              </td>
              <td className="row end">
                <button className="link" onClick={() => syncEnv(s)}>
                  Sync .env
                </button>
                <button className="link danger" onClick={() => unlink(s)}>
                  Remove
                </button>
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </Page>
  );
}
