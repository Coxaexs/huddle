#!/bin/sh
# Builds "Hoffle GPUI.app" next to the release binary, signed ad hoc so macOS remembers the
# microphone permission. Usage: scripts/bundle-macos.sh [--debug]
set -eu
cd "$(dirname "$0")/.."

profile=release
[ "${1:-}" = "--debug" ] && profile=debug
if [ -z "${NO_BUILD:-}" ]; then if [ "$profile" = release ]; then cargo build --release; else cargo build; fi; fi

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
app="target/$profile/Hoffle GPUI.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "target/$profile/hoffle-lite" "$app/Contents/MacOS/Hoffle GPUI"
cp resources/icon.icns "$app/Contents/Resources/icon.icns"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Hoffle GPUI</string>
  <key>CFBundleDisplayName</key><string>Hoffle GPUI</string>
  <key>CFBundleIdentifier</key><string>online.hoffle.gpui</string>
  <key>CFBundleExecutable</key><string>Hoffle GPUI</string>
  <key>CFBundleIconFile</key><string>icon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>LSMinimumSystemVersion</key><string>12.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSCameraUsageDescription</key><string>Hoffle uses the camera when you turn it on in a voice room or a call.</string>
  <key>NSScreenCaptureUsageDescription</key><string>Hoffle shares your screen or a window when you start sharing in a voice room or a call.</string>
  <key>NSSpeechRecognitionUsageDescription</key><string>Hoffle turns your speech into captions for the room when you choose Caption my voice. Apple does the recognition.</string>
  <key>NSMicrophoneUsageDescription</key><string>Hoffle uses the microphone when you join a voice room or record a voice message.</string>
</dict>
</plist>
PLIST
# Ad-hoc signatures change with every build, and macOS ties privacy permissions
# (microphone, camera, screen, speech, input monitoring) to the signature. An
# explicit requirement on the bundle id keeps them across rebuilds.
codesign --force --deep --sign - -r='designated => identifier "online.hoffle.gpui"' "$app"
echo "$app"
