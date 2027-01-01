"""Opt-in real private Berth exchange. All paths created under a fresh root."""

import json
import os
import shutil
import signal
import subprocess as sp
import sys
import tempfile
import time
import uuid
from pathlib import Path


def require(ok, why):
    if not ok:
        raise SystemExit(why)


def outer(mode):
    for cmd in ("berth", "freenet", "fdev", "riverctl"):
        require(shutil.which(cmd), f"Missing {cmd} on PATH. See docs/riverctl.md")
    with tempfile.TemporaryDirectory() as d:
        root = Path(d)
        (root / "berth.toml").write_text(
            'schema_version=1\n[project]\nname="tributary"\n[network]\nnodes=3\n'
        )
        env = {
            "PATH": os.environ["PATH"],
            "HOME": d,
            "TMPDIR": d,
            "LANG": "C.UTF-8",
            "PYTHONPATH": os.environ.get("PYTHONPATH", ""),
        }
        for key in (
            "CONFIG_HOME",
            "STATE_HOME",
            "CACHE_HOME",
            "DATA_HOME",
            "RUNTIME_DIR",
        ):
            env["XDG_" + key] = d
        for cmd, version in [
            ("berth", "20261226.3.0"),
            ("freenet", "1.0.0 (7907b3fce619)"),
            ("fdev", "0.3.344"),
        ]:
            require(
                version
                in sp.check_output([cmd, "--version"], cwd=root, env=env, text=True),
                f"Expected {cmd} {version}",
            )

        def run(*args, timeout=90):
            try:
                return sp.check_output(
                    ["berth", *args], env=env, cwd=root, timeout=timeout, text=True
                )
            except (sp.CalledProcessError, sp.TimeoutExpired):
                raise SystemExit(
                    f"Berth {args[0]} failed. See docs/riverctl.md"
                ) from None

        try:
            run("up", "--network-only")
            host = os.readlink("/proc/self/ns/net")
            for i in (2, 3):
                proof = run(
                    "exec",
                    "--node",
                    f"node-{i}",
                    "--",
                    sys.executable,
                    "-c",
                    'import os;print(os.readlink("/proc/self/ns/net"),os.environ["BERTH_NODE"],os.environ["BERTH_API_PORT"])',
                ).split()
                require(
                    len(proof) == 3
                    and proof[0] != host
                    and proof[1:] == [f"node-{i}", f"750{i}"],
                    "Unverified peer",
                )
                if i == 2:
                    ns = proof[0]
                require(ns == proof[0], "Separate namespaces")
            run(
                "exec",
                "--node",
                "node-2",
                "--",
                "env",
                "-i",
                *[k + "=" + v for k, v in env.items()],
                sys.executable,
                str(Path(__file__).resolve()),
                ns,
                d,
                mode,
                timeout=2400 if mode == "--native-bench" else 1400 if mode == "--recovery" else 540,
            )
        finally:
            run("down")


