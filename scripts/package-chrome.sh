#!/bin/bash
# Build the independent, read-only Chrome Web Store edition.
set -euo pipefail
cd "$(dirname "$0")/.."
out="$PWD/dist/chrome"
mkdir -p "$out"
files=(manifest.json panel.html panel.css panel.js worker.js jobs.js 16.png 32.png 48.png 128.png)
cd store/chrome/extension
version=$(node -p 'require("./manifest.json").version')
package="$out/StarEnvoy-Chrome-$version.zip"
for name in panel.js worker.js jobs.js; do node --input-type=module --check < "$name"; done
rm -f "$package"
zip -qX "$package" "${files[@]}"
unzip -tq "$package"
echo "$package"
