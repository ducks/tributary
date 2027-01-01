# Tributary

River lives in your terminal. Tributary is a keyboard-driven Rust client for River on Freenet.

![Tributary in WezTerm showing the Builders room, a Rust snippet, reactions and a selected message](docs/screenshots/builders.png)

Daily use still goes through riverctl. For the isolated native experiment, benchmark results and offline Placeville fixture, see docs/native-river.md. Run `make lighthouse` with Python 3 alone.

## Install on Linux

[Visit the download site](https://tributary.getmoist.dev/) or [download the signed Linux archive](https://github.com/ducks/tributary/releases/latest) for x86-64 or ARM64. [Verify it](docs/install.md) and extract it. Inside the folder, run `./tributary --demo` to try it or `./install` to keep it in ~/.local/bin. No Rust, sudo, account or running node is needed for the demo.

For live rooms on x86-64, `./install --with-riverctl` downloads the separate pinned River CLI from upstream. You also need a running Freenet node. See [installation, shell completions and rollback](docs/install.md). Run `tributary --completions nushell` for Nushell declarations.

## Install with Cargo

With stable Rust on Linux, install the package and start the offline demo.

    cargo install freenet-tributary --locked
    tributary --demo

The package is named `freenet-tributary`. The installed command is `tributary`. Live rooms still require a separate River CLI and Freenet node.

## Build from source

From this checkout on Linux with stable Rust and a terminal

    make demo

Or launch the local optimized build with `./dist/tributary --demo` after `make release`. To install from your own checkout run `cargo install --locked --path .`. With a populated Cargo cache, `cargo run --offline --locked -- --demo` works without River, Berth or a node.

## Reply to a message

Select a message with ↑/↓ or j/k and press `r`. In a room you can also press Enter to inspect the message, then `r`. Type your response and press Enter to send. Esc keeps the draft and its target. Press `i` to resume. Ctrl-U detaches the reply without losing your text, both while editing and after Esc.

Room replies link to the selected message ID. River 0.2.38 DMs support plain text only, so a DM reply starts with the selected message’s UTC timestamp. The original text stays in your local preview. Two DMs in the same second can share a timestamp. The native lab supports plain sends only.

### Try it offline

Press Space, type `place`, then press Enter to open Placeville. Press `+` to simulate an incoming message and `r` to reply. Enter sends the reply in memory. Esc keeps the draft in that room.

![Tributary in an 80-column WezTerm window with a reply draft addressed to Lin in Placeville](docs/screenshots/reply.png)

Both screenshots show the offline demo in WezTerm. Press `D` to simulate a dropped stream and recover a missed post. Press `G` to resume following.

## Identity and direct messages

**I** opens Identity. Inspect the full room owner and member keys, press **b** for a backup or **r** for restore. Anyone with an unencrypted export can act as you. Use an encrypted vault. Prove the backup in a separate profile before depending on it. See [the recovery guide](docs/recovery.md) for browser access, an intact profile, a backup or lost keys.

For an offline walkthrough, run `make demo`, press Space, type `place`, then Enter. Press **I** to see Alice's identity and missing backup reminder. Esc returns to the room. Press **m**, select Bob and press **d**. Check **DIRECT** and the carrier room before typing. Press **a** to review the simulated Builders invitation and Esc to cancel. Use **i** to write, Esc to keep a draft, **D** to simulate a disconnect and Esc to return to the room. Reopen Bob to find the private draft. Demo actions never export files or contact River. [Narrow terminal capture](tests/screens/dm-narrow.txt)

If River removes your inactive membership, you can still open DMs with current members. Sending a DM can rejoin the room using your saved River credentials. Tributary never sends a separate public message to rejoin.

Live threads refresh while open. **R** requests a fresh snapshot. The CLI may only have an outgoing copy on the sending device. A local observation does not verify delivery. A room switch never moves a DM draft into public chat.

## React to a room message

Select a post with j/k and press `e` in chat or the message inspector. Pick an emoji with j/k or the arrow keys. Enter adds it or removes your own reaction when the picker says “Remove yours”. Esc cancels. Press `b` to see reactions to your posts.

Try this offline with `make demo`. For live rooms use `tributary --allow-reactions` with riverctl. This enables reactions without allowing message bodies in process arguments. The existing `--allow-argv` room write option also enables reactions. Other processes may see the emoji, room and message ID. Reactions are attributable to your room membership. DMs and the native snapshot experiment do not support them.

## Keyboard shortcuts

| Keys | Action |
| --- | --- |
| Tab / Shift-Tab, j k or arrows, Enter | Browse joined channels and DMs across all joined rooms, move and open. Tab or Esc returns to chat. On narrow screens Tab opens the list full screen. |
| g G, PgUp PgDn | Oldest loaded, follow newest, page through wrapped lines |
| i, r, Ctrl-U | Write, reply, detach reply in Insert or Normal mode |
| Ctrl-N, Enter, Esc | Newline, send, leave draft in memory. Ctrl-J also works where distinct. |
| Home End, Ctrl-Left Ctrl-Right | Draft edges and word movement |
| /, n N, @ | Search loaded messages, traverse matches, find structured mentions of your room key |
| e | Add or remove a room reaction |
| b | Open notifications for the current room. Use j/k to select, Enter to jump, A to mark all read, R to refresh DMs and Esc to return. |
| m, /, M | Press m then / or use M to search members. Names ignore case. Key fragments match case exactly. Use the arrows and Enter to select, or Esc to cancel. |
| d | Open a DM with the selected member or the author of a post |
| a, v | Review a native invitation or Freenet invite link in a selected incoming DM, or choose a room to invite the recipient into. Confirm with y. |
| I | Identity, list, backup, restore and create a private (c) or public (C) room |
| ?, R, Ctrl-L | Help, reconnect or refresh, redraw the screen without reconnecting |
| q, Ctrl-C | Quit with draft protection, exit immediately |

**Notifications.** The `b[3]` badge means three unread items in this room. The inbox uses loaded posts and keeps read marks for this session. It shows mentions, replies to your loaded posts and individual reactions to your posts. River supplies the original post time for reactions. Times are UTC. The sidebar lists DMs across the current profile, newest first. Each name has its room underneath. Selecting a conversation switches to that room and checks your identity before opening it. The same person in two rooms has separate messages and drafts. Once connected, Tributary checks joined rooms one at a time and schedules another check for each room after 30 seconds. Checks can take longer while busy. River decrypts up to 50 messages per peer for this check. The list retains only metadata. Sent conversations appear too. Only incoming DMs count as notifications. The sidebar marks unread DMs with `!`, drafts with `*` and pending sends with `+`.

The composer names the open destination. An asterisk marks a draft. A question mark beside an inactive room means activity is unknown. Scrolling pauses follow. The + count covers observed new messages while paused. Search, read markers, drafts and positions last only for this process. Times are UTC. All views have bounded retention.

## Connect deliberately

Use riverctl 0.2.38 and a running Freenet node. Tributary also accepts 0.2.37 for compatible networks. If River reports a newer room contract, Tributary keeps chat readable and blocks sends. Update riverctl and restart Tributary. The argv flags cannot override contract compatibility. See docs/riverctl.md for the exact source and build. Browser membership does not transfer to the CLI. For a Freenet invite link received by DM, select the message marked `[a] review`, press `a` and check the sender, room owner and nickname. Esc cancels. Confirm with `y` only on a trusted host. Local processes may see the secret code in riverctl arguments. Native DM invites avoid this exposure. For a standalone raw invitation use a trusted client with private entry. The tested CLI takes the code on its command line. A real read can publish migrations or repair an identity. Verify the displayed directory and endpoint before typing y.

    tributary --doctor
    tributary --doctor --probe
    tributary
    tributary --allow-argv

Plain --doctor stays offline and checks local configuration and the executable version. Add --probe to contact the configured WebSocket endpoint with a temporary River directory. This opens a connection and sends a disconnect request. It does not read your rooms or verify membership. If it fails, check that Freenet is running and that --node-url includes the full WebSocket route.

For a disposable connectivity test, run `make probe-lab`. It exercises a real private node and an invalid endpoint without creating rooms.

Tributary checks each send command for stdin support after approval. The original 0.2.37 build requires positional bodies. A newer build with the same version supports stdin for room sends and replies. **Neither tested build offers protected DM input.** Unsupported sends are disabled by default. `--allow-argv` permits public room bodies in process arguments. `--allow-dm-argv` separately permits private bodies there. Other process viewers may read them. Avoid both flags for sensitive messages. A failed protected send never falls back to argv. Pending means the command is running, CLI accepted means the CLI returned an ID, observed means the ID was seen locally. None guarantees peer receipt. For an unknown outcome check history before retrying. Tributary never retries a send itself.

Use --room with a full owner key, --riverctl with the executable path, --node-url with a ws or wss URL and --river-config-dir with an absolute profile directory. Use --profile with a name from [profiles] to select a directory at startup. Restart to switch. Options override config.toml. The default directory follows RIVER_CONFIG_DIR then XDG_DATA_HOME/river or ~/.local/share/river. The endpoint defaults to ws://127.0.0.1:7509/v1/contract/command?encodingProtocol=native. Unset signing overrides before launching. No automatic gateway or identity fallback. A missing binary calls for --doctor or --demo. If a room is missing, check the profile and reopen after joining. The active room streams new messages and checks recent history every 30 seconds to catch missed posts. Press G to follow the newest message after scrolling, or R to reconnect immediately. History and stream gaps can outlast upstream retention.

Settings live under $XDG_CONFIG_HOME/tributary or ~/.config/tributary. See config.toml.example and theme.toml.example. Default dark accents respect the terminal background. Use light, mono, NO_COLOR or --ascii as needed. See docs/shell-family.md for the tested shelltrax mapping. Tributary writes no transcript or drafts. The River CLI maintains its own profile and secrets.

## Build and verify

    make help
    make ci
    make integration
    make recovery
    make release
    make package

Portable checks use Python 3.11+ with pyte 0.8.2 and Linux PTYs. Integration requires the opt-in private Berth tools in docs/riverctl.md. On this development machine they have been staged under ignored target paths. Run integration before make clean, which removes all local build and test tools under target plus dist. The release target creates a local binary and checksum. The package target needs Docker and Python 3.11+. It rehearses installation on Debian and Ubuntu. The manual signed archive workflow uses native x86-64 and ARM64 runners.

On x86_64 Linux with Nix flakes enabled

    nix develop
    nix flake check
    nix run . -- --demo

For a separate unprivileged demo with a terminal

    docker build -t tributary:local .
    docker run --rm -it tributary:local

See docs/adr-001.md for the transport decision and docs/verification.md for test details. See [the Milestone 2 report](docs/milestone-2.md) for test coverage, limitations and the upstream DM stdin request.

See the [Linux release checks](docs/distribution.md), [native River experiment and decision](docs/native-river.md) and [roadmap](ROADMAP.md).

## License

Tributary is available under either the [MIT License](LICENSE-MIT) or the [Apache License, Version 2.0](LICENSE-APACHE), at your option.
