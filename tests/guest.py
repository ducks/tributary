"""Run inside a clean guest, without pyte or access to the builder's profile."""
import os
import pty
import select
import shutil
import subprocess
import termios
import time

assert os.getuid() != 0
assert not shutil.which("riverctl")
master, slave = pty.openpty()
termios.tcsetwinsize(slave, (28, 104))
before = termios.tcgetattr(slave)
with subprocess.Popen(
    ["tributary", "--demo"], stdin=slave, stdout=slave, stderr=slave
) as proc:
    try:
        seen = b""
        end = time.monotonic() + 15
        while time.monotonic() < end:
            if select.select([master], [], [], 0.2)[0]:
                seen += os.read(master, 65536)
                if b"DEMO" in seen and b"Placeville" in seen:
                    os.write(master, b"q")
                    assert proc.wait(timeout=5) == 0
                    assert termios.tcgetattr(slave) == before
                    break
        else:
            raise RuntimeError("Demo startup timeout")
    finally:
        if proc.poll() is None:
            proc.kill()
        os.close(master)
        os.close(slave)
