"""Real mail servers for the emulator test: Dovecot (IMAP and POP3), a small SMTP server that keeps what it is sent,
a server with a certificate nobody trusts, and Radicale for the calendar. All listen on this computer, which an emulator reaches at 10.0.2.2.

  python3 mail_servers.py certs DIR   makes the throwaway certificate authority and the server certificate
"""
import base64
import getpass
import hashlib
import http.client
import http.server
import json
import grp
import os
import pathlib
import socket
import socketserver
import ssl
import subprocess
import sys
import threading
import time

IMAPS, POP3S, SMTPS, UNTRUSTED, FLAKY, UPDATES = 10993, 10995, 10465, 11993, 12995, 10443
# Where the app looks by itself. Binding it without root needs net.ipv4.ip_unprivileged_port_start set to 443 or less.
CALDAV = int(os.environ.get("CALDAV_PORT", "443"))


def openssl(*args):
    subprocess.run(["openssl", *args], check=True, capture_output=True)


def make_certs(directory):
    """ca.pem (for the test build to trust), cert.pem and key.pem (for the servers)."""
    d = pathlib.Path(directory)
    d.mkdir(parents=True, exist_ok=True)
    openssl("req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "30", "-subj", "/CN=beMAIL test authority",
            "-addext", "basicConstraints=critical,CA:TRUE", "-addext", "keyUsage=critical,keyCertSign,cRLSign",
            "-keyout", str(d / "ca.key"), "-out", str(d / "ca.pem"))
    openssl("req", "-newkey", "rsa:2048", "-nodes", "-subj", "/CN=10.0.2.2",
            "-keyout", str(d / "key.pem"), "-out", str(d / "server.csr"))
    (d / "server.ext").write_text(
        "basicConstraints=CA:FALSE\nkeyUsage=critical,digitalSignature,keyEncipherment\n"
        "extendedKeyUsage=serverAuth\nsubjectAltName=IP:10.0.2.2,IP:127.0.0.1\n")
    openssl("x509", "-req", "-in", str(d / "server.csr"), "-CA", str(d / "ca.pem"), "-CAkey", str(d / "ca.key"),
            "-CAcreateserial", "-days", "30", "-extfile", str(d / "server.ext"), "-out", str(d / "cert.pem"))
    (d / "ca.key").unlink()


