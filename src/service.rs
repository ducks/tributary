//! Single-operation worker. Never surface child diagnostics, raw JSON or secrets.
use crate::{editor::label, transport::Client, wire};
use serde_json::Value;
use std::{
    io::{Read, Write},
    process::Stdio,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
pub type Result<T> = std::result::Result<T, &'static str>;
#[derive(Clone, Default)]
pub struct Stop(Arc<AtomicBool>);
impl Stop {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }
    pub fn check(&self) -> Result<()> {
        if self.0.load(Ordering::Relaxed) {
            Err("Canceled. Check state before retrying")
        } else {
            Ok(())
        }
    }
}
pub const BAD: &str = "Unexpected River response";
pub const FAILED: &str = "River command failed. Check profile and endpoint";
pub struct Service<'a> {
    pub client: &'a Client,
    pub stop: Stop,
}
impl Service<'_> {
    pub fn raw(&self, args: &[&str], input: Option<Vec<u8>>, limit: u64) -> Result<Vec<u8>> {
        self.stop.check()?;
        let mut cmd = self.client.command();
        cmd.args(args).stderr(Stdio::null());
        if input.is_some() {
            cmd.stdin(Stdio::piped());
        }
        let mut child = cmd.spawn().map_err(|_| FAILED)?;
        let writer = input.map(|bytes| {
            let mut pipe = child.stdin.take().unwrap();
            thread::spawn(move || pipe.write_all(&bytes))
        });
        let out = child.stdout.take().unwrap();
        let reader = thread::spawn(move || {
            let mut v = vec![];
            out.take(limit + 1).read_to_end(&mut v).map(|_| v)
        });
        let start = Instant::now();
        let timeout = if args.last() == Some(&"--help") {
            3
        } else {
            45
        };
        let status = loop {
            if self.stop.check().is_err() || start.elapsed() > Duration::from_secs(timeout) {
                break Err("Interrupted or timed out. Check state before retrying");
            }
            match child.try_wait() {
                Ok(Some(s)) => break if s.success() { Ok(()) } else { Err(FAILED) },
                Ok(None) => thread::sleep(Duration::from_millis(20)),
                Err(_) => break Err(FAILED),
            }
        };
        let _ = child.kill();
        let _ = child.wait();
        let bytes = reader.join().map_err(|_| BAD)?.map_err(|_| BAD)?;
        if let Some(w) = writer {
            w.join().map_err(|_| FAILED)?.map_err(|_| FAILED)?
        }
        status?;
        if bytes.len() as u64 > limit {
            return Err(BAD);
        }
        Ok(bytes)
    }
    pub fn json(&self, args: &[&str]) -> Result<Value> {
        serde_json::from_slice(&self.raw(args, None, 4194304)?).map_err(|_| BAD)
    }
    pub fn who(&self, key: &str) -> Result<(String, String)> {
        Ok(wire::member(&self.who_record(key)?))
    }
    pub(crate) fn who_record(&self, key: &str) -> Result<Value> {
        if !wire::key(key) {
            return Err("Full room key required");
        }
        let v = self.json(&["identity", "whoami", key])?;
        let (_, me) = wire::member(&v);
        if v["room"] != key || me.is_empty() {
            return Err("Identity unavailable");
        }
        Ok(v)
    }
    pub fn supports(&self, group: &str, verb: &str) -> bool {
        self.raw(&[group, verb, "--help"], None, 65536)
            .is_ok_and(|b| {
                String::from_utf8_lossy(&b)
                    .lines()
                    .any(|l| l.split_whitespace().next() == Some("--stdin"))
            })
    }
    pub fn rooms(&self) -> Result<Vec<wire::Listing>> {
        let rows: Vec<wire::Listing> =
            serde_json::from_value(self.json(&["room", "list"])?).map_err(|_| BAD)?;
        if rows.len() > 256 || rows.iter().any(|r| !wire::key(&r.owner_key)) {
            return Err(BAD);
        }
        Ok(rows)
    }
    pub fn status(&self, key: &str) -> Result<String> {
        let (name, me) = self.who(key)?;
        Ok(format!(
            "Owner {key}\n{name} · member {me}\nLocal key verified by whoami"
        ))
    }
    pub fn list(&self) -> Result<String> {
        let mut lines = vec![];
        for r in self.rooms()? {
            self.stop.check()?;
            lines.push(format!(
                "{}\n{}",
                label(&r.name),
                self.status(&r.owner_key)
                    .unwrap_or_else(|_| format!("{} · unverified", r.owner_key))
            ));
        }
        Ok(if lines.is_empty() {
            "No rooms. Restore a room backup or create a room.".into()
        } else {
            lines.join("\n\n")
        })
    }
}
