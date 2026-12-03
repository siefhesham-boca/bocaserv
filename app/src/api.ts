import { invoke } from "@tauri-apps/api/core";

export type Tool = "php" | "node" | "caddy" | "composer" | "mysql" | "postgres" | "redis" | "mailpit" | "heidisql" | "bun" | "meilisearch" | "typesense" | "mongodb" | "rustfs" | "elasticsearch" | "opensearch" | "valkey" | "memcached" | "beanstalkd" | "mariadb" | "minio" | "adminer" | "phpmyadmin";
export const LANGUAGES: Tool[] = ["php", "node", "bun", "composer"];
export const SERVICES: Tool[] = ["mysql", "postgres", "redis", "mailpit", "meilisearch", "typesense", "mongodb", "rustfs", "elasticsearch", "opensearch", "valkey", "memcached", "beanstalkd", "mariadb", "minio"];
export const TOOL_NAMES: Record<Tool, string> = {
  php: "PHP",
  node: "Node.js",
  composer: "Composer",
  caddy: "Caddy",
  mysql: "MySQL",
  postgres: "PostgreSQL",
  redis: "Redis",
  mailpit: "Mailpit",
  heidisql: "HeidiSQL",
  bun: "Bun",
  meilisearch: "Meilisearch",
  typesense: "Typesense",
  mongodb: "MongoDB",
  rustfs: "RustFS",
  elasticsearch: "Elasticsearch",
  opensearch: "OpenSearch",
  valkey: "Valkey",
  memcached: "Memcached",
  beanstalkd: "Beanstalkd",
  mariadb: "MariaDB",
  minio: "MinIO",
  adminer: "Adminer",
  phpmyadmin: "phpMyAdmin",
};

export type Fix =
  | { kind: "install"; arg: Tool }
  | { kind: "shims" }
  | { kind: "setup" }
  | { kind: "manual"; arg: string };

export type Check = { name: string; ok: boolean; detail: string; fix: Fix | null; required: boolean };
export type Site = {
  name: string;
  path: string;
  driver: "laravel" | "php" | "static" | "node" | "proxy";
  root: string;
  php: string | null;
  url: string;
  /** For proxies: the local server it forwards to. */
  proxy: string | null;
};
export type Worker = "queue" | "schedule" | "horizon" | "reverb";
export type WorkerStatus = { worker: Worker; available: boolean; enabled: boolean; running: boolean };
export type FailedJob = { id: string; queue: string; job: string; error: string; failed_at: string };
/** queues: [name, pending jobs], -1 when unreadable. */
export type Queues = { connection: string; queues: [string, number][]; failed: FailedJob[] };
export type EnvChange ={ key: string; old: string | null; new: string };
export type Config = {
  tld: string;
  http_port: number;
  https_port: number;
  mysql_port: number;
  postgres_port: number;
  redis_port: number;
  mailpit_smtp_port: number;
  mailpit_http_port: number;
  parked: string[];
  links: Record<string, string>;
};
export type ServiceStatus = { tool: Tool; version: string | null; running: boolean; port: number; url: string | null };

