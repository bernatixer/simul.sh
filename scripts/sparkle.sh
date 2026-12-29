#!/bin/bash
# Print the path to the pinned framework and signing tools.
set -euo pipefail
cd "$(dirname "$0")/.."
VERSION=2.11.1
SHA=d1ab0b72bb04127d1bc3c530a65521a69399149c772d18937e4b5a18a73ade98
DEST="$PWD/Build/Sparkle-$VERSION"
if [ ! -d "$DEST" ]; then
    mkdir -p Build
    TMP="$(mktemp -d "$PWD/Build/.sparkle.XXXXXXXX")"
    trap 'rm -rf "$TMP"' EXIT
    curl -fsSL --retry 2 -o "$TMP/archive" \
        "https://github.com/sparkle-project/Sparkle/releases/download/$VERSION/Sparkle-$VERSION.tar.xz"
    echo "$SHA  $TMP/archive" | shasum -a 256 -c - >&2
    mkdir "$TMP/sdk"
    tar -xJf "$TMP/archive" -C "$TMP/sdk" Sparkle.framework bin LICENSE
    codesign --verify --deep --strict "$TMP/sdk/Sparkle.framework"
    mv "$TMP/sdk" "$DEST"
fi
echo "$DEST"