def inside(ns, d, mode):
    require(
        os.readlink("/proc/self/ns/net") == ns
        and Path(d).resolve() == Path.home()
        and {
            l.split(":")[0].strip()
            for l in Path("/proc/net/dev").read_text().splitlines()[2:]
        }
        == {"lo"},
        "Isolation failed",
    )
    for i in (2, 3):
        Path(d, str(i)).mkdir()

    def base(i):
        # The rejoin test uses a third profile on node 2.
        node = 2 if i == 4 else i
        return [
            "riverctl",
            "--no-version-check",
            "--format",
            "json",
            "--config-dir",
            d + "/" + str(i),
            "--node-url",
            f"ws://127.0.0.1:750{node}/v1/contract/command?encodingProtocol=native",
        ]

    def cli(i, *args):
        try:
            p = sp.run(
                base(i) + list(args), check=False, capture_output=True, timeout=90
            )
            if p.returncode:
                print("failed", args[:2], p.returncode, file=sys.stderr)
                raise SystemExit(1)
            return json.loads(p.stdout)
        except sp.TimeoutExpired:
            raise SystemExit("Timed out " + str(args[:2])) from None
        except ValueError:
            raise SystemExit("Invalid JSON " + str(args[:2])) from None

    require(sp.check_output(["riverctl", "-V"]).strip() in (b"river 0.2.37", b"river 0.2.38"), "Wrong CLI")
    from terminal import binary

    def probe(url):
        return sp.run(
            [
                binary,
                "--doctor",
                "--probe",
                "--node-url",
                url,
                "--river-config-dir",
                str(Path(d, "2")),
            ],
            check=False,
            capture_output=True,
            timeout=15,
            text=True,
        )

    passed = probe(base(2)[-1])
    require(
        passed.returncode == 0 and "WebSocket connected" in passed.stdout,
        "Freenet WebSocket probe failed",
    )
    failed = probe("ws://127.0.0.1:7502/invalid-probe-path")
    require(
        failed.returncode != 0 and "WebSocket probe failed" in failed.stderr,
        "Unexpected WebSocket success on invalid route",
    )
    require(
        not list(Path(d, "2").iterdir())
        and not list(Path(d).glob("tributary-probe-*")),
        "Probe left profile data",
    )
    print("Private node and invalid route probes passed", file=sys.stderr)
    if mode == "--probe-only":
        return

    if mode == "--reactions":
        from native_lab import BINARY, command, prepare
        from terminal import Session

        prepare(Path(d))
        room = cli(2, "room", "create", "--name", "Reactions", "--nickname", "Actor")["owner_key"]
        code = cli(2, "invite", "create", room)["invitation_code"]
        command([str(BINARY), "--transport", "native", "--river-config-dir", d + "/3",
                 "--node-url", base(3)[-1], "--lab", "accept"], code.encode())
        actor = cli(2, "identity", "whoami", room)["member_id"]
        mid = cli(3, "message", "send", room, "--", "reaction fixture")["message_id"]
        print("Private observer ready", file=sys.stderr)
        with Session("--room", room, "--allow-reactions", "--river-config-dir", d + "/2",
                     "--node-url", base(2)[-1]) as t:
            t.wait("[y/N]")
            t.send("y\r")
            t.wait("reaction fixture", 90)
            t.wait(" live", 90)
            for present in (True, False):
                t.send("e")
                t.wait("React to message", 5)
                if not present:
                    t.wait("Remove yours", 5)
                t.send("\r")
                t.wait("Reaction pending", 5)
                t.wait("Reaction accepted", 70)
                messages = cli(3, "message", "list", room)
                row = next(m for m in messages if m["message_id"] == mid)
                require((actor in row["reactors"].get("👍", [])) == present, "Observer mismatch")
                print("Observer verified", "add" if present else "remove", file=sys.stderr)
                deadline = time.monotonic() + 60
                while "Reaction accepted" in t.text() and time.monotonic() < deadline:
                    t.pump(0.1)
                require("Reaction accepted" not in t.text(), "Reaction refresh timed out")
            t.quit()
        return

    if mode == "--native-probe":
        from native_lab import probe

        probe(Path(d), base, cli)
        return

    if mode == "--native-faults":
        from native_faults import faults
        faults(Path(d), base, cli)
        return

    if mode in ("--native-smoke", "--native-bench"):
        from native_lab import benchmark
        benchmark(Path(d), base, 30 if mode == "--native-bench" else 2)
        return

    if mode == "--dm-rejoin":
        from terminal import Session

        key = cli(
            3, "room", "create", "--name", "Rejoin", "--nickname", "Alice"
        )["owner_key"]
        cli(3, "room", "config", key, "--max-messages", "1")

        def join(i, nick):
            code = cli(3, "invite", "create", key)["invitation_code"]
            cli(i, "invite", "accept", "--nickname", nick, code)
            return cli(i, "identity", "whoami", key)["verifying_key"]

        def members(i):
            return {row["verifying_key"] for row in cli(i, "member", "list", key)}

        bob = join(2, "Bob")
        require(bob in members(3), "Missing initial membership")
        print("Initial membership confirmed", file=sys.stderr)
        # A second join evicts Bob's only event from this one-event room.
        Path(d, "4").mkdir()
        join(4, "Carol")
        require(bob not in members(2) and bob not in members(3), "Sender still present")
        print("Sender pruned on both peers", file=sys.stderr)
        marker = uuid.uuid4().hex
        with Session(
            "--room", key, "--allow-dm-argv",
            "--river-config-dir", d + "/2",
            "--node-url", base(2)[-1],
        ) as t:
            t.wait("[y/N]")
            t.send("y\r")
            t.wait("Bob#" + bob[:5], 90)
            t.wait(" live", 90)
            t.send("m")
            t.wait(key[:12], 90)
            t.send("/Alice\rd")
            t.wait("DIRECT Alice", 5)
            t.wait("snapshot", 100)
            # Compose first so automatic thread refresh stays paused during the check.
            t.send("i" + marker)
            t.wait("INSERT", 5)
            require(bob not in members(3), "DM read changed membership")
            print("DM read did not rejoin", file=sys.stderr)
            t.send("\r")
            t.wait("CLI accepted", 100)
            t.wait("observed locally", 100)
            t.quit()
        require(bob in members(3), "Sender did not rejoin")
        threads = cli(3, "dm", "list", key, "--with", bob)
        received = [
            m["body"] for thread in threads for m in thread["messages"]
            if m["direction"] == "incoming"
        ]
        require(received.count(marker) == 1, "Expected exactly one DM")
        public = cli(3, "message", "list", key)
        require(all(marker not in m["content"] for m in public), "Unexpected public copy")
        print("DM rejoin verified on recipient", file=sys.stderr)
        return

    if mode == "--stdin-only":
        for verb in ("send", "reply"):
            help_text = sp.check_output(
                base(2) + ["message", verb, "--help"], timeout=5
            )
            require(b"--stdin" in help_text, "Missing room stdin support")
    key = cli(
        2, "room", "create", "--private", "--name", "Builders", "--nickname", "Alice"
    )["owner_key"]
    code = cli(2, "invite", "create", key)["invitation_code"]
    cli(3, "invite", "accept", "--nickname", "Bob", code)

    def who(i):
        return cli(i, "identity", "whoami", key)["verifying_key"]

    alice = who(2)
    require(alice != who(3), "Duplicate identity")
    print("Distinct identities", file=sys.stderr)
    from terminal import Session

    if mode == "--recovery":
        from recovery import recovery

        recovery(d, base, cli, key, alice, who(3))
        print("Recovery passed", file=sys.stderr)
        return
    second = cli(
        2, "room", "create", "--private", "--name", "General", "--nickname", "Alice"
    )["owner_key"]

    def session():
        return Session(
            "--room",
            key,
            *([] if mode == "--stdin-only" else ["--allow-argv"]),
            "--river-config-dir",
            d + "/2",
            "--node-url",
            base(2)[-1],
        )

    def enter(t):
        t.wait("[y/N]")
        t.send("y\r")
        t.wait("Alice#" + alice[:5])
        t.wait(" live")

    def history(i, k):
        return cli(i, "message", "list", k, "--limit", "200")

    def unique(rows, body):
        matches = [m for m in rows if m["content"] == body]
        require(len(matches) == 1, "wrong marker count")
        return matches[0]

    marker, reply, gap, draft, other = [uuid.uuid4().hex[:12] for _ in range(5)]
    with session() as t:
        enter(t)
        print("TUI connected", file=sys.stderr)
        # Leave enough time for the overlap read to finish. A later marker
        # has to arrive through the long-lived stream.
        time.sleep(18)
        mid = cli(3, "message", "send", key, "--", marker)["message_id"]
        t.wait(marker)
        assert t.text().count(marker) == 1
        t.send("r" + reply + "\r")
        t.wait("pending")
        t.wait("observed in room")
        require(Path("/proc", str(t.stream_pid())).exists(), "Lost concurrent stream")
        m = unique(history(3, key), reply)
        assert m["reply_to"]["message_id"] == mid and m["author_verifying_key"] == alice
        print("Bob verified reply", file=sys.stderr)
        pid = t.interrupt_stream()
        # A stopped child is still alive. Check two successive backfills so
        # the one-off history check after a send cannot mask a stalled feed.
        for _ in range(2):
            silent = uuid.uuid4().hex[:12]
            cli(3, "message", "send", key, "--", silent)
            t.wait(silent, 100)
            require(t.stream_pid() == pid, "Expected the same suspended stream")
            require(t.text().count(silent) == 1, "Duplicate backfill")
        print("Silent stream caught up twice", file=sys.stderr)
        cli(3, "message", "send", key, "--", gap)
        os.kill(pid, signal.SIGKILL)
        t.wait("reconnecting")
        t.wait(gap)
        assert t.text().count(gap) == 1 and t.text().count(reply) == 1
        t.send("i" + draft)
        t.esc()
        t.send(" general\r")
        t.wait("# General")
        t.wait(" live")
        t.send("i" + other + "\r")
        t.wait("observed in room")
        t.send(" build\r")
        t.wait("# Builders")
        t.wait(draft)
        assert other not in t.text()
        t.send("q")
        t.wait("Discard")
        t.quit()
    with session() as t:
        enter(t)
        t.wait(reply)
        t.wait(gap)
        t.quit()
    rows = history(3, key)
    unique(rows, reply)
    unique(rows, gap)
    two = history(2, second)
    unique(two, other)
    assert who(2) == alice and all(x["content"] not in (draft, other) for x in rows)
    assert all(x["content"] not in (draft, reply, gap, marker) for x in two)
    print("Private Berth exchange passed", file=sys.stderr)


if __name__ == "__main__":
    if len(sys.argv) == 1 or sys.argv[1:] in (
        ["--native-probe"], ["--native-faults"], ["--native-smoke"], ["--native-bench"],
        ["--reactions"],
        ["--dm-rejoin"],
        ["--probe-only"],
        ["--recovery"],
        ["--stdin-only"],
    ):
        outer(sys.argv[1] if len(sys.argv) > 1 else "--full")
    else:
        inside(*sys.argv[1:])
