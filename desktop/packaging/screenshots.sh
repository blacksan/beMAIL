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
shot html-mail-light --theme light --search newsletter
shot html-styled-dark --theme dark --search "style blocks"
shot html-styled-light --theme light --search "style blocks"
shot html-original --theme dark --search "style blocks" --show original-colours
shot html-menu --theme dark --search "20-1187" --show mail-menu
shot html-plain-light --theme light --search "20-1187"
shot phone-dark --theme dark --phone
shot phone-light --theme light --phone
shot calendar-dark --theme dark --show calendar
shot calendar-light --theme light --show calendar
shot calendar-week --theme dark --show week
shot calendar-conflict --theme light --show calendar --demo-conflict
shot event-dark --theme dark --show event
shot event-light --theme light --show event
shot event-form-dark --theme dark --show event-form
shot event-form-light --theme light --show event-form
shot calendars --theme light --show calendars
shot suggestions-dark --theme dark --show suggestions
shot suggestions-light --theme light --show suggestions
shot editor --theme light "mailto:someone@example.com?subject=Hello&body=A%20first%20line"
ls -l "$out"
