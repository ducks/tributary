"""Capability and selection checks. This test needs neither a node nor a profile."""

import os
import subprocess as sp
import sys
import tempfile
from pathlib import Path

from terminal import Session, binary

with tempfile.TemporaryDirectory() as tmp:
    os.environ.update(HOME=tmp, XDG_CONFIG_HOME=tmp, PATH=tmp)
    native = [binary, "--transport", "native"]
    report = sp.run([*native, "--doctor"], check=False, capture_output=True, timeout=5)
    if sys.argv[1:] == ["enabled"]:
        assert report.returncode == 0 and b"gaps possible" in report.stdout
        assert b"--transport cli" in report.stdout
        denied = sp.run(
            [
                *native,
                "--lab",
                "session",
                "--member",
                "1" * 32,
                "--room",
                "1" * 32,
                "--river-config-dir",
                tmp,
                "--node-url",
                "ws://127.0.0.1:7502",
            ],
            input=b"",
            check=False,
            capture_output=True,
            timeout=3,
        )
        assert denied.returncode and b"Berth" in denied.stderr
    else:
        assert report.returncode and b"--features native" in report.stderr
    default = sp.run([binary, "--doctor"], check=False, capture_output=True, timeout=5)
    assert default.returncode and b"Missing riverctl" in default.stderr
    with Session("--transport", "native", "--demo") as term:
        term.wait("DEMO", 4)
        assert not term.children
        term.quit()
    assert not list(Path(tmp).iterdir())
print("Transport selection, no fallback and offline demo passed")
