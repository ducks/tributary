# River transport record

Tested 2026-12-26 UTC. Source https://github.com/freenet/river at 915afa53d151ed242f4fa9cf829fc9c700f9440e. Inspected README.md, cli/README.md, cli/build.rs, cli/src/{main,lib,api,storage,error,pointer}.rs and commands/{room,message,member,identity,invite}.rs. Ran -V and subcommand help against the locally compiled binary. No installed riverctl was on PATH.

| Combination | Evidence |
| --- | --- |
| riverctl 0.2.37 (prints river 0.2.37), river-core 0.7.0, Freenet 1.0.0 (7907b3fce619), fdev 0.3.344, Berth 20261226.3.0 at 89f222ef8679c5051683287c06b18dc9e6f4dd98 | Passed private create, invite, concurrent stream/send, independent reply and PTY exchange on Linux. cli/contracts/room_contract.wasm and ui/public/contracts/room_contract.wasm both SHA-256 2ef3c926c0488f1379f0d287bc48573212cc0bf523f09c81134d0383c7acebe1. cli/build.rs embeds the latter. |
| Berth examples/upstream/river at ad75507b8433136b85c9cbf2cb077a912076f3f8 | Berth docs/reviews/milestone-2.5.md and tests/integration/{upstream.py,river.cjs} report a browser pair. This project used the CLI pair above. Cross-generation browser interoperability remains untested. |

The exact Wasm identifies the tested bundle. A live pointer can redirect the CLI to a different generation. The version check alone cannot identify a repackaged Wasm. The website version file does not establish room compatibility.

## Reproduce

Provision outside the network namespace. Use a fresh checkout of each revision above. In River run `cargo +stable build --locked -p riverctl`. In Berth run `cargo +stable build --locked`. Put the two target/debug directories and the matching freenet and fdev binaries on PATH. Berth's flake pins the runtime archives. The Tributary flake provides Python with pyte, or install pyte==0.8.2 in a disposable virtual environment. Then run `make integration` here. Local development used CARGO_TARGET_DIR set to Tributary's target/river for the CLI, ignored target/lab/bin symlinks for these four tools, and target/py for pyte. A clean removes those conveniences. No sibling checkout is needed to run the client.

The harness starts a fresh Berth project with nodes=3 and up --network-only. It verifies private namespace IDs and node-2/7502 and node-3/7503 through berth exec. Both peers share private loopback. Inside node-2's namespace it checks for loopback alone and uses distinct, newly created profile directories under disposable HOME, TMPDIR and XDG roots. Alice uses 7502, Bob 7503. Each URL uses /v1/contract/command?encodingProtocol=native. No host API forwarding. Alice creates Builders and General with room create --private --name and --nickname. Only an in-memory invitation from invite create is passed to Bob's invite accept with --nickname. The upstream invitation is itself positional and can be visible locally. No invitation is printed. Finally the runner calls down in its own project.

The PTY reads the rendered terminal. It checks unique marker delivery, reply body, full author key and parent from Bob, pauses only Alice's stream during a second write, kills that owned stream, checks recovery and duplicates, switches rooms with an unsent draft, checks both histories, reopens and checks identity, terminal flags and observed child PIDs. No public room or browser credentials are used.

## Wire contract

Every child receives `--no-version-check --config-dir DIR --node-url URL --format json` before the operation. Plain --doctor runs only --version and expects the pinned version. Explicit --doctor --probe then runs debug websocket with the same node URL and an isolated temporary --config-dir. Even this command initializes Storage. The temporary directory is removed after the child exits. The probe waits up to eight seconds and requires exit zero plus JSON status success. In cli/src/api.rs, test_connection sends ClientRequest::Disconnect after the handshake. This confirms WebSocket connectivity only. It does not establish room contract compatibility or verify a signer. Normal mode also checks the version before requesting profile access. These are abbreviated synthetic shapes. Keys are placeholders.

| Operation | Result and semantics |
| --- | --- |
| room list | Array of {name, owner_key, contract_key, self_member_id, signing_key_source}. Stored rooms, no presence or guaranteed order. Sort by name then owner, cap 256. |
| identity whoami OWNER | {room, verifying_key, member_id, nickname, is_owner, signing_key_source}. Per-room local signer. Match full base58 keys decoding to 32 bytes. Unknown keys stay uncertain. |
| member list OWNER | Array of {member_id, nickname, verifying_key, ...}. Empty nickname and null key possible. Refresh on attachment or R, up to 1024. Departures visible at refresh if absent in new roster. No presence. |
| message list OWNER --limit 200 | Most recent records returned oldest first. RFC3339 timestamp, signed decimal string message_id, author_verifying_key, nickname, content, edited, reactions, mentions and reply_to. The CLI can return null for both unavailable parents and ordinary posts. |
| message stream OWNER --subscribe --initial-messages 50 | Observed line-delimited JSON replay followed by live records while the process remained open. Default events include message, edit, reaction and delete. Additional fields and kinds tolerated. No explicit readiness frame. |
| message send OWNER -- TEXT and message reply OWNER -- ID TEXT | Observed successful JSON with status success and message_id. The separator protects negative IDs and dash-leading text. Neither command has a stdin text option. No automated retry. |
| room create, invite create, invite accept | Validated with the private harness. Creation returns owner_key. Acceptance verified via distinct whoami keys and peer history. |

Example stream frame with synthetic labels

    {"type":"message","room":"OWNER","message_id":"-18","timestamp":"2026-12-26T09:00:00Z","nickname":"Lin","author_verifying_key":"KEY","content":"Ready","reply_to":{"message_id":"17","author":"Ada","preview":"Build?"},"mentions":[],"edited":false,"reactions":{}}

Mentions use byte offsets into the original UTF-8 content. Validate boundaries and leading @ before cleaning, use the verifying_key and ignore unresolved targets. Private-room plain @words can remain unstructured. Reaction counts are displayed. Short reactor IDs do not establish identity.

## Limits and recovery

Storage uses .river.lock around mutations and atomic replacement. In the disposable probe a subscribed process stayed alive across a same-profile send and peer reply, replayed the messages, and whoami remained stable. Concurrent profile mutation by unrelated clients and power loss were not stress tested. The CLI stores rooms.json with signing material and room data, pointer floors, provisional admissions and potentially an outbound DM cache. Reads can update storage, repair identity or publish migrations. Avoid treating reads as passive.

History overlaps the stream on attachment with another bounded read after 15 seconds or once the first read finishes. One stream, ten child slots, 128 queued records per child, 256 KiB per stream line and 4 MiB per finite output. Stderr drains without retention. Finite commands time out after 45 seconds, version after 3. Idle streams have no timeout. An incomplete write result is unknown. Check history before deliberately trying again. CLI acceptance, observed room record and independent peer receipt are distinct.

Use R for a fresh connection, roster and history. Exit 75 is defined by cli/src/error.rs for a room re-key. Portable tests inject 75 then 1. Real re-key, live deletes, departures and multiple successive edits were not forced. Transient stream failures back off from 1 to 30 seconds plus jitter. Spawn errors and exits 2, 64, 77 and 78 stop automatic retry. Generic exit 1 can hide persistent problems. Malformed frames are counted without logging content. Overflow triggers reconnect.

Retention is bounded to 400 messages and 1024 tombstones per visited room. History never infers a delete from absence. Only surfaced posts reliably emit changes. During downtime, deletes, old edits, expired messages and activity beyond the window may be missing. A fresh snapshot cannot order competing edits without upstream revisions. The app guards against late snapshots using local event order and ignores obsolete room sessions.
