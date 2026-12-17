#!/bin/bash
# A redraw loop pins a core. Check the lowest sample after the window settles.
set -euo pipefail

APP="${1:-$(cd "$(dirname "$0")/.." && pwd)/Build/Simul.app}"
LIMIT=20
DATA="$(mktemp -d)"
PID=""
cleanup() {
  local status=$?
  if [ -n "$PID" ] && owned; then kill "$PID" 2>/dev/null || true; fi
  rm -rf "$DATA"
  exit "$status"
}
owned() { ps -p "$PID" -o command= | grep -Fq -- "$TOKEN"; }
trap cleanup EXIT
TOKEN="simul-idle-$(uuidgen)"
open -n -g --env SIMUL_DATA_DIR="$DATA" --env SIMUL_TEST_MODE=1 --env SIMUL_DEV_HOOKS=1 \
    --env SHELL=/bin/sh --env PATH=/usr/bin:/bin --stderr "$DATA/errors" "$APP" --args "$TOKEN"
PID="$(pgrep -n -f "Simul.app/Contents/MacOS/Simul.*$TOKEN")"
sleep 8
lowest=100
for _ in 1 2 3 4 5; do
  if ! owned || ! grep -Fxq ready "$DATA/devlog"; then
    echo "smoke: the session window did not open" >&2
    cat "$DATA/errors" >&2
    exit 1
  fi
  cpu="$(ps -o %cpu= -p "$PID" | tr -d ' ')"
  lowest="$(awk -v a="$cpu" -v b="$lowest" 'BEGIN { print (a < b ? a : b) }')"
  sleep 1
done
if awk -v c="$lowest" -v l="$LIMIT" 'BEGIN { exit !(c > l) }'; then
  echo "smoke: FAIL, idle CPU never dropped below ${lowest}% (limit ${LIMIT}%)" >&2
  exit 1
fi
echo "smoke: ok (idle CPU ${lowest}%)"
