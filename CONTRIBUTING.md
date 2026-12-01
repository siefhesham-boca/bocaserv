# Contributing to BocaServ

1. Fork the repository and create a branch in your fork.
2. Keep each pull request to one change, with tests where it adds logic.
3. Run the formatter, linter and tests (`cargo fmt`, `cargo clippy`, `cargo test`) before opening it.
4. Open the pull request against `main` and describe what changed and how you tested it.

`main` is protected: every change lands through a pull request, and only the maintainer can approve and merge.

## Versioning and releases

BocaServ follows [Semantic Versioning](https://semver.org). Releases are cut from `main` by tagging `vX.Y.Z`;
the release notes list the merged pull requests since the previous tag.
