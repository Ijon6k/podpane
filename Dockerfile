FROM rust:1-bookworm AS builder

RUN apt-get update && apt-get install -y --no-install-recommends \
    pkg-config \
    libfontconfig1-dev \
    libfreetype-dev \
    libwayland-dev \
    libxkbcommon-dev \
    libxkbcommon-x11-dev \
    libx11-dev \
    libx11-xcb-dev \
    libxcb1-dev \
    libxcb-render0-dev \
    libxcb-shape0-dev \
    libxcb-xfixes0-dev \
    libxrandr-dev \
    libxi-dev \
    libxcursor-dev \
    libegl1-mesa-dev \
    libgl1-mesa-dev \
    libgles2-mesa-dev \
    libvulkan-dev \
    libasound2-dev \
    libssl-dev \
    libzstd-dev \
    clang \
    cmake \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /app
COPY Cargo.toml .
COPY src ./src
RUN cargo build --release

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends \
    libfontconfig1 \
    libfreetype6 \
    libwayland-client0 \
    libxkbcommon0 \
    libxkbcommon-x11-0 \
    libx11-6 \
    libx11-xcb1 \
    libxcb1 \
    libxcb-render0 \
    libxcb-shape0 \
    libxcb-xfixes0 \
    libxrandr2 \
    libxi6 \
    libxcursor1 \
    libegl1 \
    libgl1 \
    libgles2 \
    libvulkan1 \
    libasound2 \
    libssl3 \
    libzstd1 \
    && rm -rf /var/lib/apt/lists/*
COPY --from=builder /app/target/release/containo /usr/local/bin/containo
ENTRYPOINT ["/usr/local/bin/containo"]
