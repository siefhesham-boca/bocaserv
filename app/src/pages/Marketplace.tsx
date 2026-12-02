import { useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, IDENTITY, SERVICES, Tool, TOOL_NAMES } from "../api";
import { InstallModal } from "../InstallModal";
import { ServiceModal } from "../ServiceModal";
import { Page, StatusPill, Tile, Toast, useAction, useLoad } from "../ui";

/** PHP web apps BocaServ serves as a site once installed. */
const WEB_APPS: Tool[] = ["adminer", "phpmyadmin"];

/** Every tool BocaServ can install, by what it is for. One click installs it (and starts a service). */
const SECTIONS: { title: string; tools: { tool: Tool; about: string }[] }[] = [
  {
    title: "Databases",
    tools: [
      { tool: "mysql", about: "The most used SQL database for Laravel and PHP apps." },
      { tool: "mariadb", about: "MySQL-compatible database (Linux and Windows; no official macOS build)." },
      { tool: "postgres", about: "SQL database with JSON, full-text search and PostGIS." },
      { tool: "mongodb", about: "Document database for apps that store JSON-like records." },
    ],
  },
  {
    title: "Cache and queues",
    tools: [
      { tool: "redis", about: "Cache, sessions and queues for Laravel (Horizon, rate limits)." },
      { tool: "valkey", about: "The open-source Redis, a drop-in replacement (macOS and Linux)." },
      { tool: "memcached", about: "Simple in-memory cache for Laravel's memcached store (macOS and Linux)." },
      { tool: "beanstalkd", about: "Lightweight work queue for Laravel's beanstalkd driver (macOS and Linux)." },
    ],
  },
  {
    title: "Search",
    tools: [
      { tool: "meilisearch", about: "Fast, typo-tolerant search for Laravel Scout." },
      { tool: "typesense", about: "Search engine for Laravel Scout (macOS and Linux)." },
      { tool: "elasticsearch", about: "Full-text search and analytics; its own Java is included." },
      { tool: "opensearch", about: "The open-source Elasticsearch fork (Linux and Windows)." },
    ],
  },
  {
    title: "Storage",
    tools: [
      { tool: "minio", about: "S3-compatible storage with a web console, built from MinIO's official source (MinIO no longer ships free builds)." },
      { tool: "rustfs", about: "S3-compatible file storage for Laravel's s3 disk, with a web console." },
    ],
  },
  {
    title: "Database admin",
    tools: [
      { tool: "adminer", about: "One-page web admin for MySQL, MariaDB, PostgreSQL and SQLite, at https://adminer.test. Server 127.0.0.1, user root." },
      { tool: "phpmyadmin", about: "The classic web admin for MySQL and MariaDB, at https://phpmyadmin.test. Sign in as root." },
    ],
  },
  {
    title: "Mail",
    tools: [{ tool: "mailpit", about: "Catches every email your apps send, with a web inbox." }],
  },
  {
    title: "Languages and runtimes",
    tools: [
      { tool: "php", about: "Any PHP version, side by side, with the extensions you pick." },
      { tool: "node", about: "Any Node.js version; each project uses the one it asks for." },
      { tool: "bun", about: "Fast JavaScript runtime and package manager." },
      { tool: "composer", about: "PHP's package manager." },
    ],
  },
  {
    title: "Tools",
    tools: [
      { tool: "caddy", about: "The web server behind every https://name.test site." },
      { tool: "heidisql", about: "A visual client for MySQL and PostgreSQL." },
    ],
  },
];

export default function Marketplace({ tick }: { tick: number }) {
  const { data: installed, reload: reloadInstalled } = useLoad(api.toolsInstalled, [tick]);
  const { data: services, reload: reloadServices } = useLoad(api.servicesStatus, [tick]);
  const [installing, setInstalling] = useState<Tool | null>(null);
  const [settings, setSettings] = useState<Tool | null>(null);
  const action = useAction();
  const reload = () => (reloadInstalled(), reloadServices());
  const run = (key: string, label: string, fn: () => Promise<unknown>) => action.run(key, label, async () => (await fn(), reload()));

  return (
    <Page title="Marketplace" subtitle="Everything a PHP and JavaScript project needs, one click each. Services start as soon as they are installed.">
      {SECTIONS.map((section) => (
        <section key={section.title} className="stack">
          <h2 className="section-title">{section.title}</h2>
          <div className="cards">
            {section.tools.map(({ tool, about }) => {
              const versions = installed?.[tool] ?? [];
              const status = services?.find((s) => s.tool === tool);
              const isService = SERVICES.includes(tool);
              const busy = action.busy?.key === tool;
              return (
                <article className="card" key={tool}>
                  <div className="card-top">
                    <Tile text={IDENTITY[tool].mark} color={IDENTITY[tool].color} />
                    <div className="grow">
                      <div className="title">{TOOL_NAMES[tool]}</div>
                      <div className="sub">{versions.length ? versions.join(", ") : "Not installed"}</div>
                    </div>
                    {isService && versions.length > 0 && <StatusPill on={!!status?.running} busy={busy} />}
                  </div>
                  <p className="muted">{about}</p>
                  <div className="card-foot row">
                    {versions.length === 0 ? (
                      <button className="btn primary" disabled={!!action.busy} onClick={() => setInstalling(tool)}>
                        Install
                      </button>
                    ) : isService ? (
                      status?.running ? (
                        <button className="btn" disabled={!!action.busy} onClick={() => run(tool, `Stopping ${TOOL_NAMES[tool]}…`, () => api.serviceStop(tool))}>
                          Stop
                        </button>
                      ) : (
                        <button className="btn primary" disabled={!!action.busy} onClick={() => run(tool, `Starting ${TOOL_NAMES[tool]}…`, () => api.serviceStart(tool))}>
                          Start
                        </button>
                      )
                    ) : WEB_APPS.includes(tool) ? (
                      <button
                        className="btn primary"
                        onClick={async () => {
                          const url = await api.toolUrl(tool);
                          if (url) openUrl(url);
                        }}
                      >
                        Open
                      </button>
                    ) : null}
                    {isService && versions.length > 0 && (
                      <button className="link" disabled={!!action.busy} onClick={() => setSettings(tool)}>
                        Settings
                      </button>
                    )}
                    {versions.length > 0 && (
                      <button className="link" disabled={!!action.busy} onClick={() => setInstalling(tool)}>
                        Add a version
                      </button>
                    )}
                  </div>
                </article>
              );
            })}
          </div>
        </section>
      ))}
      {settings && <ServiceModal tool={settings} status={services?.find((s) => s.tool === settings)} action={action} onClose={() => setSettings(null)} onChanged={reload} />}
      {installing && <InstallModal tool={installing} installed={installed?.[installing] ?? []} action={action} onClose={() => setInstalling(null)} onDone={reload} />}
      <Toast action={action} />
    </Page>
  );
}
