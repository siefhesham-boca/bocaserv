import { ask } from "@tauri-apps/plugin-dialog";
import { useEffect, useState } from "react";
import { api, McpConnected, mcpApi, McpRequest, McpServer, monitorApi } from "../api";
import { Modal, Page, Toast, useAction, useLoad } from "../ui";

const PLACES: Record<McpConnected["target"], string> = { claude: "Claude Code", codex: "Codex", cursor: "Cursor", project: "Project" };

/** The connected names a catalog entry shows up under (BocaServ ones get a database or project suffix). */
const matches = (s: McpServer, name: string) =>
  name === s.id ||
  (s.kind === "database" && name.startsWith("db-")) ||
  (s.kind === "boost" && name.startsWith("laravel-boost")) ||
  (s.kind === "files" && (name === "files" || name.startsWith("files-")));

/** MCP servers for Claude Code, Codex and Cursor: what is connected where, and a catalog to add more. */
export default function Mcp() {
  const { data, error, reload } = useLoad(mcpApi.list, []);
  const [filter, setFilter] = useState("");
  const [adding, setAdding] = useState<McpServer | null>(null);
  const action = useAction();
  const [notice, setNotice] = useState<string | null>(null);
  const [catalog, connected, saved] = data ?? [[], [], {} as Record<string, string[]>];
  const q = filter.trim().toLowerCase();
  const shown = catalog.filter((s) => !q || `${s.name} ${s.about} ${s.group}`.toLowerCase().includes(q));
  const groups = [...new Set(shown.map((s) => s.group))];

  return (
    <Page title="MCP servers" subtitle="Give Claude Code, Codex and Cursor access to your tools, databases and services. Hosted servers ask you to sign in from your AI tool the first time it uses them.">
      {error && <p className="muted">{error}</p>}
      {notice && (
        <div className="banner">
          <span className="grow">{notice}</span>
          <button className="btn ghost sm" onClick={() => setNotice(null)}>
            Dismiss
          </button>
        </div>
      )}

      {connected.length > 0 && (
        <section className="group">
          <h2 className="group-title">Connected</h2>
          <div className="list">
            {[...new Set(connected.map((c) => c.name))].map((name) => {
              const all = connected.filter((c) => c.name === name);
              const where = all.map((c) => (c.site ? `${c.site} (.mcp.json)` : PLACES[c.target])).join(", ");
              return (
                <div className="svc-row" key={name}>
                  <span className="dot on" aria-hidden />
                  <div className="grow">
                    <div className="title">{name}</div>
                    <div className="sub">{where}</div>
                  </div>
                  <button
                    className="btn ghost sm"
                    disabled={!!action.busy}
                    onClick={async () => {
                      if (!(await ask(`Remove ${name} from ${where}?`, { title: "Remove MCP server", kind: "warning" }))) return;
                      action.run(name, `Removing ${name}…`, async () => {
                        for (const c of all) await mcpApi.disconnect(c);
                        reload();
                      });
                    }}
                  >
                    Remove
                  </button>
                </div>
              );
            })}
          </div>
        </section>
      )}

      <section className="group">
        <input placeholder="Search: database, github, browser, payments…" aria-label="Search MCP servers" value={filter} onChange={(e) => setFilter(e.target.value)} />
      </section>

      {groups.map((g) => (
        <section className="group" key={g}>
          <h2 className="group-title">{g}</h2>
          <div className="list">
            {shown
              .filter((s) => s.group === g)
              .map((s) => {
                const where = connected.filter((c) => matches(s, c.name));
                return (
                  <div className="svc-row" key={s.id}>
                    <div className="grow">
                      <div className="title">
                        {s.name} <span className="faint">· {s.kind === "remote" ? "hosted" : "runs on this Mac"}</span>
                      </div>
                      <div className="sub wraps">{s.about}</div>
                    </div>
                    {where.length > 0 &&
                      (() => {
                        const places = [...new Set(where.map((c) => c.site ?? PLACES[c.target]))];
                        return (
                          <span className="pill" title={places.join(", ")}>
                            {places.length === 1 ? places[0] : `${places.length} places`}
                          </span>
                        );
                      })()}
                    <button className={`btn sm${where.length ? "" : " primary"}`} onClick={() => setAdding(s)}>
                      {where.length ? "Connect again" : "Connect"}
                    </button>
                  </div>
                );
              })}
          </div>
        </section>
      ))}

      {adding && (
        <ConnectModal
          server={adding}
          saved={saved[adding.id] ?? []}
          onClose={() => setAdding(null)}
          onConnect={(req) =>
            action.run(adding.id, `Connecting ${adding.name}…`, async () => {
              const name = await mcpApi.connect(req);
              setAdding(null);
              reload();
              setNotice(`${adding.name} is connected as “${name}”.${adding.kind === "remote" && req.targets.includes("codex") ? ` To sign in for Codex, run: codex mcp login ${name}` : ""}`);
            })
          }
        />
      )}
      <Toast action={action} />
    </Page>
  );
}

