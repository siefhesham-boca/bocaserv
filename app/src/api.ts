import { invoke } from "@tauri-apps/api/core";

export type Tool = "php" | "node" | "caddy" | "composer";
export const TOOLS: Tool[] = ["php", "node", "composer", "caddy"];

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
export type Config = { tld: string; http_port: number; https_port: number; parked: string[]; links: Record<string, string> };

export const api = {
  doctorChecks: () => invoke<Check[]>("doctor_checks"),
  doctorFix: () => invoke<string[]>("doctor_fix"),
  toolsInstalled: () => invoke<Record<Tool, string[]>>("tools_installed"),
  toolsAvailable: (tool: Tool) => invoke<string[]>("tools_available", { tool }),
  toolInstall: (tool: Tool, spec: string) => invoke<string>("tool_install", { tool, spec }),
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
  siteEnv: (path: string, url: string, dryRun: boolean) => invoke<EnvChange[]>("site_env", { path, url, dryRun }),
  sitePinPhp: (path: string, spec: string) => invoke<void>("site_pin_php", { path, spec }),
  park: (path: string) => invoke<void>("park", { path }),
  unpark: (path: string) => invoke<void>("unpark", { path }),
  configGet: () => invoke<Config>("config_get"),
  configSet: (key: string, value: string) => invoke<void>("config_set", { key, value }),
  dataDir: () => invoke<string>("data_dir"),
};
