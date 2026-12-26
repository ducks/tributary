import os
import subprocess as sp
import tempfile
from pathlib import Path

from terminal import Session, binary

with tempfile.TemporaryDirectory() as d:
    os.environ.update(TEST_PROFILE=d, XDG_CONFIG_HOME=d, HOME=d)
    args = [
        "--riverctl",
        str(Path(__file__).resolve().with_name("fake-riverctl")),
        "--river-config-dir",
        d,
        "--node-url",
        "ws://localhost:9999/test",
    ]
    sp.run([binary, *args, "--doctor"], check=True)
    assert not list(Path(d).iterdir())
    Path(d, "count").write_text("2")
    with Session(*args) as t:
        t.wait("[y/N]")
        t.send("y\r")
        t.wait("split frame", 5)
        t.send("i--test\r")
        t.wait("Read only", 3)
        assert not Path(d, "sent").exists()
        t.send(b"\x03")
        assert t.p.wait(timeout=3) == 0
    Path(d, "count").unlink(missing_ok=True)
    with Session(*args, "--allow-argv") as t:
        t.wait("[y/N]")
        t.send("y\r")
        t.wait("re-key", 4)
        t.wait("split frame", 10)
        assert b"SECRET" not in t.raw and t.text().count("split frame") == 1
        t.send("r--test\r")
        t.wait("pending", 3)
        t.pump(0.3)
        assert Path(d, "sent").exists()
        if os.environ.get("TEST_TIMEOUT"):
            t.wait("unknown", 50)
            assert "--test" in t.text()
            t.send("R")
            t.wait("split frame", 5)
            t.pump(1.0)
            assert "pending" not in t.text() and "--test" in t.text()
        t.send(b"\x03")
        assert t.p.wait(timeout=3) == 0
print("Fake transport PTY passed")
