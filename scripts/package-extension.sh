#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
dest="${1:-dist/StarEnvoy-Extension}"
mkdir -p "$dest"
cp extension/{manifest.json,worker.js,popup.html,popup.css,popup.js} src/{page,yupao}.js "$dest/"
cp assets/logo.png "$dest/icon.png"
