import { useEffect, useState } from "react";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { api, Config } from "../api";
import { Page, Toast, useAction, useLoad } from "../ui";

// Setting key (as `boca config` names it) -> Config field and label.
const FIELDS: { key: string; field: keyof Config; label: string; hint: string }[] = [
  { key: "tld", field: "tld", label: "Domain ending", hint: "Sites open at https://name.<ending>. Changing it needs the admin setup again (Doctor)." },
  { key: "http-port", field: "http_port", label: "HTTP port", hint: "80, unless another web server (Valet, nginx) already uses it." },
  { key: "https-port", field: "https_port", label: "HTTPS port", hint: "443, unless another web server already uses it." },
  { key: "mysql-port", field: "mysql_port", label: "MySQL port", hint: "3306 by default." },
  { key: "postgres-port", field: "postgres_port", label: "PostgreSQL port", hint: "5432 by default." },
  { key: "redis-port", field: "redis_port", label: "Redis port", hint: "6379 by default." },
  { key: "mailpit-smtp-port", field: "mailpit_smtp_port", label: "Mailpit SMTP port", hint: "Where apps send mail; 1025 by default." },
  { key: "mailpit-http-port", field: "mailpit_http_port", label: "Mailpit inbox port", hint: "The web inbox; 8025 by default." },
];

export default function Settings() {
  const { data: cfg, error, reload } = useLoad(api.configGet);
  const { data: dir } = useLoad(api.dataDir);
  const action = useAction();
  const [form, setForm] = useState<Record<string, string>>({});

  useEffect(() => {
    if (cfg) setForm(Object.fromEntries(FIELDS.map((f) => [f.key, String(cfg[f.field])])));
  }, [cfg]);
  const dirty = cfg != null && FIELDS.some((f) => form[f.key] !== String(cfg[f.field]));

  const save = () =>
    action.run("Saving…", async () => {
      for (const f of FIELDS) if (cfg && form[f.key] !== String(cfg[f.field])) await api.configSet(f.key, form[f.key]);
      reload();
    });

  return (
    <Page
      title="Settings"
      actions={
        <button className="primary" onClick={save} disabled={!dirty || !!action.busy}>
          Save changes
        </button>
      }
    >
      <h2>Addresses and ports</h2>
      <div className="group">
        {FIELDS.map((f) => (
          <label className="item" key={f.key}>
            <div className="grow">
              <div className="title">{f.label}</div>
              <div className="sub">{f.hint}</div>
            </div>
            <input style={{ width: 110, textAlign: "right" }} value={form[f.key] ?? ""} onChange={(e) => setForm({ ...form, [f.key]: e.target.value })} />
          </label>
        ))}
      </div>

      <h2>Folders of projects</h2>
      <div className="group">
        {cfg?.parked.length === 0 && <div className="empty">None yet. Add one from Sites.</div>}
        {cfg?.parked.map((p) => (
          <div className="item" key={p}>
            <code className="grow">{p}</code>
            <button className="plain danger" onClick={() => action.run("Removing the folder…", async () => (await api.unpark(p), reload()))}>
              Remove
            </button>
          </div>
        ))}
      </div>

      <h2>Where BocaServ keeps its files</h2>
      <div className="group">
        <div className="item">
          <code className="grow">{dir}</code>
          {dir && <button onClick={() => revealItemInDir(dir)}>Show in Finder</button>}
        </div>
      </div>
      <Toast busy={action.busy} error={error ?? action.error} onClose={action.clearError} />
    </Page>
  );
}
