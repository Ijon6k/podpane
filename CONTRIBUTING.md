# Contributing to Podpane

Thank you for helping improve Podpane. All code, comments, documentation, and commit messages in this repository are written in clear, concise English.

## Workspace Layout

Podpane is organized into five crates with strict downward dependencies. See [docs/architecture.md](docs/architecture.md) before adding new modules or dependencies:

1. `podpane-core` — Pure domain models, theme schema, safety policy, CLI parser, diagnostics sanitizer (zero I/O)
2. `podpane-platform` — OS-specific adapters only (`#[cfg(target_os = "...")]` belongs here)
3. `podpane-engine` — Async Docker/Podman client, WSL2 bridge, agentless SSH, PTY multiplexer
4. `podpane-ui` — `gpui-kit` UI primitives, layout shell, and capability-sliced views
5. `podpane-app` — Thin binary entrypoint, logging, panic hook, and bundled assets

## Development Rules

- **No OS leaks:** Keep `#[cfg(target_os = "...")]` isolated inside `podpane-platform` (aside from minimal titlebar/shortcut display helpers in `podpane-ui`).
- **No `.unwrap()` / `.expect()` / `panic!` in library or UI code:** Workspace Clippy lints deny them outside tests.
- **No silent mock data:** Never hardcode sample containers or fabricated metrics in production builds.
- **Conventional Commits:** Prefix commit messages with `feat:`, `fix:`, `refactor:`, `docs:`, `test:`, `chore:`, or `ci:`.

## Pre-PR Checklist

Run these checks locally before opening a pull request:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace
cargo deny check
```
