# River transport record

Use [riverctl 0.2.38](https://github.com/freenet/river/releases/tag/riverctl-v0.2.38) for the network generation checked on 2026-12-29. The 0.2.37 CLI can still read this generation but refuses writes after saving a local copy. A local copy alone cannot confirm delivery. Tributary detects the newer-contract warning on room reads and writes, discards raw diagnostics and blocks chat sends until restart. Check the selected executable with `tributary --doctor`. The offline check verifies the CLI version only.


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
| message send OWNER -- TEXT and message reply OWNER -- ID TEXT | Observed successful JSON with status success and message_id. The separator protects negative IDs and dash-leading text. At 915afa53 neither command has a stdin text option. No automated retry. |
| message react OWNER -- ID EMOJI and message unreact OWNER -- ID EMOJI | Only fixed picker choices and signed decimal post IDs. Require success plus the matching action and emoji, then refresh history. An uncertain outcome never triggers a retry. |
| room create, invite create, invite accept | Validated with the private harness. Creation returns owner_key. Acceptance verified via distinct whoami keys and peer history. |

Example stream frame with synthetic labels

    {"type":"message","room":"OWNER","message_id":"-18","timestamp":"2026-12-26T09:00:00Z","nickname":"Lin","author_verifying_key":"KEY","content":"Ready","reply_to":{"message_id":"17","author":"Ada","preview":"Build?"},"mentions":[],"edited":false,"reactions":{}}

Mentions use byte offsets into the original UTF-8 content. Validate boundaries and leading @ before cleaning, use the verifying_key and ignore unresolved targets. Private-room plain @words can remain unstructured. Reaction counts are displayed. Short reactor IDs do not establish identity.

## Limits and recovery

Run `make dm-rejoin` with riverctl 0.2.38 in the isolated Berth lab. A second join pushes the first member out of a one-event room. The test checks that a DM read leaves the sender absent and a single DM rejoins the sender, reaches the recipient once and stays out of the public timeline.

Storage uses .river.lock around mutations and atomic replacement. In the disposable probe a subscribed process stayed alive across a same-profile send and peer reply, replayed the messages, and whoami remained stable. Concurrent profile mutation by unrelated clients and power loss were not stress tested. The CLI stores rooms.json with signing material and room data, pointer floors, provisional admissions and potentially an outbound DM cache. Reads can update storage, repair identity or publish migrations. Avoid treating reads as passive.

History overlaps the stream on attachment with another bounded read after 15 seconds or once the first read finishes. While attached, Tributary checks the most recent 200 posts again 30 seconds after each completed history read, or after 15 seconds on failure. Earlier checks after sends or malformed frames take priority. One stream, ten child slots, 128 queued records per child, 256 KiB per stream line and 4 MiB per finite output. Stderr drains without retention. Finite commands time out after 45 seconds, version after 3. Idle streams have no timeout. An incomplete write result is unknown. Check history before deliberately trying again. CLI acceptance, observed room record and independent peer receipt are distinct.

Use R for a fresh connection, roster and history. Exit 75 is defined by cli/src/error.rs for a room re-key. Portable tests inject 75 then 1. Real re-key, live deletes, departures and multiple successive edits were not forced. Transient stream failures back off from 1 to 30 seconds plus jitter. Spawn errors and exits 2, 64, 77 and 78 stop automatic retry. Generic exit 1 can hide persistent problems. Malformed frames are counted without logging content. Overflow triggers reconnect.

Retention is bounded to 400 messages and 1024 tombstones per visited room. History never infers a delete from absence. Only surfaced posts reliably emit changes. During downtime, deletes, old edits, expired messages and activity beyond the window may be missing. A fresh snapshot cannot order competing edits without upstream revisions. The app guards against late snapshots using local event order and ignores obsolete room sessions.

## Milestone 2 capability audit

The original binary is River `915afa53d151ed242f4fa9cf829fc9c700f9440e`. A separate local build from `10ec0f3344aee0a57b1c58210c8d5bcbae8a7915` also reports **0.2.37**. The CLI diff adds stdin for public send, reply and edit. The UI contract file has the same SHA-256 as above. Do not infer that any other build reporting that version has these features. Evidence includes [upstream CLI notes](https://github.com/freenet/river/blob/main/cli/README.md), both local source revisions, global and individual command help, private peers and portable fixtures.

The executable must be trusted. Startup checks each of `message send`, `message reply` and `dm send` for an explicit `--stdin` option in its own help. A failed probe does not enable protected mode. No real writes are used to probe capabilities. A standalone dash is text. Plain doctor only checks configuration and version. Network-capable operations always follow approval.

| Operation | Input and output | Effects, limits and evidence |
| --- | --- | --- |
| identity whoami | Full owner key → local member key, nickname and short ID | Local lookup. Missing key disables DMs. Both builds exercised. |
| identity export | Owner → JSON containing room and secret native token | Network state may be read. Missing membership can prevent export. Real private owner and invitee exports. |
| identity import | Native armor on stdin through EOF → imported status, owner, nickname | Fetches room state and mutates storage. No force. Existing identity, invalid input or connectivity can prevent import. Private restore and conflict checks. |
| room list / create | No argument → array. Name and nickname in argv, optional --private → owner_key | Create publishes a new room. Default public. Only private creation tested on peers. Room names and nicknames can be exposed even when private. |
| invite create / accept | Owner → secret invitation_code. Positional code and nickname → room_owner_key | Creates a credential or joins under a new identity. Confirmed incoming Freenet DM links pass the secret code as a process argument after a warning. The link is parsed locally. Standalone raw codes are unsupported. |
| member list | Owner → rows with member_id and nullable verifying_key | Refresh can touch room state. A missing sender row is allowed when whoami confirms the local key and the short ID is unclaimed. The peer must resolve uniquely. Private and fixture tests. |
| dm list | Carrier and --with full peer key → counterparty ID and messages with direction, time, body, purge handle and invitation flag | No DM stream. May prune the CLI's plaintext outbound cache. Wrong counterparty or malformed records fail the snapshot. Real peers. |
| dm send | Carrier, full recipient, positional body → success, recipient ID, purge handle | River can bundle a pruned sender’s rejoin with the DM using stored credentials. Publishes a DM and caches sent text. Both real builds require argv. Protected route tested only with a fake. |
| dm invite | Carrier, full recipient, --room full target → same envelope receipt | Creates and delivers a structured invitation. Tributary omits the optional positional-channel note. Upstream command exercised with synthetic peers. |
| dm accept | Carrier, --from member ID, --room target prefix, --nickname → room_owner_key and contract_key | Selects newest valid credential for one target. Distinct surviving targets cause refusal. Membership checked after command including uncertain exit. Duplicate and decoy invitations tested. |
| message send / reply | Owner, optional signed parent ID, body → success and message_id | Publishes to room. Original argv and newer stdin builds exercised. |
| message edit | Owner and signed ID, positional text or newer --stdin → action edit | Replaces content. Source and help only. No Tributary binding. |
| message delete / react | Owner and signed ID, positional emoji for react → action and optional emoji | Changes retained room state. Source and help only. No Tributary binding. |

### Trust boundaries

- The CLI represents a MemberId with eight characters. Tributary checks the full room, profile, local verifying key and peer verifying key, rechecks the roster before a send, and addresses the CLI by full peer key. Current roster ambiguity blocks the operation. The upstream invitation summary only exposes eight characters of the target. Tributary requires an incoming structured invitation flag and the expected summary format, then passes both filters. Plain text imitating that summary has no action. A single incoming freenet.org/open invitation link uses a separate flow that previews the full unverified owner from the invitation and checks the joined room against it. Confirm the target separately if unsure. There is no independent proof of historical short-ID uniqueness and no atomic roster check across processes.
- A single foreground worker reserves one of ten child slots. Finite operations have a 45-second per-command timeout. Help has three seconds. Raw diagnostics never reach the UI. Invalid output, timeouts, interruption and nonzero exits after a send leave delivery uncertain. No automated retry. Use R to inspect the latest history. Room reads may publish migrations or repair identity.
- DM refresh is a foreground snapshot of up to 200 records with backoff from 5 to 80 seconds after completion. It pauses during verified composition. Up to 400 loaded records per visited thread stay in memory. Missing records do not establish deletion. Receipt handles stay internal. CLI acceptance and observation in local history do not prove peer delivery.
- Identity operations bound file and export data at 1 MiB and the compact base58 payload at 65,536 characters. Structural CBOR checks compare owner and member fields, including a second whoami on export. Only River validates the identity. Import may change storage before a failure. Verify again before retrying. No overwrite, custom encryption, persistent backup receipt or browser database access.
- Linux backup uses O_TMPFILE with mode 0600, file sync, linkat without replacement relative to the open destination directory, then directory sync. Existing names including symlinks cannot be replaced. A filesystem lacking anonymous inode support fails closed. Use a private directory. A failed directory sync can leave a complete file whose durability is uncertain. The application does not secure swap, terminal scrollback, process memory, crash dumps or River's own files.

## Room reaction verification

Run `make reactions` with the private Linux lab prerequisites in docs/native-river.md and riverctl 0.2.38. This checks the default CLI transport. The native lab helper only provisions a second profile with an invitation over stdin. The second member posts a synthetic message. The TUI adds and removes a thumbs-up with `e` and Enter. The independent member checks the actor's member ID in the target message's reactors after each operation. CLI acceptance alone cannot prove an observer received an update.

The picker uses the current room's whoami member ID to identify your reactions. It keeps its original room, signer, post and intended action as new messages arrive. A missing post, changed identity or conflicting reaction cancels the choice. After a send, wait for fresh history before making another choice. If the room stays stale, press R and check the picker again.
