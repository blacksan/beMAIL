"""The very APK that is published starts and can add an account (e2e.py tests the rest): python3 smoke.py APK OUTDIR. Needs a running device on adb."""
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
    assert find("demo") is None, "there is demo mail"
    tap("Add account")
    expect("Where is your mail?")
    shot("providers")
    for _ in range(5):
        if find("Other, IMAP") is not None:
            break
        adb("shell", "input", "swipe", "540", "1500", "540", "900", "300")
        time.sleep(1)
    tap("Other, IMAP")
    # No picture: the form refuses them, as it holds a password.
    expect("Email address")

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
