# Changelog

All notable changes to Podpane are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.0] - 2026-12-16

### Added
- Multi-crate Rust workspace (`podpane-core`, `podpane-platform`, `podpane-engine`, `podpane-ui`, `podpane-app`) with strict workspace lints (`unsafe_code = "deny"`, `unwrap_used = "deny"`).
- Tokenized GPUI desktop shell (`gpui-kit`) with built-in themes (`Dark Obsidian`, `Smoked Gray Matte`, `Clean Light`, `Teal Indigo Matte`), WCAG AA contrast compliance, JSON import/export, and vertically resizable IDE-style Inspector & Terminal Drawer.
- Native transport discovery and HTTP client over Unix Domain Sockets, Windows Named Pipes, WSL2 relays, and multiplexed SSH tunnels (`russh` with TOFU SHA256 `known_hosts` verification and OS Keyring secrets).
- Safe Mode write-lock guard protecting remote SSH hosts against accidental mutations.
- Full workload suite: Containers (500+ windowed rows, inspect, writable filesystem diff, SSH port forwarding), Images (pull/inspect layers/remove), Volumes (read-only tree/preview & backup), and Networks (driver/IPAM inspect & attach/detach).
- First-class Podman support: Pod lifecycle controls, `podman kube play` deployment, guided Quadlet unit generator (`.container`, `.pod`, `.network`, `.volume`, `.kube`), `systemd` rootless/rootful controllers, and `journalctl` viewer.
- 7-tab Deploy Hub (`Compose` workspace + Mini File Explorer, `Container` builder, `Pod & Kube`, `Quadlet`, `Build / ZIP` with Zip-Slip path guard, `From CLI` `docker/podman run` converter, `Secrets`), plus Git clone/rebuild integration.
- 4-tab Monitoring suite (`Workloads`, `Storage & Prune` with Dry-Run Prune confirmation modal, `Processes`, `Engine Events`) and full-bleed interactive Topology canvas (`Compose`, `Pod`, `Quadlet`).
- Atomic `settings.json` persistence across all 6 Settings subpages, bundled third-party license viewer, sanitized panic crash recovery modal, explicit operation timeouts, Linux desktop opener fallbacks, and dismissible UI error/status banner.
- Multi-platform packaging assets (`.ico`, `.svg`, PNGs, WiX `.wxs`, macOS `Info.plist`/DMG script, Linux `.desktop`, AppStream XML, AUR `PKGBUILD`, Flatpak manifest) and GitHub Actions release workflow with `SHA256SUMS.txt` and build provenance attestations.
