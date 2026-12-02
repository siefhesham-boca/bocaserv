<p align="center"><img src="brand/logo.svg" width="96" alt=""></p>

# BocaServ

Open-source local development environment for PHP and Node projects on macOS, Linux and Windows, by Boca Pro.
A desktop app and a `boca` CLI that install PHP, Node, Composer and Caddy in several versions side by side,
serve your projects at `https://<name>.test`, pin tool versions per project, and keep each project's `.env` in sync.

> Status: first public release (0.1). Report problems in [Issues](https://github.com/siefhesham-boca/bocaserv/issues).
> Design: [SPEC.md](SPEC.md), progress: [PLAN.md](PLAN.md),
> changes: [CHANGELOG.md](CHANGELOG.md).

## Installation

Download the installer for your system from the [latest release](https://github.com/siefhesham-boca/bocaserv/releases/latest).

### macOS (Apple Silicon or Intel)

1. Download `BocaServ_<version>_aarch64.dmg` (Apple Silicon) or `BocaServ_<version>_x64.dmg` (Intel).
2. Open the `.dmg` and drag **BocaServ** into **Applications**.
3. The app is not signed yet, so the first time, right-click **BocaServ** in Applications and choose **Open**, then **Open** again.
   (Or run `xattr -dr com.apple.quarantine /Applications/BocaServ.app`.)
4. Launch it. The **Doctor** screen checks what is missing; click **Install** next to an item and enter your Mac password when macOS asks.

### Linux

- **Debian / Ubuntu:** download `BocaServ_<version>_amd64.deb`, then `sudo apt install ./BocaServ_<version>_amd64.deb`.
- **Fedora / RHEL:** download `BocaServ-<version>-1.x86_64.rpm`, then `sudo dnf install ./BocaServ-<version>-1.x86_64.rpm`.
- **Other distributions:** download `BocaServ_<version>_amd64.AppImage`, then `chmod +x` it and run it.

The one-time admin setup (Settings → Fix all, or `boca setup`) asks for your password through polkit and:
points `.test` at BocaServ through systemd-resolved, adds BocaServ's certificate to the system CA store
(Debian/Ubuntu and Fedora), and lets Caddy use ports 80/443 (`setcap`). Redis and custom PHP extensions are
compiled on your machine, so install `build-essential` (Debian/Ubuntu) or "Development Tools" (Fedora).
On systems older than glibc 2.36 (e.g. Ubuntu 22.04), PostgreSQL is built from its official source the first time you install it (a few minutes).

### Windows

1. Download `BocaServ_<version>_x64-setup.exe` (or the `.msi`) and run it.
2. SmartScreen may warn about an unknown publisher (the app is not signed yet): click **More info**, then **Run anyway**.
3. The one-time admin setup shows the normal UAC prompt. It trusts BocaServ's certificate and adds a DNS rule (NRPT)
   that sends `.test` to BocaServ, so every site you add later works right away.

Windows notes: PHP comes from windows.php.net with the common extensions (and `redis`) switched on in its `php.ini`.
Extensions PHP doesn't ship (xdebug, apcu, imagick, …) are downloaded from PECL's official Windows builds when you add
them. Redis comes from [redis-windows](https://github.com/redis-windows/redis-windows), which builds the official
source for Windows (x64).

### The `boca` command line

Every release also has the `boca` CLI on its own: `boca-macos-arm64`, `boca-macos-x64`, `boca-linux-x64`,
`boca-windows-x64.exe`. Put it somewhere on your `PATH` (and `chmod +x` it on macOS/Linux).

### First steps

```bash
boca doctor                  # what is installed and what is missing
boca doctor --fix            # install the missing tools and run the one-time admin setup
boca info                    # detected OS, CPU and data folder
boca list --available        # versions you can install
boca install php 8.4         # newest 8.4.x
boca install node 22
boca install caddy
boca install composer
boca list                    # what is installed
boca php ext add intl        # rebuild the newest installed PHP with intl
boca uninstall php 8.3.32    # remove one version
```

### Per-project versions

```bash
boca shims                   # once: creates php, composer, node, npm, npx shims and prints the PATH line to add
cd ~/Code/my-app
boca use php 8.3             # pins PHP for this project (writes .bocaserv.toml)
boca use node 20 --global    # default for folders that do not ask for a version
boca which php               # which version this folder uses, and why
php -v                       # runs the project's PHP; composer, node, npm, npx too
```

Without `.bocaserv.toml`, BocaServ follows the files your project already has: `.php-version`, `composer.json`
(`require.php`), `.nvmrc` / `.node-version`, `package.json` (`engines.node`).

### Serving sites

```bash
boca install caddy
boca park ~/Code             # every project in ~/Code becomes https://<folder>.test
cd ~/Code/my-app && boca link shop   # or serve one folder under a name of your choice
boca start                   # web server + one PHP pool per PHP version in use
boca setup                   # once, asks for your password: .test DNS + trust the HTTPS certificate
                             # (see first: boca setup --dry-run; remove later: boca setup --undo)
boca sites                   # URL, type (laravel / php / static) and PHP version of each site
boca stop
```

Each site runs on the PHP version its project asks for (see above), so the browser and the terminal always agree.

`boca link` also points the project's `.env` at its new URL (`APP_URL`, and `ASSET_URL`, `VITE_APP_URL`, `SESSION_DOMAIN`,
`SANCTUM_STATEFUL_DOMAINS` when present). Comments and order are kept and the original is saved as `.env.bocaserv.bak`.
Preview or re-run it any time with `boca env --dry-run` / `boca env`.
If ports 80/443 are taken by another server: `boca config http-port 8080` and `boca config https-port 8443`.

### Databases and mail

```bash
boca install postgres        # also: redis (built on your Mac, ~1 minute), mailpit
boca install mysql --file ~/Downloads/mysql-8.4.8-macos15-arm64.tar.gz
                             # MySQL: download the macOS "Compressed TAR Archive" at https://dev.mysql.com/downloads/mysql/ first
boca service start postgres  # MySQL: user root, PostgreSQL: user postgres, both without a password, on 127.0.0.1 only
boca services                # version, port and state of each
cd ~/Code/my-app && boca env --db postgres --mail   # point DB_* and MAIL_* in .env at them
```

Mailpit catches every email your apps send; its inbox is at http://127.0.0.1:8025.

PostGIS (with `postgis_topology`) for the newest installed PostgreSQL, or one version with `--postgres 18`:

```bash
boca postgres ext add postgis   # then in your database: create extension postgis; create extension postgis_topology;
```

On Windows this unpacks the official OSGeo PostGIS bundle for your PostgreSQL version. On macOS and Linux it builds
PostGIS 3.7 from its official source, with the GEOS, PROJ, json-c and GMP it needs (checksum-pinned, ~10 minutes).
That needs a C/C++ compiler, `make` and `cmake` (macOS: Xcode command line tools plus `cmake`; Debian/Ubuntu:
`sudo apt install build-essential cmake libsqlite3-dev sqlite3 libxml2-dev`). Raster support is not included.

### SQL from the terminal, and HeidiSQL

```bash
cd ~/Code/my-app
boca db                           # SQL shell on this project's database (DB_CONNECTION / DB_DATABASE in .env)
boca db password                  # save MySQL's root password when root has one (data from another tool)
boca db -e "select count(*) from users"
boca db < seed.sql                # run a file
boca db list                      # also: create <name>, drop <name> --yes, dump <name> > backup.sql
boca db snapshot shop             # then: boca db snapshots shop, boca db restore shop --yes
boca install heidisql && boca db heidisql   # open it in HeidiSQL, already connected
```
### Workers, logs and Xdebug

```bash
boca worker shop                  # queue, schedule, horizon, reverb: on/off and running
boca worker shop queue on         # php artisan queue:work, started now and with your sites
boca worker shop restart          # reload workers after changing job code
boca logs shop                    # end of the Laravel log; --file horizon / "PHP 8.4" / "Web server"
boca queue shop                   # waiting and failed jobs; retry <id|all>, forget <id|all>, clear <queue>
boca autopilot                    # your Linear issues and runs; queue <ISSUE>, stop, log, timemator
boca mcp                          # MCP servers for Claude Code, Codex and Cursor; add <id> --to claude,codex, remove <name>
boca share shop                   # a public https link for shop.test through Expose; boca share lists, boca unshare shop stops
boca monitor                      # CPU, memory, disks, network, busiest processes, AI CLIs
boca php settings memory_limit=1G # php.ini values for one PHP version (--php 8.4)
boca php ext add xdebug --php 8.4 # once (macOS: a rebuild of that PHP; Windows: the PECL DLL)
boca php xdebug on --php 8.4      # step debugging on port 9003 for sites, CLI and workers; `off` to stop
```

Ports: `boca config mysql-port|postgres-port|redis-port|mailpit-smtp-port|mailpit-http-port <port>`.

Everything is stored in BocaServ's own folder (`~/Library/Application Support/BocaServ` on macOS,
`~/.local/share/bocaserv` on Linux, `%LOCALAPPDATA%\BocaServ` on Windows) and never touches system PHP or Node.

## Development

Needs Rust (stable) and Node (LTS). On Linux also the [Tauri system dependencies](https://tauri.app/start/prerequisites/).

```bash
git clone https://github.com/siefhesham-boca/bocaserv.git && cd bocaserv
cargo run -p bocaserv-cli -- info           # the boca CLI
cd app && npm install && npm run tauri dev  # the desktop app
cargo test --workspace                      # tests
```

Set `BOCASERV_HOME=/some/tmp/dir` to try installs without touching your real BocaServ folder.

Layout: `crates/core` (all logic), `crates/cli` (`boca`), `app` (Tauri + React GUI).

## Contributing

Contributions are welcome: bug reports, fixes, new tools in the catalogue, translations.

1. **Open an issue first** for anything bigger than a small fix, so we can agree on the approach.
2. **Fork** the repository and create a branch in your fork.
3. Make the change with a **test** for any new logic, and add a line under `## [Unreleased]` in [CHANGELOG.md](CHANGELOG.md).
4. Run the checks CI runs:
   ```bash
   cargo fmt --all --check
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --workspace
   ```
5. Open a **pull request against `main`** describing what changed and how you tested it.

`main` is protected: every change lands through a pull request, CI must pass, and only the maintainer approves and merges.
Details in [CONTRIBUTING.md](CONTRIBUTING.md).

## License

[MIT](LICENSE)
