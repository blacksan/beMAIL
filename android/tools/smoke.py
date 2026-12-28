"""Emulator smoke test of the release APK: python3 smoke.py APK OUTDIR. Needs a running device on adb."""
import pathlib, re, subprocess, sys, time
import xml.etree.ElementTree as ET

APP = "com.bemail.app"
apk, out = sys.argv[1], pathlib.Path(sys.argv[2])
out.mkdir(exist_ok=True)

def adb(*args, binary=False):
    result = subprocess.run(["adb", *args], check=True, capture_output=True, timeout=180)
    return result.stdout if binary else result.stdout.decode(errors="replace")

def shot(name):
    (out / f"device_{name}.png").write_bytes(adb("exec-out", "screencap", "-p", binary=True))

def nodes():
    for _ in range(8):
        # The dump tool itself can crash while a screen changes: remove the last dump so that it is not read again.
        adb("shell", "rm -f /sdcard/ui.xml; uiautomator dump /sdcard/ui.xml || true")
        xml = adb("exec-out", "cat /sdcard/ui.xml 2>/dev/null || true")
        if xml.startswith("<?xml"):
            return list(ET.fromstring(xml.encode()).iter("node"))
        time.sleep(2)
    raise SystemExit("no UI dump")

def find(label):
    for node in nodes():
        if label in (node.get("text") or "") or label in (node.get("content-desc") or ""):
            return node
    return None

def expect(label):
    for _ in range(10):
        node = find(label)
        if node is not None:
            return node
        time.sleep(2)
    shot("failure")
    raise SystemExit(f"'{label}' is not on screen")

def tap(label):
    x1, y1, x2, y2 = map(int, re.findall(r"\d+", expect(label).get("bounds")))
    adb("shell", "input", "tap", str((x1 + x2) // 2), str((y1 + y2) // 2))
    time.sleep(3)

def run():
    adb("install", apk)
    adb("logcat", "-c")
    adb("shell", "am", "start", "-W", "-n", f"{APP}/.MainActivity")
    expect("Welcome to beMAIL")
    time.sleep(3)
    shot("welcome")
    tap("Look around with demo mail")
    expect("All inboxes")
    time.sleep(3)
    shot("inbox")
    adb("shell", "input", "swipe", "540", "1700", "540", "900", "400")
    time.sleep(2)
    shot("inbox_scrolled")
    adb("shell", "input", "swipe", "540", "900", "540", "1700", "400")
    time.sleep(1)
    adb("shell", "input", "swipe", "540", "900", "540", "1700", "400")
    time.sleep(2)
    expect("All inboxes")
    adb("shell", "input", "swipe", "540", "1500", "540", "1100", "600")
    time.sleep(2)
    tap("Receipt for trip 4471")
    time.sleep(3)
    shot("html_message")
    # Kill the process in the background: coming back must restore the open message.
    adb("shell", "input", "keyevent", "KEYCODE_HOME")
    time.sleep(2)
    adb("shell", "am", "kill", APP)
    time.sleep(2)
    adb("shell", "am", "start", "-W", "-n", f"{APP}/.MainActivity")
    expect("Old mailbox")
    shot("restored")
    tap("Reply")
    expect("Subject")
    shot("reply")
    tap("Close and keep draft")
    tap("Back")
    tap("Compose")
    expect("New message")
    shot("compose")
    tap("Close and keep draft")
    # Page motion, ten times slower: catch it half way in both directions.
    expect("All inboxes")
    adb("shell", "settings", "put", "global", "animator_duration_scale", "10")
    time.sleep(1)
    tap("Venue photos for Saturday")
    time.sleep(0.6)
    shot("page_opening")
    time.sleep(7)
    adb("shell", "input", "keyevent", "KEYCODE_BACK")
    time.sleep(0.6)
    shot("page_closing")
    time.sleep(7)
    adb("shell", "settings", "put", "global", "animator_duration_scale", "1")
    expect("All inboxes")
    # A slow back swipe, caught before the finger lifts.
    adb("shell", "cmd", "overlay", "enable", "com.android.internal.systemui.navbar.gestural")
    time.sleep(5)
    tap("Venue photos for Saturday")
    time.sleep(2)
    width, height = map(int, re.findall(r"(\d+)x(\d+)", adb("shell", "wm", "size"))[-1])
    swipe = subprocess.Popen(["adb", "shell", "input", "swipe", "2", str(height // 2), str(width * 2 // 3), str(height // 2), "5000"])
    time.sleep(3)
    shot("page_swiping")
    swipe.wait(timeout=60)
    expect("All inboxes")

try:
    run()
    crash = adb("logcat", "-d", "-s", "AndroidRuntime:E")
    if f"Process: {APP}" in crash:
        raise SystemExit("the app crashed")
except BaseException as error:
    log = subprocess.run(["adb", "logcat", "-d", "-s", "AndroidRuntime:E"], capture_output=True).stdout.decode(errors="replace")
    text = f"{error}\n{log[-3000:]}".replace("%", "%25").replace("\n", "%0A")
    print(f"::error title=Smoke test::{text}")
    raise
