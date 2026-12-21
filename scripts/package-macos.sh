#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --locked --release
target="${CARGO_TARGET_DIR:-target}/release"
out="${STARENVOY_DIST_DIR:-dist}"
bundle="$out/StarEnvoy.app"
icons="$target/StarEnvoy.iconset"
mkdir -p "$bundle/Contents/MacOS" "$bundle/Contents/Resources" "$icons"
render_icon_size() {
  local size="$1" output="$2" source="assets/app-icon.png"
  if (( size <= 32 )); then source="assets/logo.png"; fi
  sips -z "$size" "$size" "$source" --out "$output" >/dev/null
}
for n in 16 32 128 256 512; do
  render_icon_size "$n" "$icons/icon_${n}x${n}.png"
  render_icon_size "$((n*2))" "$icons/icon_${n}x${n}@2x.png"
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
./scripts/package-extension.sh "$out/StarEnvoy-Extension"
archive="StarEnvoy-macOS-$(uname -m).zip"
(
  cd "$out"
  zip -q -r "$archive.tmp.zip" StarEnvoy.app StarEnvoy-Extension -x '*.DS_Store' '*/_metadata/*'
  mv "$archive.tmp.zip" "$archive"
)
echo "$bundle"
