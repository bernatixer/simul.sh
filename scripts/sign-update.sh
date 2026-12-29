#!/bin/bash
# Keep older ZIPs in Build out of this release's feed. Sparkle signs both
# the ZIP and the feed in one Keychain operation.
set -euo pipefail
ZIP="$1"
FEED="$2"
URL="$3"
shift 3
SPARKLE="$("$(dirname "$0")/sparkle.sh")"
STAGE="$(mktemp -d "$(dirname "$FEED")/.appcast.XXXXXXXX")"
trap 'rm -rf "$STAGE"' EXIT
cp "$ZIP" "$STAGE/"
"$SPARKLE/bin/generate_appcast" "$@" --download-url-prefix "$URL/" -o "$STAGE/appcast.xml" "$STAGE"
mv "$STAGE/appcast.xml" "$FEED"
