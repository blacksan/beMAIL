"""The app against real mail servers, in an emulator: python3 e2e.py APK CERTS OUTDIR

APK is the e2e build (the release build plus a way to start the background check). The test authority in
CERTS is installed on the device, which must be one that allows adb root. Needs a running device on adb, and
Dovecot 2.3, the radicale package and the right to listen on port 443 on this computer. The test passwords are made up for each run, and the whole log of the device is searched
for them at the end.
"""
import base64
import email
import json
import pathlib
import re
import secrets
import subprocess
import sys
import tempfile
import time
import traceback
import zlib
import xml.etree.ElementTree as ET
from email.message import EmailMessage
from email.utils import formatdate

import mail_servers as servers_module

APP = "com.bemail.app"
HOST = "10.0.2.2"
ALICE, BOB, CAROL, DAVE = "alice@mail.test", "bob@mail.test", "carol@mail.test", "dave@mail.test"

apk, certs, out = sys.argv[1], sys.argv[2], pathlib.Path(sys.argv[3])
out.mkdir(exist_ok=True)
PASSWORD = "Tk9x" + secrets.token_hex(9)
WRONG = "Wr0ng" + secrets.token_hex(9)


def adb(*args, binary=False, check=True):
    result = subprocess.run(["adb", *args], check=check, capture_output=True, timeout=180)
    return result.stdout if binary else result.stdout.decode(errors="replace")


def shell(command, check=True):
    return adb("shell", command, check=check)


def step(name):
    print(f"--- {name}", flush=True)


def trust_test_authority():
    """Adds it to the authorities a user can install: the engine asks the device's own certificate store."""
    ca = str(pathlib.Path(certs) / "ca.pem")
    name = subprocess.run(["openssl", "x509", "-in", ca, "-noout", "-subject_hash_old"],
                          check=True, capture_output=True, text=True).stdout.split()[0]
    folder = "/data/misc/user/0/cacerts-added"
    adb("root")
    time.sleep(5)
    adb("wait-for-device")
    shell(f"mkdir -p {folder}")
    adb("push", ca, f"{folder}/{name}.0")
    shell(f"chown -R system:system {folder} && chmod 755 {folder} && chmod 644 {folder}/{name}.0 && restorecon -R {folder}")
    adb("unroot")
    time.sleep(5)
    adb("wait-for-device")


def shot(name):
    picture = adb("exec-out", "screencap", "-p", binary=True)
    # Empty while a password can be on screen: such screens refuse pictures.
    if picture:
        (out / f"e2e_{name}.png").write_bytes(picture)


def nodes():
    for _ in range(8):
        shell("rm -f /sdcard/ui.xml; uiautomator dump /sdcard/ui.xml", check=False)
        xml = adb("exec-out", "cat", "/sdcard/ui.xml", check=False)
        if xml.startswith("<?xml"):
            return list(ET.fromstring(xml.encode()).iter("node"))
        time.sleep(2)
    raise AssertionError("no UI dump")


def matches(node, label, exact):
    values = (node.get("text") or "", node.get("content-desc") or "")
    # Buttons of the system are in capitals on some versions.
    return any(v.lower() == label.lower() if exact else label in v for v in values)


def find(label, exact=False):
    return [n for n in nodes() if matches(n, label, exact)]


def expect(label, exact=False, seconds=60):
    end = time.time() + seconds
    while True:
        found = find(label, exact)
        if found:
            return found
        if time.time() > end:
            raise AssertionError(f"'{label}' is not on screen")
        time.sleep(2)


def centre(node):
    x1, y1, x2, y2 = map(int, re.findall(r"\d+", node.get("bounds")))
    return (x1 + x2) // 2, (y1 + y2) // 2


def tap_node(node, pause=2):
    x, y = centre(node)
    shell(f"input tap {x} {y}")
    time.sleep(pause)


def tap(label, exact=False, index=0, pause=2):
    tap_node(expect(label, exact)[index], pause)