export const api = {
  doctorChecks: () => invoke<Check[]>("doctor_checks"),
  doctorFix: () => invoke<string[]>("doctor_fix"),
  toolsInstalled: () => invoke<Record<Tool, string[]>>("tools_installed"),
  toolsAvailable: (tool: Tool) => invoke<string[]>("tools_available", { tool }),
  toolInstall: (tool: Tool, spec: string) => invoke<string>("tool_install", { tool, spec }),
  toolInstallFile: (tool: Tool, path: string) => invoke<string>("tool_install_file", { tool, path }),
  toolUninstall: (tool: Tool, version: string) => invoke<void>("tool_uninstall", { tool, version }),
  toolDefault: (tool: Tool, spec: string) => invoke<void>("tool_default", { tool, spec }),
  phpExtInstalled: (version: string) => invoke<string[]>("php_ext_installed", { version }),
  phpExtAvailable: () => invoke<string[]>("php_ext_available"),
  phpExtSet: (version: string, exts: string[]) => invoke<string>("php_ext_set", { version, exts }),
  sitesList: () => invoke<Site[]>("sites_list"),
  sitesRunning: () => invoke<boolean>("sites_running"),
  sitesStart: () => invoke<void>("sites_start"),
  sitesStop: () => invoke<void>("sites_stop"),
  /** `kind`: laravel, php, static or node; null detects it. */
  siteLink: (path: string, name: string | null, kind: string | null = null) => invoke<EnvChange[]>("site_link", { path, name, kind }),
  siteNewLaravel: (parent: string, name: string) => invoke<EnvChange[]>("site_new_laravel", { parent, name }),
  siteUnlink: (name: string) => invoke<void>("site_unlink", { name }),
  siteProxy: (name: string, target: string) => invoke<string>("site_proxy", { name, target }),
  phpXdebug: (version: string) => invoke<[boolean, boolean]>("php_xdebug", { version }),
  phpXdebugSet: (version: string, on: boolean) => invoke<string>("php_xdebug_set", { version, on }),
  toolUrl: (tool: Tool) => invoke<string | null>("tool_url", { tool }),
  siteWorkers: (name: string) => invoke<WorkerStatus[]>("site_workers", { name }),
  siteWorkerSet: (name: string, worker: Worker, on: boolean) => invoke<void>("site_worker_set", { name, worker, on }),
  siteWorkersRestart: (name: string) => invoke<void>("site_workers_restart", { name }),
  siteQueues: (name: string) => invoke<Queues>("site_queues", { name }),
  siteQueueAction: (name: string, action: "retry" | "forget" | "clear", id: string) => invoke<void>("site_queue_action", { name, action, id }),
  siteLogs: (name: string) => invoke<string[]>("site_logs", { name }),
  siteLog: (name: string, label: string) => invoke<string>("site_log", { name, label }),
  siteEnv: (path: string, url: string, db: Tool | null, mail: boolean, dryRun: boolean) =>
    invoke<EnvChange[]>("site_env", { path, url, db, mail, dryRun }),
  sitePinPhp: (path: string, spec: string) => invoke<void>("site_pin_php", { path, spec }),
  park: (path: string) => invoke<void>("park", { path }),
  unpark: (path: string) => invoke<void>("unpark", { path }),
  servicesStatus: () => invoke<ServiceStatus[]>("services_status"),
  serviceStart: (tool: Tool) => invoke<void>("service_start", { tool }),
  serviceStop: (tool: Tool) => invoke<void>("service_stop", { tool }),
  /** The Laravel .env lines for a service, as [key, value]. */
  serviceEnv: (tool: Tool) => invoke<[string, string][]>("service_env", { tool }),
  serviceEnvApply: (path: string, url: string, tool: Tool) => invoke<EnvChange[]>("service_env_apply", { path, url, tool }),
  openHeidisql: (engine: Tool) => invoke<void>("db_open_heidisql", { engine }),
  configGet: () => invoke<Config>("config_get"),
  configSet: (key: string, value: string) => invoke<void>("config_set", { key, value }),
  dataDir: () => invoke<string>("data_dir"),
};

export const startAll = () => invoke<void>("start_all");
export const stopAll = () => invoke<void>("stop_all");

/** Identity of each tool: a two-letter mark and a color (no third-party logos). */
export const IDENTITY: Record<Tool | "web", { mark: string }> = {
  web: { mark: "Wb" },
  php: { mark: "Ph" },
  node: { mark: "No" },
  composer: { mark: "Co" },
  caddy: { mark: "Ca" },
  mysql: { mark: "My" },
  postgres: { mark: "Pg" },
  redis: { mark: "Re" },
  mailpit: { mark: "Ma" },
  heidisql: { mark: "He" },
  bun: { mark: "Bu" },
  meilisearch: { mark: "Me" },
  typesense: { mark: "Ty" },
  mongodb: { mark: "Mo" },
  rustfs: { mark: "Rf" },
  elasticsearch: { mark: "Es" },
  opensearch: { mark: "Os" },
  valkey: { mark: "Va" },
  memcached: { mark: "Mc" },
  beanstalkd: { mark: "Be" },
  mariadb: { mark: "Ma" },
  minio: { mark: "Mi" },
  adminer: { mark: "Ad" },
  phpmyadmin: { mark: "Pm" },
};

export const SQL_ENGINES: Tool[] = ["mysql", "mariadb", "postgres"];
export const dbApi = {
  list: (engine: Tool) => invoke<string[]>("db_list", { engine }),
  admin: (engine: Tool, action: "create" | "drop", name: string) => invoke<void>("db_admin", { engine, action, name }),
  export: (engine: Tool, name: string, path: string) => invoke<void>("db_export", { engine, name, path }),
  import: (engine: Tool, name: string, path: string) => invoke<void>("db_import", { engine, name, path }),
  snapshot: (engine: Tool, name: string) => invoke<string>("db_snapshot", { engine, name }),
  snapshots: (engine: Tool, name: string) => invoke<string[]>("db_snapshots", { engine, name }),
  restore: (engine: Tool, name: string, id: string) => invoke<void>("db_restore", { engine, name, id }),
  setRootPassword: (engine: Tool, password: string) => invoke<void>("db_root_password", { engine, password }),
};

