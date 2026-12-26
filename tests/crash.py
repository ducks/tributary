"""Linux only. Adopt the orphaned fake stream so this test can reap it."""

import ctypes
import os
import signal
import tempfile
import time
from pathlib import Path

from terminal import Session


def check():
    # PR_SET_CHILD_SUBREAPER in linux/prctl.h
    if ctypes.CDLL(None).prctl(36, 1, 0, 0, 0) != 0:
        raise RuntimeError("Could not become subreaper")
    with tempfile.TemporaryDirectory() as d:
        os.environ.update(TEST_PROFILE=d, XDG_CONFIG_HOME=d, HOME=d)
        Path(d, "count").write_text("2")
        t = Session(
            "--riverctl",
            str(Path(__file__).resolve().with_name("fake-riverctl")),
            "--river-config-dir",
            d,
            "--node-url",
            "ws://localhost:9999/test",
        )
        try:
            t.wait("[y/N]", 4)
            t.send("y\r")
            t.wait("split frame", 5)
            t.pump(0.6)
            pid = t.stream_pid()
            t.p.kill()
            t.p.wait(timeout=3)
            for _ in range(50):
                child, status = os.waitpid(pid, os.WNOHANG)
                if child:
                    assert os.waitstatus_to_exitcode(status) == -signal.SIGKILL
                    return
                time.sleep(0.04)
            raise AssertionError("stream outlived client")
        finally:
            try:
                os.killpg(t.p.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            t.p.wait()
            os.close(t.fd)
            os.close(t.tty)
            while True:
                try:
                    os.wait()
                except ChildProcessError:
                    break


if __name__ == "__main__":
    check()
    print("Parent death cleanup passed")
