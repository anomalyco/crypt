"""The shared test Dovecot's relay (round 13): Dovecot's submission service hands each message it
takes to an SMTP relay; this one, in the Dovecot container's network on 127.0.0.1:2525, gives it to
Dovecot's own LMTP (127.0.0.1:2424), so mail sent through submission lands in the recipients'
INBOX here. A recipient's mailbox is its address's local part (bea@outlook.test: the user "bea"),
as the Microsoft stand-in names them. Test equipment only: nothing leaves the container."""
import smtplib, socketserver

LMTP = ("127.0.0.1", 2424)
MAX = 50 * 1024 * 1024


class Session(socketserver.StreamRequestHandler):
    def say(self, line):
        self.wfile.write(line.encode() + b"\r\n")
        self.wfile.flush()

    def handle(self):
        self.say("220 inbox-dovecot-shared relay")
        sender, rcpts = None, []
        while True:
            raw = self.rfile.readline(4096)
            if not raw:
                return
            cmd = raw.decode("latin-1").rstrip("\r\n")
            verb = cmd[:4].upper()
            if verb in ("EHLO", "HELO"):
                self.say("250-relay" if verb == "EHLO" else "250 relay")
                if verb == "EHLO":
                    self.say("250-8BITMIME")
                    self.say("250 SIZE %d" % MAX)
            elif verb == "MAIL":
                sender, rcpts = cmd[10:].split(" ")[0].strip("<>"), []
                self.say("250 ok")
            elif verb == "RCPT":
                rcpts.append(cmd[8:].split(" ")[0].strip("<>"))
                self.say("250 ok")
            elif verb == "DATA":
                self.say("354 go ahead")
                body = bytearray()
                while True:
                    line = self.rfile.readline(1 << 20)
                    if not line or line in (b".\r\n", b".\n"):
                        break
                    body += line[1:] if line.startswith(b"..") else line
                    if len(body) > MAX:
                        self.say("552 too big")
                        return
                try:
                    users = [r.split("@")[0] for r in rcpts if r]
                    with smtplib.LMTP(*LMTP) as l:
                        refused = l.sendmail(sender or "", users, bytes(body))
                    self.say("250 delivered" if len(refused) < len(users) else "550 no recipient taken")
                except Exception as e:
                    self.say("451 relay: %s" % type(e).__name__)
                sender, rcpts = None, []
            elif verb == "RSET":
                sender, rcpts = None, []
                self.say("250 ok")
            elif verb == "NOOP":
                self.say("250 ok")
            elif verb == "QUIT":
                self.say("221 bye")
                return
            else:
                self.say("502 not here")


class Server(socketserver.ThreadingTCPServer):
    allow_reuse_address = True
    daemon_threads = True


Server(("127.0.0.1", 2525), Session).serve_forever()