export type Usage = { cpu: number; memory: number; processes: number };
export type Proc = { pid: number; name: string; cpu: number; memory: number; bocaserv: string | null };
export type Snapshot = {
  cpu: number; cores: number; memory_used: number; memory_total: number; swap_used: number; swap_total: number; uptime: number;
  disks: { name: string; mount: string; total: number; available: number }[];
  net_rx: number; net_tx: number; services: Record<string, Usage>; processes: Proc[];
};
export type AiCli = { name: string; path: string | null; signed_in: boolean; plan: string | null; tokens_24h: number };
export const monitorApi = {
  snapshot: (limit: number) => invoke<Snapshot>("monitor_snapshot", { limit }),
  kill: (pid: number) => invoke<void>("monitor_kill", { pid }),
  ai: () => invoke<AiCli[]>("monitor_ai"),
};

export const phpApi = {
  settings: (version: string) => invoke<[string, string][]>("php_settings", { version }),
  setSettings: (version: string, values: Record<string, string>) => invoke<void>("php_settings_set", { version, values }),
  defaultVersion: (tool: Tool) => invoke<string | null>("tool_default_get", { tool }),
};

export type AutopilotSettings = { linear_api_key: string; agent: string; instructions: string; projects: Record<string, string> };
export type AutopilotTask = { id: string; title: string; url: string; state: string; project: string | null; team: string; description: string; folder: string | null; done: boolean; pr: string | null; pr_status: string | null };
export type ClaudeLimits = { five_hour: number; five_hour_resets: number; seven_day: number; seven_day_resets: number; at: number };
export type AutopilotRun = { id: string; title: string; url: string; folder: string; agent: string; started: number; finished: number; status: "queued" | "running" | "done" | "failed" | "stopped"; sent_to_timemator: boolean; description: string };
export const autopilotApi = {
  settings: () => invoke<AutopilotSettings>("autopilot_settings"),
  saveSettings: (settings: AutopilotSettings) => invoke<void>("autopilot_settings_set", { settings }),
  tasks: () => invoke<AutopilotTask[]>("autopilot_tasks"),
  /** Claude plan use from the newest Claude run, or null before one has run. */
  limits: () => invoke<ClaudeLimits | null>("autopilot_limits"),
  /** The runs, and whether Timemator is installed. */
  runs: () => invoke<[AutopilotRun[], boolean]>("autopilot_runs"),
  act: (action: "queue" | "stop" | "remove" | "timemator" | "log", id: string) => invoke<string>("autopilot_do", { action, id }),
};
export type AutopilotActivity = {
  reached: number;
  now: string;
  todos: [string, "done" | "doing" | "todo"][];
  events: [kind: "say" | "tool" | "error" | "info", text: string][];
  branch: string;
  pr: string;
  model: string;
  cost: number | null;
  tokens: number;
  summary: string;
  failed: boolean;
};
export const AUTOPILOT_STAGES = ["Reading the issue", "Branch", "Code changes", "Tests", "Commit", "Pull request", "Finished"];
export const autopilotActivity = (id: string) => invoke<AutopilotActivity>("autopilot_activity", { id });

export type McpServer = { id: string; name: string; group: string; about: string; kind: "remote" | "local" | "database" | "redis" | "files" | "boost"; url: string | null; keys: [string, string][] };
export type McpConnected = { name: string; target: "claude" | "codex" | "cursor" | "project"; site: string | null };
export type McpRequest = { id: string; targets: string[]; site: string; keys: Record<string, string> };
export const mcpApi = {
  list: () => invoke<[McpServer[], McpConnected[], Record<string, string[]>]>("mcp_list"),
  connect: (request: McpRequest) => invoke<string>("mcp_connect", { request }),
  disconnect: (c: McpConnected) => invoke<void>("mcp_disconnect", { name: c.name, target: c.target, site: c.site }),
};

export type Share = { site: string; local: string; url: string | null };
export type ShareStatus = { version: string | null; token: boolean };

export const shareApi = {
  list: () => invoke<[Share[], ShareStatus]>("share_list"),
  start: (site: string, subdomain: string | null, token: string | null) => invoke<string>("share_start", { site, subdomain, token }),
  stop: (site: string) => invoke<void>("share_stop", { site }),
};
