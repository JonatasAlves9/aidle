#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-or-later
# Builds Aidle from the branch of the current worktree and replaces /Applications/Aidle.app.
#   scripts/install-mac.sh               build, quit the app, replace it, open it
#   scripts/install-mac.sh --build-only  build and stop (the app is not touched)
# The build runs while the installed app keeps working; only the swap restarts it.
set -euo pipefail

[ "$(uname)" = "Darwin" ] || { echo "this script is for macOS"; exit 1; }

app_dir="${AIDLE_APP_DIR:-/Applications}"
root="$(git rev-parse --show-toplevel)"
cd "$root"
echo "==> Building $(git rev-parse --abbrev-ref HEAD) @ $(git rev-parse --short HEAD)"

# 1. Build (UI, daemon and the app bundle). `--bundles app` skips the .dmg.
(cd desktop && pnpm install --frozen-lockfile && pnpm exec tauri build --bundles app)

built="$root/desktop/src-tauri/target/release/bundle/macos/Aidle.app"
[ -d "$built" ] || { echo "build finished but $built is missing"; exit 1; }
echo "==> Built $built"
[ "${1:-}" = "--build-only" ] && exit 0

# `pgrep` does not see the app on some Macs, `ps` does. Only the app counts, not its daemon or agents.
running() { ps -axo args= | grep -q '[A]idle\.app/Contents/MacOS/aidle-desktop$'; }

# 2. Quit the running app, politely. Its daemon, and any agent working, keep running.
if running; then
  echo "==> Quitting Aidle"
  osascript -e 'tell application "Aidle" to quit' >/dev/null 2>&1 || true
  for _ in $(seq 30); do
    running || break
    sleep 0.5
  done
  if running; then
    echo "Aidle did not quit. Close it yourself and run this again."
    exit 1
  fi
fi

# 3. Swap. The copy goes next to the target first, so a failed copy leaves the old app in place.
echo "==> Installing to $app_dir/Aidle.app"
rm -rf "$app_dir/Aidle.app.new"
ditto "$built" "$app_dir/Aidle.app.new"
rm -rf "$app_dir/Aidle.app"
mv "$app_dir/Aidle.app.new" "$app_dir/Aidle.app"
xattr -dr com.apple.quarantine "$app_dir/Aidle.app" 2>/dev/null || true

# 4. Open it. The new app replaces the old daemon unless an agent is working; then it waits.
open "$app_dir/Aidle.app"
echo "==> Done. If agents were working, the old daemon stays until they finish; quit and reopen Aidle after that."
