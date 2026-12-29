#!/bin/sh
# Builds Drift for Linux into dist: a .deb for Ubuntu 24.04, Debian 13 and later, and a .tar.gz for other systems.
# Needs Rust, and on Ubuntu or Debian: libwebkitgtk-6.0-dev build-essential pkg-config dpkg-dev
set -eu
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
arch=$(uname -m)
# Drift may not be handed on without these, so there is no build without them.
for file in LICENSE THIRD-PARTY-NOTICES.md; do [ -f "$file" ] || { echo "$file is missing" >&2; exit 1; }; done

# The compiler writes the paths of its sources into the program, and with them the name of whoever built it.
RUSTFLAGS="--remap-path-prefix=$HOME=~" cargo build --release --locked
built=${CARGO_TARGET_DIR:-target}/release/drift
if [ "$HOME" != / ] && grep -qaF "$HOME/" "$built"; then echo "The program contains the path of your home folder" >&2; exit 1; fi

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
root=$work/drift-browser
install -Dm755 "$built" "$root/usr/bin/drift"
install -Dm644 scripts/drift.desktop "$root/usr/share/applications/app.drift.browser.desktop"
install -Dm644 assets/drift.png "$root/usr/share/icons/hicolor/512x512/apps/app.drift.browser.png"
install -Dm644 LICENSE "$root/usr/share/doc/drift-browser/copyright"
install -Dm644 THIRD-PARTY-NOTICES.md "$root/usr/share/doc/drift-browser/THIRD-PARTY-NOTICES.md"

mkdir -p dist
tarball=dist/Drift-$version-linux-$arch.tar.gz
tar -C "$root" --owner=0 --group=0 --transform "s,^usr,Drift-$version," -czf "$tarball" usr
echo "Built $tarball"

if command -v dpkg-shlibdeps >/dev/null; then
    mkdir -p "$work/debian" "$root/DEBIAN"
    printf 'Source: drift-browser\n\nPackage: drift-browser\nArchitecture: any\n' > "$work/debian/control"
    needs=$(cd "$work" && dpkg-shlibdeps -O drift-browser/usr/bin/drift 2>/dev/null | sed -n 's/^shlibs:Depends=//p')
    [ -n "$needs" ] || { echo "The libraries Drift needs couldn't be worked out" >&2; exit 1; }
    cat > "$root/DEBIAN/control" <<END
Package: drift-browser
Version: $version
Architecture: $(dpkg --print-architecture)
Maintainer: Drift contributors <drift@localhost>
Section: web
Priority: optional
Depends: $needs
Recommends: gstreamer1.0-plugins-good, gstreamer1.0-libav, xdg-desktop-portal
Provides: www-browser
Description: A small, quiet web browser
 Tabs sit in a column at the side, and the page gets the rest.
 Drift uses WebKitGTK, which the system keeps up to date.
END
    deb=dist/Drift-$version-linux-$(dpkg --print-architecture).deb
    dpkg-deb --build --root-owner-group "$root" "$deb" >/dev/null
    echo "Built $deb"
fi
