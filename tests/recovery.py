"""Disposable namespace only. Called after lab.py verifies isolation."""

import os
import subprocess as sp
import sys
import uuid
from pathlib import Path

from terminal import Session, binary


def recovery(d, base, cli, key, alice, bob):
    def identity(profile, *args, ok=True):
        p = sp.run(
            [
                binary,
                "--node-url",
                base(2)[-1],
                "--river-config-dir",
                profile,
                "identity",
                *args,
            ],
            check=False,
            input=b"y\n",
            capture_output=True,
            timeout=190,
        )
        if (p.returncode == 0) != ok:
            raise SystemExit(
                "Identity " + args[0] + " unexpected result " + str(p.returncode)
            )
        assert b"BEGIN RIVER" not in p.stdout + p.stderr
        return p.stdout.decode()

    original = Path(d, "2")
    fresh = Path(d, "recovered")
    fresh.mkdir(mode=0o700)

    def backup(k, already_saved=False):
        dest = Path(d, k + ".backup")
        if not already_saved:
            identity(original, "backup", "--room", k, "--output", dest)
        assert dest.stat().st_mode & 0o777 == 0o600
        old = dest.read_bytes()
        identity(original, "backup", "--room", k, "--output", dest, ok=False)
        assert dest.read_bytes() == old
        return dest

    def create(name):
        return cli(
            3, "room", "create", "--private", "--name", name, "--nickname", "Bob"
        )["owner_key"]

    def session(profile):
        return Session(
            "--room",
            key,
            "--allow-dm-argv",
            "--river-config-dir",
            str(profile),
            "--node-url",
            base(2)[-1],
        )

    def direct(t):
        t.wait("[y/N]")
        t.send("y\r")
        t.wait("Alice#" + alice[:5], 90)
        t.wait(" live", 90)
        t.send("m")
        t.wait(bob[:12], 90)
        t.send("d")
        t.wait("DIRECT")
        t.wait("snapshot", 120)
        t.wait("ARGV!")

    def send(t):
        marker = uuid.uuid4().hex[:12]
        t.send("i" + marker + "\r")
        t.wait("CLI accepted", 100)
        t.wait("observed locally", 120)
        rows = cli(3, "dm", "list", key, "--with", alice)
        assert len(rows) == 1
        assert (
            sum(
                m["body"] == marker and m["direction"] == "incoming"
                for m in rows[0]["messages"]
            )
            == 1
        )
        assert all(
            marker not in m["content"]
            for m in cli(3, "message", "list", key, "--limit", "200")
        )
        return marker

    target, other = create("Second"), create("Decoy")
    for room in (other, target, target):
        cli(3, "dm", "invite", key, alice, "--room", room)
    print("Synthetic invitations delivered", file=sys.stderr)
    with session(original) as t:
        direct(t)
        t.wait(target[:8])
        first = send(t)
        response = uuid.uuid4().hex[:12]
        cli(3, "dm", "send", key, alice, "--", response)
        t.send("R")
        t.wait(response, 120)
        print("Private exchange verified", file=sys.stderr)
        t.send("/" + target[:8] + "\r")
        t.wait("snapshot", 120)
        t.send("a")
        t.wait("Accept newest")
        t.send("y")
        t.wait("Joined.", 180)
        t.wait("Back up this room")
        t.wait("Local key from whoami", 60)
        t.send("b")
        t.wait("Unencrypted")
        t.send(str(Path(d, target + ".backup")) + "\r")
        t.wait("Export completed", 120)
        t.esc()
        t.quit()
        assert b"BEGIN RIVER" not in t.raw

    assert {r["owner_key"] for r in cli(2, "room", "list")} == {key, target}
    second = cli(2, "identity", "whoami", target)["verifying_key"]
    assert second != alice
    post = uuid.uuid4().hex[:12]
    cli(3, "message", "send", key, "--", post)
    saved, extra = backup(key), backup(target, True)
    os.rename(original, Path(d, "retired"))
    assert "No rooms" in identity(fresh, "list")
    with Session("--river-config-dir", str(fresh), "--node-url", base(2)[-1]) as t:
        t.wait("[y/N]")
        t.send("y\r")
        t.wait("No rooms")
        t.send("r")
        t.wait("Import into")
        t.send(str(saved) + "\r")
        t.wait(post, 150)
        t.send("I")
        t.wait("Member matches backup")
        t.wait(alice)
        assert b"BEGIN RIVER" not in t.raw
        t.esc()
        t.quit()
    assert alice in identity(fresh, "status", "--room", key)
    print("TUI restore matched original key", file=sys.stderr)
    assert target not in identity(fresh, "list")
    assert "key matches" in identity(
        fresh, "restore", "--input", extra, "--expected-member", second
    )
    print("Both keys restored separately", file=sys.stderr)
    identity(fresh, "restore", "--input", saved, ok=False)
    identity(Path(d, "3"), "restore", "--input", saved, ok=False)
    assert cli(3, "identity", "whoami", key)["verifying_key"] == bob
    with session(fresh) as t:
        direct(t)
        assert first not in t.text()
        t.wait("sent copy unavailable")
        send(t)
        t.esc()
        t.quit()
    print("Restored Alice verified by Bob (DM argv compatibility)", file=sys.stderr)
