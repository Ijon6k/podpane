<p align="center">
  <img src="assets/logo-title.svg" alt="Podpane" width="240">
</p>

Container management for machines you already have.

Podpane is a desktop client for **Podman** and **Docker** on existing hosts —
local engines, WSL distros, or remote machines over SSH. It ships no VM, no
runtime, and no daemon of its own: it just talks to the engines that are
already running.

> Work in progress. Expect breaking changes.

## What it does

- Connects to existing engines — no bundled machine
- Local, WSL, and remote hosts over SSH
- Containers, images, deploy, logs, and maintenance (prune)
- Native GPU UI, no WebView

## Stack

Rust + [GPUI](https://gpui.rs) with `gpui-component`.

## Run

```powershell
cargo run
```