def swipe_up():
    hide_keyboard()
    shell("input swipe 540 1500 540 900 300")
    time.sleep(1)


def scroll_to(label, exact=False):
    for _ in range(8):
        found = find(label, exact)
        if found:
            return found
        swipe_up()
    raise AssertionError(f"'{label}' was not found by scrolling")


def hide_keyboard():
    if "mInputShown=true" in shell("dumpsys input_method"):
        shell("input keyevent KEYCODE_BACK")
        time.sleep(1)


def fields(label):
    """The text fields of this name; the label written above a field is not one."""
    return [n for n in nodes() if n.get("content-desc") == label]


def scroll_to_field(label):
    for _ in range(8):
        found = fields(label)
        if found:
            return found
        swipe_up()
    raise AssertionError(f"there is no field '{label}'")


def fill(label, value, index=0):
    """Replaces what a field holds. The value must be free of characters the device's shell would read."""
    hide_keyboard()
    tap_node(scroll_to_field(label)[index], 1)
    shell("input keyevent KEYCODE_MOVE_END " + " ".join(["KEYCODE_DEL"] * 40 + ["KEYCODE_FORWARD_DEL"] * 10))
    shell(f"input text '{value}'")
    time.sleep(1)
    hide_keyboard()


def until(what, test, seconds=90):
    end = time.time() + seconds
    while not test():
        if time.time() > end:
            raise AssertionError(what)
        time.sleep(2)


def mail(subject, to, text, html=None, attachment=None, minutes_ago=0):
    message = EmailMessage()
    message["From"] = f"Carol Example <{CAROL}>"
    message["To"] = to
    message["Subject"] = subject
    message["Date"] = formatdate(time.time() - 60 * minutes_ago, localtime=False)
    message["Message-ID"] = f"<{secrets.token_hex(8)}@mail.test>"
    message.set_content(text)
    if html:
        message.add_alternative(html, subtype="html")
    if attachment:
        message.add_attachment(attachment.encode(), maintype="text", subtype="plain", filename="notes.txt")
    return message.as_bytes()


def account_form(address, password, incoming_port, outgoing_port=servers_module.SMTPS, incoming="Incoming (IMAP)"):
    fill("Email address", address)
    fill("Password", password)
    fill(incoming, HOST)
    fill("Port", str(incoming_port), index=0)
    fill("Outgoing (SMTP)", HOST)
    scroll_to_field("Outgoing (SMTP)")
    ports = fields("Port")
    fill("Port", str(outgoing_port), index=len(ports) - 1)
    tap("Test and connect", pause=3)


def open_message(subject):
    tap(subject, pause=3)


def back():
    tap("Back", exact=True)


def tab(name):
    # The bar is at the bottom: the last of that name.
    tap(name, exact=True, index=-1)


