# A Linux box that builds the desktop app and the CLI. The packages are README's "Build from source" list for
# Debian and Ubuntu, plus pkg-config, git and curl. Rust comes from rustup, pinned by rust-toolchain.toml.
FROM mcr.microsoft.com/devcontainers/base:ubuntu-24.04

RUN apt-get update \
    && export DEBIAN_FRONTEND=noninteractive \
    && apt-get install -y --no-install-recommends \
        build-essential clang cmake ninja-build pkg-config git curl ca-certificates \
        libfontconfig-dev libfreetype-dev libwayland-dev libxkbcommon-dev libxkbcommon-x11-dev libxcb1-dev \
        libvulkan1 libasound2-dev libgtk-3-dev libayatana-appindicator3-dev \
    && rm -rf /var/lib/apt/lists/*

# rustup with no default toolchain: rust-toolchain.toml picks the version, so this file never names one.
ENV RUSTUP_HOME=/usr/local/rustup \
    CARGO_HOME=/usr/local/cargo \
    PATH=/usr/local/cargo/bin:$PATH
RUN curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \
        | sh -s -- -y --no-modify-path --profile minimal --default-toolchain none \
    && chown -R vscode:vscode "$RUSTUP_HOME" "$CARGO_HOME"

# Install the pinned toolchain now, so the first `cargo` in the container does not download it.
USER vscode
COPY rust-toolchain.toml /tmp/toolchain/rust-toolchain.toml
RUN cd /tmp/toolchain && rustup toolchain install && rustc -V
