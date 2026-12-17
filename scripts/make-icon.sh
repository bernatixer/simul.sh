#!/bin/bash
# Regenerate the app icon and the README and website banners.
set -euo pipefail
HERE="$(cd "$(dirname "$0")/.." && pwd)"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
cd "$WORK"
clang -fobjc-arc -Wall -Wextra -Werror -framework AppKit "$HERE/scripts/make-icon.m" -o make-icon
mkdir AppIcon.iconset
./make-icon
iconutil -c icns AppIcon.iconset -o AppIcon.icns
cp AppIcon.icns "$HERE/Resources/"
cp AppIcon.iconset/icon_512x512@2x.png "$HERE/Resources/AppIcon.png"
cp banner.png og.png "$HERE/docs/assets/"
echo "ok: $HERE/Resources/AppIcon.icns"
