#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --locked --release
target="${CARGO_TARGET_DIR:-target}/release"
bundle="dist/StarEnvoy.app"
icons="$target/StarEnvoy.iconset"
mkdir -p "$bundle/Contents/MacOS" "$bundle/Contents/Resources" "$icons"
for n in 16 32 128 256 512; do
  sips -z "$n" "$n" assets/app-icon.png --out "$icons/icon_${n}x${n}.png" >/dev/null
  sips -z "$((n*2))" "$((n*2))" assets/app-icon.png --out "$icons/icon_${n}x${n}@2x.png" >/dev/null
done
iconutil -c icns "$icons" -o "$bundle/Contents/Resources/StarEnvoy.icns"
install -m 0755 "$target/starenvoy" "$bundle/Contents/MacOS/starenvoy"
version="$(awk -F '"' '/^version = / {print $2; exit}' Cargo.toml)"
cat > "$bundle/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>StarEnvoy</string>
<key>CFBundleDisplayName</key><string>星使</string>
<key>CFBundleIdentifier</key><string>com.stardreamfly.starenvoy</string>
<key>CFBundleExecutable</key><string>starenvoy</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleIconFile</key><string>StarEnvoy.icns</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>CFBundleVersion</key><string>$version</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
plutil -lint "$bundle/Contents/Info.plist"
codesign --force --sign - "$bundle"
codesign --verify --strict "$bundle"
ditto -c -k --keepParent "$bundle" "dist/StarEnvoy-macOS-$(uname -m).zip"
echo "$bundle"