def run(servers):
    dovecot, smtp = servers.dovecot, servers.smtp
    dovecot.deliver(ALICE, mail("Archive me e2e", ALICE, "File this away.", minutes_ago=40))
    dovecot.deliver(ALICE, mail("Attachment e2e", ALICE, "A file for you.", attachment="attached notes", minutes_ago=30))
    dovecot.deliver(ALICE, mail(
        "Newsletter e2e", ALICE, "Plain version",
        html="<html><body style='background:#eeeeee'><table width='100%' bgcolor='#ffffff'><tr><td style='color:#222222;padding:12px'>"
             "<h1>HTMLMARKER heading</h1><script>document.title='x'</script>"
             "<img src='https://tracker.invalid/pixel.png' width='10' height='10'><p>Rich body</p>"
             "<p style='background-color:#fff4ce;color:#000;padding:8px'>A light yellow note</p>"
             "<p><a href='https://example.org' style='background:#1a73e8;color:#ffffff;padding:8px'>A blue button</a></p>"
             "<p style='color:#00bcd4'>A cyan line</p><p style='color:#888'>Small print, <a href='https://example.org'>a link</a></p>"
             "</td></tr></table></body></html>",
        minutes_ago=20))
    dovecot.deliver(ALICE, mail("Plain hello e2e", ALICE, "Hello Alice, this is plain text PLAINMARKER.", minutes_ago=10))
    dovecot.deliver(BOB, mail("Pop hello e2e", BOB, "Hello Bob over POP3.", minutes_ago=5))

    trust_test_authority()
    step("add an IMAP account")
    adb("install", apk)
    shell("logcat -G 16M", check=False)
    adb("logcat", "-c")
    shell(f"am start -W -n {APP}/.MainActivity")
    expect("Welcome to beMAIL")
    shot("welcome")
    tap("Add account", exact=True)
    expect("Where is your mail?")
    scroll_to("Other, IMAP")
    tap("Other, IMAP")
    expect("Email address")
    account_form(ALICE, PASSWORD, servers_module.IMAPS)
    expect("Allow", exact=True, seconds=120)
    shot("notification_permission")
    tap("Allow", exact=True)

    step("see the mail")
    expect("Plain hello e2e", seconds=90)
    shot("inbox")

    step("plain and HTML mail")
    open_message("Plain hello e2e")
    expect("PLAINMARKER")
    shot("plain_message")
    until("the message was not marked read on the server",
          lambda: any("S" in n.partition(":2,")[2] for n in dovecot.find(ALICE, "INBOX", "PLAINMARKER")))
    back()
    open_message("Newsletter e2e")
    expect("Pictures from the internet are not loaded")
    expect("HTMLMARKER")
    shot("html_message")
    shell("cmd uimode night yes")
    time.sleep(3)
    expect("HTMLMARKER")
    shot("html_message_dark")
    tap("More actions", exact=True)
    tap("Original colours", exact=True)
    time.sleep(2)
    shot("html_message_original")
    shell("cmd uimode night no")
    time.sleep(3)
    back()
    open_message("Attachment e2e")
    expect("notes.txt")
    shot("attachment")
    back()

    step("reply")
    open_message("Plain hello e2e")
    tap("to you", pause=1)
    expect("Sent", exact=True)
    shot("people")
    tap("Reply", exact=True, pause=3)
    expect("Subject")
    fill("Message", "REPLYMARKER42")
    shot("compose")
    tap("Send", exact=True)
    until("the reply never reached the SMTP server", lambda: any(b"REPLYMARKER42" in m[2] for m in smtp.messages))
    sender, recipients, raw = next(m for m in smtp.messages if b"REPLYMARKER42" in m[2])
    assert any(CAROL in r for r in recipients), recipients
    assert email.message_from_bytes(raw)["Subject"] == "Re: Plain hello e2e"
    until("the reply was not filed in Sent", lambda: dovecot.find(ALICE, "Sent", "REPLYMARKER42"))
    time.sleep(3)
    back()

    step("recipients are suggested from the mail")
    tap("Compose", exact=True, pause=3)
    tap_node(scroll_to_field("To recipients")[0], 1)
    shell("input text car")
    expect(CAROL, seconds=30)
    shot("suggestions")
    tap(CAROL, pause=3)
    # The chip shows the name; the list is gone, and what was typed with it.
    expect("Carol Example", exact=True)
    assert not find(CAROL) and not find("car", exact=True), "the suggestions stayed"
    shot("suggestion_chosen")
    hide_keyboard()
    tap("Discard draft", exact=True, pause=3)
    expect("All inboxes")

    step("archive")
    open_message("Archive me e2e")
    tap("Archive", exact=True)
    until("not archived on the server", lambda: dovecot.find(ALICE, "Archive", "File this away."))
    until("still in the inbox on the server", lambda: not dovecot.find(ALICE, "INBOX", "File this away."))

    step("a change made offline reaches the server later")
    open_message("Plain hello e2e")
    shell("cmd connectivity airplane-mode enable")
    time.sleep(8)
    tap("Star", exact=True)
    expect("Remove star", exact=True)
    time.sleep(5)
    assert not any("F" in n.partition(":2,")[2] for n in dovecot.find(ALICE, "INBOX", "PLAINMARKER"))
    shot("offline")
    back()
    shell("cmd connectivity airplane-mode disable")
    until("the star never reached the server",
          lambda: any("F" in n.partition(":2,")[2] for n in dovecot.find(ALICE, "INBOX", "PLAINMARKER")), seconds=180)

    step("notification from the background check")
    shell("input keyevent KEYCODE_HOME")
    time.sleep(8)
    dovecot.deliver(ALICE, mail("Notify e2e", ALICE, "Wake up."))
    shell(f"am broadcast -n {APP}/.CheckNow")
    until("no notification", lambda: "Notify e2e" in shell("dumpsys notification --noredact"), seconds=120)
    shell("cmd statusbar expand-notifications")
    time.sleep(3)
    shot("notification")
    shell("cmd statusbar collapse")

    step("kill and restart keeps everything")
    shell(f"am force-stop {APP}")
    time.sleep(2)
    shell(f"am start -W -n {APP}/.MainActivity")
    expect("Plain hello e2e")
    expect("Notify e2e")
    shot("restarted")

    step("wrong password")
    tab("More")
    expect("Add account")
    shot("more")
    tap("Add account")
    scroll_to("Other, IMAP")
    tap("Other, IMAP")
    account_form(CAROL, WRONG, servers_module.IMAPS)
    expect("did not accept")
    shot("wrong_password")

    step("untrusted certificate")
    hide_keyboard()
    for _ in range(4):
        shell("input swipe 540 700 540 1600 200")
    time.sleep(1)
    scroll_to_field("Incoming (IMAP)")
    fill("Port", str(servers_module.UNTRUSTED), index=0)
    tap("Test and connect", pause=3)
    expect("secure connection")
    shot("untrusted_certificate")
    hide_keyboard()
    # The header with its own back button is scrolled away.
    shell("input keyevent KEYCODE_BACK")
    time.sleep(2)

    step("add a POP3 account, though the phone drops the connection half way")
    scroll_to("Other, POP3")
    tap("Other, POP3")
    account_form(BOB, PASSWORD, servers_module.FLAKY, incoming="Incoming (POP3)")
    until("no connection was made", lambda: servers.flaky.count == 1, seconds=20)
    # The system aborts open connections here: "Software caused connection abort (os error 103)".
    shell("cmd connectivity airplane-mode enable")
    time.sleep(2)
    shell("cmd connectivity airplane-mode disable")
    expect("Set up another device", seconds=90)
    assert servers.flaky.count > 1
    shot("two_accounts")
    tab("Inbox")
    expect("Pop hello e2e", seconds=90)
    shot("inbox_two_accounts")
    open_message("Pop hello e2e")
    expect("Hello Bob over POP3.")
    back()
    assert dovecot.find(BOB, "INBOX", "Hello Bob over POP3."), "POP3 mail was removed from the server"


