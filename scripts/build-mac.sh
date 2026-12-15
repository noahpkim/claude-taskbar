#!/bin/sh
# Build the UI and the macOS app. Output: src-tauri/target/release/bundle/macos/claude-taskbar.app
set -e
cd "$(dirname "$0")/.."
npm --prefix ui ci --no-audit --no-fund
npm --prefix ui run build
cd src-tauri
npx --yes '@tauri-apps/cli@2.13.0' build --bundles app
echo "OK: $PWD/target/release/bundle/macos/claude-taskbar.app"
