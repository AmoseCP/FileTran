#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

case "$(uname -m)" in
  x86_64) portable_arch=x86_64; deb_arch=amd64 ;;
  aarch64) portable_arch=aarch64; deb_arch=arm64 ;;
  *) echo "Supported Linux architectures: x86_64 and aarch64." >&2; exit 1 ;;
esac
if [[ "$(uname -s)" != Linux ]]; then
  echo "Run this script on Linux, or build using scripts/linux.Dockerfile." >&2
  exit 1
fi

cargo build --locked --release
binary="${CARGO_TARGET_DIR:-target}/release/filetran"
glibc="$( { echo 2.31; objdump -p "$binary" | sed -n 's/.*GLIBC_\([0-9.]*\)$/\1/p'; } | sort -V | tail -1)"
version="$(sed -n 's/^version = "\([^"]*\)"$/\1/p' Cargo.toml)"
name="FileTran-Linux-$portable_arch"
package="filetran_${version}_${deb_arch}.deb"
staging="$(mktemp -d)"
trap 'rm -rf "$staging"' EXIT

install -D -m 755 "$binary" "$staging/$name/filetran"
install -m 644 assets/NotoSansSC-OFL.txt README.md "$staging/$name/"
tar -C "$staging" -czf "$staging/$name.tar.gz" "$name"

deb="$staging/deb"
install -D -m 755 "$binary" "$deb/usr/bin/filetran"
install -D -m 644 scripts/com.filetran.desktop.desktop "$deb/usr/share/applications/com.filetran.desktop.desktop"
install -D -m 644 assets/NotoSansSC-OFL.txt "$deb/usr/share/doc/filetran/NotoSansSC-OFL.txt"
mkdir "$deb/DEBIAN"
cat > "$deb/DEBIAN/control" <<CONTROL
Package: filetran
Version: $version
Architecture: $deb_arch
Maintainer: FileTran maintainers
Section: net
Priority: optional
Depends: libc6 (>= $glibc), libgcc-s1, libegl1, libgl1, libxkbcommon0, libxkbcommon-x11-0, libx11-6, libxcb1, libxcursor1, libxi6, libxrandr2, libwayland-client0, libwayland-cursor0, libwayland-egl1, zenity | xdg-desktop-portal-gtk | xdg-desktop-portal-kde | xdg-desktop-portal-gnome
Description: Transfer files and text between computers and phones
 FileTran pairs a phone browser with the desktop application by scanning
 a QR code. Transfers stay on the local network.
CONTROL
dpkg-deb --root-owner-group --build "$deb" "$staging/$package"

mkdir -p dist
mv -f "$staging/$name.tar.gz" "$staging/$package" dist/
printf '%s\n' "dist/$name.tar.gz" "dist/$package"