def motion(servers):
    step("scrolling hides the header, scrolling back shows it")
    for n in range(15):
        servers.dovecot.deliver(ALICE, mail(f"Filler {n}", ALICE, "To make the list long.", minutes_ago=90 + n))
    tab("More")
    scroll_to("Check mail now")
    tap("Check mail now", pause=10)
    tab("Inbox")
    expect("Filler 0")
    shell("input swipe 540 1700 540 900 400")
    time.sleep(2)
    assert not find("All inboxes"), "the header did not hide"
    shot("inbox_scrolled")
    for _ in range(3):
        shell("input swipe 540 900 540 1700 400")
        time.sleep(1)
    expect("All inboxes")

    step("pulling down checks for mail, and the indicator goes")
    servers.dovecot.deliver(ALICE, mail("Pulled e2e", ALICE, "Came with a pull."))
    shell("input swipe 540 800 540 1900 500")
    expect("Pulled e2e", seconds=30)
    # The indicator is described only while it shows.
    until("the indicator did not go", lambda: not find("Checking for mail"), seconds=8)
    shot("after_refresh")

    step("the open message is back after the system ends the app")
    open_message("Newsletter e2e")
    expect("HTMLMARKER")
    shell("input keyevent KEYCODE_HOME")
    time.sleep(3)
    shell(f"am kill {APP}")
    time.sleep(2)
    shell(f"am start -W -n {APP}/.MainActivity")
    expect("HTMLMARKER")
    back()

    step("page motion, 25 times slower")
    shell("settings put global animator_duration_scale 25")
    time.sleep(1)
    tap("Plain hello e2e", pause=0.6)
    shot("page_opening")
    time.sleep(7)
    shell("input keyevent KEYCODE_BACK")
    time.sleep(0.6)
    shot("page_closing")
    time.sleep(7)
    shell("settings put global animator_duration_scale 1")
    expect("All inboxes")

    step("a slow back swipe, caught before the finger lifts")
    shell("cmd overlay enable com.android.internal.systemui.navbar.gestural")
    time.sleep(5)
    open_message("Plain hello e2e")
    width, height = map(int, re.findall(r"(\d+)x(\d+)", shell("wm size"))[-1])
    swipe = subprocess.Popen(["adb", "shell", "input", "swipe", "2", str(height // 2), str(width * 2 // 3), str(height // 2), "5000"])
    time.sleep(3)
    shot("page_swiping")
    swipe.wait(timeout=60)
    expect("All inboxes")


def another_device(servers):
    step("the code for another device, read from a picture of the screen")
    tab("More")
    scroll_to("Set up another device")
    tap("Set up another device", pause=4)
    expect("Code with your account settings")
    shot("share_code")
    read = subprocess.run(["zbarimg", "-q", "--raw", str(out / "e2e_share_code.png")], capture_output=True, text=True)
    code = read.stdout.strip()
    assert code.startswith("BEMAIL1:"), f"the code on the screen cannot be read: {code[:20]!r}"

    def unpack(text):
        text = text.partition(":")[2]
        return json.loads(zlib.decompress(base64.urlsafe_b64decode(text + "=" * (-len(text) % 4)), -15))

    wire = unpack(code)
    assert [a["e"] for a in wire["a"]] == [ALICE, BOB], wire
    assert PASSWORD not in json.dumps(wire), "a password is in the code"
    back()

    step("the camera opens to scan")
    tap("Add account")
    scroll_to("Scan a code")
    tap("Scan a code", pause=4)
    tap("While using the app", exact=True, pause=8)
    expect("Hold the camera over the code")
    shot("scan")
    for _ in range(2):
        shell("input keyevent KEYCODE_BACK")
        time.sleep(2)

    step("an account from a scanned code needs only its password")
    servers.dovecot.deliver(DAVE, mail("Dave hello e2e", DAVE, "Hello Dave.", minutes_ago=1))
    dave = dict(wire["a"][0], e=DAVE, n="Dave")
    packer = zlib.compressobj(9, zlib.DEFLATED, -15)
    packed = packer.compress(json.dumps({"a": [wire["a"][0], dave], "s": wire["s"]}).encode()) + packer.flush()
    code = "BEMAIL1:" + base64.urlsafe_b64encode(packed).decode().rstrip("=")
    shell(f"am broadcast -n {APP}/.ScanResult --es code '{code}'")
    expect("1 to add")
    expect("Added", exact=True)
    shot("import")
    tap(DAVE, pause=3)
    fill("Password", PASSWORD)
    tap("Test and connect", pause=3)
    expect("Everything is added", seconds=90)
    shot("import_done")
    tap("Done", exact=True)
    tab("Inbox")
    expect("Dave hello e2e", seconds=90)


def pull_down():
    shell("input swipe 540 1450 540 2100 500")
    time.sleep(2)


def calendar(servers):
    radicale = servers.radicale
    step("an event made on the server appears, on a calendar the app found by itself")
    now = int(time.time())
    radicale.add_event(ALICE, "server-made", "Server event e2e", now + 3600)
    tab("Calendar")
    expect("Today", exact=True)
    pull_down()
    expect("Server event e2e", seconds=90)
    shot("calendar")

    step("an event added in the app reaches the server")
    tap("New event", exact=True, pause=3)
    fill("Title", "AddedE2E")
    shot("event_form")
    tap("Save", exact=True, pause=3)
    until("the new event never reached the server", lambda: radicale.has(ALICE, "SUMMARY:AddedE2E"))

    step("editing it changes it on the server")
    scroll_to("AddedE2E")
    tap("AddedE2E", pause=3)
    shot("event")
    tap("Edit", exact=True, pause=3)
    fill("Title", "EditedE2E")
    tap("Save", exact=True, pause=3)
    until("the change never reached the server", lambda: radicale.has(ALICE, "SUMMARY:EditedE2E"))
    assert not radicale.has(ALICE, "SUMMARY:AddedE2E"), "the old event is still there"
    expect("EditedE2E")

    step("deleting it removes it from the server")
    tap("Delete", exact=True)
    expect("Delete this event?")
    tap("Delete", exact=True, index=-1, pause=3)
    until("still on the server", lambda: not radicale.has(ALICE, "SUMMARY:EditedE2E"))
    assert radicale.has(ALICE, "SUMMARY:Server event e2e"), "another event went too"
    expect("Server event e2e")
    assert not find("EditedE2E"), "the deleted event is still shown"

    step("a reminder notification for an event starting soon")
    # Due in a minute and a half.
    radicale.add_event(ALICE, "soon", "Reminder e2e", int(time.time()) + 15 * 60 + 90, reminder=15)
    pull_down()
    scroll_to("Reminder e2e")
    until("no reminder", lambda: "Reminder e2e" in shell("dumpsys notification --noredact"), seconds=300)
    shell("cmd statusbar expand-notifications")
    time.sleep(3)
    shot("reminder")
    tap("Reminder e2e", pause=3)
    expect("Edit", exact=True)
    shot("reminder_opened")
    back()
    tab("Inbox")


def widget():
    step("the calendar's widget goes on the home screen and shows what is coming")
    tab("More")
    scroll_to("Add to the home screen")
    tap("Add to the home screen", exact=True, pause=4)
    shot("widget_add")
    tap("Add to home screen", exact=True, index=-1, pause=4)
    shell("input keyevent KEYCODE_HOME")
    time.sleep(3)
    shot("widget")
    expect("Reminder e2e")

    step("its + adds an event, and the widget shows it by itself")
    tap("New event", exact=True, pause=3)
    fill("Title", "WidgetE2E")
    tap("Save", exact=True, pause=3)
    shell("input keyevent KEYCODE_HOME")
    time.sleep(5)
    x, y = centre(expect("Reminder e2e")[0])
    for _ in range(5):
        if find("WidgetE2E"):
            break
        shell(f"input swipe {x} {y} {x} {y - 150} 400")
        time.sleep(1)
    shot("widget_updated")

    step("an event on it opens in the app, and its date opens the calendar")
    tap("WidgetE2E", pause=4)
    expect("Edit", exact=True)
    expect("WidgetE2E")
    shell("input keyevent KEYCODE_HOME")
    time.sleep(2)
    tap(shell("date +%A").strip(), exact=True, pause=4)
    expect("Today", exact=True)
    tab("Inbox")


def update():
    step("the app finds, checks and installs its own update")
    server = servers_module.update_server(certs, pathlib.Path(apk).with_name("app-e2e-next.apk"))
    # What the user allows on the system's page the first time.
    shell(f"appops set {APP} REQUEST_INSTALL_PACKAGES allow")
    shell(f"am start -W -n {APP}/.MainActivity")
    tab("Inbox")
    shell(f"am broadcast -n {APP}/.UpdateFrom --es base https://{HOST}:{servers_module.UPDATES}")
    found = expect("beMAIL 99.0.0 is", seconds=60)
    if not find("is ready"):
        # The emulator's network counts as one that costs money.
        tap_node(found[0])
        expect("is ready", seconds=90)
    shot("update_ready")
    tap("is ready", pause=1)
    until("the new version was not installed", lambda: "versionName=99.0.0" in shell(f"dumpsys package {APP}"), seconds=90)
    until("nothing said so", lambda: "beMAIL was updated" in shell("dumpsys notification --noredact"), seconds=60)
    shell(f"am start -W -n {APP}/.MainActivity")
    expect("All inboxes")
    expect("Dave hello e2e")
    shot("updated")
    server.shutdown()


def secrets_must_not_show():
    step("search the log and the app's files for the passwords")
    needles = []
    for password, user in ((PASSWORD, ALICE), (PASSWORD, BOB), (WRONG, CAROL)):
        needles += [password.encode(), base64.b64encode(password.encode()),
                    base64.b64encode(f"\0{user}\0{password}".encode())]
    log = adb("logcat", "-d", "-b", "all", binary=True)
    (out / "logcat.txt").write_bytes(log)
    assert len(log) > 10_000 and APP.encode() in log, "the log was not captured"
    assert not any(n in log for n in needles), "a password is in the device log"
    adb("root", check=False)
    time.sleep(5)
    adb("wait-for-device")
    # The patterns are read from a file, so that no command line holds a password.
    with tempfile.NamedTemporaryFile("w") as patterns:
        patterns.write(PASSWORD + "\n" + WRONG)
        patterns.flush()
        adb("push", patterns.name, "/data/local/tmp/patterns")
    # The search must be able to find something, or finding nothing says nothing.
    assert "status:0" in shell("grep -qF -f /data/local/tmp/patterns /data/local/tmp/patterns; echo status:$?"), "grep does not work"
    found = shell(f"grep -rlF -f /data/local/tmp/patterns /data/data/{APP}; echo status:$?")
    shell("rm /data/local/tmp/patterns")
    assert "status:1" in found, f"a password is stored in clear, or the files could not be read: {found}"
    assert shell(f"ls /data/data/{APP}/no_backup/secrets").strip(), "no encrypted password file"


def main():
    with tempfile.TemporaryDirectory() as temp:
        pathlib.Path(temp).chmod(0o755)
        servers = servers_module.Servers(temp, certs, {ALICE: PASSWORD, BOB: PASSWORD, DAVE: PASSWORD})
        servers.radicale.make_calendar(ALICE)
        try:
            run(servers)
            motion(servers)
            another_device(servers)
            calendar(servers)
            widget()
            update()
            secrets_must_not_show()
            crash = adb("logcat", "-d", "-s", "AndroidRuntime:E")
            assert f"Process: {APP}" not in crash, "the app crashed"
            print("All steps passed")
        except BaseException as error:
            try:
                shot("failure")
                screen = " | ".join(
                    v for n in nodes() for v in (n.get("text"), n.get("content-desc")) if v)[:1500]
            except Exception:
                screen = "(no screen)"
            log = adb("logcat", "-d", "-s", "AndroidRuntime:E", "BeMail:*", check=False)[-2500:]
            server_log = (pathlib.Path(temp) / "dovecot" / "dovecot.log").read_text(errors="replace")[-1200:]
            calendar_log = servers.radicale.log.read_text(errors="replace")[-800:]
            text = f"{error}\n{traceback.format_exc()[-900:]}\nSCREEN: {screen}\n{log}\n{server_log}\n{calendar_log}"
            for value in (PASSWORD, WRONG):
                text = text.replace(value, "<password>")
            text = text.replace("%", "%25").replace("\n", "%0A")
            print(f"::error title=Emulator test::{text}", flush=True)
            raise
        finally:
            servers.stop()


main()
