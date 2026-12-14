#!/usr/bin/env bash
# Git Cano (GPUI shell) — macOS .app + .dmg bundle (arm64 host assumed).
# Written for the Phase 8 pipeline; verified on a Mac only when one is handy
# (docs/gpui.md risk #8). Run from the repo root on macOS:
#   bash gpui/scripts/build-mac.sh
set -euo pipefail

cd "$(dirname "$0")/../.."

VERSION="$(grep -m1 '^version' gpui/crates/cano-app/Cargo.toml | sed 's/version = "\(.*\)"/\1/')"
echo "Building Git Cano $VERSION (.app + .dmg)..."

cargo build --release -j 4 --manifest-path gpui/Cargo.toml -p cano-app

APP="gpui/release/Git Cano.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "${CARGO_TARGET_DIR:-gpui/target}/release/git-cano" "$APP/Contents/MacOS/git-cano"
cp build/icons/cano.icns "$APP/Contents/Resources/cano.icns"
chmod +x "$APP/Contents/MacOS/git-cano"

cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key>
    <string>Git Cano</string>
    <key>CFBundleDisplayName</key>
    <string>Git Cano</string>
    <key>CFBundleIdentifier</key>
    <string>com.jutipong.git-cano</string>
    <key>CFBundleVersion</key>
    <string>${VERSION}</string>
    <key>CFBundleShortVersionString</key>
    <string>${VERSION}</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleIconFile</key>
    <string>cano.icns</string>
    <key>LSMinimumSystemVersion</key>
    <string>11.0</string>
    <key>NSHighResolutionCapable</key>
    <true/>
</dict>
</plist>
PLIST

DMG="gpui/release/git-cano-${VERSION}.dmg"
rm -f "$DMG"
hdiutil create -volname "Git Cano" -srcfolder "$APP" -ov -format UDZO "$DMG"
echo "Done: $DMG"
