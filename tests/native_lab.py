"""Only called inside tests/lab.py's verified Berth network namespace."""

import json
import math
import os
import select
import statistics
import subprocess as sp
import sys
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from lighthouse import observed, payload

BINARY = Path(__file__).resolve().parents[1] / "target/m3/native"
CLOCK = time.monotonic
WARMUPS = 1


def check(value, reason):
    if not value:
        raise SystemExit(reason)


def report(case, **data):
    print(
        json.dumps(dict(case=case, **data), sort_keys=True), file=sys.stderr, flush=True
    )


def stats(samples, count):
    samples = sorted(samples)
    return {
        "n": len(samples),
        "failures": count - len(samples),
        "median_ms": round(statistics.median(samples), 3),
        "p95_ms": round(samples[math.ceil(0.95 * len(samples)) - 1], 3),
    }


def command(args, data=b"", deadline=40):
    try:
        p = sp.run(args, input=data, check=False, capture_output=True, timeout=deadline)
    except sp.TimeoutExpired:
        raise SystemExit("Timed out, check membership or delivery") from None
    if p.returncode:
        stage = (
            args[args.index("--lab") + 1] if "--lab" in args else "-".join(args[8:10])
        )
        hints = [
            s
            for s in (
                "isolation",
                "disposable",
                "Unknown",
                "timeout",
                "WebSocket",
                "profile",
                "lock",
                "panic",
                "refused",
                "not found",
                "Permission",
                "invalid",
            )
            if s.encode() in p.stderr
        ]
        report("failure", stage=stage, exit=p.returncode, hints=hints)
        raise SystemExit("Lab subprocess failed")
    return p.stdout


class Transport:
    """Measure the adapter, excluding observer, provisioning and Berth."""

    def __init__(self, kind, prefix, cli, room):
        self.kind, self.prefix, self.cli, self.room = kind, prefix, cli, room
        self.worker = None
        self.starts = self.peak = 0

    def start(self):
        if self.kind == "native":
            self.worker = sp.Popen(
                self.prefix + ["--lab", "session"],
                stdin=sp.PIPE,
                stdout=sp.PIPE,
                stderr=sp.DEVNULL,
            )
            self.starts += 1

    def close(self):
        if self.worker:
            self.worker.stdin.close()
            try:
                self.worker.wait(timeout=2)
            except sp.TimeoutExpired:
                self.worker.kill()
                self.worker.wait()
                raise SystemExit("Shutdown timeout") from None
            check(self.worker.returncode == 0, "Worker failure")
            self.worker.stdout.close()
            self.worker = None

    def call(self, op, body=None):
        if self.worker:
            p = self.worker
            p.stdin.write(json.dumps({"op": op, "body": body}).encode() + b"\n")
            p.stdin.flush()
            check(select.select([p.stdout], [], [], 35)[0], "No response")
            raw = p.stdout.readline(8 * 1024 * 1024)
            status = Path(f"/proc/{p.pid}/status").read_text().splitlines()
            rss = next(int(l.split()[1]) for l in status if l.startswith("VmHWM:"))
        else:
            # Only the committed, non-secret synthetic bulletin goes in CLI argv.
            # 0.2.38 lacks --stdin. Never call this with user input.
            args = ["list", self.room, "--limit", "200"]
            if op == "send":
                args = ["send", self.room, "--", body]
            self.starts += 1
            with (
                os.fdopen(os.memfd_create("synthetic"), "w+b") as output,
                sp.Popen(
                    self.cli + ["message", *args],
                    stdout=output,
                    stdin=sp.DEVNULL,
                    stderr=sp.DEVNULL,
                ) as p,
            ):
                end = CLOCK() + 35
                while True:
                    pid, status, usage = os.wait4(p.pid, os.WNOHANG)
                    if pid:
                        p.returncode = os.waitstatus_to_exitcode(status)
                        break
                    if CLOCK() > end:
                        p.kill()
                        raise SystemExit("CLI timeout, delivery uncertain")
                    time.sleep(0.001)
                check(p.returncode == 0, "CLI operation failed")
                rss = usage.ru_maxrss
                output.seek(0)
                raw = output.read(8 * 1024 * 1024)
        self.peak = max(self.peak, rss)
        try:
            result = json.loads(raw)
        except ValueError:
            raise SystemExit("Unexpected lab response") from None
        check("error" not in result, "Transport failed, no retry")
        return result

    def idle(self):
        def ticks():
            if not self.worker:
                return 0
            proc = Path(f"/proc/{self.worker.pid}/stat").read_text().split()
            return int(proc[13]) + int(proc[14])

        before = ticks()
        start = CLOCK()
        time.sleep(3)
        return round(
            (ticks() - before) / os.sysconf("SC_CLK_TCK") / (CLOCK() - start) * 100, 3
        )


