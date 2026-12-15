# Building from Source

## Toolchain

Podpane targets stable Rust (`>= 1.85`), tracked in `rust-toolchain.toml`.

```sh
rustup toolchain install stable --component rustfmt clippy
```

## Platform Prerequisites

### Windows
- Visual Studio Build Tools 2022 (Desktop development with C++ workload, MSVC v143, Windows 10/11 SDK)
- DirectX 12 compatible GPU driver (default GPUI Windows backend)

### macOS
- Xcode Command Line Tools (`xcode-select --install`)
- Metal-capable macOS (Apple Silicon or Intel)

### Linux (Debian / Ubuntu)
```sh
sudo apt-get update && sudo apt-get install -y \
  build-essential pkg-config cmake \
  libxkbcommon-dev libxkbcommon-x11-dev \
  libwayland-dev libvulkan-dev vulkan-tools \
  libssl-dev libdbus-1-dev libsecret-1-dev \
  libfontconfig1-dev libfreetype-dev
```

### Linux (Fedora)
```sh
sudo dnf install -y \
  gcc gcc-c++ cmake pkgconf-pkg-config \
  libxkbcommon-devel libxkbcommon-x11-devel \
  wayland-devel vulkan-loader-devel \
  openssl-devel dbus-devel libsecret-devel \
  fontconfig-devel freetype-devel
```

### Linux (Arch Linux)
```sh
sudo pacman -S --needed \
  base-devel cmake pkgconf libxkbcommon libxkbcommon-x11 \
  wayland vulkan-icd-loader openssl dbus libsecret fontconfig freetype2
```

## Build & Test Commands

```sh
cargo run -p podpane-app
cargo test --workspace
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo fmt --all -- --check
```
