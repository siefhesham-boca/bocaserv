import { invoke } from "@tauri-apps/api/core";

export type Tool = "php" | "node" | "caddy" | "composer" | "mysql" | "postgres" | "redis" | "mailpit";
export const LANGUAGES: Tool[] = ["php", "node", "composer"];
export const SERVICES: Tool[] = ["mysql", "postgres", "redis", "mailpit"];
export const TOOL_NAMES: Record<Tool, string> = {
  php: "PHP",
  node: "Node.js",
  composer: "Composer",
  caddy: "Caddy",
  mysql: "MySQL",
  postgres: "PostgreSQL",
  redis: "Redis",
  mailpit: "Mailpit",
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
  driver: "laravel" | "php" | "static";
  root: string;
  php: string | null;
  url: string;
};
export type EnvChange = { key: string; old: string | null; new: string };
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
  siteLink: (path: string, name: string | null) => invoke<EnvChange[]>("site_link", { path, name }),
  siteUnlink: (name: string) => invoke<void>("site_unlink", { name }),
  siteEnv: (path: string, url: string, db: Tool | null, mail: boolean, dryRun: boolean) =>
    invoke<EnvChange[]>("site_env", { path, url, db, mail, dryRun }),
  sitePinPhp: (path: string, spec: string) => invoke<void>("site_pin_php", { path, spec }),
  park: (path: string) => invoke<void>("park", { path }),
  unpark: (path: string) => invoke<void>("unpark", { path }),
  servicesStatus: () => invoke<ServiceStatus[]>("services_status"),
  serviceStart: (tool: Tool) => invoke<void>("service_start", { tool }),
  serviceStop: (tool: Tool) => invoke<void>("service_stop", { tool }),
  configGet: () => invoke<Config>("config_get"),
  configSet: (key: string, value: string) => invoke<void>("config_set", { key, value }),
  dataDir: () => invoke<string>("data_dir"),
};