class Dovecot:
    def __init__(self, directory, certs, users):
        """users: address -> password."""
        self.dir = pathlib.Path(directory).resolve()
        self.dir.mkdir(parents=True, exist_ok=True)
        self.dir.chmod(0o755)
        certs = pathlib.Path(certs).resolve()
        user = getpass.getuser()
        group = grp.getgrgid(os.getgid()).gr_name
        own = ""
        chroot = ""
        if os.getuid() == 0:
            user, group = "nobody", "nogroup"
        else:
            own = (f"default_internal_user = {user}\ndefault_internal_group = {group}\n"
                   f"default_login_user = {user}\nservice anvil {{\n  chroot =\n}}\n")
            chroot = "chroot ="
        self.owner = (user, group)
        (self.dir / "users").write_text("".join(f"{u}:{{PLAIN}}{p}\n" for u, p in users.items()))
        special = "".join(
            f"  mailbox {name} {{\n    auto = subscribe\n    special_use = \\{name}\n  }}\n"
            for name in ("Sent", "Trash", "Archive", "Junk"))
        (self.dir / "dovecot.conf").write_text(f"""base_dir = {self.dir}/run
state_dir = {self.dir}/state
protocols = imap pop3
listen = 127.0.0.1
log_path = {self.dir}/dovecot.log
ssl = required
ssl_cert = <{certs}/cert.pem
ssl_key = <{certs}/key.pem
disable_plaintext_auth = yes
auth_mechanisms = plain login
auth_failure_delay = 0
{own}
passdb {{
  driver = passwd-file
  args = {self.dir}/users
}}
userdb {{
  driver = static
  args = uid={user} gid={group} home={self.dir}/mail/%u
}}
mail_location = maildir:~/Maildir
namespace inbox {{
  inbox = yes
{special}}}
service imap-login {{
  {chroot}
  inet_listener imap {{
    port = 0
  }}
  inet_listener imaps {{
    port = {IMAPS}
    ssl = yes
  }}
}}
service pop3-login {{
  {chroot}
  inet_listener pop3 {{
    port = 0
  }}
  inet_listener pop3s {{
    port = {POP3S}
    ssl = yes
  }}
}}
""")
        self.count = 0
        for address in users:
            for sub in ("cur", "new", "tmp"):
                (self.maildir(address) / sub).mkdir(parents=True, exist_ok=True)
        self._own(self.dir / "mail")
        self.process = subprocess.Popen(["/usr/sbin/dovecot", "-F", "-c", str(self.dir / "dovecot.conf")])
        for port in (IMAPS, POP3S):
            wait_for_port(port)

    def _own(self, path):
        if os.getuid() == 0:
            subprocess.run(["chown", "-R", ":".join(self.owner), str(path)], check=True)

    def maildir(self, address, folder="INBOX"):
        base = self.dir / "mail" / address / "Maildir"
        return base if folder == "INBOX" else base / f".{folder}"

    def deliver(self, address, raw):
        self.count += 1
        name = f"{int(time.time())}.{self.count}.e2e"
        box = self.maildir(address)
        (box / "tmp" / name).write_bytes(raw)
        self._own(box / "tmp" / name)
        os.rename(box / "tmp" / name, box / "new" / name)

    def find(self, address, folder, text):
        """File names (which end in the flags) of the messages in a folder that contain text."""
        found = []
        for sub in ("new", "cur"):
            directory = self.maildir(address, folder) / sub
            for path in directory.glob("*") if directory.is_dir() else []:
                try:
                    if text.encode() in path.read_bytes():
                        found.append(path.name)
                except FileNotFoundError:
                    pass  # renamed while we looked
        return found

    def stop(self):
        self.process.terminate()
        self.process.wait(timeout=30)


class Radicale:
    """The calendar server, on the mail host's own https port so that the app has to find it."""

    def __init__(self, directory, certs, users, port=CALDAV):
        """users: address -> password. Needs the radicale package in the Python named by RADICALE_PYTHON."""
        self.dir = pathlib.Path(directory).resolve()
        self.dir.mkdir(parents=True, exist_ok=True)
        self.certs = pathlib.Path(certs).resolve()
        self.users, self.port = users, port
        (self.dir / "users").write_text("".join(f"{u}:{p}\n" for u, p in users.items()))
        (self.dir / "config").write_text(f"""[server]
hosts = 127.0.0.1:{port}
ssl = True
certificate = {self.certs}/cert.pem
key = {self.certs}/key.pem

[auth]
type = htpasswd
htpasswd_filename = {self.dir}/users
htpasswd_encryption = plain
delay = 0

[rights]
type = owner_only

[storage]
filesystem_folder = {self.dir}/storage

[logging]
level = warning
""")
        python = os.environ.get("RADICALE_PYTHON", sys.executable)
        self.log = self.dir / "radicale.log"
        with self.log.open("w") as log:
            self.process = subprocess.Popen([python, "-m", "radicale", "--config", str(self.dir / "config")],
                                            stdout=log, stderr=log)
        wait_for_port(port)

    def request(self, user, method, path, body=None, headers=None):
        context = ssl.create_default_context(cafile=str(self.certs / "ca.pem"))
        connection = http.client.HTTPSConnection("127.0.0.1", self.port, context=context, timeout=30)
        token = base64.b64encode(f"{user}:{self.users[user]}".encode()).decode()
        connection.request(method, path, body, {"Authorization": f"Basic {token}", **(headers or {})})
        response = connection.getresponse()
        text = response.read().decode(errors="replace")
        connection.close()
        return response.status, text

    def make_calendar(self, user, name="Calendar"):
        body = ('<?xml version="1.0"?><c:mkcalendar xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav">'
                f"<d:set><d:prop><d:displayname>{name}</d:displayname></d:prop></d:set></c:mkcalendar>")
        # The user's own folder is made on the first request.
        self.request(user, "PROPFIND", f"/{user}/", headers={"Depth": "0"})
        status, text = self.request(user, "MKCALENDAR", f"/{user}/{name}/", body)
        assert status == 201, f"no calendar: {status} {text[:200]}"

    def add_event(self, user, uid, title, start, minutes=60, reminder=None, calendar="Calendar"):
        """start: seconds since 1970. reminder: minutes before."""
        def stamp(at):
            return time.strftime("%Y%m%dT%H%M%SZ", time.gmtime(at))

        lines = ["BEGIN:VCALENDAR", "VERSION:2.0", "PRODID:-//beMAIL//test//EN", "BEGIN:VEVENT", f"UID:{uid}",
                 f"DTSTAMP:{stamp(time.time())}", f"DTSTART:{stamp(start)}", f"DTEND:{stamp(start + 60 * minutes)}",
                 f"SUMMARY:{title}"]
        if reminder is not None:
            lines += ["BEGIN:VALARM", "ACTION:DISPLAY", f"DESCRIPTION:{title}", f"TRIGGER:-PT{reminder}M", "END:VALARM"]
        lines += ["END:VEVENT", "END:VCALENDAR", ""]
        status, text = self.request(user, "PUT", f"/{user}/{calendar}/{uid}.ics", "\r\n".join(lines),
                                    {"Content-Type": "text/calendar; charset=utf-8"})
        assert status in (201, 204), f"the event was not stored: {status} {text[:200]}"

    def events(self, user, calendar="Calendar"):
        """The text of every event in the calendar."""
        folder = self.dir / "storage" / "collection-root" / user / calendar
        found = []
        for path in folder.glob("*.ics"):
            try:
                found.append(path.read_text(errors="replace"))
            except FileNotFoundError:
                pass  # deleted while we looked
        return found

    def has(self, user, text):
        return any(text in event for event in self.events(user))

    def stop(self):
        self.process.terminate()
        self.process.wait(timeout=30)


