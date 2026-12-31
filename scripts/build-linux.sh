#!/bin/sh
# Builds Drift for Linux into dist: a .deb for Ubuntu 24.04, Debian 13 and later, and a .tar.gz for other systems.
# With `fortress` as its argument it builds Drift Fortress instead.
# Needs Rust, and on Ubuntu or Debian: libwebkitgtk-6.0-dev build-essential pkg-config dpkg-dev
set -eu
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\([^"]*\)".*/\1/p' Cargo.toml | head -1)
arch=$(uname -m)
case "${1:-}" in
    "") features= name=Drift pkg=drift-browser bin=drift id=app.drift.browser icon=drift about="A small, quiet web browser" ;;
    fortress) version=$(sed -n '/^\[package.metadata.fortress\]/,$s/^version = "\([^"]*\)".*/\1/p' Cargo.toml | head -1)
        features="--features fortress" name="Drift Fortress" pkg=drift-fortress bin=drift-fortress id=app.drift.fortress icon=drift-fortress about="A web browser that keeps to itself" ;;
    *) echo "Usage: $0 [fortress]" >&2; exit 2 ;;
esac
title=$(echo "$name" | tr ' ' -)
# Drift may not be handed on without these, so there is no build without them.
for file in LICENSE THIRD-PARTY-NOTICES.md; do [ -f "$file" ] || { echo "$file is missing" >&2; exit 1; }; done

# The compiler writes the paths of its sources into the program, and with them the name of whoever built it.
RUSTFLAGS="--remap-path-prefix=$HOME=~" cargo build --release --locked $features
built=${CARGO_TARGET_DIR:-target}/release/drift
if [ "$HOME" != / ] && grep -qaF "$HOME/" "$built"; then echo "The program contains the path of your home folder" >&2; exit 1; fi

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
root=$work/$pkg
install -Dm755 "$built" "$root/usr/bin/$bin"
mkdir -p "$root/usr/share/applications"
sed -e "s/^Name=.*/Name=$name/" -e "s/^Comment=.*/Comment=$about/" -e "s/^Exec=drift /Exec=$bin /" -e "s/app\.drift\.browser/$id/" scripts/drift.desktop > "$root/usr/share/applications/$id.desktop"
chmod 644 "$root/usr/share/applications/$id.desktop"
install -Dm644 "assets/$icon.png" "$root/usr/share/icons/hicolor/512x512/apps/$id.png"
install -Dm644 LICENSE "$root/usr/share/doc/$pkg/copyright"
install -Dm644 THIRD-PARTY-NOTICES.md "$root/usr/share/doc/$pkg/THIRD-PARTY-NOTICES.md"

mkdir -p dist
tarball=dist/$title-$version-linux-$arch.tar.gz
tar -C "$root" --owner=0 --group=0 --transform "s,^usr,$title-$version," -czf "$tarball" usr
echo "Built $tarball"

if command -v dpkg-shlibdeps >/dev/null; then
    mkdir -p "$work/debian" "$root/DEBIAN"
    printf 'Source: %s\n\nPackage: %s\nArchitecture: any\n' $pkg $pkg > "$work/debian/control"
    needs=$(cd "$work" && dpkg-shlibdeps -O "$pkg/usr/bin/$bin" 2>/dev/null | sed -n 's/^shlibs:Depends=//p')
    [ -n "$needs" ] || { echo "The libraries Drift needs couldn't be worked out" >&2; exit 1; }
    cat > "$root/DEBIAN/control" <<END
Package: $pkg
Version: $version
Architecture: $(dpkg --print-architecture)
Maintainer: Drift contributors <drift@localhost>
Section: web
Priority: optional
Depends: $needs
Recommends: gstreamer1.0-plugins-good, gstreamer1.0-libav, xdg-desktop-portal
Provides: www-browser
Description: $about
 Tabs sit in a column at the side, and the page gets the rest.
 Drift uses WebKitGTK, which the system keeps up to date.
END
    deb=dist/$title-$version-linux-$(dpkg --print-architecture).deb
    dpkg-deb --build --root-owner-group "$root" "$deb" >/dev/null
    echo "Built $deb"
fi
