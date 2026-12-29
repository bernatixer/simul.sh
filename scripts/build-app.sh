#!/bin/bash
# Build the Rust application and stage the same resources as Simul 0.12.
set -euo pipefail

HERE="$(cd "$(dirname "$0")/.." && pwd)"
cd "$HERE"
OUT="${SIMUL_OUTPUT_DIR:-$HERE/Build}"
GHOSTTY="$HERE/Vendor/Ghostty/zig-out"
VERSION="$(awk -F '"' '/^version = /{print $2; exit}' Cargo.toml)"
if [ "${SIMUL_VERSION:-$VERSION}" != "$VERSION" ]; then
    echo "Update the package version in Cargo.toml and Cargo.lock before releasing." >&2
    exit 1
fi
if [ ! -f "$GHOSTTY/lib/libghostty.a" ]; then
    echo "Run scripts/build-ghostty.sh first." >&2
    exit 1
fi
cmp Vendor/Ghostty/include/ghostty.h "$GHOSTTY/include/ghostty.h"
export MACOSX_DEPLOYMENT_TARGET=14.0
SIMUL_SPARKLE_DIR="$(scripts/sparkle.sh)"
export SIMUL_SPARKLE_DIR
cargo build --locked --release
mkdir -p "$OUT"
OUT="$(cd "$OUT" && pwd -P)"
APP="$OUT/Simul.app"
STAGE="$(mktemp -d "$OUT/.build.XXXXXXXX")"
trap 'rm -rf "$STAGE"' EXIT
BUNDLE="$STAGE/Simul.app"
CONTENTS="$BUNDLE/Contents"
RESOURCES="$CONTENTS/Resources"
mkdir -p "$CONTENTS/MacOS" "$CONTENTS/Frameworks" "$RESOURCES/share"
ditto "$SIMUL_SPARKLE_DIR/Sparkle.framework" "$CONTENTS/Frameworks/Sparkle.framework"
cp "$SIMUL_SPARKLE_DIR/LICENSE" "$RESOURCES/LICENSE-Sparkle"
cp "${CARGO_TARGET_DIR:-$HERE/target}/release/simul" "$CONTENTS/MacOS/Simul"
cp Support/Info.plist "$CONTENTS/Info.plist"
plutil -replace CFBundleShortVersionString -string "$VERSION" "$CONTENTS/Info.plist"
plutil -replace CFBundleVersion -string "$(git rev-list --count HEAD)" "$CONTENTS/Info.plist"
cp LICENSE Resources/AppIcon.icns "$RESOURCES/"
cp Vendor/Ghostty/LICENSE "$RESOURCES/LICENSE-Ghostty"
cp Resources/LICENSE-GPUI "$RESOURCES/"
cargo tree --frozen --prefix none --edges normal,build --format '{p} {l} {r}' |
    sed -E '1d; s/ \(\*\)$//; s/ +$//' | LC_ALL=C sort -u > "$RESOURCES/Rust-dependencies.txt"
cp -R Resources/icons "$RESOURCES/"
cp -R "$GHOSTTY/share/ghostty" "$GHOSTTY/share/terminfo" "$RESOURCES/share/"
codesign --force --sign - --timestamp=none "$BUNDLE"
codesign --verify --strict "$BUNDLE"
"$HERE/scripts/smoke.sh" "$BUNDLE"

if [ -e "$APP" ]; then
    if [ "$(plutil -extract CFBundleIdentifier raw -o - "$APP/Contents/Info.plist")" != "sh.simul.app" ]; then
        echo "Refusing to replace an unrelated bundle at $APP" >&2
        exit 1
    fi
    mv "$APP" "$STAGE/previous.app"
fi
if ! mv "$BUNDLE" "$APP"; then
    if [ -e "$STAGE/previous.app" ]; then mv "$STAGE/previous.app" "$APP"; fi
    exit 1
fi
echo "Built Simul $VERSION at $APP"
