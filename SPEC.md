# BocaServ — Spec

Open-source local dev environment for PHP and Node projects, in the spirit of Herd / Lerd / Flock.
One app, a GUI and a CLI, the same behaviour on macOS, Linux and Windows.

## Goals

1. **Detect the OS** (macOS / Linux distro / Windows, CPU arch) and install what is missing.
2. **Dependency check ("Doctor")** before anything else. Each missing item has an **Install** button;
   if it needs admin rights, the OS's own password prompt appears (BocaServ never sees the password).
   Everything is downloaded from its **official source** and checksum-verified.
3. **Tools catalogue**: PHP, Node, Composer, Caddy at first; MySQL, PostgreSQL, Redis, Mailpit later.
   Each tool can have **several versions installed side by side**.
4. **Serve projects** at `https://<name>.test`: park a folder (every subfolder becomes a site) or link one folder.
5. **Secure by default**: every site gets HTTPS from BocaServ's own local CA, trusted once by the system.
6. **Per-project isolation**: each project pins its own PHP / Node / other tool versions;
   running `php`, `composer`, `node`, `npm` inside a project uses that project's versions.
7. **Project config update**: on link / secure / version change, update the project's `.env`
   (`APP_URL` and related keys), with a backup and a preview of the change.
8. **Normal app**: branded, installable package (`.dmg`, `.msi`, `.deb` / `.AppImage`), plus a `boca` CLI.

## Non-goals (for now)

- Code signing / notarisation (ships unsigned at first; Gatekeeper / SmartScreen warn).
- Remote sharing / tunnels, Xdebug UI, log viewer, mail UI (Mailpit has its own).
- Valet compatibility. We borrow its ideas (park, link, drivers), not its code.

## Architecture

```
bocaserv/
  crates/core     Rust library: platform, paths, tool registry, downloads, sites, Caddy, DNS, env, privileged actions
  crates/cli      `boca` binary  -> thin layer over core
  app/            Tauri v2 app   -> React UI, Tauri commands call core directly (no sidecar)
```

Tools are **not bundled**; they are downloaded into BocaServ's data dir on demand:

| OS      | Data dir                                    |
|---------|---------------------------------------------|
| macOS   | `~/Library/Application Support/BocaServ`    |
| Linux   | `~/.local/share/bocaserv`                   |
| Windows | `%LOCALAPPDATA%\BocaServ`                   |

```
<data>/tools/<tool>/<version>/...   installed tool versions
<data>/bin/                          shims (php, composer, node, npm, npx) — put first on PATH
<data>/sites.toml                    parked paths, linked sites, per-site settings
<data>/caddy/Caddyfile               generated, never hand-edited
<data>/run/                          php-fpm sockets / pids, logs
```

### Web serving

- **Caddy** is the single web server. BocaServ generates the Caddyfile from `sites.toml` and reloads Caddy.
- Each **installed PHP version runs its own php-fpm** (socket on macOS/Linux, port on Windows: `php-cgi`).
  A site routes to the fpm of its pinned version via `php_fastcgi`.
- Node sites: BocaServ starts the project's dev command (optional) and Caddy `reverse_proxy`s to its port.
- Drivers (detected per site): Laravel (`public/`), generic PHP (`index.php`), static (`index.html`), Node (proxy).

### HTTPS

- Caddy's internal CA (`tls internal`) issues a cert per `*.test` site.
- One-time privileged step: `caddy trust` installs the root into the system trust store.
- Firefox / Java use their own stores — Doctor shows a warning with a fix.

### `.test` DNS

| OS      | Approach (one-time admin) |
|---------|---------------------------|
| macOS   | Tiny DNS responder inside BocaServ on `127.0.0.1:53535`, answering `*.test -> 127.0.0.1`; `/etc/resolver/test` points there. No dnsmasq needed. PHP's curl (c-ares) ignores `/etc/resolver`, so a managed block in `/etc/hosts` also lists every site (updated as root, with a password prompt, only when sites change). |
| Linux   | Same responder; register it with systemd-resolved for `~test`. Fallback: managed block in `/etc/hosts`. |
| Windows | Managed block in `C:\Windows\System32\drivers\etc\hosts` (updated via elevated helper when sites change). |

### Ports 80/443

- macOS: unprivileged bind to 80/443 on all interfaces is allowed. No root needed.
- Linux: one-time `setcap cap_net_bind_service=+ep` on the Caddy binary.
- Windows: no restriction.

### Privileged actions

Never run an arbitrary shell as root. The app re-launches itself as `boca privileged <action>` through the OS prompt:

| OS      | Prompt mechanism |
|---------|------------------|
| macOS   | `osascript … with administrator privileges` |
| Linux   | `pkexec` (polkit) |
| Windows | UAC (`ShellExecute` with `runas`) |

`<action>` is one of a fixed list: `trust-ca`, `install-resolver`, `setcap-caddy`, `write-hosts`, `install-system-package <id>`.
Each action validates its own inputs.

### Per-project version isolation

Resolution order for a project (first hit wins):

1. `.bocaserv.toml` in the project (`php = "8.3"`, `node = "22"`, …) — written when the user pins in the GUI/CLI
2. Ecosystem files: `.php-version`, `.nvmrc` / `.node-version`, `composer.json` `require.php`, `package.json` `engines.node`
3. The global default version per tool

Shims in `<data>/bin` resolve the version by walking up from the current directory, then `exec` the real binary.
The web side uses the same resolution, so the browser and the terminal always agree.

