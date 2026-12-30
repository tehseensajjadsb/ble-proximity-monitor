#!/bin/sh
# Builds the installers without this computer's folder names, which would
# otherwise give away the account name to anyone who looks inside the app.
set -e
cd "$(dirname "$0")/.."
# The later rule wins, so the home folder comes first.
export RUSTFLAGS="--remap-path-prefix=$HOME=/home --remap-path-prefix=$PWD=/app"
export CFLAGS="-ffile-prefix-map=$HOME=/home"
# Arguments go to tauri build, for example: --target universal-apple-darwin
npm run tauri build -- "$@"

app="$(ls -d src-tauri/target/release/bundle/macos/*.app src-tauri/target/*/release/bundle/macos/*.app 2>/dev/null || true)"
if [ -n "$app" ] && echo "$app" | tr '\n' '\0' | xargs -0 grep -rqF "$HOME"; then
  echo "The home folder is still named inside $app" >&2
  exit 1
fi
