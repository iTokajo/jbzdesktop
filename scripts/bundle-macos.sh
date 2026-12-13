#!/bin/sh
# Wraps the release binary in a macOS .app bundle (ad-hoc signed).
# Pass --universal for an Apple Silicon + Intel binary (needs both rustup targets).
set -e
cd "$(dirname "$0")/.."
V=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
if [ "$1" = "--universal" ]; then
  rustup target add aarch64-apple-darwin x86_64-apple-darwin >/dev/null
  cargo build --release --target aarch64-apple-darwin
  cargo build --release --target x86_64-apple-darwin
  mkdir -p target/release
  lipo -create -output target/release/jbzdesktop \
    target/aarch64-apple-darwin/release/jbzdesktop target/x86_64-apple-darwin/release/jbzdesktop
else
  cargo build --release
fi
APP="target/release/jbzdesktop.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp assets/icon/icon.icns "$APP/Contents/Resources/icon.icns"
cp target/release/jbzdesktop "$APP/Contents/MacOS/jbzdesktop"
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>jbzdesktop</string>
  <key>CFBundleDisplayName</key><string>jbzdesktop</string>
  <key>CFBundleIdentifier</key><string>dev.jbzdesktop</string>
  <key>CFBundleExecutable</key><string>jbzdesktop</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleIconFile</key><string>icon</string>
  <key>CFBundleShortVersionString</key><string>$V</string>
  <key>CFBundleVersion</key><string>$V</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
codesign --force --deep -s - "$APP" 2>/dev/null || true
echo "Built $APP"
