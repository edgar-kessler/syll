#!/bin/sh
# Builds Syll in release mode and installs it as /Applications/Syll.app (or the path given).
#
# Signing: uses the stable "Syll Code Signing" identity when it is available (keychain created
# from ~/.syll-signing, see docs/releasing.md), so macOS keeps Microphone and Accessibility
# permissions across rebuilds and updates. Without it the app is signed ad hoc.
#
#   scripts/install-macos.sh                 # build + install to /Applications/Syll.app
#   SKIP_BUILD=1 scripts/install-macos.sh    # reuse target/release binaries
set -eu

ROOT=$(cd "$(dirname "$0")/.." && pwd)
DEST=${1:-/Applications/Syll.app}
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' "$ROOT/Cargo.toml" | head -1)
SIGN_DIR="$HOME/.syll-signing"
KEYCHAIN="$HOME/Library/Keychains/syll-signing.keychain-db"
IDENTITY="Syll Code Signing"

if [ "${SKIP_BUILD:-0}" != "1" ]; then
  (cd "$ROOT" && cargo build --release --workspace)
fi

STAGE=$(mktemp -d)
trap 'rm -rf "$STAGE"' EXIT
APP="$STAGE/Syll.app"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$ROOT/target/release/syll" "$ROOT/target/release/syll-engine" "$ROOT/target/release/syll-cli" "$APP/Contents/MacOS/"
cp "$ROOT/app/icons/icon.icns" "$APP/Contents/Resources/AppIcon.icns"
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Syll</string>
  <key>CFBundleDisplayName</key><string>Syll</string>
  <key>CFBundleIdentifier</key><string>de.edgarkessler.syll</string>
  <key>CFBundleVersion</key><string>${VERSION}</string>
  <key>CFBundleShortVersionString</key><string>${VERSION}</string>
  <key>CFBundleExecutable</key><string>syll</string>
  <key>CFBundleIconFile</key><string>AppIcon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>LSMinimumSystemVersion</key><string>13.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSMicrophoneUsageDescription</key><string>Syll needs microphone access to transcribe your speech locally on this Mac.</string>
  <key>NSAppleEventsUsageDescription</key><string>Syll pastes your dictation into the app you are using.</string>
</dict>
</plist>
PLIST

if [ -f "$KEYCHAIN" ] && [ -f "$SIGN_DIR/keychain-password" ]; then
  security unlock-keychain -p "$(cat "$SIGN_DIR/keychain-password")" "$KEYCHAIN"
  # Self-signed certificates aren't trusted, so codesign wants the hash rather than the name.
  HASH=$(security find-identity -p codesigning "$KEYCHAIN" | awk -v id="\"$IDENTITY\"" '$0 ~ id {print $2; exit}')
  codesign --force --deep --keychain "$KEYCHAIN" --sign "${HASH:-$IDENTITY}" "$APP"
  echo "Signed with \"$IDENTITY\"."
else
  codesign --force --deep --sign - "$APP"
  echo "Signed ad hoc (no stable identity found)."
fi
codesign --verify --deep "$APP"

# Quit a running copy (and its engine), then swap the bundle in place.
if pgrep -x syll >/dev/null 2>&1; then
  pkill -x syll >/dev/null 2>&1 || true
  sleep 1
fi
pkill -x syll-engine >/dev/null 2>&1 || true
rm -rf "$DEST"
ditto "$APP" "$DEST"
echo "Installed Syll $VERSION to $DEST"
