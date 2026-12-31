"""Portable checks. Use only generated fixtures in a new temporary home."""

import os
import subprocess as sp
import tempfile
from pathlib import Path

from terminal import Session, binary

with tempfile.TemporaryDirectory() as home:
    root = Path(home)
    os.environ.update(TEST_PROFILE=home, XDG_CONFIG_HOME=home, HOME=home)
    args = [
        "--riverctl",
        str(Path(__file__).with_name("fake-riverctl").resolve()),
        "--river-config-dir",
        home,
        "--node-url",
        "ws://localhost:9999/test",
    ]
    key = "1" * 32
    backup = root / "backup"

    def run(*cmd, ok=True, **extra):
        p = sp.run(
            [binary, *args, "identity", *cmd],
            check=False,
            env=dict(os.environ, **extra),
            input=b"y\n",
            capture_output=True,
            timeout=6,
        )
        assert (p.returncode == 0) == ok
        assert b"SECRET" not in p.stdout + p.stderr
        assert b"BEGIN RIVER" not in p.stdout + p.stderr

    export = ["backup", "--room", key, "--output", backup]
    restore = ["restore", "--input", backup]
    run(*export, ok=False, CORRUPT="1")
    assert not backup.exists()
    backup.symlink_to(root / "missing")
    run(*export, ok=False)
    assert not (root / "missing").exists()
    backup.unlink()
    run(*export)
    assert backup.stat().st_mode & 0o777 == 0o600
    run(*export, ok=False)
    run(*restore, "--expected-member", "1" * 31 + "2", ok=False)
    assert not (root / "imported").exists()
    run(*restore, ok=False, CORRUPT="1")
    run(*restore)
    assert (root / "imported").exists()
    token = backup.read_bytes()
    backup.unlink()
    os.mkfifo(backup)
    run(*restore, ok=False)
    backup.unlink()
    backup.write_bytes(b"x" * 1048577)
    run(*restore, ok=False)
    backup.unlink()

    (root / "count").write_text("2")
    os.environ["HANG"] = "1"
    with Session(*args) as t:
        t.wait("[y/N]")
        t.send("y\r")
        t.wait("split frame", 6)
        t.send("Ib")
        t.wait("Unencrypted")
        t.send(str(backup) + "\r")
        t.wait("Working")
        t.pump(0.4)
        assert (root / "hanging").exists()
        t.esc()
        t.wait("Canceled", 4)
        assert not backup.exists() and b"SECRET" not in t.raw
        t.esc()
        t.quit()
    (root / "hanging").unlink()
    backup.write_bytes(token)
    with Session(*args) as t:
        t.wait("[y/N]")
        t.send("y\r")
        t.wait("split frame", 6)
        t.send("Ir")
        t.wait("Import into")
        t.send(str(backup) + "\r")
        t.wait("Working")
        t.pump(0.4)
        assert (root / "hanging").exists()
        t.esc()
        t.wait("Canceled", 4)
        assert token.splitlines()[1] not in t.raw
        t.esc()
        t.quit()
    del os.environ["HANG"]
    invalid = root / "invalid"
    invalid.write_bytes(b"incomplete")
    with Session(*args) as t:
        t.wait("[y/N]")
        t.send("y\r")
        t.wait("split frame", 6)
        t.send("Ir")
        t.wait("Import into")
        t.send(str(invalid) + "\r")
        t.wait("Invalid or incomplete River backup", 6)
        assert "IDENTITY" in t.text()
        t.send("r")
        t.wait("Import into")
        t.send(str(backup) + "\r")
        t.wait("split frame", 10)
        assert "IDENTITY" not in t.text()
        t.send("I")
        t.wait("Member matches backup", 6)
        assert token.splitlines()[1] not in t.raw
        t.esc()
        t.quit()
    (root / "tributary").mkdir()
    (root / "tributary/config.toml").write_text(f'[profiles]\nlab = "{home}"\n')
    for name, ok in [("lab", True), ("missing", False)]:
        named = [binary, *args[:2], *args[4:], "--profile", name, "--doctor"]
        assert (sp.run(named, check=False, capture_output=True).returncode == 0) == ok
    os.environ["DM_READ"] = "1"
    with Session(*args, "--allow-argv") as t:
        t.wait("[y/N]")
        t.send("y\r")
        t.wait("split frame", 6)
        t.send("md")
        t.wait("snapshot", 6)
        t.send("iPRIVATE\r")
        t.wait("Read only", 3)
        assert not (root / "dmsend").exists()
        t.send(b"\x03")
    del os.environ["DM_READ"]
    os.environ.update(STDIN_TEST="1", PRUNED_SENDER="1")
    with Session(*args, "--allow-argv", "--allow-dm-argv") as t:
        t.wait("[y/N]")
        t.send("y\r")
        t.wait("split frame", 6)

        def send(key):
            t.send(key + "\x1b[200~--MARKER 界\n  second\x1b[201~")
            t.wait("INSERT", 3)
            t.send("\r")

        send("i")
        t.wait("CLI accepted", 4)
        t.send("md")
        t.wait("snapshot", 5)
        send("i")
        t.wait("CLI accepted", 4)
        t.esc()
        send("r")
        t.wait("unknown", 5)
        assert b"SECRET" not in t.raw
        t.send(b"\x03")
    assert all((root / x).exists() for x in ("messagesend", "messagereply", "dmsend"))
    (root / "dmsend").unlink()
    del os.environ["PRUNED_SENDER"]
    os.environ["LOST_AFTER_SEND"] = "1"
    with Session(*args, "--allow-dm-argv") as t:
        t.wait("[y/N]")
        t.send("y\r")
        t.wait("split frame", 6)
        t.send("md")
        t.wait("snapshot", 6)
        t.wait("private marker", 4)
        send("r")
        t.wait("unknown", 6)
        t.wait("detach | Re:", 3)
        assert b"SECRET" not in t.raw and "MARKER" in t.text()
        (root / "dmsend").unlink()
        t.send("R")
        t.wait("snapshot", 6)
        assert not (root / "dmsend").exists()
        t.send(b"\x03")
    assert not (root / "leak").exists()

with Session("--demo") as t:
    t.wait("DEMO")
    t.send(" place\rmd")
    t.wait("DIRECT Bob")
    t.send("a")
    t.wait("Accept newest")
    t.esc()
    t.send("v")
    t.wait("INVITE via")
    t.esc()
    t.send("iPRIVATE")
    t.esc()
    t.esc()
    assert "PRIVATE" not in t.text()
    t.send("md")
    t.wait("PRIVATE")
    t.send("D")
    t.wait("Reconnected")
    t.esc()
    t.send("q")
    t.wait("Discard")
    t.quit()
print("Private files, redaction, protected stdin and demo DMs passed")
