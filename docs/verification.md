# Local verification · 2026-12-26 UTC

Linux x86_64. Minimum tested compiler rustc 1.100.1 (20ddd0171), stable Cargo 1.100.1, Ratatui 0.29.0, Crossterm 0.28.1. Nushell 0.117.0, Python 3.14.10 and pyte 0.8.2. Nix 2.24.9 with nix-command and flakes enabled. Docker 29.9.3. Exact network stack and source revisions are in docs/riverctl.md.

## Passed

- `make help`, `cargo build --offline`, `cargo fmt`, `make ci` including `cargo clippy --locked --all-targets -- -D warnings`, `cargo test --locked` (13 tests), `make build`, PTYs and `cargo fmt --all -- --check`.
- `CARGO_NET_OFFLINE=true make ci` from a clean git checkout-index export without riverctl on PATH, using the populated Cargo cache and a separate pyte directory. `make clean` ran inside that export only.
- `nu -c 'make demo'`, `./dist/tributary --demo --ascii`, `nix run . -- --demo` and `docker run --rm -it tributary:local` displayed DEMO in PTYs and exited successfully with q. `make release` and `sha256sum -c SHA256SUMS` from dist passed. No release was published or installed globally.
- `nix flake check`, `nix build --no-link`, `nix run . -- --version`, `nix develop -c sh -c 'rustc -V; python3 -c "import pyte"; cargo -V'` and `docker build -t tributary:local .`.
- `PYTHONPATH=target/py CAPTURE=1 python3 tests/terminal.py` produced docs/demo.txt from the running demo. Repeated with XDG_CONFIG_HOME pointing at a copy of the full shelltrax example. Inspected rendered snapshots under tests/screens at 120×36, 80×24, 60×16 and 30×7.
- `target/debug/tributary --doctor --river-config-dir /tmp/no-such-profile` with the pinned executable on PATH. Help and version succeeded. Expected nonzero exits for redirected demo input, missing executable and malformed node URL.
- `make integration` passed the real private PTY exchange three times, including a run delaying Bob's send until after the overlap window. Alice received exactly one marker and Bob verified the exact reply, parent ID and author. The gap, second room, draft, reopen, terminal and child assertions passed. A separate initial two-peer CLI probe also passed.

- `TEST_TIMEOUT=1 PYTHONPATH=target/py python3 tests/fake.py` confirmed that a hung send becomes unknown after 45 seconds, keeps its draft and is not retried on reconnect. `PYTHONPATH=target/py python3 tests/crash.py` used a Linux subreaper to verify child termination after abrupt client death.

## Failures and coverage boundaries

- First Nix invocation lacked experimental features. The first enabled flake check exhausted /tmp copying the Cargo build tree. Symlinking the vendor directory and installing just the executable fixed it.
- Early harness checks rejected the host-mounted sysfs network listing. The runner now checks /proc/net/dev inside the verified namespace. pyte's display helper also failed on a wide emoji cell. The capture reads cells directly.
- A repeat integration run concurrent with three builds stopped at invite acceptance. The original 35-second lab wrapper grouped timeouts and JSON parse failures, so the precise cause is unknown. The runner now distinguishes them and gives provisioning commands 90 seconds. The TUI's own timeout remains 45 seconds. The next Nushell run passed through private teardown.
- The optional timeout test initially caught a refresh hint masking the unknown result. Send warnings now take priority. The permission test initially raced a simulated re-key. It now verifies read-only behavior on a stable stream before running the separate re-key scenario.
- No real re-key was induced. Exit 75 followed by 1 is a fake-CLI check. No browser client, personal River setup, public network, real desktop WezTerm session, NixOS host, cross-platform build or global installation was tested. Terminal restoration covers ordinary exit, Ctrl-C and unwinding via a guard. Forced process death cannot run destructors.

## River readiness

GitHub Actions portable checks passed for main at 21209ad in run 51983854176. On feature/river-readiness, make ci, make probe-lab and make release passed locally. The probe connected to the isolated node, rejected an invalid WebSocket route and left no profile artifacts. Fake CLI tests exercised malformed option combinations and a JSON error with a successful exit code. No public endpoint was contacted by the probe.

## Milestone 2

The earlier test count and browser exclusions describe the baseline. See [Milestone 2](milestone-2.md) for the current matrix. Run `make recovery` separately from portable CI. It uses the same private namespace checks as integration and a longer bounded deadline for two-room recovery. The synthetic bootstrap invitation travels via upstream argv during provisioning. Network namespaces do not hide process arguments from host observers. Never substitute personal profiles, real invitations or sensitive text.

The checked-in direct snapshots come from the TestBackend with fictional data. Regenerate with `UPDATE_SNAPSHOTS=1 cargo test --locked` only when reviewing intentional layout changes. The fake CLI models stdin support separately for public and private operations. The tested real binaries have no private stdin input.

The extended `TEST_TIMEOUT=1 PYTHONPATH=target/py python3 tests/fake.py` run passed. The simulated hang exceeded 45 seconds, preserved the draft and produced an unknown outcome. Reconnect did not submit another write.
