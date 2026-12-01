# BocaServ

Open-source local development environment for PHP and Node projects on macOS, Linux and Windows.
A desktop app and a `boca` CLI that install PHP, Node, Composer and Caddy in several versions side by side,
serve your projects at `https://<name>.test`, pin tool versions per project, and keep each project's `.env` in sync.

> Status: early development. Nothing to install yet. See [SPEC.md](SPEC.md) and [PLAN.md](PLAN.md).

## Development

Needs Rust (stable) and Node (LTS). On Linux also the [Tauri system dependencies](https://tauri.app/start/prerequisites/).

```bash
cargo run -p bocaserv-cli -- info          # the boca CLI
cd app && npm install && npm run tauri dev  # the desktop app
cargo test --workspace
```

Layout: `crates/core` (all logic), `crates/cli` (`boca`), `app` (Tauri + React GUI).

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md).

## License

[MIT](LICENSE)
