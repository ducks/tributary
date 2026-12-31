# Native River decision · 2026-12-31 UTC

**Keep riverctl for daily use.** A reused ApiClient substantially improved warm operations in this private lab. It still lacks a supported event and recovery interface. The native adapter is a Linux-only, disposable-room experiment. No account migration, release, or automatic backend selection.

## Clean start

From the repository root on x86_64 Linux, use stable Rust with rustfmt and clippy, Make, Python 3.11+ with venv, and a C toolchain. Fetch dependencies before entering the lab. Ordinary checks require no sibling trees, daemon, account or live River node.

```sh
python3 -m venv target/m3/venv
. target/m3/venv/bin/activate
python3 -m pip install pyte==0.8.2
cargo fetch --locked
make ci
make native-check
target/debug/tributary --transport native --doctor
target/debug/tributary --demo --transport native
```

Expect the default build to reject native selection, the feature build to report the library version, snapshot limit and CLI route, and both to pass offline demo and privacy checks. Press q in the demo. Both builds default to --transport cli. Rebuild with `make build` to restore a default debug executable. Nix users can use `nix develop` for tools and `nix build .#native-lab --no-link` for the optional binary. The default flake and installer stay on CLI.

### Live opt-in

On a machine permitting Berth's Linux network namespaces, provision Berth 20261226.3.0 (89f222ef8679c5051683287c06b18dc9e6f4dd98), freenet 1.0.0 (7907b3fce619), fdev 0.3.344 and riverctl 0.2.38 outside the namespace. See docs/riverctl.md for Berth runtime provisioning. Use the release CLI or `cargo install --locked riverctl --version '=0.2.38'`. Check PATH including any local target/lab/bin overrides. Run these targets sequentially, each in a fresh lab.

```sh
berth --version
freenet --version
fdev --version
riverctl -V
make native-probe
make native-lab
make native-faults
make native-bench
make dm-rejoin
```

The standalone native-probe prints contention timings only after provisioning a room. For the comparison expect private node probes, a plan, provisioning, contention timings and two transport records per backend, then summaries with n=2 (smoke) or n=30. The fault test should report one copy after discarded acknowledgement and a retention gap on both paths. DM rejoin is an existing CLI regression. Allow several minutes per target. Only use synthetic content. Pinned CLI message send takes positional text, so these benchmark arguments contain exclusively the published test fixture. No invite, key backup or private text goes into new arguments. The invitation code travels by pipe into a fresh observer profile.

tests/lab.py creates a temporary HOME and XDG directories, verifies the peers share a distinct namespace, runs Berth down in finally and removes temporary profiles. If setup fails, check versions, namespace support, ports and node startup. Never point these tests at an existing network. After forced termination, run `berth down` from the surviving disposable project with its temporary HOME before removing that project. A timeout during send is uncertain. Inspect the observer and discard the lab instead of repeating a write. Restore the CLI build with `make build`. Deactivate the venv with `deactivate` and remove only the generated target/m3/venv and target/m3/native if desired.

The live TUI test launches the feature binary inside that namespace with --transport native, --room OWNER, --member FULL_KEY, --river-config-dir DIR and --node-url URL. It confirms consent, reads a snapshot, checks b shows the CLI route and keeps a draft across R. Only loopback ports 7502 and 7503 with the exact lab endpoint, a direct child of the marked temporary HOME, and an existing matching identity are accepted. These checks prevent accidents. They do not authenticate a hostile host.

## What upstream exposes

Inspected https://github.com/freenet/river at the earlier study's 99788ef7e2f8d983f23b987c7ae33b548631c29a (0.2.37), the published 0.2.38 crate and matching tag commit e7abecd8a35692e6168c0d4904d3ee40610bd41e, and newer HEAD f0f8069b4f862336ab73aff172af1d537ba3e7bc. The last two had identical cli and common sources (cli tree 5c1d24012a2eb7a3946286f9fa4274f09afeb08e). The older api.rs blob also matches. The experiment links the registry package with river-core 0.8.0. No fork. Symbols below refer to cli/src/api.rs on both newer commits unless otherwise specified.

