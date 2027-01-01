use crate::wire::{self, Change, Listing};
use serde_json::Value;
use std::{
    io::{self, BufRead, BufReader, Read},
    process::{Child, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

#[derive(Clone)]
pub struct Client {
    pub bin: String,
    pub dir: String,
    pub url: String,
}
#[derive(Clone)]
pub enum Job {
    Version,
    Probe,
    Rooms,
    SelfId,
    Members,
    History(u64),
    Stream,
    Reaction {
        id: String,
        emoji: &'static str,
        remove: bool,
    },
    Write {
        attempt: u64,
        protected: bool,
        rev: u64,
        parent: Option<String>,
        body: String,
    },
}
pub enum Data {
    Compatible(&'static str),
    Connected,
    Rooms(Vec<Listing>),
    Identity(String, String, String),
    Reacted,
    Members(
        Vec<(String, String)>,
        std::collections::HashMap<String, String>,
    ),
    History(u64, Vec<Change>),
    Event(Change),
    Accepted(String),
    Bad,
}
pub struct ResultEvent {
    pub generation: u64,
    pub room: String,
    pub job: Job,
    pub result: Result<Data, Failure>,
}
#[derive(Clone, Copy, Debug)]
pub enum Failure {
    #[cfg(feature = "native")]
    Rejected,
    #[cfg(feature = "native")]
    Unacknowledged,
    Unavailable,
    Timeout,
    Exited(i32),
    Malformed,
    Overflow,
}
impl Failure {
    pub fn permanent(self) -> bool {
        matches!(self, Self::Unavailable | Self::Exited(2 | 64 | 77 | 78))
    }
}
impl Client {
    pub fn check(&self) -> Result<&'static str, String> {
        match self.diagnostic(Job::Version) {
            Ok(Data::Compatible(version)) => Ok(version),
            Err(Failure::Unavailable) => {
                Err("Missing riverctl. Set --riverctl or try --demo".into())
            }
            Err(Failure::Timeout) => Err("Version check timed out".into()),
            _ => Err("Expected riverctl 0.2.37 or 0.2.38".into()),
        }
    }

    pub fn probe(&self) -> Result<(), String> {
        // Even debug websocket opens Storage. Keep its lock file out of the
        // selected profile, and retain the scratch directory until child exit.
        let scratch = tempfile::Builder::new()
            .prefix("tributary-probe-")
            .tempdir()
            .map_err(|_| "Cannot create disposable probe profile")?;
        let isolated = Self {
            dir: scratch
                .path()
                .to_str()
                .ok_or("Invalid temporary path")?
                .into(),
            ..self.clone()
        };
        match isolated.diagnostic(Job::Probe) {
            Ok(Data::Connected) => Ok(()),
            Err(Failure::Timeout) => {
                Err("Node probe timed out. Check --node-url and node availability.".into())
            }
            Err(Failure::Malformed | Failure::Overflow) => {
                Err("Unexpected riverctl probe response.".into())
            }
            _ => Err("WebSocket probe failed. Check the Freenet node and --node-url.".into()),
        }
    }

    fn diagnostic(&self, job: Job) -> Result<Data, Failure> {
        let mut pool = Pool::default();
        pool.start(self, String::new(), 0, job)?;
        loop {
            if let Some(e) = pool.poll().pop() {
                return e.result;
            }
            thread::sleep(Duration::from_millis(20))
        }
    }

    pub fn command(&self) -> Command {
        let mut c = Command::new(&self.bin);
        c.args([
            "--no-version-check",
            "--config-dir",
            &self.dir,
            "--node-url",
            &self.url,
            "--format",
            "json",
        ])
        .env_remove("RIVERCTL_LOG_FILE")
        .env_remove("RIVER_SIGNING_KEY_FILE")
        .env_remove("RIVER_SIGNING_KEY")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
        #[cfg(target_os = "linux")]
        {
            use std::os::unix::process::CommandExt;
            let parent = std::process::id();
            // SAFETY: after fork only issue Linux syscalls, without acquiring
            // locks or allocating. Check for parent death before prctl as well.
            unsafe {
                c.pre_exec(move || {
                    if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL, 0, 0, 0) != 0 {
                        return Err(io::Error::last_os_error());
                    }
                    if libc::getppid() as u32 != parent {
                        return Err(io::Error::from_raw_os_error(libc::ECHILD));
                    }
                    Ok(())
                });
            }
        }
        c
    }
    fn launch(&self, key: &str, job: &Job) -> io::Result<Child> {
        let mut c = self.command();
        match job {
            Job::Version => c.arg("--version"),
            Job::Probe => c.args(["debug", "websocket"]),
            Job::Rooms => c.args(["room", "list"]),
            Job::SelfId => c.args(["identity", "whoami", key]),
            Job::Members => c.args(["member", "list", key]),
            Job::History(_) => c.args(["message", "list", key, "--limit", "200"]),
            Job::Stream => c.args([
                "message",
                "stream",
                key,
                "--subscribe",
                "--initial-messages",
                "50",
            ]),
            Job::Reaction { id, emoji, remove } => c.args([
                "message",
                if *remove { "unreact" } else { "react" },
                key,
                "--",
                id,
                emoji,
            ]),
            Job::Write {
                parent,
                body,
                protected,
                ..
            } => {
                c.args([
                    "message",
                    if parent.is_some() { "reply" } else { "send" },
                    key,
                ]);
                if *protected {
                    c.arg("--stdin").stdin(Stdio::piped());
                }
                c.arg("--");
                if let Some(id) = parent {
                    c.arg(id);
                }
                if !protected {
                    c.arg(body);
                }
                &mut c
            }
        };
        c.spawn()
    }
}
fn parse(job: &Job, key: &str, bytes: &[u8]) -> Option<Data> {
    if matches!(job, Job::Version) {
        return match bytes.trim_ascii() {
            b"river 0.2.37" => Some(Data::Compatible("0.2.37")),
            b"river 0.2.38" => Some(Data::Compatible("0.2.38")),
            _ => None,
        };
    }
    let v: Value = serde_json::from_slice(bytes).ok()?;
    Some(match job {
        Job::Probe if v["status"] == "success" => Data::Connected,
        Job::Rooms => {
            let mut rows: Vec<Listing> = serde_json::from_value(v).ok()?;
            if rows.iter().any(|r| !wire::key(&r.owner_key)) {
                return None;
            }
            rows.sort_by_key(|r| (r.name.to_lowercase(), r.owner_key.clone()));
            let mut keys = std::collections::HashSet::new();
            rows.retain(|r| keys.insert(r.owner_key.clone()));
            rows.truncate(256);
            Data::Rooms(rows)
        }
        Job::SelfId => {
            if v["room"] != key {
                return None;
            }
            let (n, k) = wire::member(&v);
            let member = v["member_id"]
                .as_str()
                .filter(|s| s.len() == 8 && s.bytes().all(|b| b.is_ascii_alphanumeric()))
                .unwrap_or_default();
            Data::Identity(n, k, member.into())
        }
        Job::Members => {
            let rows = v.as_array()?;
            let mut ids = std::collections::HashMap::new();
            let mut roster = vec![];
            for row in rows.iter().take(1024) {
                let member = wire::member(row);
                if let Some(id) = row["member_id"].as_str()
                    && id.len() == 8
                {
                    ids.entry(id.to_owned())
                        .and_modify(|s: &mut String| s.clear())
                        .or_insert_with(|| member.1.clone());
                }
                roster.push(member);
            }
            ids.retain(|_, k| !k.is_empty());
            Data::Members(roster, ids)
        }
        Job::History(t) => Data::History(
            *t,
            v.as_array()?
                .iter()
                .map(|m| wire::decode(m, None))
                .collect::<Option<_>>()?,
        ),
        Job::Stream => Data::Event(wire::decode(&v, Some(key))?),
        Job::Reaction { emoji, remove, .. }
            if v["status"] == "success"
                && v["emoji"] == *emoji
                && v["action"] == if *remove { "unreact" } else { "react" } =>
        {
            Data::Reacted
        }
        Job::Write { .. } if v["status"] == "success" => Data::Accepted(wire::id(&v)?),
        _ => return None,
    })
}
const LINE: u64 = 256 * 1024;
fn read_output(
    out: impl Read,
    job: &Job,
    key: &str,
    send: SyncSender<Data>,
) -> Result<(), Failure> {
    let mut reader = BufReader::new(out);
    let mut buf = Vec::new();
    if matches!(job, Job::Stream) {
        loop {
            buf.clear();
            let n = reader
                .by_ref()
                .take(LINE + 1)
                .read_until(b'\n', &mut buf)
                .map_err(|_| Failure::Malformed)?;
            if n == 0 {
                return Ok(());
            }
            if n as u64 > LINE {
                return Err(Failure::Overflow);
            }
            if buf.iter().all(u8::is_ascii_whitespace) {
                continue;
            }
            send.try_send(parse(job, key, &buf).unwrap_or(Data::Bad))
                .map_err(|_| Failure::Overflow)?;
        }
    } else {
        reader
            .take(4194305)
            .read_to_end(&mut buf)
            .map_err(|_| Failure::Malformed)?;
        if buf.len() > 4194304 {
            return Err(Failure::Overflow);
        }
        send.try_send(parse(job, key, &buf).ok_or(Failure::Malformed)?)
            .map_err(|_| Failure::Overflow)
    }
}
struct Task {
    job: Job,
    key: String,
    generation: u64,
    child: Child,
    start: Instant,
    rx: Receiver<Data>,
    reader: Option<JoinHandle<Result<(), Failure>>>,
    writer: Option<JoinHandle<io::Result<()>>>,
    drain: Option<JoinHandle<()>>,
}
impl Drop for Task {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(h) = self.writer.take() {
            let _ = h.join();
        }
        if let Some(h) = self.reader.take() {
            let _ = h.join();
        }
        if let Some(h) = self.drain.take() {
            let _ = h.join();
        }
    }
}
#[derive(Default)]
pub struct Pool(
    Vec<Task>,
    Arc<AtomicBool>,
    #[cfg(feature = "native")] Option<crate::native::Worker>,
);

