# Install Tributary on Linux

Choose x86_64 for most Intel and AMD computers or aarch64 for 64-bit ARM. Check with `uname -m`. The release uses glibc. The offline demo needs no account, node, Rust toolchain or network connection.

Download your archive from https://github.com/ducks/tributary/releases and verify it before extracting. In the commands below substitute your architecture if necessary. GitHub CLI verification requires a recent authenticated gh. The signed provenance binds the archive to the repository workflow. SHA256SUMS alone checks integrity.

    gh attestation verify tributary-20261227.0.0-linux-x86_64.tar.gz --repo ducks/tributary --signer-workflow ducks/tributary/.github/workflows/release.yml
    tar -xzf tributary-20261227.0.0-linux-x86_64.tar.gz
    cd tributary-20261227.0.0-linux-x86_64
    ./tributary --demo

Press Space, type place, press Enter and then m and d to see a direct conversation. Press q to exit. Launching without options also offers a demo.

## Keep it

Run `./install` inside the extracted folder. The installer uses sh, tar and standard Linux coreutils. It verifies FILES.sha256 and copies the executable into ~/.local/bin without sudo. Run `~/.local/bin/tributary --demo`. To use the short command, add ~/.local/bin to PATH. In Nushell, use the following in config.nu once.

    $env.PATH = ($env.PATH | prepend ($nu.home-dir | path join '.local/bin'))

The archive includes completions for Bash, Zsh, Fish, Elvish, PowerShell and Nushell. In Nushell, run the following once and add the second line to config.nu. Use a fresh filename if you already have a completion file.

    tributary --completions nushell | save ~/.config/nushell/tributary.nu
    source ~/.config/nushell/tributary.nu

## Connect deliberately

On x86-64, `./install --with-riverctl` also fetches the separate [River CLI 0.2.37](https://github.com/freenet/river/releases/tag/riverctl-v0.2.37) directly from upstream over HTTPS using curl. It verifies the pinned SHA-256 before extraction. This CLI uses LGPL-3.0-only. [Source and license](https://github.com/freenet/river/tree/99788ef7e2f8d983f23b987c7ae33b548631c29a). No River executable is inside the Tributary archive. No official Linux ARM CLI archive is supplied by that release.

You need a running Freenet node and a River CLI profile for live rooms. Start with `tributary --doctor` to check the selected executable offline. Use `tributary --doctor --probe` to contact the configured node with a temporary profile. Check the endpoint and profile before approving live access. If ~/.local/bin is outside PATH, supply the absolute path with --riverctl. See recovery.md before using personal data. A browser login does not create a CLI identity. The official CLI exposes message bodies through process arguments. Sending is disabled unless you explicitly accept the corresponding exposure. Keep sensitive content out of compatibility mode.

## Offline transfer and rollback

Keep the original tarball, signature bundle and the release URL. Verify the archive on a trusted connected machine. Carry its digest via a trusted independent channel and compare again after transfer. The JSON inventory records the loader, libc, libgcc and executable hashes observed on each clean base. Libraries come from your OS and can change with security updates. Use a matching supported Linux base. Avoid copying system libraries onto another distribution.

To upgrade, move the existing ~/.local/bin/tributary to a backup filename, install the next release and try the demo. To roll back, move the new executable aside and restore the old one. To uninstall, remove just the executable and any completions you installed. Leave the separate River profile and backups intact.
