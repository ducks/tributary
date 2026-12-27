"""Rehearse a verified native release with only its recorded ELF dependencies."""

import hashlib
import json
import os
import platform
import pty
import select
import subprocess
import sys
import tarfile
import tempfile
import termios
import time
from pathlib import Path


def run(*cmd):
    return subprocess.check_output(cmd, timeout=90)


def demo(command):
    master, slave = pty.openpty()
    termios.tcsetwinsize(slave, (28, 104))
    before = termios.tcgetattr(slave)
    with subprocess.Popen(
        [*command, "--demo"], stdin=slave, stdout=slave, stderr=slave
    ) as child:
        try:
            screen = b""
            end = time.monotonic() + 15
            while time.monotonic() < end:
                if select.select([master], [], [], 0.2)[0]:
                    screen += os.read(master, 65536)
                    if b"DEMO" in screen and b"Placeville" in screen:
                        os.write(master, b"q")
                        if child.wait(timeout=5) or termios.tcgetattr(slave) != before:
                            raise RuntimeError("Terminal cleanup failed")
                        return
                if child.poll() is not None:
                    break
            raise RuntimeError("Isolated demo failed")
        finally:
            if child.poll() is None:
                child.kill()
            os.close(master)
            os.close(slave)


def rehearse(archive, stage):
    run(
        "gh",
        "attestation",
        "verify",
        archive,
        "--repo",
        "ducks/tributary",
        "--signer-workflow",
        "ducks/tributary/.github/workflows/release.yml",
    )
    with tarfile.open(archive) as package:
        prefix = archive.name.removesuffix(".tar.gz")
        report = json.load(package.extractfile(prefix + "/runtime.json"))
        binary = package.extractfile(prefix + "/tributary").read()
    if report["arch"] != platform.machine():
        raise RuntimeError("Choose a native archive")
    runtime = next(r for r in report["runtime"] if r["base"] == "ubuntu:24.04")
    for path, expected in runtime["sha256"].items():
        data = (
            binary
            if path == "/media/tributary"
            else run(
                "docker",
                "run",
                "--pull=never",
                "--rm",
                "--network",
                "none",
                "--read-only",
                "--user",
                "65532:65532",
                runtime["image_id"],
                "cat",
                path,
            )
        )
        if hashlib.sha256(data).hexdigest() != expected:
            raise RuntimeError(f"Unexpected bytes for {path}")
        target = stage / Path(path).name
        target.write_bytes(data)
        target.chmod(0o500)
    command = [
        "bwrap",
        "--unshare-all",
        "--die-with-parent",
        "--clearenv",
        "--dev",
        "/dev",
        "--proc",
        "/proc",
        "--tmpfs",
        "/tmp",
        "--ro-bind",
        stage,
        "/app",
        "--symlink",
        "app",
        "/lib64",
        "--symlink",
        "app",
        "/lib",
        "--setenv",
        "LD_LIBRARY_PATH",
        "/app",
        "--setenv",
        "TERM",
        "xterm-256color",
        "--setenv",
        "HOME",
        "/tmp",
        "--chdir",
        "/",
        "/app/tributary",
    ]
    library = stage / "libgcc_s.so.1"
    held = stage.parent / "held"
    library.rename(held)
    result = subprocess.run(
        [*command, "--version"], capture_output=True, check=False, timeout=10
    )
    if not result.returncode or b"libgcc_s.so.1" not in result.stderr:
        raise RuntimeError("Missing-library control did not fail as expected")
    held.rename(library)
    demo(command)
    print("Signature, runtime hashes, missing-libgcc control and isolated demo passed")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        folder = Path(tmp) / "stage"
        folder.mkdir()
        rehearse(Path(sys.argv[1]), folder)
