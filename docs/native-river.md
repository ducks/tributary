# Milestone 3 · Native River feasibility

Keep [the CLI adapter](adr-001.md) as the production default. A scoped Rust experiment is worthwhile for room snapshots and sending. A complete switch would currently require maintaining behavior that River owns.

## What compiled

I checked River [riverctl-v0.2.37](https://github.com/freenet/river/tree/99788ef7e2f8d983f23b987c7ae33b548631c29a) in an isolated source tree. To repeat the probe, save this as `cli/examples/tributary_probe.rs` in that checkout and run `cargo check --locked -p riverctl --example tributary_probe`.

```rust
// Type-check only. No connections or account access.
use riverctl::api::ApiClient;
use ed25519_dalek::VerifyingKey;

#[allow(dead_code)]
async fn check(client: &ApiClient, owner: &VerifyingKey, text: String) -> anyhow::Result<()> {
    let _rooms = client.list_rooms().await?;
    let _state = client.get_room(owner, false).await?;
    let _receipt = client.send_message(owner, text).await?;
    Ok(())
}

fn main() {
    fn transferable<T: Send + Sync>() {}
    transferable::<ApiClient>();
}
```

This type-checks public methods and thread transfer. It never constructs a client. Linking, runtime behavior, API stability and latency remain untested.

## Where the interface ends

* [ApiClient](https://github.com/freenet/river/blob/99788ef7e2f8d983f23b987c7ae33b548631c29a/cli/src/api.rs#L3049) shares a mutex-protected WebApi. Reuse could save process startup and connection setup. A blocked subscription could also delay reads and writes. Send + Sync alone says nothing about progress.
* [get_room](https://github.com/freenet/river/blob/99788ef7e2f8d983f23b987c7ae33b548631c29a/cli/src/api.rs#L3653) can perform migration. Keep explicit consent even for reads. [send_message](https://github.com/freenet/river/blob/99788ef7e2f8d983f23b987c7ae33b548631c29a/cli/src/api.rs#L5506) takes an owned string and returns a message ID. This avoids putting text in argv. Audit diagnostics and logs separately. A timeout after submission leaves delivery unknown.
* [Streaming](https://github.com/freenet/river/blob/99788ef7e2f8d983f23b987c7ae33b548631c29a/cli/src/api.rs#L6111) and [subscription](https://github.com/freenet/river/blob/99788ef7e2f8d983f23b987c7ae33b548631c29a/cli/src/api.rs#L7288) format output internally and return Result<()>. Ask upstream for a cancellable typed event receiver, snapshot boundary, reconnect gap signal and replay semantics. Until then keep unknown activity explicit. A last-seen ID cannot count messages lost to retention.
* [DM commands](https://github.com/freenet/river/blob/99788ef7e2f8d983f23b987c7ae33b548631c29a/cli/src/commands/dm.rs#L141) consume the client and print results. Send selection and local outgoing copies depend on private helpers. Request typed DM operations and stdin support upstream. Keep signer selection, locks, admission, pointer migration and outgoing history in River. The river-core types alone do not supply this behavior.
* The locked normal and build dependency trees on Linux had roughly 247 distinct packages for riverctl and 124 for Tributary, including roots. [River's build script](https://github.com/freenet/river/blob/99788ef7e2f8d983f23b987c7ae33b548631c29a/cli/build.rs) also embeds Wasm. Confirm upstream support, release packaging and LGPL-3.0-only distribution obligations before shipping a linked build.

## Experiment and decision

Use an opt-in adapter in the isolated Berth lab. Compare the same two rooms and synthetic identities with the pinned CLI. Measure cold and warm p50/p95 room open and send acknowledgement, memory and process count. Include a stalled stream, node restart, dropped acknowledgement, profile lock contention and cancellation during shutdown. Verify identity, reply IDs, recovery, draft isolation and absence of bodies in process listings and logs. Classify errors by operation and preserve ambiguous writes without automatic retries.

Proceed only for operations with measurable benefit and recovery parity. Keep a single owner for each profile. Defer background subscriptions and exact unread counts until the upstream event contract covers gaps. Revisit the decision when upstream ships typed events or protected CLI input.
