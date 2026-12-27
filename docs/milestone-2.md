# Milestone 2 · Identity, privacy and direct messages

## Recommendation

For a personal Builders room, start with a disposable recovery drill. Keep a working browser profile, use an encrypted vault and verify both full keys. Browser export compatibility remains untested. **Avoid sensitive DMs on either tested CLI build.** Both require the body in process arguments and can keep a plaintext sender cache. A private lab routing check cannot establish end-to-end confidentiality.

## Implementation sequence

1. Audit the two local command surfaces, verify isolation and run the existing regression suite.
2. Share a bounded export and restore service across the TUI and CLI. Verify full public keys.
3. Keep DM drafts and pending writes scoped to the profile, carrier and both member keys. Gate each body transport independently.
4. Exercise recovery and routing through real isolated peers, then document the coverage boundaries.

## Evidence

| Environment | Operation | Result |
| --- | --- | --- |
| Offline simulation | Placeville Alice and Bob, Builders invitation, draft separation, reconnect, missing backup | Passed through a PTY. No live operations. |
| Portable fake CLI | Protected room and DM input, unsupported capabilities, cancellation, redaction, malformed output and interrupted sends | Passed in fixtures only. |
| Private Berth, original CLI | Public room compatibility send, reply, reconnect, private drafts and terminal cleanup | Passed. |
| Private Berth, newer CLI | Room send and reply through stdin | Passed with both argv opt-ins disabled in Tributary. |
| Private Berth, original CLI | DM compatibility mode, incoming response, two plausible targets, duplicate invitations to one target | Passed. Bob independently saw the expected marker. It was absent from room history. |
| Private Berth, original CLI | Two independent room backups, 0600, no replacement, original profile moved aside, separate imports, same-key and conflicting reimport refusal | Passed. The second run drove one backup and one restore in the TUI, the others through Tributary's CLI. |
| Private Berth, restored client | Missing old outgoing copy, fresh DM from original identity verified by Bob | Passed with explicit DM argv permission. |
| Protected DM on real peers | No supported stdin on either build | Blocked upstream. |
| Browser identity migration | Matching gateway and account | Untested. No personal account accessed. |

Private testing used Linux, Berth 20261226.3.0 at 89f222ef, Freenet 1.0.0 at 7907b3fce619, fdev 0.3.344 and two River 0.2.37 builds at 915afa53 and 10ec0f33. See [transport evidence](riverctl.md) for the full revisions, contract hash and capability table. The second River build came from an adjacent checkout. No upstream changes were needed.

The final portable run passed 17 Rust tests, all PTY scripts, Clippy and formatting. Ruff, Nix flake checks, the release build, SHA256SUMS verification and the standalone probe passed. The private runs took place during development. The final attempt-ID guard and compact fingerprint collision check were added after the private recovery run.

The staged Berth executable initially pointed to a missing file. Rebuilding the pinned revision in the ignored build tree restored the harness. The host filesystem ran out of space during local compilation. After temporary build cleanup and space becoming available, the checks passed. No upstream checkout, personal profile or system setting was changed.

## Reproduce

From the repository root with the dependencies in [verification](verification.md) and the private tooling in [riverctl](riverctl.md), run the following individually.

    make demo
    make ci
    make probe-lab
    make integration
    make recovery
    make release
    nix --extra-experimental-features 'nix-command flakes' flake check

To require stdin for Tributary room sends and replies, use this Bash command with the newer build first on PATH. The harness provisions synthetic accounts and uses a separate peer CLI for independent observations.

    PATH="$PWD/../river/target/debug:$PWD/target/lab/bin:$PATH" PYTHONPATH="$PWD/target/py" python3 tests/lab.py --stdin-only

The private harness requires permission to start an isolated network namespace. The two ordinary peers use separate profiles and ports inside a disposable network with a gateway. Synthetic bootstrap credentials are passed to upstream invite accept by argv. The client has no raw invitation-code entry.

## Changes by file

| Files | Changes |
| --- | --- |
| src/config.rs, config.toml.example | Identity subcommands, separate compatibility opt-ins and named profiles on startup |
| src/identity.rs, Cargo.toml, Cargo.lock | Native armor and CBOR checks, atomic no-clobber output and verified stdin restore |
| src/service.rs, src/transport.rs | Bounded private subprocesses, help detection, stdin writers and cancellation |
| src/direct.rs, src/wire.rs | Full-key routing, DM decoding, invite filters and room creation |
| src/main.rs, src/model.rs, src/workspace.rs | Identity UI, independent threads, attempts, drafts, refresh and reminders |
| src/demo.rs, src/input.rs, src/ui.rs | Simulated workflows, shortcuts, destination labels and invitation review |
| src/tests.rs, tests/screens/ | State tests and terminal captures at four sizes |
| tests/fake-riverctl, tests/fake.py, tests/privacy.py, tests/terminal.py | Hostile input, cancellation, protected mode, terminal output and cleanup |
| tests/lab.py, tests/recovery.py, Makefile | Opt-in private tests for recovery and protected room writes |
| README.md, CHANGELOG.md, docs/ | Walkthrough, recovery routes, transport boundaries and evidence |

## Remaining limitations

- Colliding roster IDs are covered by synthetic checks. The live invitation test used one sender. An ambiguous roster blocks the current route. The invitation target is an upstream-rendered prefix and the upstream selector rejects multiple distinct valid targets.
- The upstream command delivered the synthetic invitations and created private rooms. Tributary's outgoing invite and room creation controls have no independent live TUI verification. No public room was created.
- Interrupted operations and lost responses use hostile fixtures. A filesystem full during backup, a real membership change during submission and a real post-submit network break were not induced. CLI operations cannot atomically lock membership from check through send.
- Editing, deletion, reactions as writes and desktop notifications remain deferred. Profile changes use restart. Backup indicators are session-only. The client stores no additional transcript.

## Minimal upstream request

Add `riverctl dm send ROOM RECIPIENT --stdin` using the newer public message text reader. Require exactly one body source, preserve UTF-8 and whitespace through EOF, keep the current JSON receipt and never echo input in errors. Include a test for an empty stream, multiline Unicode and a leading dash. This removes the process-argument exposure for DM bodies. The sender cache needs a separate privacy decision.
