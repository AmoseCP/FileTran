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

identity="${FILETRAN_MACOS_SIGN_IDENTITY:-}"
notary_profile="${FILETRAN_MACOS_NOTARY_PROFILE:-}"
if [[ -n "$identity" && -z "$notary_profile" || -z "$identity" && -n "$notary_profile" ]]; then
  echo "Set both FILETRAN_MACOS_SIGN_IDENTITY and FILETRAN_MACOS_NOTARY_PROFILE for notarization." >&2
  exit 1
fi
if [[ -n "$identity" && "$identity" != "Developer ID Application: "* ]]; then
  echo "FILETRAN_MACOS_SIGN_IDENTITY must be the full name of a Developer ID Application certificate." >&2
  exit 1
fi

binaries=()
for arch in "${architectures[@]}"; do
  target="$arch-apple-darwin"
  cargo build --locked --release --target "$target"
  binaries+=("target/$target/release/filetran")
done

mkdir -p dist
staging="$(mktemp -d "${TMPDIR:-/tmp}/filetran-package.XXXXXX")"
trap 'rm -rf "$staging"' EXIT
image_root="$staging/image"
app="$image_root/FileTran.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp scripts/Info.plist "$app/Contents/Info.plist"
cp assets/FileTran.icns assets/NotoSansSC-OFL.txt "$app/Contents/Resources/"
/usr/bin/lipo -create "${binaries[@]}" -output "$app/Contents/MacOS/FileTran"

notarize() {
  local archive="$1"
  local result="$staging/notary-result.json"
  if ! /usr/bin/xcrun notarytool submit "$archive" --keychain-profile "$notary_profile" \
      --wait --output-format json >"$result" ||
      [[ "$(/usr/bin/plutil -extract status raw "$result")" != Accepted ]]; then
    cat "$result" >&2
    return 1
  fi
}

if [[ -n "$identity" ]]; then
  /usr/bin/codesign --force --sign "$identity" --timestamp --options runtime "$app"
  /usr/bin/ditto -c -k --keepParent "$app" "$staging/notary-app.zip"
  notarize "$staging/notary-app.zip"
  /usr/bin/xcrun stapler staple "$app"
  /usr/bin/xcrun stapler validate "$app"
else
  /usr/bin/codesign --force --sign - "$app"
fi
/usr/bin/codesign --verify --strict "$app"
/usr/bin/ditto -c -k --keepParent "$app" "$staging/FileTran-macOS.zip"
ln -s /Applications "$image_root/Applications"
/usr/bin/hdiutil create -quiet -fs HFS+ -format UDZO -volname FileTran \
  -srcfolder "$image_root" -o "$staging/FileTran-macOS.dmg"
if [[ -n "$identity" ]]; then
  /usr/bin/codesign --sign "$identity" --timestamp --identifier com.filetran.desktop.dmg "$staging/FileTran-macOS.dmg"
  notarize "$staging/FileTran-macOS.dmg"
  /usr/bin/xcrun stapler staple "$staging/FileTran-macOS.dmg"
  /usr/bin/xcrun stapler validate "$staging/FileTran-macOS.dmg"
fi
/usr/bin/hdiutil verify -quiet "$staging/FileTran-macOS.dmg"
mv -f "$staging/FileTran-macOS.zip" "$staging/FileTran-macOS.dmg" dist/
printf '%s\n' dist/FileTran-macOS.zip dist/FileTran-macOS.dmg
