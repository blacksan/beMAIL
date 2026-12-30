#!/usr/bin/env bash
# One file for any Linux that has Flatpak. Usage: flatpak.sh BINARY OUT_DIR
# Needs the runtime named below from Flathub, which also brings WebKitGTK and the rest.
set -euo pipefail
binary=$1
out=$(mkdir -p "$2" && cd "$2" && pwd)
here=$(cd "$(dirname "$0")" && pwd)
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$here/../../Cargo.toml" | head -1)
id=io.github.blacksan.bemail
runtime=${FLATPAK_RUNTIME:?such as 50}
flathub=https://dl.flathub.org/repo/flathub.flatpakrepo
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

app=$work/app
flatpak build-init "$app" "$id" org.gnome.Platform org.gnome.Platform "$runtime"
install -Dm755 "$binary" "$app/files/bin/bemail"
install -d "$app/files/share/applications"
sed "s/^Icon=.*/Icon=$id/" "$here/bemail.desktop" > "$app/files/share/applications/$id.desktop"
install -Dm644 "$here/bemail.svg" "$app/files/share/icons/hicolor/scalable/apps/$id.svg"
install -Dm644 "$here/bemail.png" "$app/files/share/icons/hicolor/256x256/apps/$id.png"
sed "s/@VERSION@/$version/; s/@DATE@/$(date -u +%F)/" "$here/$id.metainfo.xml" |
    install -Dm644 /dev/stdin "$app/files/share/metainfo/$id.metainfo.xml"

# Files are only reached through the file dialog; passwords go to the system's keyring.
flatpak build-finish "$app" --command=bemail \
    --share=network --share=ipc \
    --socket=wayland --socket=fallback-x11 --device=dri \
    --talk-name=org.freedesktop.secrets --talk-name=org.freedesktop.Notifications
flatpak build-export "$work/repo" "$app" stable
flatpak build-bundle --runtime-repo="$flathub" "$work/repo" \
    "$out/bemail-$version-linux-$(uname -m).flatpak" "$id" stable
ls -l "$out"
