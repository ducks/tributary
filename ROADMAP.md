# Tributary roadmap

## 2.5 · Shipped

[Linux delivery and verification](docs/distribution.md) covers the signed release, dependency inventories and clean installs. [Installation](docs/install.md) includes the optional River CLI and shell completions.

## 3 · Native River integration

[The feasibility study](docs/native-river.md) supports a limited experiment. Measure room reads and sends against the CLI in the private lab. Keep the CLI available while pursuing typed subscriptions, safe message input and DM operations upstream.

## 4 · Chat client

1. Build the command palette and user-defined keybindings on a shared action registry. Show active bindings in help and flag conflicts before applying changes.
2. Extend named startup profiles to in-app switching. Isolate drafts, subscriptions, notifications and persistent read markers by profile and room. Jump to the first unread message when the boundary is known and show gaps when history is missing.
3. Add thread navigation, reactions, editing and deletion. Reconcile by message ID and preserve context when a parent disappears. Confirm destructive actions.
4. Add desktop notifications with per-profile and per-room policies for mentions, DMs, all messages or mute. Keep private previews off by default and suppress duplicates on reconnect.
