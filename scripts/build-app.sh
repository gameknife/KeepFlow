#!/usr/bin/env bash
# Build KeepFlow.app (macOS) or the plain binary (Linux) for this machine.
set -euo pipefail
cd "$(dirname "$0")/.."

if [[ "$(uname)" == Darwin ]]; then
  npx tauri build --bundles app
  ls -d src-tauri/target/release/bundle/macos/*.app
else
  npx tauri build --no-bundle -- --bin keepflow
  ls src-tauri/target/release/keepflow
fi
