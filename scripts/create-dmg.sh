#!/usr/bin/env bash
# Manual DMG creation for QuickBuds macOS build
# Usage: ./scripts/create-dmg.sh <version> <arch>
# Example: ./scripts/create-dmg.sh 6.4.2 aarch64

set -euo pipefail

VERSION="$1"
ARCH="$2"
APP_NAME="QuickBuds"
# Correct relative path from scripts folder
APP_BUNDLE="../desktop-tauri/target/release/bundle/macos/${APP_NAME}.app"
DMG_DIR="../desktop-tauri/target/release/bundle/dmg"
DMG_NAME="${APP_NAME}_${VERSION}_${ARCH}.dmg"

if [[ ! -d "$APP_BUNDLE" ]]; then
  echo "Error: App bundle not found at $APP_BUNDLE"
  exit 1
fi

mkdir -p "$DMG_DIR"

echo "Creating DMG $DMG_DIR/$DMG_NAME ..."
# Create a read‑only compressed DMG
hdiutil create -volname "$APP_NAME" -srcfolder "$APP_BUNDLE" -ov -format UDZO "$DMG_DIR/$DMG_NAME"

echo "DMG created successfully."
