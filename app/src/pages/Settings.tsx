import { useEffect, useState } from "react";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { api, Config } from "../api";
import { Page, Toast, useAction, useLoad } from "../ui";

// Setting key (as `boca config` names it) -> Config field, label, hint.
const FIELDS: { key: string; field: keyof Config; label: string; hint: string }[] = [
  { key: "tld", field: "tld", label: "Domain ending", hint: "Sites open at https://name.<ending>" },
  { key: "http-port", field: "http_port", label: "HTTP port", hint: "Change it if Valet or nginx uses 80" },
  { key: "https-port", field: "https_port", label: "HTTPS port", hint: "Change it if another server uses 443" },
  { key: "mysql-port", field: "mysql_port", label: "MySQL port", hint: "Usually 3306" },
  { key: "postgres-port", field: "postgres_port", label: "PostgreSQL port", hint: "Usually 5432" },
  { key: "redis-port", field: "redis_port", label: "Redis port", hint: "Usually 6379" },
  { key: "mailpit-smtp-port", field: "mailpit_smtp_port", label: "Mailpit SMTP port", hint: "Where apps send mail" },
  { key: "mailpit-http-port", field: "mailpit_http_port", label: "Mailpit inbox port", hint: "The web inbox" },
];

export default function Settings() {
  const { data: checks, reload: reloadChecks } = useLoad(api.doctorChecks);
  const { data: cfg, reload } = useLoad(api.configGet);
  const { data: dir } = useLoad(api.dataDir);
  const action = useAction();
  const [form, setForm] = useState<Record<string, string>>({});
  const [log, setLog] = useState<string[]>([]);

  useEffect(() => {
    if (cfg) setForm(Object.fromEntries(FIELDS.map((f) => [f.key, String(cfg[f.field])])));
  }, [cfg]);
  const dirty = cfg != null && FIELDS.some((f) => form[f.key] !== String(cfg[f.field]));
  const missing = checks?.filter((c) => !c.ok && c.required).length ?? 0;
  const fixable = checks?.some((c) => !c.ok && c.fix && c.fix.kind !== "manual");
  const [allChecks, setAllChecks] = useState(false);
  const shown = checks?.filter((c) => allChecks || !c.ok);

  return (
    <Page title="Settings">
      <section>
        <div className="section-head">
          <div>
            <h2>System health</h2>
            <p className="muted">{missing === 0 ? "Everything BocaServ needs is in place." : `${missing} item${missing > 1 ? "s" : ""} to fix.`}</p>
          </div>
          {fixable && (
          <button
            className="btn primary"
            disabled={!!action.busy}
            onClick={() => action.run("fix", "Fixing… your system may ask for your password once", async () => (setLog(await api.doctorFix()), reloadChecks()))}
          >
            Fix all
          </button>
          )}
        </div>
        {shown && shown.length > 0 && (
        <div className="list">
          {shown.map((c) => (
            <div className="list-row" key={c.name}>
              <span className={`check ${c.ok ? "ok" : c.required ? "bad" : "warn"}`} aria-label={c.ok ? "OK" : "Needs attention"}>
                {c.ok ? "✓" : "!"}
              </span>
              <div className="grow">
                <div className="title">{c.name}</div>
                <div className="sub">{!c.ok && c.fix?.kind === "manual" ? c.fix.arg : c.detail}</div>
              </div>
            </div>
          ))}
        </div>
        )}
        <button className="btn ghost sm" style={{ marginTop: 8 }} onClick={() => setAllChecks(!allChecks)}>
          {allChecks ? "Hide checks" : `Show all ${checks?.length ?? ""} checks`}
        </button>
        {log.length > 0 && <pre className="list mono" style={{ padding: 16, marginTop: 12, whiteSpace: "pre-wrap" }}>{log.join("\n")}</pre>}
      </section>

      <section className="section">
        <div className="section-head">
          <h2>Addresses and ports</h2>
          <button
            className="btn primary"
            disabled={!dirty || !!action.busy}
            onClick={() =>
              action.run("save", "Saving…", async () => {
                for (const f of FIELDS) if (cfg && form[f.key] !== String(cfg[f.field])) await api.configSet(f.key, form[f.key]);
                reload();
              })
            }
          >
            Save changes
          </button>
        </div>
        <div className="list">
          {FIELDS.map((f) => (
            <label className="list-row field" key={f.key}>
              <span>
                <span className="title">{f.label}</span>
                <br />
                <small>{f.hint}</small>
              </span>
              <input value={form[f.key] ?? ""} onChange={(e) => setForm({ ...form, [f.key]: e.target.value })} />
            </label>
          ))}
        </div>
      </section>

      <section className="section">
        <div className="section-head">
          <h2>Folders of projects</h2>
        </div>
        <div className="list">
          {cfg?.parked.length === 0 && <div className="empty">None yet. Add one from Sites.</div>}
          {cfg?.parked.map((p) => (
            <div className="list-row" key={p}>
              <code className="grow">{p}</code>
              <button className="btn sm danger" onClick={() => action.run("unpark", "Removing the folder…", async () => (await api.unpark(p), reload()))}>
                Remove
              </button>
            </div>
          ))}
        </div>
      </section>

      <section className="section">
        <div className="section-head">
          <h2>Data</h2>
        </div>
        <div className="list">
          <div className="list-row">
            <code className="grow">{dir}</code>
            {dir && (
              <button className="btn sm" onClick={() => revealItemInDir(dir)}>
                Show in folder
              </button>
            )}
          </div>
        </div>
      </section>
      <Toast action={action} />
    </Page>
  );
}