def wait_for(fetch, body, sender, mid):
    end = CLOCK() + 15
    while CLOCK() < end:
        rows = fetch()
        hits = [r for r in rows if r["message_id"] == mid]
        if hits:
            check(
                len(hits) == 1
                and hits[0]["content"] == body
                and hits[0]["author_verifying_key"] == sender,
                "Delivery mismatch",
            )
            return hits[0]["content"]
        time.sleep(0.05)
    raise SystemExit("Unobserved delivery")


def prepare(root):
    check(
        sp.check_output(["riverctl", "-V"]).strip() == b"river 0.2.38",
        "Use pinned 0.2.38",
    )
    (root / ".tributary-disposable").touch(exist_ok=False)


def contention(args):
    raw = command(args + ["--lab", "contention"])
    report("contention", **json.loads(raw.splitlines()[-1]))


def probe(root, base, cli):
    prepare(root)
    owner = cli(2, "room", "create", "--name", "Probe", "--nickname", "Sender")[
        "owner_key"
    ]
    member = cli(2, "identity", "whoami", owner)["verifying_key"]
    contention(
        [
            str(BINARY),
            "--transport",
            "native",
            "--river-config-dir",
            str(root / "2"),
            "--node-url",
            base(2)[-1],
            "--room",
            owner,
            "--member",
            member,
        ]
    )


def benchmark(root, base, count):
    prepare(root)
    lanes = 6 if count == 30 else 1
    report("plan", samples=count, warmups_per_lane=WARMUPS, lanes=lanes)

    def lane(kind, number):
        time.sleep(number * 3 + (1 if kind == "cli" else 0))
        samples = count // lanes

        def route(i):
            args = base(i)
            args[args.index("--config-dir") + 1] = str(root / f"{kind}-{number}-{i}")
            return args

        def local(i, *args):
            return json.loads(command(route(i) + list(args)))

        for i in (2, 3):
            Path(root, f"{kind}-{number}-{i}").mkdir(mode=0o700)

        def prefix(i):
            return [
                str(BINARY),
                "--transport",
                "native",
                "--river-config-dir",
                str(root / f"{kind}-{number}-{i}"),
                "--node-url",
                base(i)[-1],
            ]

        key = local(
            2, "room", "create", "--name", "Placeville", "--nickname", "Sender"
        )["owner_key"]
        code = local(2, "invite", "create", key)["invitation_code"]
        command(prefix(3) + ["--lab", "accept"], code.encode())
        report("provisioned", backend=kind, lane=number)
        me, other = [
            local(i, "identity", "whoami", key)["verifying_key"] for i in (2, 3)
        ]
        check(me != other, "Observer shares identity")
        args = prefix(2) + ["--room", key, "--member", me]

        def observer():
            return local(3, "message", "list", key, "--limit", "200")

        transport = Transport(kind, args, route(2), key)
        if kind == "native" and number == 0:
            contention(args)
        cases = {k: [] for k in ("cold", "warm", "confirmed", "catch_up")}
        try:
            for n in range(-WARMUPS, samples):
                start = CLOCK()
                transport.start()
                transport.call("read")
                elapsed = (CLOCK() - start) * 1000
                if n >= 0:
                    cases["cold"].append(elapsed)
                if n != samples - 1:
                    transport.close()
            for n in range(-WARMUPS, samples):
                rev = n % 2
                body = payload(rev, n)
                start = CLOCK()
                transport.call("read")
                read = (CLOCK() - start) * 1000
                start = CLOCK()
                receipt = transport.call("send", body)
                forward = wait_for(observer, body, me, receipt["message_id"])
                sent = (CLOCK() - start) * 1000
                reverse = payload(rev, n + 1000)
                remote = local(3, "message", "send", key, "--", reverse)["message_id"]
                start = CLOCK()
                received = wait_for(
                    lambda: transport.call("reconnect"), reverse, other, remote
                )
                caught = (CLOCK() - start) * 1000
                if n >= 0:
                    for tag, t in zip(
                        ("warm", "confirmed", "catch_up"), (read, sent, caught)
                    ):
                        cases[tag].append(t)
                if number == 0 and n in (0, 1):
                    report(
                        "transport",
                        backend=kind,
                        forward=observed(forward, rev, n),
                        reverse=observed(received, rev, n + 1000),
                    )
            report("completed", backend=kind, lane=number)
            return cases, transport.idle(), transport.peak, transport.starts
        finally:
            transport.close()

    # Independent pairs share the same pinned nodes. No profile is shared.
    with ThreadPoolExecutor(max_workers=lanes * 2) as pool:
        runs = {
            kind: [pool.submit(lane, kind, n) for n in range(lanes)]
            for kind in ("native", "cli")
        }
        for kind, futures in runs.items():
            results = [future.result() for future in futures]
            metrics = {
                tag: stats([t for cases, *_ in results for t in cases[tag]], count)
                for tag in results[0][0]
            }
            report(
                kind,
                **metrics,
                idle_cpu_pct=statistics.median(r[1] for r in results),
                peak_kib=max(r[2] for r in results),
                processes=sum(r[3] for r in results),
            )
