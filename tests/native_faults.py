"""Live, synthetic adapter-level faults. No network faults are implied."""

import json
import signal
import subprocess as sp
import time

from lighthouse import payload
from native_lab import BINARY, Transport, check, command, report, wait_for


def faults(root, base, cli):
    check(
        sp.check_output(["riverctl", "-V"]).strip() == b"river 0.2.38",
        "Use pinned 0.2.38",
    )
    (root / ".tributary-disposable").touch(exist_ok=False)

    def args(i):
        return [
            str(BINARY),
            "--transport",
            "native",
            "--river-config-dir",
            str(root / str(i)),
            "--node-url",
            base(i)[-1],
        ]

    key = cli(2, "room", "create", "--name", "Placeville", "--nickname", "Sender")[
        "owner_key"
    ]
    code = cli(2, "invite", "create", key)["invitation_code"]
    command(args(3) + ["--lab", "accept"], code.encode())
    me, other = [cli(i, "identity", "whoami", key)["verifying_key"] for i in (2, 3)]
    check(me != other, "Expected distinct keys")
    actor = args(2) + ["--room", key, "--member", me]
    observer = args(3) + ["--room", key, "--member", other]
    # Test the native TUI as well as the pipe adapter. No real CLI on this path.
    import terminal

    terminal.binary = BINARY
    with terminal.Session(*actor[1:]) as t:
        t.wait("[y/N]", 4)
        t.send("y\r")
        t.wait("snapshot • gaps possible", 25)
        t.send("b")
        t.wait("--transport cli", 3)
        t.send("iunsent draft")
        t.esc()
        t.send("R")
        t.send("i")
        t.wait("unsent draft", 3)
        check(not t.children, "CLI fallback")
    report("native-ui", shutdown=True, draft=True, fallback=False)
    with sp.Popen(
        actor + ["--lab", "session"], stdin=sp.PIPE, stdout=sp.PIPE, stderr=sp.DEVNULL
    ) as pending:
        pending.stdin.write(b'{"op":"read"}\n')
        pending.stdin.flush()
        time.sleep(0.2)
        check(pending.poll() is None, "Read exited early")
        pending.send_signal(signal.SIGSTOP)
        try:
            duplicate = sp.run(
                actor + ["--lab", "session"],
                input=b"",
                check=False,
                capture_output=True,
                timeout=4,
            )
            check(
                duplicate.returncode != 0 and b"already owned" in duplicate.stderr,
                "Profile ownership",
            )
            wrong = args(3) + ["--room", key, "--member", me, "--lab", "session"]
            check(
                json.loads(command(wrong, b'{"op":"read"}\n')) == {"error": "rejected"},
                "Identity switch",
            )
            # A fresh session is the supported profile switch. Its pipe cannot
            # receive replies from the first process.
            check(
                isinstance(
                    json.loads(
                        command(observer + ["--lab", "session"], b'{"op":"read"}\n')
                    ),
                    list,
                ),
                "Second profile",
            )
        finally:
            pending.send_signal(signal.SIGCONT)
            pending.kill()
            pending.wait(timeout=3)
    report(
        "profile-switch",
        delayed_read="discarded",
        wrong_member="rejected",
        lock="exclusive",
    )

    def observed():
        return cli(3, "message", "list", key, "--limit", "200")

    for n, kind in enumerate(("native", "cli")):
        t = Transport(kind, actor, base(2), key)
        t.start()
        try:
            body = payload(0, 2000 + n)
            # Drop the complete adapter response at the caller. Only the peer
            # can tell us whether this submission reached the room.
            t.call("send", body)
            rows = [
                row
                for row in observed()
                if row["content"] == body and row["author_verifying_key"] == me
            ]
            check(len(rows) == 1, "Expected single delivery after lost receipt")
            mid = rows[0]["message_id"]
            first = t.call("read")
            second = t.call("read")
            check(
                all(
                    sum(r["message_id"] == mid for r in snap) == 1
                    for snap in (first, second)
                ),
                "Duplicate replay",
            )
            report("ack-dropped", backend=kind, copies=1, replayed_same_id=True)
        finally:
            t.close()
    cli(2, "room", "config", key, "--max-messages", "1")
    missed = cli(3, "message", "send", key, "--", payload(0, 3000))["message_id"]
    body = payload(1, 3001)
    last = cli(3, "message", "send", key, "--", body)["message_id"]
    for kind in ("native", "cli"):
        t = Transport(kind, actor, base(2), key)
        t.start()
        try:
            rows = t.call("reconnect")
            wait_for(lambda rows=rows: rows, body, other, last)
            check(
                not any(r["message_id"] == missed for r in rows),
                "Expected retention gap",
            )
            report("gap", backend=kind, revision="B", missing="A", recovered=False)
        finally:
            t.close()
