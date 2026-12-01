import { useEffect, useState } from "react";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { api } from "../api";
import { Notice, Page, useAction, useLoad } from "../ui";

export default function Settings() {
  const { data: cfg, error, reload } = useLoad(api.configGet);
  const { data: dir } = useLoad(api.dataDir);
  const action = useAction();
  const [form, setForm] = useState({ tld: "", http: "", https: "" });

  useEffect(() => {
    if (cfg) setForm({ tld: cfg.tld, http: String(cfg.http_port), https: String(cfg.https_port) });
  }, [cfg]);

  const save = () =>
    action.run("Saving…", async () => {
      if (form.tld !== cfg?.tld) await api.configSet("tld", form.tld);
      if (form.http !== String(cfg?.http_port)) await api.configSet("http-port", form.http);
      if (form.https !== String(cfg?.https_port)) await api.configSet("https-port", form.https);
      reload();
    });

  const field = (key: keyof typeof form, label: string, hint: string) => (
    <label className="field">
      <span>{label}</span>
      <input value={form[key]} onChange={(e) => setForm({ ...form, [key]: e.target.value })} />
      <small className="muted">{hint}</small>
    </label>
  );

  return (
    <Page
      title="Settings"
      actions={
        <button className="primary" onClick={save} disabled={!!action.busy}>
          Save
        </button>
      }
    >
      <Notice error={error ?? action.error} busy={action.busy} />
      <div className="form">
        {field("tld", "Domain ending", "Sites are served at https://<name>.<ending>. Changing it needs the admin setup again (Doctor).")}
        {field("http", "HTTP port", "80 unless another web server (Valet, nginx) uses it.")}
        {field("https", "HTTPS port", "443 unless another web server uses it.")}
      </div>
      <h2>Parked folders</h2>
      {cfg?.parked.length === 0 && <p className="muted">None. Park a folder from the Sites screen.</p>}
      <ul className="plain">
        {cfg?.parked.map((p) => (
          <li key={p} className="row">
            <code>{p}</code>
            <button className="link danger" onClick={() => action.run("Unparking…", async () => (await api.unpark(p), reload()))}>
              Unpark
            </button>
          </li>
        ))}
      </ul>
      <h2>Data folder</h2>
      <p className="row">
        <code>{dir}</code>
        {dir && (
          <button className="link" onClick={() => revealItemInDir(dir)}>
            Show
          </button>
        )}
      </p>
    </Page>
  );
}
