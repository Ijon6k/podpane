<p align="center">
  <img src="assets/logo-title.svg" alt="Podpane" width="240">
</p>

Native GPU-accelerated desktop client for existing Docker, Podman, WSL2, and remote SSH engines — zero bundled VM or daemon.

[![License: GPL-3.0](https://img.shields.io/badge/License-GPL--3.0-blue.svg)](LICENSE)

## Why Podpane

- **Uses engines you already run** — talks directly to existing local sockets, Windows Named Pipes, WSL2 distros, and macOS runtimes without shipping a VM.
- **Agentless remote SSH** — manages remote servers over a single multiplexed SSH connection with zero server-side agent installation.
- **First-class Podman support** — native handling for Pods, Quadlet units, `systemd` user/system services, `journalctl`, and `podman kube play`.
- **Native Rust + GPUI** — GPU-rendered desktop UI built on `gpui-kit`, 100% local-only with zero telemetry.

## Supported Engines & Platforms

| Target | Transport | Runtime Support |
| :--- | :--- | :--- |
| **Windows + WSL2** | Named Pipe & WSL2 socket bridge | Docker Engine, rootful/rootless Podman, Podman Machine |
| **Linux Native** | Unix Domain Socket | Docker Engine, rootful/rootless Podman |
| **macOS** | Unix Domain Socket | OrbStack, Colima, Lima, Podman Machine, Docker Desktop |
| **Remote SSH** | Multiplexed SSH socket forward (`russh`) | Remote Docker & Podman over standard `sshd` |

## Build from Source

See [docs/building.md](docs/building.md) for OS prerequisites (Windows MSVC, macOS Xcode CLT, Linux Wayland/X11/Vulkan headers).

```sh
cargo run -p podpane-app
```

To build a release binary:

```sh
cargo build --release -p podpane-app
```

## Documentation & Governance

- [Architecture](docs/architecture.md) — Workspace crate boundaries and dependency rules
- [Building](docs/building.md) — Platform dependencies and toolchain setup
- [Security Model](docs/security-model.md) — SSH verification, Safe Mode, and keyring handling
- [Contributing](CONTRIBUTING.md) — Development workflow and PR checklist
- [Security Policy](SECURITY.md) — Reporting vulnerabilities
- [License](LICENSE) — GNU General Public License v3.0
