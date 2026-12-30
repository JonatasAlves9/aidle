#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-or-later
# Starts the installed Aidle app against a throwaway daemon with demo data, to take screenshots.
#   scripts/demo/demo.sh start | stop
# Everything lives in $AIDLE_DEMO_DIR (default /tmp/aidle-demo); your real ~/.aidle is untouched.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
dir="${AIDLE_DEMO_DIR:-/tmp/aidle-demo}"
port="${AIDLE_DEMO_PORT:-7533}"
app="${AIDLE_DEMO_APP:-/Applications/Aidle.app}"

stop() {
  [ -f "$dir/app.pid" ] && kill "$(cat "$dir/app.pid")" 2>/dev/null || true
  pid="$(lsof -ti "tcp:$port" -sTCP:LISTEN 2>/dev/null || true)"
  [ -n "$pid" ] && kill $pid 2>/dev/null || true
  rm -f "$dir/app.pid"
}

case "${1:-}" in
stop)
  stop
  echo "stopped (data left in $dir; delete it if you want a clean start)"
  ;;
start)
  [ -x "$app/Contents/MacOS/aidle-desktop" ] || { echo "no app at $app"; exit 1; }
  lsof -ti "tcp:$port" -sTCP:LISTEN >/dev/null 2>&1 && { echo "port $port is busy; run '$0 stop' first"; exit 1; }
  rm -rf "$dir"
  mkdir -p "$dir/data" "$dir/workspaces" "$dir/repos/acme-shop"

  # a small repository with a bit of history
  repo="$dir/repos/acme-shop"
  git -C "$repo" init -q -b main
  git -C "$repo" config user.name "Demo"
  git -C "$repo" config user.email "demo@example.com"
  mkdir -p "$repo/src"
  printf '# Acme Shop\n\nA tiny storefront.\n' >"$repo/README.md"
  printf 'body { font-family: system-ui; color: #1a1a1a; background: #fff; }\n' >"$repo/src/styles.css"
  printf 'export function total(items) {\n  return items.reduce((sum, i) => sum + i.price * i.qty, 0)\n}\n' >"$repo/src/cart.js"
  git -C "$repo" add -A && git -C "$repo" commit -q -m "Initial storefront"
  printf 'export const currency = "USD"\n' >"$repo/src/config.js"
  git -C "$repo" add -A && git -C "$repo" commit -q -m "Add config"

  AIDLE_PORT="$port" AIDLE_DATA_DIR="$dir/data" AIDLE_WORKSPACES_DIR="$dir/workspaces" \
    AIDLE_CLAUDE="$here/agent.py" AIDLE_PR_CHECK_SECS=0 \
    nohup "$app/Contents/MacOS/aidle-desktop" >"$dir/app.log" 2>&1 &
  echo $! >"$dir/app.pid"

  for _ in $(seq 60); do
    [ -f "$dir/data/token" ] && curl -sf "http://127.0.0.1:$port/health" >/dev/null && break
    sleep 1
  done
  python3 -I "$here/seed.py" "$port" "$dir/data/token" "$repo"
  echo "Aidle is open on the demo data. Take the screenshots, then run: $0 stop"
  ;;
*)
  echo "usage: $0 start|stop"
  exit 2
  ;;
esac