def wait_for_port(port):
    for _ in range(150):
        try:
            socket.create_connection(("127.0.0.1", port), timeout=1).close()
            return
        except OSError:
            time.sleep(0.2)
    raise SystemExit(f"nothing listens on port {port}")


class Server(socketserver.ThreadingMixIn, socketserver.TCPServer):
    allow_reuse_address = True
    daemon_threads = True

    def __init__(self, port, handler, context):
        self.context = context
        super().__init__(("127.0.0.1", port), handler)
        threading.Thread(target=self.serve_forever, daemon=True).start()

    def handle_error(self, request, client_address):
        pass  # a client that refuses the certificate is the point of one of these


class Smtp(socketserver.BaseRequestHandler):
    def handle(self):
        sock = self.server.context.wrap_socket(self.request, server_side=True)
        lines = sock.makefile("rb")

        def reply(text):
            sock.sendall((text + "\r\n").encode())

        def read():
            return lines.readline().decode(errors="replace").rstrip("\r\n")

        def decode(text):
            return base64.b64decode(text).decode(errors="replace")

        reply("220 test ESMTP")
        signed_in, sender, recipients = False, None, []
        while True:
            line = read()
            if not line:
                return
            command = line.split(" ", 1)[0].upper()
            if command in ("EHLO", "HELO"):
                reply("250-test\r\n250-8BITMIME\r\n250 AUTH PLAIN LOGIN")
            elif command == "AUTH":
                parts = line.split()
                if parts[1].upper() == "PLAIN":
                    if len(parts) < 3:
                        reply("334 ")
                        parts.append(read())
                    _, user, password = decode(parts[2]).split("\0")
                else:
                    if len(parts) < 3:
                        reply("334 VXNlcm5hbWU6")
                        parts.append(read())
                    user = decode(parts[2])
                    reply("334 UGFzc3dvcmQ6")
                    password = decode(read())
                signed_in = self.server.users.get(user) == password
                reply("235 2.7.0 Accepted" if signed_in else "535 5.7.8 Authentication failed")
            elif command == "MAIL":
                sender, recipients = line, []
                reply("250 OK" if signed_in else "530 5.7.0 Authentication required")
            elif command == "RCPT":
                recipients.append(line)
                reply("250 OK")
            elif command == "DATA":
                reply("354 Go ahead")
                data = []
                while True:
                    raw = lines.readline()
                    if not raw or raw == b".\r\n":
                        break
                    data.append(raw[1:] if raw.startswith(b".") else raw)
                self.server.messages.append((sender, list(recipients), b"".join(data)))
                reply("250 OK: queued")
            elif command in ("RSET", "NOOP"):
                reply("250 OK")
            elif command == "QUIT":
                reply("221 Bye")
                return
            else:
                reply("502 Not implemented")


