"""Build and rehearse native Linux archives on each release runner."""

import hashlib
import json
import os
import platform
import pty
import select
import shutil
import subprocess as sp
import sys
import termios
import tempfile
import time
import tomllib
from pathlib import Path

ARCH = platform.machine()
VERSION = tomllib.loads(Path("Cargo.toml").read_text())["package"]["version"]
NAME = f"tributary-{VERSION}-linux-{ARCH}"
DIST = Path("dist").resolve()
BASES = ["debian:bookworm-slim", "ubuntu:24.04"]


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def capture(*args, **kwargs):
    return sp.check_output(args, text=True, timeout=90, **kwargs)


def notices(stage, dest):
    packages = json.loads(
        capture(
            "cargo",
            "metadata",
            "--format-version",
            "1",
            "--frozen",
            "--filter-platform",
            f"{ARCH}-unknown-linux-gnu",
            cwd=stage,
        )
    )["packages"]
    with dest.open("wb") as output:
        for package in sorted(packages, key=lambda p: p["id"]):
            if package["source"] is None:
                continue
            folder = Path(package["manifest_path"]).parent
            files = sorted(
                f
                for f in folder.iterdir()
                if f.name.lower().startswith(
                    ("license", "licence", "copying", "notice")
                )
                and f.is_file()
            )
            if not files:
                raise RuntimeError(f"Review notices for {package['name']}")
            for file in files:
                output.write(
                    f"\n{folder.name} · {package['license']} · {file.name}\n".encode()
                )
                output.write(file.read_bytes() + b"\n")


def container(image, directory, tty=False):
    return [
        "docker",
        "run",
        "--rm",
        "--network",
        "none",
        "--read-only",
        "--user",
        "65532:65532",
        "--cap-drop=ALL",
        "--security-opt=no-new-privileges",
        "--tmpfs",
        "/tmp:exec,mode=1777",
        "-e",
        "HOME=/tmp",
        "-e",
        "TERM=xterm-256color",
        "-v",
        f"{directory}:/media:ro",
        "-w",
        "/tmp",
        *(["-it"] if tty else []),
        image,
        "sh",
        "-ec",
    ]


def inventory(image, folder):
    # Only execute ldd on our own just-built binary.
    output = capture(
        *container(image, folder),
        """
        getconf GNU_LIBC_VERSION
        libs=$(ldd /media/tributary)
        echo "$libs" | awk '{for (i=1;i<=NF;i++) if (substr($i,1,1)=="/") {print $i; break}}' >/tmp/libs
        for file in /media/tributary $(cat /tmp/libs); do
            sha256sum "$file"
        done
    """,
    )
    libc, *lines = output.splitlines()
    hashes = {path: sha for sha, path in (line.split() for line in lines)}
    names = {Path(p).name for p in hashes}
    loader = {"x86_64": "ld-linux-x86-64.so.2", "aarch64": "ld-linux-aarch64.so.1"}[
        ARCH
    ]
    expected = {"tributary", "libgcc_s.so.1", "libc.so.6", loader}
    if ARCH == "aarch64":
        expected.add("libm.so.6")
    if names != expected:
        raise RuntimeError(f"Review runtime change: {names}")
    return {
        "base": image,
        "image_id": capture(
            "docker", "image", "inspect", image, "--format", "{{.Id}}"
        ).strip(),
        "libc": libc,
        "sha256": hashes,
    }


def rehearse(image, archive):
    # Only this archive is mounted. Fresh home, no compiler, no outbound network.
    command = f"""
        tar xzf /media/{archive.name}
        cd {NAME}
        cp tributary intact
        echo damaged >> tributary
        if ./install >/dev/null 2>&1; then exit 1; fi
        test ! -e /tmp/.local/bin/tributary
        mv intact tributary
        ./install
        ./install
        cd /
        test "$(/tmp/.local/bin/tributary --version)" = 'tributary {VERSION}'
        exec /tmp/.local/bin/tributary --demo
    """
    master, slave = pty.openpty()

    termios.tcsetwinsize(slave, (28, 104))
    process = sp.Popen(
        [*container(image, archive.parent, True), command],
        stdin=slave,
        stdout=slave,
        stderr=slave,
    )
    os.close(slave)
    try:
        data = b""
        until = time.monotonic() + 40
        while time.monotonic() < until and process.poll() is None:
            if not select.select([master], [], [], 0.2)[0]:
                continue
            try:
                data += os.read(master, 65536)
            except OSError:
                break
            if b"DEMO" in data and b"Placeville" in data:
                os.write(master, b"q")
                if process.wait(timeout=8) == 0:
                    print(
                        image, "tamper rejection, installation and offline demo passed"
                    )
                    return
                break
        raise RuntimeError(data[-700:])
    finally:
        os.close(master)
        if process.poll() is None:
            process.kill()
        process.wait()


def package(stage, root):
    folder = root / NAME
    folder.mkdir()
    shutil.copy2(stage / "target/release/tributary", folder)
    shutil.copy2("packaging/install", folder)
    for file in [
        "docs/install.md",
        "docs/recovery.md",
        "config.toml.example",
        "theme.toml.example",
    ]:
        shutil.copy2(file, folder)
    notices(stage, folder / "THIRD-PARTY.txt")
    (folder / "completions").mkdir()
    for name, shell in [
        ("tributary.bash", "bash"),
        ("_tributary", "zsh"),
        ("tributary.fish", "fish"),
        ("tributary.nu", "nushell"),
        ("tributary.ps1", "powershell"),
        ("tributary.elv", "elvish"),
    ]:
        (folder / "completions" / name).write_text(
            capture(folder / "tributary", "--completions", shell)
        )
    for image in BASES:
        if sp.run(
            ["docker", "image", "inspect", image],
            stdout=sp.DEVNULL,
            stderr=sp.DEVNULL,
            check=False,
        ).returncode:
            sp.run(["docker", "pull", image], check=True)
    report = {
        "version": VERSION,
        "arch": ARCH,
        "entry": "tributary --demo",
        "runtime": [inventory(base, folder) for base in BASES],
    }
    (folder / "runtime.json").write_text(json.dumps(report, indent=2) + "\n")
    files = sorted(p for p in folder.rglob("*") if p.is_file())
    (folder / "FILES.sha256").write_text(
        "".join(f"{digest(p)}  {p.relative_to(folder)}\n" for p in files)
    )
    media = root / "media"
    media.mkdir()
    archive = media / (NAME + ".tar.gz")
    sp.run(
        [
            "tar",
            "--sort=name",
            "--owner=0",
            "--group=0",
            "--numeric-owner",
            "--mtime=@0",
            "-czf",
            archive,
            "-C",
            root,
            NAME,
        ],
        check=True,
    )
    for base in BASES:
        rehearse(base, archive)
    DIST.mkdir(exist_ok=True)
    shutil.copy2(archive, DIST)
    shutil.copy2(folder / "runtime.json", DIST / (NAME + ".runtime.json"))
    print(digest(archive), archive.name)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(dir=Path("target").resolve()) as temp:
        root = Path(temp)
        if len(sys.argv) > 1:
            stage = Path(sys.argv[1]).resolve()
        else:
            stage = root / "build"
            sp.run(["sh", "scripts/build-linux.sh", stage], check=True)
        package(stage, root)