function ConnectModal(p: { server: McpServer; saved: string[]; onClose: () => void; onConnect: (r: McpRequest) => void }) {
  const s = p.server;
  const { data: sites } = useLoad(api.sitesList, []);
  const { data: ai } = useLoad(monitorApi.ai, []);
  const [targets, setTargets] = useState<string[]>([]);
  const [site, setSite] = useState("");
  const [keys, setKeys] = useState<Record<string, string>>({});
  const needsSite = s.kind === "database" || s.kind === "boost" || s.kind === "files" || targets.includes("project");
  const hasKey = s.keys.length > 0;

  // Tick the AI tools that are installed, so the common case is one click.
  useEffect(() => {
    if (ai && !targets.length) setTargets(ai.filter((a) => a.path).map((a) => (a.name.startsWith("Claude") ? "claude" : "codex")));
  }, [ai]);

  const toggle = (t: string) => setTargets(targets.includes(t) ? targets.filter((x) => x !== t) : [...targets, t]);
  const places: [string, string][] = [
    ["claude", "Claude Code"],
    ["codex", "Codex"],
    ["cursor", "Cursor"],
    ["project", "A project's .mcp.json (shared with your team)"],
  ];
  const ready = targets.length > 0 && (!needsSite || site) && s.keys.every(([k]) => keys[k]?.trim() || p.saved.includes(k));

  return (
    <Modal
      title={`Connect ${s.name}`}
      onClose={p.onClose}
      footer={
        <>
          <button className="btn" onClick={p.onClose}>
            Cancel
          </button>
          <button className="btn primary" disabled={!ready} onClick={() => p.onConnect({ id: s.id, targets, site, keys })}>
            Connect
          </button>
        </>
      }
    >
      <p className="muted">{s.about}</p>
      <fieldset className="stack plain">
        <legend className="muted">Where</legend>
        {places.map(([t, label]) => (
          <label key={t} className="check-row">
            <input type="checkbox" checked={targets.includes(t)} disabled={t === "project" && hasKey} onChange={() => toggle(t)} />
            {label}
            {t === "project" && hasKey && <span className="faint"> · not for servers with a key</span>}
          </label>
        ))}
      </fieldset>

      {needsSite && (
        <label className="stack">
          <span className="muted">Project</span>
          <select value={site} onChange={(e) => setSite(e.target.value)}>
            <option value="">Pick a project</option>
            {(sites ?? [])
              .filter((x) => x.driver !== "proxy")
              .map((x) => (
                <option key={x.name} value={x.name}>
                  {x.name}
                </option>
              ))}
          </select>
        </label>
      )}


      {s.keys.map(([k, label]) => (
        <label className="stack" key={k}>
          <span className="muted">{label}</span>
          <input type="password" autoComplete="off" placeholder={p.saved.includes(k) ? "Saved: leave empty to keep it" : k} value={keys[k] ?? ""} onChange={(e) => setKeys({ ...keys, [k]: e.target.value })} />
        </label>
      ))}
      {hasKey && <p className="faint">Keys are kept in a file only you can read, and written into the configs of the tools you pick.</p>}
      {s.kind === "remote" && <p className="faint">No key needed here: Claude Code and Cursor ask you to sign in the first time they use it; for Codex, run codex mcp login {s.id}.</p>}
      {s.kind === "boost" && <p className="faint">Needs Laravel Boost in the project: composer require laravel/boost --dev.</p>}
      {s.kind === "database" && <p className="faint">Uses the database settings in the project's .env (DB_CONNECTION, DB_HOST, DB_PORT, DB_DATABASE, DB_USERNAME, DB_PASSWORD).</p>}
    </Modal>
  );
}
