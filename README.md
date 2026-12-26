# Tributary

River lives in your terminal. Tributary is a keyboard-driven Rust client for River on Freenet.

![Tributary in WezTerm showing the Builders room, a Rust snippet, reactions and a selected message](docs/screenshots/builders.png)

## Start in Nushell

From this checkout on Linux with stable Rust and a terminal

    cd ~/dev/tributary
    make demo

Or launch the local optimized build with `./dist/tributary --demo` after `make release`. To install from your own checkout run `cargo install --locked --path .`. No registry release is required. With a populated Cargo cache, `cargo run --offline --locked -- --demo` works without River, Berth or a node.

## Try a reply

Press Space, type `place`, then press Enter to open Placeville. Press `+` to simulate an incoming message and `r` to reply. Enter sends the reply in memory. Esc keeps the draft in that room.

![Tributary in an 80-column WezTerm window with a reply draft addressed to Lin in Placeville](docs/screenshots/reply.png)

Both screenshots show the offline demo in WezTerm. Press `D` to simulate a dropped stream and recover a missed post. Press `G` to resume following.

## Keyboard shortcuts

| Keys | Action |
| --- | --- |
| Tab / Shift-Tab, j k or arrows, Enter | Change focus, highlight, open a room or inspect a post. Narrow screens use the room switcher. |
| g G, PgUp PgDn | Oldest loaded, follow newest, page through wrapped lines |
| i, r, Ctrl-U | Write, reply, detach parent while editing |
| Ctrl-N, Enter, Esc | Newline, send, leave draft in memory. Ctrl-J also works where distinct. |
| Home End, Ctrl-Left Ctrl-Right | Draft edges and word movement |
| /, n N, @ | Search loaded messages, traverse matches, find structured mentions of your room key |
| m, ?, R | Membership, help, reconnect and refresh recent history |
| q, Ctrl-C | Quit with draft protection, exit immediately |

The composer names the open destination. An asterisk marks a draft. A question mark beside an inactive room means activity is unknown. Scrolling pauses follow. The + count covers observed new messages while paused. Search, read markers, drafts and positions last only for this process. Times are UTC. All views have bounded retention.

## Connect deliberately

Use the tested riverctl 0.2.37 and a running Freenet node. See docs/riverctl.md for the exact source and build. Browser membership does not transfer to the CLI. Join through upstream tooling using `riverctl invite accept --help` and the intended profile. A real read can publish migrations or repair an identity. Verify the displayed directory and endpoint before typing y.

    tributary --doctor
    tributary --doctor --probe
    tributary
    tributary --allow-argv

Plain --doctor stays offline and checks local configuration and the executable version. Add --probe to contact the configured WebSocket endpoint with a temporary River directory. This opens a connection and sends a disconnect request. It does not read your rooms or verify membership. If it fails, check that Freenet is running and that --node-url includes the full WebSocket route.

For a disposable connectivity test, run `make probe-lab`. It exercises a real private node and an invalid endpoint without creating rooms.

The default client is read-only for chat sends. **The pinned CLI exposes sent text in process arguments, including private replies.** Only pass --allow-argv when that exposure to process viewers is acceptable. Pending means the command is running, CLI accepted means the CLI returned an ID, observed means the ID was seen locally. None guarantees peer receipt. For an unknown outcome check history before retrying. Tributary never retries a send itself.

Use --room with a full owner key, --riverctl with the executable path, --node-url with a ws or wss URL and --river-config-dir with an absolute profile directory. Options override config.toml. The default directory follows RIVER_CONFIG_DIR then XDG_DATA_HOME/river or ~/.local/share/river. The endpoint defaults to ws://127.0.0.1:7509/v1/contract/command?encodingProtocol=native. Unset signing overrides before launching. No automatic gateway or identity fallback. A missing binary calls for --doctor or --demo. If a room is missing, check the profile and reopen after joining. For stale timelines try R. History and stream gaps can outlast upstream retention.

Settings live under $XDG_CONFIG_HOME/tributary or ~/.config/tributary. See config.toml.example and theme.toml.example. Default dark accents respect the terminal background. Use light, mono, NO_COLOR or --ascii as needed. See docs/shell-family.md for the tested shelltrax mapping. Tributary writes no transcript or drafts. The River CLI maintains its own profile and secrets.

## Build and verify

    make help
    make ci
    make integration
    make release

Portable checks use Python 3.11+ with pyte 0.8.2 and Linux PTYs. Integration requires the opt-in private Berth tools in docs/riverctl.md. On this development machine they have been staged under ignored target paths. Run integration before make clean, which removes all local build and test tools under target plus dist. Release creates a local binary and SHA256SUMS only.

On x86_64 Linux with Nix flakes enabled

    nix develop
    nix flake check
    nix run . -- --demo

For a separate unprivileged demo with a terminal

    docker build -t tributary:local .
    docker run --rm -it tributary:local

See docs/adr-001.md for the transport decision and docs/verification.md for test details. Next priorities are protected input upstream, reliable change tracking for older messages and a matching browser generation for a separate UI interoperability run.
