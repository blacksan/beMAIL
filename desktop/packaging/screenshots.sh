#!/usr/bin/env bash
# Pictures of the real window with demo mail, for checking by eye. Usage: screenshots.sh BINARY OUT_DIR
set -uo pipefail
binary=$1
out=$(mkdir -p "$2" && cd "$2" && pwd)
data=$(mktemp -d)
windows=false
case "$(uname -s)" in
MINGW* | MSYS*)
    windows=true
    data=$(cygpath -w "$data")
    # The runner's screen is smaller than the window.
    powershell -NoProfile -Command "Set-DisplayResolution -Width 1920 -Height 1080 -Force" || true
    ;;
esac

capture() {
    case "$(uname -s)" in
    Darwin) screencapture -x "$1" ;;
    Linux) import -window root "$1" ;;
    *)
        powershell -NoProfile -Command "Add-Type -AssemblyName System.Windows.Forms,System.Drawing; \
            \$b=[System.Windows.Forms.Screen]::PrimaryScreen.Bounds; \
            \$i=New-Object System.Drawing.Bitmap \$b.Width,\$b.Height; \
            [System.Drawing.Graphics]::FromImage(\$i).CopyFromScreen(0,0,0,0,\$i.Size); \
            \$i.Save('$(cygpath -w "$1")')"
        ;;
    esac
}

shot() {
    name=$1
    shift
    "$binary" --demo --data-dir "$data" "$@" &
    pid=$!
    sleep 12
    capture "$out/$name.png" || echo "::warning::no screenshot $name"
    if $windows; then
        taskkill //F //IM "$(basename "$binary")" >/dev/null 2>&1
    else
        kill "$pid"
    fi
    wait "$pid" 2>/dev/null
}

shot inbox-dark --theme dark
shot inbox-light --theme light
shot html-mail --theme dark --search newsletter
shot phone-dark --theme dark --phone
shot phone-light --theme light --phone
shot editor --theme light "mailto:someone@example.com?subject=Hello&body=A%20first%20line"
ls -l "$out"
