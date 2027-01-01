//! Single-profile, single-room experiment. No stream or CLI service fallback.
mod lab;
use crate::{
    config::Args,
    editor::{clean, label},
    transport::{Client, Data, Failure, Job, ResultEvent},
    wire::{self, Change, Listing, Msg},
};
use river_core::room_state::{member::MemberId, privacy::PrivacyMode};
use riverctl::{api::ApiClient, config::Config, pointer::KeyIntent};
use std::{
    collections::VecDeque,
    fs::File,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
use tokio::{
    sync::{mpsc as queue, watch},
    time::timeout,
};

pub const CAPS: &str = "native lab • riverctl library 0.2.38 • one public-format room in isolated Berth • snapshots (latest 200, gaps possible), plain sends • use --transport cli for subscriptions, encrypted rooms, reactions, replies, identity, DMs and invites";
const LIMIT: usize = 4;
const DEADLINE: Duration = Duration::from_secs(30);
type Reply = Result<Data, Failure>;

pub struct Scope {
    client: Client,
    owner: String,
    member: String,
    _lock: File,
}
impl Scope {
    pub fn checked(a: &Args, c: &Client) -> Result<Self, String> {
        let (Some(owner), Some(member)) = (&a.room, &a.member) else {
            return Err("Specify --room OWNER and --member KEY".into());
        };
        if !wire::key(owner)
            || !wire::key(member)
            || a.river_config_dir.is_none()
            || a.node_url.is_none()
            || a.allow_argv
            || a.allow_dm_argv
            || a.command.is_some()
            || a.riverctl.is_some()
        {
            return Err("Use full keys, explicit --river-config-dir and --node-url. Identity and argv modes require --transport cli.".into());
        }
        let lock = lab::isolate(c)?;
        Ok(Self {
            client: c.clone(),
            owner: owner.clone(),
            member: member.clone(),
            _lock: lock,
        })
    }
    async fn connect(&self) -> Result<ApiClient, Failure> {
        ApiClient::new(&self.client.url, Config::default(), Some(&self.client.dir))
            .await
            .map_err(|_| Failure::Unavailable)
    }
    async fn listing(&self, api: &ApiClient) -> Result<riverctl::storage::RoomListing, Failure> {
        api.list_rooms()
            .await
            .map_err(|_| Failure::Unavailable)?
            .into_iter()
            .find(|r| {
                bs58::encode(r.owner_vk.as_bytes()).into_string() == self.owner
                    && bs58::encode(r.self_identity.verifying_key.as_bytes()).into_string()
                        == self.member
            })
            .ok_or(Failure::Rejected)
    }
    async fn execute(&self, api: &ApiClient, job: &Job) -> Reply {
        let listing = self.listing(api).await?;
        let owner = listing.owner_vk;
        match job {
            Job::Rooms => {
                return Ok(Data::Rooms(vec![Listing {
                    owner_key: self.owner.clone(),
                    name: label(&listing.name),
                }]));
            }
            Job::SelfId => {
                return Ok(Data::Identity(
                    label(&listing.self_identity.nickname.unwrap_or_default()),
                    self.member.clone(),
                    String::new(),
                ));
            }
            Job::History(_) | Job::Write { parent: None, .. } => (),
            _ => return Err(Failure::Rejected),
        }
        let state = api
            .get_room(&owner, false)
            .await
            .map_err(|_| Failure::Unavailable)?;
        if state.configuration.configuration.privacy_mode != PrivacyMode::Public {
            return Err(Failure::Rejected);
        }
        // GET can migrate or repair. Verify the selected identity again.
        self.listing(api).await?;
        if let Job::Write { body, .. } = job {
            if body.trim().is_empty() || body.len() > 16384 {
                return Err(Failure::Rejected);
            }
            api.room_anchor()
                .await
                .map_err(|_| Failure::Unavailable)?
                .authorize(KeyIntent::Write)
                .map_err(|_| Failure::Rejected)?;
            // Once invoked, even Err may follow local persistence or submission.
            return api
                .send_message(&owner, body.clone())
                .await
                .map(|id| Data::Accepted(id.0.0.to_string()))
                .map_err(|_| Failure::Unacknowledged);
        }
        let Job::History(clock) = job else {
            unreachable!()
        };
        let recent = &state.recent_messages;
        let mut messages: Vec<_> = recent.display_messages().collect();
        messages.sort_by_key(|m| std::cmp::Reverse(m.message.time));
        messages.truncate(200);
        let mut changes = vec![];
        let mut total = 0;
        for m in messages.into_iter().rev() {
            let Some(text) = recent.effective_text(m) else {
                continue;
            };
            total += text.len();
            if total > 4194304 {
                return Err(Failure::Overflow);
            }
            let id = m.message.author;
            let key = if id == MemberId::from(&owner) {
                Some(owner)
            } else {
                state
                    .members
                    .members
                    .iter()
                    .find(|x| x.member.id() == id)
                    .map(|x| x.member.member_vk)
            };
            let author = key
                .map(|k| bs58::encode(k.as_bytes()).into_string())
                .unwrap_or_default();
            let mid = m.id();
            changes.push(Change::Post(Msg {
                id: mid.0.0.to_string(),
                at: riverctl::signed_time::utc_datetime(m.message.time).timestamp_micros(),
                name: if author.is_empty() {
                    "unknown".into()
                } else {
                    author[..8].into()
                },
                author,
                text: clean(&text),
                edited: recent.is_edited(&mid),
                ..Default::default()
            }));
        }
        Ok(Data::History(*clock, changes))
    }
}

struct Request {
    job: Job,
    generation: u64,
    epoch: u64,
    start: Instant,
}
pub struct Worker {
    binding: (String, String, String),
    tx: queue::Sender<Request>,
    rx: mpsc::Receiver<Reply>,
    epoch: watch::Sender<u64>,
    stop: watch::Sender<bool>,
    pending: VecDeque<(Instant, ResultEvent)>,
    failed: bool,
    done: mpsc::Receiver<()>,
}
impl Worker {
    pub fn new(scope: Scope) -> Self {
        let binding = (
            scope.client.dir.clone(),
            scope.client.url.clone(),
            scope.owner.clone(),
        );
        let (tx, mut input) = queue::channel::<Request>(LIMIT);
        let (output, rx) = mpsc::sync_channel(LIMIT);
        let (epoch, mut changed) = watch::channel(0);
        let (stop, mut shutdown) = watch::channel(false);
        let (finished, done) = mpsc::channel();
        thread::spawn(move || {
            let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            else {
                return;
            };
            runtime.block_on(async move {
                let mut session = None;
                let mut generation = None;
                loop {
                    let request = tokio::select! {
                        biased;
                        _ = shutdown.changed() => break,
                        r = input.recv() => match r {
                            Some(r) => r,
                            None => break,
                        }
                    };
                    let write = matches!(request.job, Job::Write { .. });
                    if !write && *changed.borrow_and_update() != request.epoch {
                        if output.try_send(Err(Failure::Unavailable)).is_err() {
                            break;
                        }
                        continue;
                    }
                    if generation != Some(request.generation) {
                        session = None;
                        generation = Some(request.generation);
                    }
                    let work = async {
                        if session.is_none() {
                            session = Some(scope.connect().await?);
                        }
                        scope.execute(session.as_ref().unwrap(), &request.job).await
                    };
                    let remaining = DEADLINE.saturating_sub(request.start.elapsed());
                    if remaining.is_zero() {
                        // Tokio may poll an immediately-ready future even at zero.
                        if output.try_send(Err(Failure::Unavailable)).is_err() {
                            break;
                        }
                        continue;
                    }
                    let result = tokio::select! {
                        biased;
                        _ = shutdown.changed() => break,
                        _ = changed.changed(), if !write => Err(Failure::Unavailable),
                        result = timeout(remaining, work) => result.unwrap_or(Err(Failure::Timeout)),
                    };
                    // A cancelled receive may leave a frame partially consumed.
                    if result.is_err() {
                        session = None;
                    }
                    if output.try_send(result).is_err() {
                        break;
                    }
                }
            });
            runtime.shutdown_timeout(Duration::from_millis(100));
            let _ = finished.send(());
        });
        Self {
            binding,
            tx,
            rx,
            epoch,
            stop,
            pending: VecDeque::new(),
            failed: false,
            done,
        }
    }
    pub fn submit(
        &mut self,
        c: &Client,
        room: String,
        generation: u64,
        job: Job,
    ) -> Result<(), Failure> {
        if self.failed
            || self.binding.0 != c.dir
            || self.binding.1 != c.url
            || (!matches!(job, Job::Rooms) && room != self.binding.2)
        {
            return Err(Failure::Rejected);
        }
        if self.pending.len() >= LIMIT {
            return Err(Failure::Overflow);
        }
        let start = Instant::now();
        self.tx
            .try_send(Request {
                job: job.clone(),
                generation,
                epoch: *self.epoch.borrow(),
                start,
            })
            .map_err(|_| Failure::Unavailable)?;
        self.pending.push_back((
            start,
            ResultEvent {
                job,
                generation,
                room,
                result: Err(Failure::Timeout),
            },
        ));
        Ok(())
    }
    pub fn cancel_reads(&self) {
        self.epoch.send_modify(|n| *n += 1);
    }
    pub fn busy(&self) -> bool {
        self.pending
            .iter()
            .any(|(_, e)| matches!(e.job, Job::History(_)))
    }
    pub fn poll(&mut self) -> Vec<ResultEvent> {
        let mut events = vec![];
        while let Some((start, _)) = self.pending.front() {
            let result = match self.rx.try_recv() {
                Ok(result) => result,
                Err(mpsc::TryRecvError::Empty)
                    if start.elapsed() < DEADLINE + Duration::from_secs(1) =>
                {
                    break;
                }
                Err(_) => {
                    self.failed = true;
                    let _ = self.stop.send(true);
                    Err(Failure::Timeout)
                }
            };
            let (_, mut e) = self.pending.pop_front().unwrap();
            e.result = result;
            events.push(e);
        }
        events
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.stop.send(true);
        let _ = self.done.recv_timeout(Duration::from_millis(250));
    }
}
pub use lab::run as run_lab;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Action, App, Effect, Room};

    #[test]
    fn private_worker_queue_rejects_other_profiles_and_rooms() {
        let client = Client {
            bin: String::new(),
            url: String::new(),
            dir: "first".into(),
        };
        let mut worker = Worker::new(Scope {
            client: client.clone(),
            owner: "room".into(),
            member: String::new(),
            _lock: tempfile::tempfile().unwrap(),
        });
        // Invalid URL fails locally. Nothing is drained until the UI polls.
        let second = Client {
            dir: "second".into(),
            ..client.clone()
        };
        assert!(matches!(
            worker.submit(&second, "room".into(), 1, Job::History(0)),
            Err(Failure::Rejected)
        ));
        assert!(matches!(
            worker.submit(&client, "other".into(), 1, Job::History(0)),
            Err(Failure::Rejected)
        ));
        for _ in 0..LIMIT {
            worker
                .submit(&client, "room".into(), 1, Job::History(0))
                .unwrap();
        }
        assert!(matches!(
            worker.submit(&client, "room".into(), 1, Job::History(0)),
            Err(Failure::Overflow)
        ));
        worker.cancel_reads();
        let start = Instant::now();
        drop(worker);
        assert!(start.elapsed() < Duration::from_secs(1));
    }

    fn app() -> App {
        App {
            rooms: vec![Room::new("owner".into(), "lab")],
            native: true,
            protected: [true, false],
            generation: 2,
            ..Default::default()
        }
    }

    #[test]
    fn delayed_history_replay_and_retention_do_not_invent_deletions() {
        let mut a = app();
        let deliver = |a: &mut App, generation, id: &str| {
            let msg = Msg {
                id: id.into(),
                text: "same body".into(),
                ..Default::default()
            };
            let clock = a.room().clock;
            a.receive(
                ResultEvent {
                    generation,
                    room: "owner".into(),
                    job: Job::History(clock),
                    result: Ok(Data::History(clock, vec![Change::Post(msg)])),
                },
                0,
                0,
            );
        };
        deliver(&mut a, 1, "old");
        assert!(a.room().messages.is_empty());
        for id in ["101", "101", "103"] {
            deliver(&mut a, 2, id);
        }
        assert_eq!(a.room().messages.len(), 2);
        assert!(a.state.contains("gaps possible"));
    }

    #[test]
    fn rejected_and_missing_receipts_keep_the_draft_without_a_resend() {
        for (failure, unknown) in [
            (Failure::Rejected, false),
            (Failure::Unacknowledged, true),
            (Failure::Timeout, true),
        ] {
            let mut a = app();
            a.reduce(Action::Compose(false));
            a.reduce(Action::Paste("橋\nclosed".into()));
            let Effect::Send(job) = a.reduce(Action::Open) else {
                panic!()
            };
            a.receive(
                ResultEvent {
                    generation: 2,
                    room: "owner".into(),
                    job,
                    result: Err(failure),
                },
                0,
                0,
            );
            assert_eq!(a.room().draft.text, "橋\nclosed");
            assert_eq!(a.room().retry_guard, unknown);
            assert!(!a.room().pending);
            if unknown {
                a.reduce(Action::Compose(false));
                assert!(matches!(a.reduce(Action::Open), Effect::None));
            } else {
                assert!(a.room().receipt.starts_with("rejected"));
            }
        }
    }
}
