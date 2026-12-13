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
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources" "$APP/Contents/Frameworks"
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
# Inline video needs libmpv: ship Homebrew's copy and its libraries inside the
# bundle (src/mpv.rs looks in Contents/Frameworks first). Without it the app
# still runs and asks for `brew install mpv` when a video is played.
MPV=""
for d in /opt/homebrew/lib /usr/local/lib; do
  [ -f "$d/libmpv.2.dylib" ] && MPV="$d/libmpv.2.dylib" && break
done
if [ -n "$MPV" ] && command -v dylibbundler >/dev/null; then
  cp "$MPV" "$APP/Contents/Frameworks/libmpv.2.dylib"
  chmod u+w "$APP/Contents/Frameworks/libmpv.2.dylib"
  dylibbundler -of -b -x "$APP/Contents/Frameworks/libmpv.2.dylib" \
    -d "$APP/Contents/Frameworks/" -p @loader_path/ >/dev/null
  # dylibbundler can add the same rpath twice; current dyld refuses such a
  # library ("duplicate LC_RPATH") and the app would silently fall back to
  # Homebrew's libmpv. Keep one, and give libmpv a bundle-relative id.
  for f in "$APP/Contents/Frameworks/"*.dylib; do
    n=$(otool -l "$f" | grep -c "path @loader_path/ " || true)
    while [ "$n" -gt 1 ]; do
      install_name_tool -delete_rpath @loader_path/ "$f" 2>/dev/null
      n=$((n - 1))
    done
  done
  install_name_tool -id @loader_path/libmpv.2.dylib "$APP/Contents/Frameworks/libmpv.2.dylib" 2>/dev/null
  codesign --force -s - "$APP/Contents/Frameworks/"*.dylib 2>/dev/null
  echo "Bundled libmpv ($(ls "$APP/Contents/Frameworks" | wc -l | tr -d ' ') libraries)."
else
  echo "Not bundling libmpv (needs Homebrew mpv and dylibbundler); the app will use Homebrew's."
fi
codesign --force --deep -s - "$APP" 2>/dev/null || true
echo "Built $APP"