### Versions and PHP extensions

- **Any version** a source publishes can be installed, several side by side; any installed version can be removed.
- **PHP extensions are chosen per installed version.** Static PHP has extensions compiled in, so they cannot be
  loaded or unloaded at runtime. BocaServ handles this in two ways:
  1. **Prebuilt (default, fast):** the static-php-cli "common" build (≈40 extensions incl. pdo_mysql, pdo_pgsql,
     pdo_sqlite, redis, gd, zip, bcmath; no intl).
  2. **Custom build:** the user picks extensions (checkbox list in the GUI, `boca php ext add|remove <ext> --php 8.4` in the CLI)
     and BocaServ builds that version with static-php-cli's own builder (`spc`, downloaded from dl.static-php.dev).
     Adding or removing an extension rebuilds that one version (minutes, sources are cached); the old binary keeps
     serving until the new one is ready, then it is swapped in. Needs a C toolchain (Xcode CLT / build-essential),
     which Doctor checks and offers to install.
- The chosen extension list is stored per version in `<data>/tools/php/<version>/extensions.json`, so rebuilds and
  upgrades (8.4.23 → 8.4.24) keep the same set.
- Windows uses windows.php.net builds, where extensions are real DLLs: add/remove there is just enabling them in php.ini.

### Tool catalogue

Tools are defined in one catalogue (name, version source, download URL pattern, checksum source, archive layout),
so adding a tool (MySQL, PostgreSQL, Redis, Mailpit, Bun, …) is a catalogue entry plus a test, not new plumbing.

### Database management

- **Services:** MySQL / MariaDB, PostgreSQL, Redis — installed and versioned like any tool, started/stopped from the GUI or CLI.
- **SQL from the terminal:** `boca db` runs SQL against a BocaServ database without remembering ports or passwords:
  ```
  boca db                                  # interactive shell (mysql / psql) on the project's DB from .env
  boca db -e "SELECT count(*) FROM users"  # one statement, prints a table
  boca db < dump.sql                       # run a file
  boca db list | create <name> | drop <name> | dump <name> > file.sql
  ```
  It picks the engine/database from the project's `.env` (`DB_CONNECTION`, `DB_DATABASE`) when run inside a project,
  or `--engine mysql|pgsql --database <name>`.
- **GUI client:** HeidiSQL as an installable tool from its official GitHub releases (SHA-256 published):
  Windows (portable zip), Linux (`.tgz` QT6 build), macOS (arm64 app bundle). The Sites screen gets an
  "Open in HeidiSQL" button that launches it with the site's connection prefilled. Intel Macs have no HeidiSQL build;
  they get the CLI only.

### `.env` updater

When a site is linked, secured, renamed, or its DB service changes:

- Keys updated **only if present** (except `APP_URL`, which is added if missing):
  `APP_URL`, `ASSET_URL`, `SESSION_DOMAIN`, `SANCTUM_STATEFUL_DOMAINS`, `VITE_APP_URL`,
  and when the user picks a BocaServ database: `DB_HOST`, `DB_PORT`, `REDIS_HOST`, `REDIS_PORT`, `MAIL_HOST`, `MAIL_PORT`.
- Comments, order and unknown keys are preserved (line-based edit, not re-serialise).
- Backup `.env.bocaserv.bak` before the first write; GUI shows a diff and asks; CLI has `--dry-run` and `--no-env`.

### Official sources

| Tool     | Source | Verification |
|----------|--------|--------------|
| Caddy    | github.com/caddyserver/caddy releases | published checksums file |
| Node     | nodejs.org/dist | `SHASUMS256.txt` |
| Composer | getcomposer.org | published sha256 |
| PHP (Win)| windows.php.net releases | published sha256 |
| PHP (mac/Linux) | static-php-cli prebuilt binaries (dl.static-php.dev); php.net ships source only | published checksums where available, else size + version check after extract |
| MySQL / PostgreSQL / Redis | phase 2 — vendor archives where they exist |

## CLI (`boca`)

```
boca doctor                 check dependencies, offer to fix
boca install php 8.3        install a version (also: node 22, caddy, composer)
boca uninstall php 8.2
boca list [php]             installed + available versions
boca use php 8.3 [--global] pin for this project (or global default)
boca park [path] / unpark   serve every subfolder as <folder>.test
boca link [name] / unlink   serve this folder as <name>.test
boca sites                  list sites with versions and URLs
boca secure / unsecure      HTTPS on/off (on by default)
boca env [--dry-run]        sync the project's .env
boca start | stop | restart services
boca open                   open the site in the browser
```

## GUI screens

1. **Doctor** — checklist with Install buttons (first run lands here).
2. **Tools** — per tool: installed versions, available versions, install / remove, default.
3. **Sites** — list, add folder (park/link), per site: PHP/Node version, HTTPS, open, `.env` sync with diff.
4. **Services** — start/stop Caddy, php-fpm pools, DBs; logs link.
5. **Settings** — TLD (default `test`), parked paths, launch at login.

## Acceptance (MVP = macOS)

- Fresh Mac → install app → Doctor green after one password prompt.
- Install PHP 8.3 and 8.4 side by side; `boca link` a Laravel app; pin 8.3; `https://app.test` loads with a valid cert.
- `php -v` inside that folder shows 8.3; another project pinned to 8.4 shows 8.4.
- `.env` `APP_URL` becomes `https://app.test`, backup exists, other lines unchanged.
- Same flows from GUI and CLI.