| Operation | Structured result or limitation | Native decision |
| --- | --- | --- |
| Room snapshots | ApiClient::get_room returns ChatRoomStateV1 and may migrate. river-core recent_messages.display_messages and effective_text supply public text. room_display_secrets, message_display_with_mentions and unseal_nickname_display are crate-private. | Continue public-format snapshots. Defer encrypted display and mentions. |
| Send | ApiClient::send_message and send_reply return MessageId. update_room_state may precede a network error. commands/message.rs execute formats CLI output. | Continue plain sends. Defer replies and exact rejection classification after submission. |
| Subscribe | ApiClient::subscribe_and_stream and stream_messages print formatted events and return Result<()>. EventSelection selects printed events. | Defer. No typed cursor or readiness contract. |
| Cancellation | The receive loop awaits WebApi under web_api.lock() with a 500 ms receive timeout. No public typed unsubscribe or drain handle here. | Adopt local read cancellation and discard that connection. Defer shared subscription cancellation. |
| Profile ownership | ApiClient::new, storage, list_rooms (Vec<RoomListing>), storage.rs Storage::load_rooms and with_lock, self_identity, room_anchor and KeyIntent::Write. Storage reads may repair state. | Adopt exclusive lab ownership. Keep identity and recovery on CLI. |
| DMs | commands/dm.rs execute consumes ApiClient, prints results and returns Result<()>. execute_list and execute_send are private. | Defer. Use CLI for room-scoped keys, outgoing copies and rejoin. |
| Invites | ApiClient::create_invitation returns secret text. accept_invitation and accept_invitation_struct return structured results. DM execute_invite and execute_accept are private commands. | Adopt pipe-fed room join only for provisioning. Defer user workflows to CLI confirmation. |

## Boundaries and recovery

src/transport.rs routes the existing jobs and result events. src/native.rs owns one client per generation on a separate current-thread Tokio runtime. Four outstanding jobs maximum, bounded FIFO results, 30 s deadline including queue time, 31 s UI watchdog, 250 ms shutdown wait. Cancellation abandons reads and invalidates the connection. No write replay. These deadlines bound UI waiting. A blocked synchronous upstream call may outlive the wait until process exit. A directory advisory lock excludes a second native worker. It cannot exclude riverctl, so never share a live profile with another program. The harness runs CLI setup before the native worker and uses a distinct peer during observation.

Compare full owner and member keys before and after GET and check write authorization. Accept only public-format rooms. Keep the latest 200 display messages, capped at 4 MiB of selected text. This does not bound upstream snapshot allocation. Merge by stable message ID and ignore old read generations. Missing rows cannot establish deletion. R refreshes, successful history schedules another read after 30 seconds and transient failure after 15 seconds. The UI says “snapshot • gaps possible”. There is no inferred replay, unread count or background subscription.

Refusal before submission keeps the draft. An error after invoking send or an elapsed deadline leaves delivery unknown and guards the next send until history refresh. An accepted ID clears only an unchanged draft. Observation in local state can reflect a persisted copy. Only a separate peer establishes delivery here. See docs/native-upstream.md for the reproducible shared-client delay and proposed API.

## Measurements

Linux x86_64, private three-peer Berth, pinned versions above. See docs/native-evidence.json for binary hashes, sample counts, faults and observed revision digests. First concurrent setup aborted before a complete run. Staggered launches by 3 s per lane and 1 s between backends. Six concurrent lanes per backend share nodes, each with separate profiles and one room. Exclude one warmup per lane per latency case. Pool five measured iterations per lane. Use monotonic elapsed milliseconds, median and nearest-rank p95. Every cell below has 30 successes and zero failures. A failed lane aborts the run.

| Operation (ms) | CLI median | CLI p95 | Native median | Native p95 |
| --- | ---: | ---: | ---: | ---: |
| Fresh process to snapshot | 10018.8 | 10049.9 | 10015.5 | 10028.4 |
| Repeat snapshot | 10030.7 | 10108.9 | 8.9 | 22.4 |
| Send to independent observation | 20089.6 | 20243.7 | 10067.5 | 10170.9 |
| New connection to peer reply | 10043.2 | 10090.9 | 10013.8 | 10027.5 |

Cold uses existing profiles and running nodes. CLI invokes message list/send directly. Native uses a pipe into the same Pool as the TUI. Send includes a fresh CLI observation on node 3. Catch-up begins after the observer's reply and recreates the actor connection on node 2. Both directions check the exact message ID, author key and UTF-8 body. This measures client reconnect without a node restart. The unseeded lab's roughly 10 s cost is consistent with POINTER_GET_TIMEOUT and cached room_anchor. Do not extrapolate to other nodes or attribute all differences to process launch.

Median idle CPU was 0.0% for both (six 3 s windows, process ticks, no resident CLI between requests). Maximum recorded RSS was 30,304 KiB CLI (wait4, may include fork baseline) and 17,508 KiB native (sampled VmHWM). No claim of memory savings across these measurement methods. Including warmups the actor started 144 CLI subprocesses versus 36 fresh native test processes with zero transport children. Excludes provisioning, observer and nodes. Idle figures exclude the interactive UI and CLI streaming.

