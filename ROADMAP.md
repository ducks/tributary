# Tributary roadmap

## 2.5 · Shipped

[Linux delivery and verification](docs/distribution.md) covers the signed release, dependency inventories and clean installs. [Installation](docs/install.md) includes the optional River CLI and shell completions.

## 3 · Native River integration

The bounded experiment is complete. Keep riverctl for daily use. Continue private snapshots and sends behind the native feature. Recovery and a typed subscription remain open. See docs/native-river.md and docs/adr-001.md.

## 4 · Chat client

Room reactions are available in the CLI and demo paths. The remaining work is deferred.

1. Build the command palette and user-defined keybindings on a shared action registry. Show active bindings in help and flag conflicts before applying changes.
2. Extend named startup profiles to in-app switching. Isolate drafts, subscriptions, notifications and persistent read markers by profile and room. Jump to the first unread message when the boundary is known and show gaps when history is missing.
3. Add thread navigation, editing and deletion. Reconcile by message ID and preserve context when a parent disappears. Confirm destructive actions.
4. Add desktop notifications with per-profile and per-room policies for mentions, DMs, all messages or mute. Keep private previews off by default and suppress duplicates on reconnect.
