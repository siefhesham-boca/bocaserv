# BocaServ — Build plan

Each phase ends with something that runs and a test. macOS first; Linux and Windows reuse the core.

| # | Phase | Done when |
|---|-------|-----------|
| 0 | ✅ Scaffold: Cargo workspace (`core`, `cli`), Tauri v2 + React app, MIT license, README, CI build on macOS/Linux/Windows | `cargo test` and `npm run tauri build` pass in CI |
| 1 | ✅ Core basics: OS/arch detect, data dirs (config files land with the phases that use them) | unit tests |
| 2 | ✅ Tool registry + downloader: list versions, download, checksum verify, extract. Caddy, Node, Composer, PHP | `boca install caddy` / `node 22` / `php 8.3` work, checksum mismatch rejected |
| 2b | ✅ PHP extensions: per-version list, custom builds via static-php-cli `spc`, add/remove = rebuild and swap | `boca php ext add intl --php 8.4` rebuilds and `php -m` shows intl; remove takes it out |
| 3 | ✅ Shims + version resolution | `php -v` / `node -v` differ per project folder |
| 4 | ✅ Sites: park/link, driver detect, Caddyfile generation, php-fpm per version, start/stop/reload | `http://app.test` (via hosts for now) serves a Laravel app on its pinned PHP |
| 5 | ✅ Privileged helper (macOS osascript), `.test` DNS responder + resolver, `caddy trust` | `https://app.test` valid cert, no hosts edits |
| 6 | ✅ `.env` updater with backup, dry-run, diff | tests on sample .env files keep comments/order |
| 7 | ✅ Doctor command | fresh-user path goes green |
| 8 | ✅ GUI screens: Doctor, Tools, Sites, Services, Settings | the acceptance flows from SPEC work from the GUI |
| 9 | ✅ Branding (name, logo, icon set, colours) + `.dmg` | installable app with icon |
| 10 | ✅ Linux: pkexec, setcap, systemd-resolved, `.deb` / `.AppImage` | acceptance on Ubuntu |
| 11 | ✅ Windows: UAC, hosts file, php-cgi, `.msi` | acceptance on Windows 11 |
| 12 | ✅ Services: MySQL, PostgreSQL, Redis, Mailpit; DB keys in `.env` | services start/stop from GUI and CLI |
| 13 | ✅ Database management: `boca db` (shell, `-e`, files, list/create/drop/dump), HeidiSQL as a tool + "Open in HeidiSQL" | `boca db -e "select 1"` works in a Laravel project; HeidiSQL opens connected |

## Open decisions

Decided: PHP on macOS/Linux comes from static-php-cli prebuilt binaries; MIT licence; repo at github.com/siefhesham-boca/bocaserv.

## Phase 14: Herd / Lerd parity (from lerd.sh docs, 2026-12-02)

Done so far: Marketplace with 21 tools (MySQL, MariaDB, PostgreSQL+PostGIS, MongoDB, Redis, Valkey, Memcached,
Beanstalkd, Meilisearch, Typesense, Elasticsearch, OpenSearch, MinIO, RustFS, Mailpit, PHP, Node, Bun, Composer,
Caddy, HeidiSQL), service settings with Laravel .env values, Node/Laravel/PHP/static sites, proxies, isolate, About.

### Services still missing
- [~] Admin UIs: [x] phpMyAdmin, [x] Adminer, [ ] pgAdmin, Mongo Express, RedisInsight, Elasticvue, Typesense Dashboard, OpenSearch Dashboards
- [ ] PostgreSQL extensions: pgvector, TimescaleDB (next to PostGIS)
- [ ] Reverb (Laravel WebSockets, run per project) / Soketi
- [ ] RabbitMQ (needs Erlang), Kafka (+Kafbat UI), ClickHouse, Solr, Mercure, Gotenberg, LocalStack, Selenium, Stripe Mock, SpamAssassin, Dragonfly
- [ ] External database servers (point a project at a server BocaServ does not run)

### Developer features still missing
- [x] Queue workers, scheduler, Horizon, Reverb per site (start/stop with the site, logs)
- [x] Queues page: waiting and failed jobs per project, retry/delete/clear
- [x] Menu bar: every service with status and Start/Stop/Restart
- [x] Monitor: CPU, memory, disk, network, processes, BocaServ services, AI CLIs (Claude Code, Codex)
- [x] Xdebug on/off per PHP version (SPX profiler still missing)
- [ ] Dumps / debug window (dump(), dd(), queries, mail, jobs), log viewer, tinker
- [x] Database tools: create (+_testing), import/export, snapshots and restore (auto snapshots and progress still missing)
- [ ] Share a site: public tunnel (cloudflared/Expose/ngrok) and LAN share with QR code
- [ ] New project for more frameworks (Symfony, WordPress, Statamic, …) and `setup` (composer, npm, env, key, migrate)
- [ ] Framework detection beyond Laravel (Symfony, WordPress, Drupal, …), per-site nginx/Caddy overrides, extra domains
- [ ] Git worktrees with their own domain and database
- [ ] .env tools: restore, check against .env.example, secrets providers
- [~] [x] php.ini settings per version, [ ] ODBC/ionCube, IDE support
- [ ] Idle suspend of workers and services; pause a site
- [ ] Site doctor, cleanup, update/rollback of BocaServ itself, bug report
- [ ] MCP servers: catalog of common ones, run and connect them to projects and AI tools
- [x] Autopilot: Linear issues worked by Claude Code or Codex, one at a time per project, with Timemator time entries
- [x] MCP servers: a catalog connected to Claude Code, Codex, Cursor or a project's .mcp.json
- [x] Share a site on a public link through Expose
- [ ] TUI, command palette, themes, languages
