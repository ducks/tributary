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
    result = sp.check_output([binary, *args, "--doctor"], env=dict(os.environ, FAKE_VERSION="0.2.38"))
    assert b"riverctl 0.2.38" in result
    assert not list(Path(d).iterdir())
    with tempfile.TemporaryDirectory() as scratch:
        env = dict(os.environ, TMPDIR=scratch)
        command = [binary, *args, "--doctor", "--probe"]
        result = sp.run(command, capture_output=True, env=env, check=True)
        assert b"WebSocket connected" in result.stdout
        result = sp.run(
            command, check=False, capture_output=True, env=dict(env, PROBE_ERROR="1")
        )
        assert result.returncode and b"SECRET" not in result.stdout + result.stderr
        assert not list(Path(scratch).iterdir()) and not list(Path(d).iterdir())
    for mode in ([], ["--demo"]):
        result = sp.run([binary, *mode, "--probe"], check=False, capture_output=True)
        assert result.returncode == 2
    Path(d, "count").write_text("2")
    with Session(*args) as t:
        t.wait("[y/N]")
        t.send("y\r")
        t.wait("split frame", 5)
        t.wait(" live", 5)
        t.send("e")
        t.wait("--allow-reactions", 3)
        assert not Path(d, "react").exists()
        t.send("i--test\r")
        t.wait("Read only", 3)
        assert not Path(d, "sent").exists()
        t.send(b"\x03")
        assert t.p.wait(timeout=3) == 0
    with Session(*args, "--allow-reactions") as t:
        t.wait("[y/N]")
        t.send("y\r")
        t.wait("split frame", 5)
        t.wait(" live", 5)
        t.send("e")
        t.wait("React to message", 3)
        t.esc()
        assert not Path(d, "react").exists()
        t.send("e\r")
        t.wait("👍 1", 5)
        t.send("e")
        t.wait("Remove yours", 3)
        t.send("\r")
        t.wait("m members", 5)
        assert "👍 1" not in t.text() and Path(d, "unreact").exists()
        t.send("iunsent\r")
        t.wait("Read only", 3)
        assert not Path(d, "sent").exists()
    Path(d, "react").unlink()
    Path(d, "unreact").unlink()
    os.environ["BAD_REACTION"] = "1"
    with Session(*args, "--allow-reactions") as t:
        t.wait("[y/N]")
        t.send("y\r")
        t.wait("split frame", 5)
        t.wait(" live", 5)
        t.send("e\r")
        t.wait("Reaction unknown", 5)
        Path(d, "react").unlink()
        t.pump(0.6)
        assert not Path(d, "react").exists()
    del os.environ["BAD_REACTION"]
    os.environ.update(INBOX_TEST="1", DM_READ="1", PRUNED_SENDER="1")
    with Session(*args) as t:
        t.wait("[y/N]")
        t.send("y\r")
        t.wait("@! Bob", 6)
        t.wait("@  Carol")
        t.wait("b[2]")
        assert b"outgoing marker" not in t.raw
        t.send("b")
        t.wait("Bob reacted", 4)
        t.wait("Bob sent a DM", 5)
        assert "private marker" not in t.text() and b"private marker" not in t.raw
        t.send("g\r")
        t.wait("DIRECT", 4)
        t.wait("private marker", 5)
        t.esc()
        t.wait("b[1]", 3)
        t.send("bA")
        t.wait("0 unread", 3)
        t.esc()
        t.quit()
    # Synthetic CBOR envelope with a dummy signing key and no real credentials.
    payload = (b"\xa3\x64room\x58\x20" + bytes([4])*32
               + b"\x73invitee_signing_key\x58\x20" + bytes(32)
               + b"\x67invitee\xa1\x66member\xa0")
    n = int.from_bytes(payload, "big")
    code = ""
    while n:
        n, digit = divmod(n, 58)
        code = "123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz"[digit] + code
    os.environ["LINK_TEST"] = code
    with Session(*args) as t:
        t.wait("[y/N]", 3)
        t.send("y\r")
        t.wait("@! Bob", 6)
        t.send("\tgj\r")
        t.wait("[a] review", 5)
        t.send("a")
        t.wait("process arguments", 3)
        t.wait("Join as Tester", 3)
        t.wait("GgBaCs3NCBuZN12kCJgAW63ydqohFkHEdfdEXBPzLHq", 3)
        t.esc()
        t.wait("DIRECT", 3)
        assert not Path(d, "link-joined").exists()
        t.send("a")
        t.wait("process arguments", 3)
        t.send("y")
        t.wait("Joined.", 6)
        t.esc()
        t.wait("# LinkRoom", 4)
        assert code[:20].encode() not in t.raw
        t.quit()
    del os.environ["LINK_TEST"]
    # Cold start in Lab. Both rooms have the same Bob key, nickname and DM token.
    with Session(*args) as t:
        t.wait("[y/N]", 3)
        t.send("y\r")
        t.wait("DMs  3", 8)
        assert t.text().count("@! Bob") == 2
        assert b"private marker" not in t.raw
        t.send("\tgjj\r")
        t.wait("via LinkRoom", 5)
        t.wait("other private marker", 5)
        t.send("iLinkRoom draft")
        t.esc()
        t.send("\tj\r")
        t.wait("via Lab", 5)
        t.wait("private marker", 5)
        assert "other private marker" not in t.text() and "LinkRoom draft" not in t.text()
        t.send("\tk\r")
        t.wait("via LinkRoom", 5)
        t.wait("LinkRoom draft", 3)
    Path(d, "link-joined").unlink()
    del os.environ["INBOX_TEST"], os.environ["DM_READ"], os.environ["PRUNED_SENDER"]
    os.environ["NEW_CONTRACT"] = "1"
    with Session(*args, "--allow-argv") as t:
        t.wait("[y/N]")
        t.send("y\r")
        t.wait("update riverctl", 5)
        t.send("iunsent draft\r")
        t.pump(0.6)
        assert "unsent draft" in t.text() and b"SECRET" not in t.raw
        assert not Path(d, "sent").exists()
        t.send(b"\x03")
        assert t.p.wait(timeout=3) == 0
    del os.environ["NEW_CONTRACT"]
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