// The CLI can warn during a successful read, including a long-running stream.
// Keep only enough overlap to recognize a warning split across pipe reads.
fn drain_stderr(mut err: impl Read, outdated: &AtomicBool) {
    const WARNING: &[u8] = b"River's room contract is NEWER than this riverctl";
    let mut buf = [0; 4096];
    let mut kept = 0;
    loop {
        let n = match err.read(&mut buf[kept..]) {
            Ok(0) => break,
            Ok(n) => kept + n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        };
        if buf[..n].windows(WARNING.len()).any(|w| w == WARNING) {
            outdated.store(true, Ordering::Relaxed);
            let _ = io::copy(&mut err, &mut io::sink());
            break;
        }
        kept = n.min(WARNING.len() - 1);
        buf.copy_within(n - kept..n, 0);
    }
}
impl Pool {
    #[cfg(feature = "native")]
    pub fn native(scope: crate::native::Scope) -> Self {
        Self(
            Vec::new(),
            Arc::default(),
            Some(crate::native::Worker::new(scope)),
        )
    }
    pub fn outdated(&self) -> bool {
        self.1.load(Ordering::Relaxed)
    }
    pub fn history_busy(&self) -> bool {
        #[cfg(feature = "native")]
        if let Some(worker) = &self.2 {
            return worker.busy();
        }
        self.0.iter().any(|t| matches!(t.job, Job::History(_)))
    }
    pub fn cancel_reads(&mut self) {
        #[cfg(feature = "native")]
        if let Some(worker) = &mut self.2 {
            worker.cancel_reads();
        }
        self.0
            .retain(|t| matches!(t.job, Job::Write { .. } | Job::Reaction { .. }))
    }
    pub fn start(
        &mut self,
        c: &Client,
        key: String,
        generation: u64,
        job: Job,
    ) -> Result<(), Failure> {
        #[cfg(feature = "native")]
        if let Some(worker) = &mut self.2 {
            return worker.submit(c, key, generation, job);
        }
        // Reserve the tenth subprocess slot for the foreground service.
        if self.0.len() >= 9 {
            return Err(Failure::Overflow);
        }
        if matches!(job, Job::History(_)) && self.0.iter().any(|t| matches!(t.job, Job::History(_)))
        {
            return Ok(());
        }
        let mut child = c.launch(&key, &job).map_err(|_| Failure::Unavailable)?;
        let (tx, rx) = mpsc::sync_channel(128);
        let writer = if let Job::Write {
            protected: true,
            body,
            ..
        } = &job
        {
            let mut pipe = child.stdin.take().unwrap();
            let body = body.clone();
            Some(thread::spawn(move || {
                use std::io::Write;
                pipe.write_all(body.as_bytes())
            }))
        } else {
            None
        };
        let out = child.stdout.take().unwrap();
        let err = child.stderr.take().unwrap();
        let (j, k) = (job.clone(), key.clone());
        let reader = Some(thread::spawn(move || read_output(out, &j, &k, tx)));
        let outdated = Arc::clone(&self.1);
        let drain = Some(thread::spawn(move || drain_stderr(err, &outdated)));
        self.0.push(Task {
            job,
            key,
            generation,
            child,
            start: Instant::now(),
            rx,
            reader,
            writer,
            drain,
        });
        Ok(())
    }
    pub fn poll(&mut self) -> Vec<ResultEvent> {
        #[cfg(feature = "native")]
        if let Some(worker) = &mut self.2 {
            return worker.poll();
        }
        let mut events = vec![];
        self.0.retain_mut(|t| {
            let mut emit = |result| {
                events.push(ResultEvent {
                    job: t.job.clone(),
                    generation: t.generation,
                    room: t.key.clone(),
                    result,
                })
            };
            let stream = matches!(t.job, Job::Stream);
            if stream {
                for data in t.rx.try_iter().take(128) {
                    emit(Ok(data))
                }
            }
            let status = t.child.try_wait().ok().flatten();
            let timeout = match t.job {
                Job::Version => 3,
                Job::Probe => 8,
                _ => 45,
            };
            let timed = !stream && t.start.elapsed() > Duration::from_secs(timeout);
            if !timed && status.is_none() && !t.reader.as_ref().unwrap().is_finished() {
                return true;
            }
            if timed {
                emit(Err(Failure::Timeout));
                return false;
            }
            if status.is_none() && !stream {
                return true;
            }
            let read = t
                .reader
                .take()
                .unwrap()
                .join()
                .unwrap_or(Err(Failure::Malformed));
            if stream {
                for data in t.rx.try_iter() {
                    emit(Ok(data))
                }
            }
            let code = status.and_then(|s| s.code()).unwrap_or(-1);
            let incomplete = t
                .writer
                .take()
                .is_some_and(|w| !matches!(w.join(), Ok(Ok(()))));
            let result = if incomplete {
                Err(Failure::Malformed)
            } else if matches!(read, Err(Failure::Overflow)) {
                Err(Failure::Overflow)
            } else if stream || code != 0 {
                Err(Failure::Exited(code))
            } else {
                read.and_then(|_| t.rx.try_recv().map_err(|_| Failure::Malformed))
            };
            emit(result);
            false
        });
        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn detects_split_warning_without_matching_unrelated_output() {
        let flag = AtomicBool::default();
        drain_stderr(&b"SECRET NEWER"[..], &flag);
        assert!(!flag.load(Ordering::Relaxed));
        drain_stderr(
            (&b"warning: River's room contract"[..])
                .chain(&b" is NEWER than this riverctl. SECRET"[..]),
            &flag,
        );
        assert!(flag.load(Ordering::Relaxed));
        assert!(parse(&Job::Version, "", b"river 0.2.39").is_none());
    }
    #[test]
    fn overload_is_explicit() {
        let (tx, _rx) = mpsc::sync_channel(1);
        let line = vec![b'x'; LINE as usize + 1];
        assert!(matches!(
            read_output(line.as_slice(), &Job::Stream, "", tx),
            Err(Failure::Overflow)
        ));
        let (tx, _rx) = mpsc::sync_channel(1);
        assert!(matches!(
            read_output(&b"bad\nbad\n"[..], &Job::Stream, "", tx),
            Err(Failure::Overflow)
        ));
    }
    #[test]
    fn unknown_events_and_invalid_profiles() {
        assert!(matches!(
            parse(&Job::Stream, "", br#"{"type":"future"}"#),
            Some(Data::Event(Change::Skip))
        ));
        assert!(
            parse(
                &Job::Rooms,
                "",
                br#"[{"name":"demo","owner_key":"--other"}]"#
            )
            .is_none()
        );
    }
}
