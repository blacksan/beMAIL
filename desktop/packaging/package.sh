#!/usr/bin/env bash
# Packs a built binary for the system this runs on. Usage: package.sh BINARY OUT_DIR
set -euo pipefail
binary=$1
out=$(mkdir -p "$2" && cd "$2" && pwd)
here=$(cd "$(dirname "$0")" && pwd)
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$here/../../Cargo.toml" | head -1)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

case "$(uname -s)" in
Linux)
    arch=$(uname -m)
    root=$work/deb
    install -Dm755 "$binary" "$root/usr/bin/bemail"
    install -Dm644 "$here/bemail.desktop" "$root/usr/share/applications/bemail.desktop"
    install -Dm644 "$here/bemail.svg" "$root/usr/share/icons/hicolor/scalable/apps/bemail.svg"
    install -Dm644 "$here/bemail.png" "$root/usr/share/pixmaps/bemail.png"

    # The same tree as a plain archive.
    mkdir -p "$work/tar"
    cp -r "$root/usr" "$work/tar/bemail-$version"
    tar -C "$work/tar" -czf "$out/bemail-$version-linux-$arch.tar.gz" "bemail-$version"

    mkdir -p "$root/DEBIAN"
    cat > "$root/DEBIAN/control" <<CONTROL
Package: bemail
Version: $version
Architecture: $(dpkg --print-architecture)
Maintainer: beMAIL <noreply@users.noreply.github.com>
Section: mail
Priority: optional
Depends: libwebkit2gtk-4.1-0, libxkbcommon0, libxkbcommon-x11-0, libx11-xcb1, libfontconfig1, libvulkan1
Recommends: mesa-vulkan-drivers, gnome-keyring | kwalletmanager
Description: beMAIL email app
 Reads and writes email.
CONTROL
    dpkg-deb --root-owner-group --build "$root" "$out/bemail_${version}_$(dpkg --print-architecture).deb"
    ;;
Darwin)
    app=$work/dmg/beMAIL.app
    mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
    cp "$binary" "$app/Contents/MacOS/bemail"
    cp "$here/bemail.icns" "$app/Contents/Resources/bemail.icns"
    sed "s/@VERSION@/$version/" "$here/Info.plist" > "$app/Contents/Info.plist"
    plutil -lint "$app/Contents/Info.plist"
    # No developer certificate: an ad-hoc signature only keeps the bundle consistent.
    codesign --force --sign - "$app"
    ln -s /Applications "$work/dmg/Applications"
    hdiutil create -quiet -volname beMAIL -srcfolder "$work/dmg" -ov -format UDZO \
        "$out/bemail-$version-macos-$(uname -m).dmg"
    ;;
MINGW* | MSYS*)
    mkdir -p "$work/beMAIL"
    cp "$binary" "$work/beMAIL/bemail.exe"
    zip="$out/bemail-$version-windows-x86_64.zip"
    powershell -NoProfile -Command \
        "Compress-Archive -Force -Path '$(cygpath -w "$work/beMAIL")' -DestinationPath '$(cygpath -w "$zip")'"
    ;;
*)
    echo "unknown system" >&2
    exit 1
    ;;
esac
ls -l "$out"
