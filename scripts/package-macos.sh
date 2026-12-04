#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

export MACOSX_DEPLOYMENT_TARGET="12.0"
architectures=()
case "${1:-$(uname -m)}" in
  arm64|aarch64) architectures=(aarch64) ;;
  x86_64) architectures=(x86_64) ;;
  universal) architectures=(aarch64 x86_64) ;;
  *) echo "Usage: $0 [arm64|x86_64|universal]" >&2; exit 1 ;;
esac

binaries=()
for arch in "${architectures[@]}"; do
  target="$arch-apple-darwin"
  cargo build --locked --release --target "$target"
  binaries+=("target/$target/release/filetran")
done

mkdir -p dist
staging="$(mktemp -d "${TMPDIR:-/tmp}/filetran-package.XXXXXX")"
trap 'rm -rf "$staging"' EXIT
app="$staging/FileTran.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp scripts/Info.plist "$app/Contents/Info.plist"
cp assets/NotoSansSC-OFL.txt "$app/Contents/Resources/"
/usr/bin/lipo -create "${binaries[@]}" -output "$app/Contents/MacOS/FileTran"
/usr/bin/codesign --force --sign - "$app"
/usr/bin/codesign --verify --strict "$app"
/usr/bin/ditto -c -k --keepParent "$app" "$staging/FileTran-macOS.zip"
mv -f "$staging/FileTran-macOS.zip" dist/FileTran-macOS.zip
echo "dist/FileTran-macOS.zip"
