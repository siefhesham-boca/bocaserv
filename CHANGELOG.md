# Changelog

All notable changes to BocaServ. Versions follow [Semantic Versioning](https://semver.org).
Each release's notes on GitHub are taken from its section here.

## [Unreleased]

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
- CI on macOS, Linux and Windows; tag-triggered release builds (`.dmg`, `.deb`/`.AppImage`, `.msi`).
