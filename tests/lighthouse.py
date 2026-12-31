"""Offline, byte-exact transport fixture. No publisher or URL resolution."""

import hashlib
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1] / "fixtures/placeville"
CASE = json.loads((ROOT / "flood.json").read_bytes())


def digest(data):
    return hashlib.sha256(data).hexdigest()


def payload(revision, sample):
    item = CASE["revisions"][revision]
    snapshot = json.loads((ROOT / item["snapshot"]).read_bytes())["body"]
    if (
        snapshot["entries"]["news"] != item["destination"]
        or snapshot["revision"] != item["sequence"]
        or item["destination"] != {"contract": item["contract"], "path": CASE["path"]}
    ):
        raise ValueError("Fixture destination mismatch")
    raw = (ROOT / item["file"]).read_bytes()
    if digest(raw) != item["sha256"]:
        raise ValueError("Fixture digest mismatch")
    return (
        json.dumps(
            {
                "logical_id": CASE["logical_id"],
                "entry": CASE["entry"],
                "revision": item["revision"],
                "sequence": item["sequence"],
                "destination": item["destination"],
                "sample": sample,
                "sha256": item["sha256"],
            },
            sort_keys=True,
            separators=(",", ":"),
        )
        + "\n"
        + raw.decode()
    )


def observed(body, revision, sample):
    if body != payload(revision, sample):
        raise ValueError("Transport changed the payload")
    header, data = body.split("\n", 1)
    row = json.loads(header)
    if digest(data.encode()) != row["sha256"]:
        raise ValueError("Unverified content")
    return dict(row, payload_sha256=digest(body.encode()), scope="transport-only")


if __name__ == "__main__":
    import sys

    if len(sys.argv) == 2 and sys.argv[1] in ("A", "B"):
        sys.stdout.buffer.write(payload(int(sys.argv[1] == "B"), 0).encode())
    elif sys.argv[1:] in (["--verify", "A"], ["--verify", "B"]):
        raw = sys.stdin.buffer.read(131073)
        print(json.dumps(observed(raw.decode(), int(sys.argv[2] == "B"), 0)))
    elif len(sys.argv) != 1:
        raise SystemExit("usage: lighthouse.py [ [--verify] A|B ]")
    else:
        for i, suffix in enumerate(("12", "13")):
            msg = payload(i, 0)
            check = observed(msg, i, 0)
            assert check["logical_id"] == "placeville/flood-1"
            assert check["destination"] == {
                "contract": "1" * 30 + suffix,
                "path": "/news/flood-1.html",
            }
            assert ("closed" if not i else "reopened") in msg
            for bad in (
                msg.rstrip(),
                msg.replace("/news/", "/News/"),
                payload(1 - i, 0),
            ):
                try:
                    observed(bad, i, 0)
                except ValueError:
                    continue
                raise AssertionError("Accepted changed bytes")
            print(json.dumps(check))

        # Check the recorded digests against the fixture without running a lab.
        evidence = ROOT.parents[1] / "docs/native-evidence.json"
        records = json.loads(evidence.read_bytes())["benchmark"]
        seen = set()
        for record in records:
            if record["case"] != "transport":
                continue
            for direction in ("forward", "reverse"):
                row = record[direction]
                i = ("A", "B").index(row["revision"])
                sample = row["sample"]
                assert observed(payload(i, sample), i, sample) == row
                seen.add((record["backend"], direction, i))
        assert seen == {
            (backend, direction, i)
            for backend in ("native", "cli")
            for direction in ("forward", "reverse")
            for i in range(2)
        }
