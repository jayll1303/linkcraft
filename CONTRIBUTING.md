# Contributing to LinkCraft

LinkCraft aims to become a clean, fast, pure-Rust diagramming application aligned with the [ArtCraft](https://getartcraft.com/) (`storytold`) open-source suite.

## Development Workflow

Before opening a pull request or pushing commits, run the full verification suite:

```bash
cargo fmt --all -- --check
cargo clippy --release --locked --all-targets -- -D warnings
cargo test --release --locked -- --test-threads=1
```

## Conventions

- **Pure Rust & Native UI**: Keep dependencies lean; avoid webviews or Electron.
- **Deterministic Tests**: Add unit tests for geometry/file formats and headless `Window` interaction tests in `src/ui/interactions.rs` for UI gestures.
- **Conventional Commits**: Use `feat(...)`, `fix(...)`, `docs(...)`, `refactor(...)`, `chore(...)`, `test(...)`.
- **Licensing**: All contributions are dual-licensed under `MIT OR Apache-2.0`.
