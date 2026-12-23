#!/bin/bash
# Build Simul in a new checkout under the current directory.
set -euo pipefail

fail() {
    echo "Simul: $1" >&2
    exit 1
}

main() {
    [[ "$(uname -sm)" == "Darwin arm64" ]] || fail "Run this on an Apple silicon Mac."
    local macos
    macos="$(sw_vers -productVersion)"
    [[ "${macos%%.*}" -ge 14 ]] || fail "Simul requires macOS 14 or later."
    xcode-select -p >/dev/null 2>&1 || fail "Run xcode-select --install first."
    command -v rustup >/dev/null || fail "Install rustup from https://rustup.rs/ first."
    [[ ! -e simul.sh && ! -L simul.sh ]] || fail "simul.sh already exists. Run this in another folder."

    git clone --recurse-submodules --shallow-submodules https://github.com/bernatixer/simul.sh.git simul.sh
    cd simul.sh

    # Zig publishes the archive checksum at https://ziglang.org/download/index.json.
    local zig=0.17.0
    local sha256=b607e9b9234790a008116ae5bdb71c6243b84b9fb42a53a9e70fde41c06c536a
    echo "Downloading Zig $zig..."
    curl -fL --progress-bar --retry 3 "https://ziglang.org/download/$zig/zig-aarch64-macos-$zig.tar.xz" -o Vendor/zig.tar.xz
    printf '%s  Vendor/zig.tar.xz\n' "$sha256" | shasum -a 256 -c -
    mkdir Vendor/zig
    tar -xJf Vendor/zig.tar.xz -C Vendor/zig --strip-components=1
    rm Vendor/zig.tar.xz

    echo "Building Ghostty..."
    scripts/build-ghostty.sh
    SIMUL_OUTPUT_DIR="$PWD/Build" scripts/build-app.sh
}

main </dev/null
