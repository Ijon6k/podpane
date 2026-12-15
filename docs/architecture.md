# Architecture

Podpane is structured as a five-crate Rust workspace with strict downward dependency flow so domain logic, OS adapters, runtime protocols, and GPU UI remain decoupled.

```text
podpane-app       Binary entrypoint, rolling logger, panic hook, bundled assets
    │
    ▼
podpane-ui        gpui-kit views, theme engine, window shell, feature modules
    │
    ▼
podpane-engine    Docker/Podman HTTP client, WSL2 bridge, russh SSH, PTY multiplexer
    │
    ▼
podpane-platform  OS-isolated adapters (paths, SSH config/agent, keyring, WSL, discovery)
    │
    ▼
podpane-core      Pure domain models, Theme JSON, Safe Mode guard, CLI parser, sanitizer
```

## Crate Boundaries

- **`podpane-core` (zero I/O):** Contains pure Rust data structures, validation, `docker/podman run` parsing, secret redaction, and `WriteLockMode` rules. Must never perform filesystem, network, or OS calls.
- **`podpane-platform`:** Houses all OS-specific modules (`#[cfg(target_os = "...")]`) behind uniform cross-platform signatures using an OS file-split pattern (`mod.rs` + `unix.rs` / `windows.rs` / `macos.rs` / `linux.rs`).
- **`podpane-engine`:** Implements async `ContainerEngine` operations over pluggable streams (Unix socket, Windows Named Pipe, WSL2 bridge, `russh` socket forward), enforces `WriteLockGuard`, and manages persistent PTY/log sessions.
- **`podpane-ui`:** Built exclusively on `gpui-kit`. Organizes product screens into capability-sliced feature modules (`home`, `containers`, `pods`, `deploy`, `images`, `volumes`, `networks`, `monitoring`, `topology`, `settings`) sharing reusable primitives and a single reactive theme state.
- **`podpane-app`:** Thin executable wiring diagnostics, embedded fonts/icons, and window initialization.
