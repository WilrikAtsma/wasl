#!/bin/sh
# Builds the .deb inside Ubuntu 22.04, so it also runs on older systems: a build on a newer system
# needs its newer glibc. Works on Ubuntu 22.04+, Debian 12+ and distributions based on them.
# Builds the files as they are in this folder, committed or not. Result: target/deb/*.deb
set -eu
cd "$(dirname "$0")/../.."
mkdir -p target/deb

git ls-files -co --exclude-standard | tar -cf - -T - | docker run --rm -i \
    -v "$PWD/target/deb:/out" \
    -v wasl-deb-rustup:/root/.rustup -v wasl-deb-cargo:/root/.cargo \
    -e HOST_IDS="$(id -u):$(id -g)" \
    ubuntu:22.04 sh -euc '
        mkdir /src && tar -xf - -C /src && cd /src
        export DEBIAN_FRONTEND=noninteractive
        apt-get update -qq
        apt-get install -y -qq --no-install-recommends build-essential ca-certificates curl file \
            pkg-config xz-utils libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev \
            libssl-dev >/dev/null

        [ -x /root/.cargo/bin/cargo ] || curl -sSf https://sh.rustup.rs | sh -s -- -y -q --profile minimal
        . /root/.cargo/env
        rustup update -q stable >/dev/null 2>&1 || true

        # Node 22, checked against its published checksum
        cd /tmp
        sums=$(curl -fsSL https://nodejs.org/dist/latest-v22.x/SHASUMS256.txt)
        node=$(echo "$sums" | awk "/linux-x64.tar.xz\$/ {print \$2}")
        curl -fsSLO "https://nodejs.org/dist/latest-v22.x/$node"
        echo "$sums" | grep " $node\$" | sha256sum -c - >/dev/null
        tar -xJf "$node" -C /usr/local --strip-components=1
        cd /src

        cargo test --release -q --workspace
        cargo build --release -q -p wasl-daemon -p wasl-cli -p wasl-input
        cd apps/wasl-ui
        npm ci --no-audit --no-fund --loglevel=error
        npx --yes @tauri-apps/cli@2 build --bundles deb
        cp src-tauri/target/release/bundle/deb/*.deb /out/
        chown "$HOST_IDS" /out/*.deb
    '
ls -l target/deb/*.deb
