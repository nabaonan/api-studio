#!/usr/bin/env bash
# Build the macOS app bundle, a universal .dmg for sharing and a .zip.
#
# Usage: scripts/package-macos.sh <version> [binary] [output-dir] [arch]
set -euo pipefail

VERSION="${1:?usage: package-macos.sh <version> [binary] [output-dir] [arch]}"
BINARY="${2:-target/release/apifox-studio}"
OUT_DIR="${3:-dist}"
ARCH="${4:-universal}"

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

if [[ ! -x "$BINARY" ]]; then
  echo "package-macos: no executable at $BINARY" >&2
  exit 1
fi

APP_NAME="RustAPI Studio"
APP="$ROOT/build/macos/$APP_NAME.app"
STAGE="$ROOT/build/macos/dmg"
rm -rf "$ROOT/build/macos"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources" "$OUT_DIR"

cp "$BINARY" "$APP/Contents/MacOS/$APP_NAME"
chmod +x "$APP/Contents/MacOS/$APP_NAME"
if [[ -f Assets/AppIcon.icns ]]; then
  cp Assets/AppIcon.icns "$APP/Contents/Resources/AppIcon.icns"
fi

# CFBundleVersion must be a monotonically increasing integer.
BUILD_NUMBER="${GITHUB_RUN_NUMBER:-1}"

cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key><string>zh_CN</string>
  <key>CFBundleDisplayName</key><string>$APP_NAME</string>
  <key>CFBundleName</key><string>$APP_NAME</string>
  <key>CFBundleExecutable</key><string>$APP_NAME</string>
  <key>CFBundleIdentifier</key><string>com.example.rustapi-studio</string>
  <key>CFBundleIconFile</key><string>AppIcon</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleVersion</key><string>$BUILD_NUMBER</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.developer-tools</string>
  <key>LSMinimumSystemVersion</key><string>14.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSSupportsAutomaticGraphicsSwitching</key><true/>
  <key>NSHumanReadableCopyright</key><string>RustAPI Studio</string>
</dict>
</plist>
PLIST

# Ad-hoc signing is enough for a locally built, unnotarized app. Without it
# Apple Silicon refuses to start an unsigned bundle.
if command -v codesign >/dev/null 2>&1; then
  codesign --force --deep --sign - "$APP" >/dev/null 2>&1 || true
fi
# Extended attributes (quarantine, Finder info) turn into AppleDouble `._*`
# files inside the zip; drop them so the download unpacks cleanly.
xattr -cr "$APP" 2>/dev/null || true

mkdir -p "$STAGE"
cp -R "$APP" "$STAGE/"
ln -s /Applications "$STAGE/Applications"

DMG="$OUT_DIR/RustAPI-Studio-$VERSION-macOS-$ARCH.dmg"
ZIP="$OUT_DIR/RustAPI-Studio-$VERSION-macOS-$ARCH.zip"

rm -f "$DMG" "$ZIP"
# The dmg is the nicest download, but a sandboxed or headless macOS may not
# allow attaching a disk image. The zip is always produced, so packaging and
# the release still work there.
if hdiutil create \
  -volname "$APP_NAME" \
  -srcfolder "$STAGE" \
  -ov -format UDZO \
  "$DMG" >/dev/null 2>&1; then
  echo "package-macos: wrote $DMG"
else
  rm -f "$DMG"
  echo "package-macos: warning: this machine cannot create a dmg; keeping the zip" >&2
fi
ditto -c -k --norsrc --noextattr --keepParent "$APP" "$ZIP"

echo "package-macos: wrote $ZIP"
