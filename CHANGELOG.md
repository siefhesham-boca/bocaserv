# Changelog

All notable changes to BocaServ. Versions follow [Semantic Versioning](https://semver.org).
Each release's notes on GitHub are taken from its section here, grouped as Fixes, Updates and New.

## [Unreleased]

## [0.3.4] - 2026-12-09

### Fixes

- `boca start` no longer hangs on macOS when `boca setup` was never run (CI, SSH): the `/etc/hosts` block is only kept, and the password only asked for, once the one-time admin setup is done.

## [0.3.3] - 2026-12-08

### Fixes

- PHP can call other local sites by their `https://<site>.test` address (one app calling another's API). PHP's curl doesn't use `/etc/resolver/test` or the keychain, so on macOS BocaServ now keeps a marked block in `/etc/hosts` with every site (it asks for your password only when a site is added or removed), and every PHP version trusts BocaServ's certificate through a `ca-bundle.pem` with the system's certificates plus BocaServ's.

## [0.3.2] - 2026-12-03

### Updates

- Autopilot shows the pull request linked to each Linear issue and its state (in review, merged, closed), including work done by hand outside Autopilot.
- Autopilot lists issues you finished in the last 14 days and shows each run's state in Linear.
- Autopilot shows how much of your Claude plan is used (5 hours and the week), as the newest Claude run read it. `boca autopilot` prints it too.

## [0.3.1] - 2026-12-03

### Fixes
- Adding or removing a PHP extension rebuilt PHP from the download's own extension list, which leaves out some of what the downloaded PHP really has (pdo_sqlite; mbregex, which gives mb_split): they were silently dropped, breaking the sites that used them. BocaServ now reads the extensions from the PHP binary itself. On PHP 8.4 and newer, adding any extension also failed with "imap is no longer part of PHP"; the rebuild now goes on without imap and says so.
- A download server that didn't answer (cloud machines often can't reach GNU's, or reach it only over IPv6, which they don't have) left installs hanging for many minutes. Every BocaServ request now gives up after 30 seconds without a connection or a minute without data, then tries the next mirror; adding PostGIS fetches GMP from kernel.org's GNU mirror first.

### Updates
- Autopilot runs compact their context once it reaches 400k tokens, with Claude Code and with Codex, so long issues keep going instead of running out of room.

## [0.3.0] - 2026-12-02

### Fixes
- MySQL or MariaDB whose root user already has a password (data from another tool) failed everywhere with "Access denied for user root": databases, snapshots, export, and clean shutdown (on Windows it was force-stopped instead). Their settings now ask for the password once (or `boca db password`, asked without echo); it is checked, kept in a MySQL option file only you can read, used by every BocaServ MySQL command, and written as DB_PASSWORD when you connect a project.
- **Windows:** Autopilot runs could not start (they went through /bin/sh), and Claude Code or Codex installed with npm (a .cmd launcher) was not found. Runs now start the agent directly, with the issue sent on its standard input (no 32K command-line limit), and tell done from failed by the agent's own last event. MCP servers that go through such an npx run via cmd /c.
- **Windows:** queue workers, Node apps, shared sites and Autopilot runs started from the app no longer each open a console window.
- **Linux and Windows:** OpenSearch would not start when the machine had an older Java set in JAVA_HOME ("OpenSearch requires Java 21"); it now always uses the Java it ships with.
- `boca config minio-port <port>` (and the MinIO port setting) was rejected as an unknown setting.
- **Linux:** MariaDB's first start failed when BocaServ's folder had a space in its path (its setup script breaks on spaces); it now runs through a short link without spaces.
- **Windows:** Elasticsearch and OpenSearch were started through a hand-made `cmd /C`, which mangled paths with spaces; they now start from their .bat with proper quoting.
- **Intel Macs:** Elastic stopped publishing Intel Mac builds after Elasticsearch 9.5.4; BocaServ offers 9.5.4 and older there instead of failing on a missing download.
- Rebuilding a PHP version with other extensions could quietly build a different PHP minor (the one built last); it now always builds the version you picked.
- Versions made of dates (MinIO's RELEASE.2025-10-15T17-29-55Z) now sort correctly, so "latest" picks the newest.
- Page headers wrap their buttons onto a second line instead of squeezing the description into a narrow column.
- **Linux:** Meilisearch's builds need glibc 2.39 or newer (Ubuntu 24.04+). On older systems BocaServ now refuses to install it with that reason (and points to Typesense) instead of installing a server that cannot start.
- Web server: stopping or reloading could wait forever while a browser or a dev server kept a connection open; open connections now get 3 seconds.
- The Open button next to each site did nothing: the app was not allowed to open web addresses. It opens the site in your browser again.
- Adding a PHP extension on macOS stopped with "Cannot find pkg-config" and asked you to run `spc doctor`. BocaServ now runs that step itself, and builds in a folder without spaces (spc breaks on "Application Support").
- Version lists failed with "http status: 403" once GitHub's API limit (60 requests an hour per network) was used up; they now fall back to GitHub's public tags feed.
- Starting the web server while another program (such as Laravel Valet's nginx) holds port 80 or 443 now says which program it is and how to fix it, instead of Caddy's raw error. Doctor names that program too (it used to say "used by BocaServ" whenever BocaServ's web server was running).
- The Dashboard refreshes when you come back to the window and every 15 seconds, so tools installed from the terminal and services that stop on their own show up.

### Updates
- New look in Boca Pro colours: navy for text and the main action, sky blue for focus and progress, green only for what is running. A new B logo and app icon to match, and the app now shows as "BocaServ" in Activity Monitor instead of "bocaserv-app". Services are compact rows grouped by kind (Web, Databases, Cache and queues, Search, Storage, Mail) with version, port and Start or Stop, instead of a wall of cards. Overview replaces the Dashboard (is the stack up, what is stopped, your sites), and Services replaces the Marketplace: "Add service" opens the catalog with search. Settings shows only health checks that need attention.
- Projects: when you add a project you can pick its type (Automatic, Laravel, PHP, Static or Node.js); Automatic detects it as before, now including Node.js. `boca link --type node`.
- Installing MySQL, PostgreSQL, Redis or Mailpit also starts it: one click and it is running.
- MySQL installs in one click like every other tool: BocaServ downloads it from MySQL's own download server (cdn.mysql.com) and checks the MD5 published next to it. Only versions still published there are offered.
- Sites: choosing a site's PHP version in BocaServ no longer writes a file into the project; it is kept in BocaServ's settings, like `valet isolate` (`boca isolate php 8.3`, the PHP menu in Sites).

### New
- Share a site on the internet, like Herd's Share: Sites → ··· → Share on the internet gives it a public https link through Expose (expose.dev), copied for you, for a client, a phone or a webhook. Shared sites are listed at the top of Sites with Copy link, Open and Stop sharing. BocaServ downloads the Expose client itself (checked against its SHA256SUMS); add your free Expose token once. Also `boca share <site>` (`--subdomain` with Expose Pro, `--token` to save your token), `boca share` to list and `boca unshare <site>`.
- MCP servers: give Claude Code, Codex and Cursor access to about 55 tools in a few clicks: your project's database (read from its .env), Laravel Boost, Redis, project files, Playwright and Chrome DevTools, GitHub, Context7, Linear, Notion, Slack, Sentry, Stripe, Figma, Vercel, Supabase and more. Pick where each one goes (Claude Code, Codex, Cursor, or a project's .mcp.json for your team), see what is connected where, and remove it from everywhere at once. Hosted servers ask you to sign in the first time; keys are kept in a file only you can read. Also `boca mcp`, `boca mcp add <id> --to claude,codex --site shop`, `boca mcp remove <name> --from claude`.
- Autopilot: add your Linear API key and pick a folder for each Linear project, and BocaServ works your assigned issues with Claude Code or Codex, one at a time per project. Each run branches, tests, commits and opens a pull request for you to review (never merges). Click any issue to open its page: where the run is (issue, branch, code changes, tests, commit, pull request), what the agent is doing right now, its own checklist, every step it took with errors in red, the branch, the PR link, time, cost and tokens, its closing summary and the issue text. Stop it, and, if you use Timemator, send the time it took with one click. Also `boca autopilot`, `boca autopilot queue <ISSUE>`, `stop`, `log` and `timemator`. Your key is kept in a file only you can read.
- Queues: a page with every Laravel project's workers, waiting jobs per queue and failed jobs (job, error, time), refreshed every 10 seconds. Retry or delete one failed job or all of them, and clear a queue. It reads the queue through Laravel itself, so database, Redis, SQS and Horizon queues all work. CLI: `boca queue shop`, `boca queue shop retry <id|all>`, `forget <id|all>`, `clear <queue>`.
- Menu bar, like Herd: clicking the icon opens a panel with the web server and every installed service, its version and port, a status light, and Start, Stop and Restart; Start all / Stop all at the top. Right-click keeps a short menu.
- Monitor: CPU, memory, disk and network; what each BocaServ service uses; every process, busiest first, with End process; and Claude Code and Codex on this computer (signed in, plan, tokens of the last 24 hours, from their own local files). CLI: `boca monitor`.
- PHP settings per version: memory limit, max upload and post size, execution and input time, input vars, files per upload, display errors and timezone (PHP & Node → Settings, or `boca php settings upload_max_filesize=200M --php 8.4`). Sites pick them up at once. The default PHP and Node version is shown on the page, with "Make default" on the others.
- Database admin in the Marketplace: Adminer (MySQL, MariaDB, PostgreSQL, SQLite) at https://adminer.test and phpMyAdmin (MySQL, MariaDB) at https://phpmyadmin.test, one click each, checksum-checked, set up for BocaServ's local databases (root, no password). If one of your sites already has that name, it gets `<name>-boca.test`.
- Database tools: the MySQL, MariaDB and PostgreSQL settings list your databases; create one (with its `_testing` twin), take a snapshot and restore it, export to or import from a .sql file, or delete it. CLI: `boca db snapshot|snapshots|restore <name>`; `boca db --engine mariadb …` works too.
- RustFS and MinIO settings show the web console sign-in (bocaserv / bocaserv-secret).
- Workers, like Herd: a Laravel site's queue worker, scheduler, Horizon and Reverb run with one switch each (Sites → ⋯ → Workers, or `boca worker shop queue on`). They use the site's PHP, start and stop with your sites, and `boca worker shop restart` reloads them after a code change.
- Logs: Sites → ⋯ → Logs shows the end of a site's Laravel log, its workers, its PHP version and the web server (`boca logs shop`, `--file horizon`).
- Xdebug: one button per PHP version (PHP & Node page, or `boca php xdebug on`). The first time it adds the newest stable Xdebug to that PHP; then on/off is instant, for sites, CLI and workers, with your IDE listening on port 9003. macOS and Windows (BocaServ's Linux PHP is fully static and can't load Xdebug).
- Marketplace: MinIO. MinIO no longer publishes free builds (its download site answers 410), so BocaServ builds its official source with the official Go toolchain from go.dev (checksum-checked) on macOS, Linux and Windows, then runs it with a web console (port 9970, console 9971).
- Motion: pages rise in when you switch tabs, windows pop in and fade out when they close, the status bar slides up, and tabs and buttons ease between states (all off with Reduce motion).
- Marketplace: MariaDB on Linux (x86_64) and Windows, from MariaDB's official download API with sha256s, on port 3307 next to MySQL. MariaDB publishes no macOS build, and BocaServ says so.
- About: Help → About BocaServ in the menu bar (and "About BocaServ" in the sidebar) shows the version, that BocaServ is open source (MIT), coded by Sief Hesham from Boca Pro, with links to the source and releases.
- Service settings, like Herd: "Settings" on a service (Dashboard or Marketplace) opens its Laravel .env lines (host, port, user, password, keys) to copy, or to add to a project's .env in one click. The Dashboard shows MySQL, PostgreSQL, Redis, Mailpit and whatever else you installed; everything is in the Marketplace.
- Marketplace: RustFS (S3-compatible storage with a web console; what Lerd uses instead of MinIO, whose free builds have ended), Elasticsearch, OpenSearch (Linux and Windows), and Valkey, Memcached and Beanstalkd (built from their official source on macOS and Linux). All one click to install and start.
- Marketplace: a page with every tool BocaServ can install, grouped by what it is for (databases, cache, search, mail, languages, tools). One click installs a tool and starts it if it is a service.
- MongoDB: one-click install and start. BocaServ reads MongoDB's official release list (with sha256s) and picks the build for your system, including your Linux distribution (port 27017).
- Typesense: one-click install (official builds, macOS and Linux) and start, for Laravel Scout; the local API key is `bocaserv` (port 8108).
- Meilisearch: one-click install (official binaries) and start, for Laravel Scout; its dashboard opens from the Dashboard card (`boca install meilisearch`, port 7700).

- Node.js projects: BocaServ runs `npm run dev` (or `start`) with the project's Node version on its own port and serves it at https://<name>.test; it starts and stops with your sites.
- New Laravel project: "New Laravel project" in Sites (or `boca new laravel <name>`) creates it with Composer and serves it right away.
- PostGIS for BocaServ's PostgreSQL: `boca postgres ext add postgis` makes `create extension postgis` and `postgis_topology` work. On Windows it uses the official OSGeo bundle (MD5-checked); on macOS and Linux it builds PostGIS 3.7 with GEOS, PROJ, json-c and GMP from their official sources (SHA-256-pinned). Needs `cmake` and a C/C++ compiler there.
- Proxies: `boca proxy <name> 127.0.0.1:<port>` and "Add a proxy" in Sites open a server already running on this machine (a Node app, an API) at https://<name>.test with a trusted certificate.
- Every download shows a progress bar in the app (file, size, percent) and an updating line in `boca`.

### Known limitations
- The apps are not code-signed yet: on macOS, right-click → Open the first time; on Windows, SmartScreen → "Run anyway".

## [0.2.0] - 2026-12-01

### Fixes
- **Windows:** Settings said "macOS may ask for your password once", and the System check said BocaServ only supports macOS and Linux. Both now describe Windows correctly.
- Texts that only described the Mac ("Show in Finder", the menu bar, the MySQL download hint) now fit every system.
- **Windows:** the "Build tools" check showed Linux install advice; Windows needs no build tools, so it is no longer shown there.

### Updates
- **Linux:** PostgreSQL now works on systems older than glibc 2.36 (Ubuntu 22.04, Debian 11, RHEL 9). There it is built from the official PostgreSQL source (checksum-verified), like Redis; it needs `build-essential`.
- Releases: both Mac installers (Apple Silicon and Intel) are built on GitHub's Intel Mac machines, which are reliably available.
- **Windows:** `.test` names resolve through BocaServ's DNS (an NRPT rule added once by the admin setup) instead of the `hosts` file, so sites you add later work without running the setup again. The old `hosts` block is removed.

### New
- **Windows:** Redis, from redis-windows (the official source built for Windows; checksum from GitHub).
- **Windows:** PHP's `redis` extension is switched on by default.
- **Windows:** any PECL extension (xdebug, apcu, imagick, …), downloaded from PECL's official Windows builds when you add it.
- Releases are ready for code signing: macOS builds are signed and notarized once the project's Apple keys are added (see SIGNING.md).

### Known limitations
- The apps are not code-signed yet: on macOS, right-click → Open the first time; on Windows, SmartScreen → "Run anyway".
- MySQL's site only serves browsers: download its archive there, then pick the file in BocaServ.

## [0.1.1] - 2026-12-01

### Fixes
- **macOS:** trusting the HTTPS certificate failed with "no user interaction was possible". It is now trusted from your own session (macOS shows its password dialog).
- **macOS:** the admin step is skipped when `/etc/resolver/test` is already set, so there's no extra password prompt.
- **Windows:** sites didn't serve, because project folders were stored as `\\?\D:\…`. Paths in the web server config now use `/`.
- **Windows:** `boca service start postgres` never returned (the server kept the command's output open).
- Downloads: checksum lists are fetched with one retry, and a missing checksum now shows what was received.

### Updates
- **Linux:** installing PostgreSQL on a system older than glibc 2.36 (e.g. Ubuntu 22.04) now says so up front instead of failing when the database starts.
- The automated tests now cover macOS, Ubuntu 24.04 and Windows end to end, and a stuck step fails after 30 minutes instead of hanging.

### New
- `php`, `composer`, `node`, `npm` and `npx` are put on your PATH automatically, when the app starts and when you install PHP, Node or Composer. No manual shell profile edit.

### Known limitations
- PostgreSQL on Linux needs glibc 2.36 or newer (Ubuntu 23.04+, Debian 12+, Fedora 37+).
- The apps are not code-signed yet: on macOS, right-click → Open the first time; on Windows, SmartScreen → "Run anyway".

## [0.1.0] - 2026-12-01

### Added
- Desktop app (Tauri + React) and `boca` CLI sharing one Rust core; detects the OS and CPU.
- `boca install|uninstall|list [--available]` for PHP, Node, Caddy and Composer: any published version,
  several side by side, downloaded from the official source and checksum-verified (Node, Caddy, Composer).
- PHP from static-php-cli's "common" build (pdo_mysql, pdo_pgsql, pdo_sqlite, redis, gd, zip, …).
- `boca php ext list|available|add|remove`: choose the extensions compiled into each PHP version;
  changes rebuild that version on your machine with static-php-cli.
- Per-project versions: `php`, `composer`, `node`, `npm` and `npx` shims run the version the project asks for
  (`.bocaserv.toml`, `.php-version`, `.nvmrc`/`.node-version`, `composer.json` `require.php`, `package.json` `engines.node`),
  else the global default, else the newest installed. `boca use <tool> <version> [--global]`, `boca which <tool>`, `boca shims`.
- Sites: `boca park` (every project in a folder) and `boca link` (one project) serve projects at
  `https://<name>.test` through Caddy with local HTTPS certificates. Laravel, plain PHP and static sites are detected;
  each PHP site runs on its project's PHP version (one php-fpm pool per version). `boca sites|start|stop|restart|unlink|unpark`,
  `boca config tld|http-port|https-port`. macOS and Linux.
- `.test` domains without hosts-file edits: a built-in DNS responder (127.0.0.1:53535) runs with the sites, and
  `boca setup` (one macOS password prompt) points `/etc/resolver/test` at it and trusts BocaServ's HTTPS certificate.
  Leaves an existing resolver from another tool (e.g. Valet) untouched. `boca setup --dry-run` / `--undo`.
- `.env` sync: `boca link` and `boca env [--dry-run]` point `APP_URL` (added if missing), `ASSET_URL`, `VITE_APP_URL`,
  `SESSION_DOMAIN` and `SANCTUM_STATEFUL_DOMAINS` (only if present) at the site URL, keeping comments, order and quotes,
  with a one-time backup in `.env.bocaserv.bak`.
- `boca doctor [--fix]`: checks the system, tools, shims on PATH, `.test` DNS, the trusted HTTPS certificate,
  free ports and build tools; `--fix` installs what is missing and runs the admin setup with one password prompt.
- Desktop app screens: **Doctor** (checks + "Fix all"), **Tools** (install/remove versions, set defaults, pick PHP
  extensions and rebuild), **Sites** (start/stop, add a project or park a folder with a folder picker, per-site PHP version,
  open in browser, `.env` sync with a preview), **Settings** (domain ending, ports, parked folders, data folder).
  The app binary also acts as shim, DNS responder and admin helper, so it works without the CLI installed.
- Databases and mail: MySQL, PostgreSQL, Redis and Mailpit as installable, versioned services that run on 127.0.0.1
  (`boca services`, `boca service start|stop|restart <name>`, ports via `boca config`). PostgreSQL from theseus-rs builds
  (checksum-verified), Redis built from the official source (verified against redis-hashes), Mailpit from its GitHub
  releases, MySQL from the macOS archive you download at dev.mysql.com (`boca install mysql --file <archive>`).
- `boca env --db mysql|postgres|redis --mail` points a project's `DB_*`, `REDIS_*` and `MAIL_*` at those services.
- `boca db`: an SQL shell on the project's database (from `.env`), `-e "<sql>"`, `boca db < file.sql`,
  `boca db list|create|drop --yes|dump <name>`, and `boca db heidisql`.
- HeidiSQL as an installable app (macOS, Apple Silicon; checksum from heidisql.com) with "Open in HeidiSQL"
  connected to the running MySQL or PostgreSQL.
- Redesigned desktop app: a Dashboard of service cards (status, one main action each, Open in HeidiSQL / inbox),
  a "Finish setting up" banner, Sites with a ⋯ menu and a Connect database and mail window, PHP & Node with
  versions and extensions, Settings with system health. Native macOS title bar, light and dark mode.
- Menu-bar icon: open BocaServ, start or stop everything, quit. Closing the window keeps BocaServ running there.
- Linux: admin setup through polkit (`pkexec`) that points `.test` at BocaServ via systemd-resolved, trusts the
  certificate in the system CA store (Debian/Ubuntu, Fedora/RHEL) and lets Caddy use ports 80/443 (`setcap`);
  MySQL from the Linux "glibc" `.tar.xz` archive. Tested end to end on Ubuntu 26.04.
- Windows: tools from their official Windows builds (PHP from windows.php.net, checksum-verified), PHP served by
  php-cgi, extensions switched on in `php.ini`, admin setup through UAC that trusts the certificate and adds sites
  to the `hosts` file, MySQL from the Windows ZIP archive, HeidiSQL portable. Redis is not offered on Windows.
- CI smoke test on macOS, Linux and Windows: installs PHP, Caddy, Composer, Node, PostgreSQL and Mailpit, serves a
  site over HTTPS and runs SQL through `boca db`.
- Releases include the `boca` CLI for each platform next to the installers.
- BocaServ logo and icon set (macOS, Windows, Linux), used in the app, the installers and the README.
- CI on macOS, Linux and Windows; tag-triggered release builds (`.dmg`, `.deb`/`.AppImage`, `.msi`).

### Known limitations
- The apps are not code-signed yet: macOS asks you to right-click → Open the first time; Windows SmartScreen asks
  you to choose "Run anyway".
- MySQL's site only serves browsers, so download its archive there and pick the file in BocaServ.
- Redis is not available on Windows (no official build). HeidiSQL is offered on macOS (Apple Silicon) and Windows.
- Windows support is tested by an automated end-to-end run on Windows; macOS and Linux were also tested by hand.
- On Windows, sites added later need the admin setup again to land in the `hosts` file (Settings → Fix all).