class Refuse(socketserver.BaseRequestHandler):
    """Offers its certificate and hangs up; no client should get further."""

    def handle(self):
        with self.server.context.wrap_socket(self.request, server_side=True) as sock:
            sock.sendall(b"* OK hello\r\n")
            sock.recv(1024)


class Flaky(socketserver.BaseRequestHandler):
    """POP3 behind a line that swallows its first connection: only a client that tries again gets through."""

    def handle(self):
        with self.server.lock:
            self.server.count += 1
            first = self.server.count == 1
        if first:
            time.sleep(120)
            return
        with socket.create_connection(("127.0.0.1", POP3S)) as upstream:
            def copy(source, target):
                try:
                    while data := source.recv(65536):
                        target.sendall(data)
                    target.shutdown(socket.SHUT_WR)
                except OSError:
                    pass
            back = threading.Thread(target=copy, args=(upstream, self.request), daemon=True)
            back.start()
            copy(self.request, upstream)
            back.join()


class Updates(http.server.BaseHTTPRequestHandler):
    """A list of releases as GitHub gives it, with one version, and its file."""

    def do_GET(self):
        apk = self.server.apk.read_bytes()
        name = "beMAIL-99.0.0.apk"
        if self.path == "/releases":
            body = json.dumps([{
                "tag_name": "android-v99.0.0", "draft": False, "prerelease": False,
                "assets": [{"name": name, "size": len(apk), "digest": "sha256:" + hashlib.sha256(apk).hexdigest(),
                            "browser_download_url": f"https://10.0.2.2:{UPDATES}/download/{name}"}]}]).encode()
        elif self.path == f"/download/{name}":
            body = apk
        else:
            self.send_error(404)
            return
        self.send_response(200)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *args):
        pass


def update_server(certs, apk):
    server = http.server.ThreadingHTTPServer(("127.0.0.1", UPDATES), Updates)
    server.apk = pathlib.Path(apk)
    certs = pathlib.Path(certs)
    server.socket = server_context(certs / "cert.pem", certs / "key.pem").wrap_socket(server.socket, server_side=True)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return server


def server_context(cert, key):
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    context.load_cert_chain(cert, key)
    return context


class Servers:
    def __init__(self, directory, certs, users):
        d = pathlib.Path(directory)
        certs = pathlib.Path(certs)
        self.dovecot = Dovecot(d / "dovecot", certs, users)
        self.smtp = Server(SMTPS, Smtp, server_context(certs / "cert.pem", certs / "key.pem"))
        self.smtp.users, self.smtp.messages = users, []
        openssl("req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "2", "-subj", "/CN=10.0.2.2",
                "-addext", "subjectAltName=IP:10.0.2.2", "-keyout", str(d / "bad.key"), "-out", str(d / "bad.pem"))
        self.untrusted = Server(UNTRUSTED, Refuse, server_context(d / "bad.pem", d / "bad.key"))

        self.flaky = Server(FLAKY, Flaky, None)
        self.flaky.lock, self.flaky.count = threading.Lock(), 0
        self.radicale = Radicale(d / "radicale", certs, users)

    def stop(self):
        self.smtp.shutdown()
        self.flaky.shutdown()
        self.untrusted.shutdown()
        self.radicale.stop()
        self.dovecot.stop()


if __name__ == "__main__":
    if len(sys.argv) != 3 or sys.argv[1] != "certs":
        sys.exit("usage: mail_servers.py certs DIR")
    make_certs(sys.argv[2])
