# Contributing to BocaServ

1. Fork the repository and create a branch in your fork.
2. Keep each pull request to one change, with tests where it adds logic, and a line under `## [Unreleased]` in `CHANGELOG.md`.
3. Run the formatter, linter and tests (`cargo fmt`, `cargo clippy`, `cargo test`) before opening it.
4. Open the pull request against `main` and describe what changed and how you tested it.

`main` is protected: every change lands through a pull request, and only the maintainer can approve and merge.

## Versioning and releases

BocaServ follows [Semantic Versioning](https://semver.org). A release is cut from `main` only when the app works end to end:
the maintainer moves `## [Unreleased]` in `CHANGELOG.md` to `## [X.Y.Z] - date`, bumps the version in `Cargo.toml`, and tags `vX.Y.Z`.
The release workflow builds the installers and publishes that CHANGELOG section as the release notes.
