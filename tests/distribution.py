"""No profile, no network, and no toolchain needed by the installed application."""

import os
import shutil
import subprocess
import tempfile
from pathlib import Path

from terminal import Session, binary

with tempfile.TemporaryDirectory() as home:
    os.environ.update(HOME=home, XDG_CONFIG_HOME=home)
    for shell in ["bash", "zsh", "fish", "elvish", "powershell", "nushell"]:
        result = subprocess.check_output([binary, "--completions", shell], timeout=5)
        assert b"tributary" in result and b"demo" in result
        if shell == "nushell" and shutil.which("nu"):
            Path(home, "tributary.nu").write_bytes(result)
            subprocess.run(
                [
                    "nu",
                    "--no-config-file",
                    "-c",
                    "source tributary.nu; which tributary | length",
                ],
                cwd=home,
                check=True,
            )
    with Session() as t:
        t.wait("Explore the offline demo", 4)
        t.send("\r")
        t.wait("Placeville", 4)
        t.quit()
    assert not Path(home, ".local/share/river").exists()
print("Shell completions and offline onboarding passed")