Pending subscription GET finished in 411 ms versus 4 ms warm. The fault harness discards a completed receipt at the caller, checks one observed copy and repeats snapshots. It does not drop network packets. It stops a delayed worker, rejects a second owner and wrong member, opens a different profile in a separate process, then kills the stale worker. Offline tests inject old results, duplicates, rejection and missing acknowledgement. With retention set to one, both actors observed B and missed A. Neither could recover A. No in-app profile switch or node-crash recovery parity is claimed.

## Lighthouse Test handoff

The standalone fixtures/placeville directory carries the synthetic Majakka example. flood.json maps the stable logical ID placeville/flood-1 and moist/news to two revisions. The literal destination is the contract and path together.

| Observed revision | Bridge | Contract | Path | SHA-256 of HTML bytes |
| --- | --- | --- | --- | --- |
| A | closed | 11111111111111111111111111111112 | /news/flood-1.html | 53f0e88e811caae8f810c19da1d7f44ad67fc317019e588105e38a11bb4571c4 |
| B | reopened | 11111111111111111111111111111113 | /news/flood-1.html | 84e8be840810a932491d26e0c0b344d5ab89676d72f8c818f3b47e336ca5a81d |

```sh
make lighthouse
python3 tests/lighthouse.py A | python3 tests/lighthouse.py --verify A
python3 tests/lighthouse.py B | python3 tests/lighthouse.py --verify B
```

Emit A or B to a file or pipe it through the next project unchanged. Feed its returned bytes into the corresponding --verify command. Success prints revision, destination, sha256 and payload_sha256. Wrong revision, path case, body or newline fails. The wire example is one compact UTF-8 JSON header, LF, then the original HTML including final LF. Offline examples use sample 0. The benchmark varies sample to distinguish repeats and direction. The checked-in report records both directions for A and B in lane zero. Snapshot files are used only to compare entries and sequence. Transport equality verifies neither signatures nor publication, resolution, rendering or downstream adoption of B.

## Cost and distribution

Count unique packages including the root with the commands below. The normal and build graph grew from 124 to 279 packages on Linux. The registry cli/build.rs embeds room_contract.wasm (SHA-256 66216fe52822135ad50743f51d085a2863dbd53e4071a62992142097b60d0b2e).

```sh
for mode in cli native; do
    flags=''
    if [ "$mode" = native ]; then flags='--features native'; fi
    cargo tree --locked -e normal,build --prefix none $flags | sed 's/ (\*)$//' | sort -u | wc -l
    CARGO_BUILD_JOBS=4 CARGO_TARGET_DIR="target/m3/size-$mode" cargo build --release --locked --offline $flags
    wc -c "target/m3/size-$mode/release/tributary"
done
```

Clean independent release target directories with rustc 1.100.1 and four Cargo jobs produced a 3,567,664-byte CLI build in 105 s and a 16,859,480-byte feature build in 335 s. The registry cache was populated. Other workloads ran concurrently, so treat the times as indicative. The lockfile includes both graphs, so dependency fetching and vendoring can grow even for a default build.

The project source remains MIT OR Apache-2.0. Linked riverctl and river-core declare LGPL-3.0-only, as do several Freenet crates. freenet-scaffold and its macro declare LGPL-2.1-only. The graph also includes MPL-2.0. Linking is conditional on respecting each license. For static distribution assess LGPLv3 section 4 and LGPLv2.1 section 6, notices and license texts, corresponding source, reverse engineering for debugging modifications and the ability to relink a modified library. Audit bundled Wasm separately. Local evaluation does not clear a combined binary for redistribution. See docs/distribution.md.

## Verification record

The starting checkout at 73bff6c already contained local changes. Baseline make ci passed 24 Rust tests and the portable suite. Final make ci passed 25 and make native-check passed 28, including a stale DM selection after identity change. The PTYs cover cross-room drafts, invite confirmation, input protection and offline selection. A loaded run exposed an early disconnect keystroke in tests/repaint.py. Waiting for the draft and normal mode fixed the race. The private DM rejoin regression verified one recipient copy and no public copy.

The opt-in Nix build ran 28 tests and its binary reported native capabilities. The default x86_64 make package rehearsal passed tamper rejection, install and offline demo in Debian bookworm and Ubuntu 24.04. These builds ran from isolated working snapshots during development. Final Cargo checks ran in the working tree. No ARM, signing, release or downstream verification was attempted.
