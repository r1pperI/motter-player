#!/usr/bin/env bash
# Puts the .dmg for Apple processors into dist/. Usage: bash scripts/package-macos.sh target/release/motter-app
set -euo pipefail
cd "$(dirname "$0")/.."
program="$1"
constant() { sed -n "s/^pub const $1: &str = \"\(.*\)\";/\1/p" crates/core/src/brand.rs; }
name="$(constant NAME)"
file="$(constant FILE_NAME)"
folder="$(constant DATA_DIR)"
version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
app="dist/macos/$name.app"
rm -rf dist/macos
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$program" "$app/Contents/MacOS/$name"
cp emblem/motter.icns "$app/Contents/Resources/icon.icns"
cp THIRD_PARTY_LICENSES.txt "$app/Contents/Resources/"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>$name</string>
  <key>CFBundleDisplayName</key><string>$name</string>
  <key>CFBundleExecutable</key><string>$name</string>
  <key>CFBundleIdentifier</key><string>io.github.$folder</string>
  <key>CFBundleIconFile</key><string>icon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>LSMinimumSystemVersion</key><string>12.0</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.music</string>
  <key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
# Signed for this computer only: there is no paid Apple account.
codesign --force --deep --sign - "$app"
ln -s /Applications dist/macos/Applications
hdiutil create -volname "$name" -srcfolder dist/macos -ov -format UDZO "dist/$file-$version-macos-arm64.dmg"
