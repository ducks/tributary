import os
import pty
import select
import signal
import subprocess as sp
import termios
import time
from pathlib import Path

import pyte

binary = Path(__file__).resolve().parents[1] / "target/debug/tributary"


class Session:
    def __init__(self, *args):
        self.fd, self.tty = pty.openpty()
        termios.tcsetwinsize(self.tty, (28, 104))
        self.before = termios.tcgetattr(self.tty)
        self.screen = pyte.Screen(104, 28)
        self.stream = pyte.ByteStream(self.screen)
        self.p = sp.Popen(
            [binary, *args],
            stdin=self.tty,
            stdout=self.tty,
            stderr=self.tty,
            start_new_session=True,
        )
        self.children = set()
        self.raw = b""

    def __enter__(self):
        return self

    def __exit__(self, *err):
        try:
            if self.p.poll() is None:
                self.send(b"\x03")
                try:
                    self.p.wait(timeout=3)
                except sp.TimeoutExpired:
                    os.killpg(self.p.pid, signal.SIGKILL)
                    self.p.wait()
            self.pump(0.1)
            if not err[0]:
                assert termios.tcgetattr(self.tty) == self.before
                assert b"\x1b[?2004l" in self.raw and b"\x1b[?1049l" in self.raw
                assert not any(
                    Path("/proc", str(pid)).exists() for pid in self.children
                )
        finally:
            os.close(self.fd)
            os.close(self.tty)

    def send(self, data):
        os.write(self.fd, data if isinstance(data, bytes) else data.encode())
        self.pump(0.15)

    def pump(self, duration):
        end = time.monotonic() + duration
        while (
            time.monotonic() < end
            and select.select([self.fd], [], [], max(0, end - time.monotonic()))[0]
        ):
            data = os.read(self.fd, 65536)
            self.raw = (self.raw + data)[-65536:]
            self.stream.feed(data)
        root = Path("/proc", str(self.p.pid), "task", str(self.p.pid), "children")
        if root.exists():
            self.children.update(map(int, root.read_text().split()))

    def text(self):
        return "\n".join(
            "".join(self.screen.buffer[y][x].data for x in range(104)).rstrip()
            for y in range(28)
        )

    def wait(self, needle, timeout=50):
        end = time.monotonic() + timeout
        while time.monotonic() < end:
            self.pump(0.1)
            if needle in self.text():
                return
            if self.p.poll() is not None:
                break
        # Failure logs must not include terminal contents, bodies or key material.
        raise AssertionError("Expected terminal state did not appear")

    def quit(self):
        self.send("q")
        assert self.p.wait(timeout=3) == 0

    def esc(self):
        self.send(b"\x1b")

    def stream_pid(self):
        self.pump(0.1)
        owned = []
        # Recheck parentage immediately before selecting a signal target.
        live = Path("/proc", str(self.p.pid), "task", str(self.p.pid), "children")
        for pid in self.children.intersection(map(int, live.read_text().split())):
            try:
                cmd = Path("/proc", str(pid), "cmdline").read_bytes().split(b"\0")
            except FileNotFoundError:
                continue
            if b"stream" in cmd:
                owned.append(pid)
        assert len(owned) == 1
        return owned[0]

    def interrupt_stream(self):
        pid = self.stream_pid()
        os.kill(pid, signal.SIGSTOP)
        return pid


if __name__ == "__main__":
    with Session("--demo") as t:
        t.wait("DEMO")
        t.send(" place\r")
        t.wait("# Placeville")
        t.send("+")
        t.wait("New build")
        t.send("r")
        t.send(b"\x1b[200~Looks good.\n  Ready for review!\x1b[201~")
        t.wait("INSERT")
        t.send("\r")
        t.wait("observed in room")
        assert "  Ready for review!" in t.text()
        if os.getenv("CAPTURE"):
            Path("docs/demo.txt").write_text(t.text() + "\n")
        t.send("D")
        t.wait("reconnecting")
        t.wait("Recovered")
        t.quit()
    print("Demo PTY passed")
    with Session("--demo") as t:
        t.wait("DEMO", 3)
        t.send("m")
        t.wait("/ search", 3)
        t.send("/LiN")
        t.wait("Find member", 3)
        t.send(b"\x1b[B\rd")
        t.wait("DIRECT Lin#GgBaC", 3)
        t.esc()
        t.send("M")
        t.send(b"\x1b[200~nobody\x1b[201~")
        t.wait("No matching members", 3)
        t.esc()
        t.esc()
        t.send("MsvEN\rd")
        t.wait("DIRECT Sven", 3)
        t.esc()
        t.quit()
    print("Member search and DM selection passed")
    with Session("--demo") as t:
        t.wait("DEMO", 3)
        t.send("k\r")
        t.wait("r reply", 3)
        t.send("r")
        t.wait("^U detach", 3)
        t.send(b"\x15")
        t.esc()
        t.send(" place\rmd")
        t.wait("DIRECT Bob", 3)
        t.send("rThanks")
        t.wait("detach | Re:", 3)
        t.send("\r")
        t.wait("observed locally", 3)
        assert "Thanks" in t.text() and " UTC" in t.text()
        t.esc()
        t.quit()
    print("Inspector and DM replies passed")
    with Session("--demo") as t:
        t.wait("DEMO", 3)
        for direct in (False, True):
            if direct:
                t.send(" place\rmd")
                t.wait("DIRECT Bob", 3)
            t.send("rkeep this draft")
            t.wait("keep this draft", 3)
            t.wait("^U detach", 3)
            t.esc()
            t.wait("NORMAL", 3)
            assert "^U detach" in t.text()
            t.send(b"\x15")
            assert "^U detach" not in t.text() and "keep this draft" in t.text()
            t.send("i")
            t.wait("INSERT", 3)
            assert "^U detach" not in t.text()
            t.esc()
            t.send("r")
            t.wait("^U detach", 3)
            t.send(b"\x15")
            assert "^U detach" not in t.text() and "keep this draft" in t.text()
            t.esc()
    print("Room and DM reply detachment passed")
