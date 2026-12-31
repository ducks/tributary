# Milestone 2.5 · Linux distribution

[Install and roll back](install.md) · [First release](https://github.com/ducks/tributary/releases/tag/v20261227.0.0) · [Signed build](https://github.com/ducks/tributary/actions/runs/52167401648)

## Rehearse a build

Run `make package` on each native Linux architecture with Rust, Docker and Python 3.11+. The build vendors the locked crate set, compiles offline in a Debian container and collects third-party notices. Clean Debian 12 and Ubuntu 24.04 containers run without networking as UID 65532 with read-only roots. Checks include rejecting a damaged package, installing twice and driving the demo through a pseudo-terminal.

The Anyware inventory covers the tested demo entry point. Each runtime.json records the base image ID, glibc version and SHA-256 for the executable and each resolved library or loader. On x86-64 the demo used the loader, libc and libgcc_s. ARM64 also needed libm. These are host dependencies. Do not freeze system updates to match their hashes. Live operation additionally needs riverctl, a profile, network access and a node. See [River compatibility](riverctl.md).

For a stricter replay, use the native signed archive, authenticated GitHub CLI, Python 3.11+, Docker with the exact recorded Ubuntu image cached, and bubblewrap with user namespaces enabled.

    python3 scripts/rehearse.py target/public25/tributary-20261227.0.0-linux-x86_64.tar.gz

The script verifies provenance, rechecks the binary and library bytes, withholds libgcc_s to confirm failure, then restores it and checks the isolated demo and terminal cleanup. This replay passed on x86-64. It exercises only the demo. The separate NixOS test builds the flake package and boots a clean VM with an ordinary user and no River CLI. On x86-64 Linux with KVM run `nix build .#guest-test --no-link -L`.

## Publish

1. Update the package version, lockfile, install examples and site links for a new tag. Run `make ci` and the private recovery lab with the pinned CLI. Review notices, upstream companion hashes and the supported architectures.
2. Dispatch the signed Linux workflow on main. Check both native builds and download the signed-linux artifact. Record the run's full source commit. For each archive, runtime report and SHA256SUMS, substitute its name and that commit below.

       gh attestation verify "$file" --repo ducks/tributary --bundle tributary.sigstore.json --signer-workflow ducks/tributary/.github/workflows/release.yml --source-digest "$commit"

3. Run `sha256sum -c SHA256SUMS` in the artifact directory. Create a fresh version tag at the verified commit and publish the six files together. Download the public assets again and repeat verification. Preserve previous releases for rollback. Check both download links on [the site](https://tributary.getmoist.dev/).

For v20261227.0.0 the signed source was `f20367cc13a460cfe0c1b292e6e41d3afb230ed6`. The optional x86-64 companion comes directly from River. Its version and dynamic dependencies were checked on both bases. The official executable also passed the private two-room recovery lab.

## Native lab exclusion

Keep the default features for all release binaries. The locked dependency inventory includes optional packages. Use `cargo tree --locked -e normal,build` to distinguish the default linkage from `cargo tree --locked -e normal,build --features native`. The latter links LGPL code and embeds contract Wasm. Before any distribution review the exact licenses, notices, corresponding sources, Wasm provenance and a tested user relinking path. The local Nix native-lab output is experimental. Do not include it in the installer or release archives.
