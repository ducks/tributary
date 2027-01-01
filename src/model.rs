use crate::{
    editor::{Editor, label},
    transport::{Data, Failure, Job, ResultEvent},
    wire::{Change, Msg},
};
use crossterm::event::KeyEvent;
use std::collections::{HashMap, HashSet, VecDeque};

pub enum ReplyTarget {
    Room { id: String, preview: String },
    // DM IDs are purge tokens. Keep both token and original text off the wire.
    Direct { reference: String, preview: String },
}

#[derive(Default)]
pub struct Room {
    pub key: String,
    pub name: String,
    pub messages: Vec<Msg>,
    pub selected: String,
    pub paused: bool,
    pub unread: HashSet<String>,
    pub draft: Editor,
    pub reply: Option<ReplyTarget>,
    pub query: String,
    pub mentions: bool,
    pub me: String,
    pub member_id: String,
    pub reaction_pending: bool,
    pub reaction_refresh: Option<u64>,
    last_identity: String,
    pub identity_changed: bool,
    pub nick: String,
    pub inbox: crate::inbox::Inbox,
    pub roster: Vec<(String, String)>,
    pub pending: bool,
    attempt: u64,
    pub receipt: String,
    accepted: Option<String>,
    deleted: VecDeque<String>,
    versions: HashMap<String, u64>,
    pub clock: u64,
    pub line: usize,
    pub retry_guard: bool,
}
impl Room {
    pub fn new(key: String, name: &str) -> Self {
        Self {
            key,
            name: label(name),
            ..Default::default()
        }
    }
    pub fn set_identity(&mut self, nick: String, key: String) -> bool {
        let changed =
            !key.is_empty() && !self.last_identity.is_empty() && self.last_identity != key;
        if changed {
            self.member_id.clear();
            self.identity_changed = true;
            self.inbox = crate::inbox::Inbox {
                members: std::mem::take(&mut self.inbox.members),
                ..Default::default()
            };
        }
        if !key.is_empty() {
            self.last_identity.clone_from(&key);
        }
        self.nick = nick;
        self.me = key;
        changed
    }
    pub fn index(&self) -> usize {
        self.messages
            .iter()
            .position(|m| m.id == self.selected)
            .unwrap_or_default()
    }
    pub fn current(&self) -> Option<&Msg> {
        self.messages.get(self.index())
    }
    pub fn pick(&mut self, i: usize, follow: bool) {
        self.paused = !follow;
        self.line = 0;
        if let Some(m) = self
            .messages
            .get(i.min(self.messages.len().saturating_sub(1)))
        {
            self.selected = m.id.clone()
        }
        if follow {
            self.unread.clear()
        }
    }
    pub fn apply(&mut self, event: Change, snapshot: Option<u64>) {
        self.clock += 1;
        match event {
            Change::Skip => return,
            Change::Remove(id) => {
                self.messages.retain(|m| m.id != id);
                self.unread.remove(&id);
                self.versions.remove(&id);
                self.deleted.push_back(id);
                if self.deleted.len() > 1024 {
                    self.deleted.pop_front();
                }
            }
            Change::React(id, s, reactors) => {
                if let Some(m) = self.messages.iter_mut().find(|m| m.id == id) {
                    m.reactions = s;
                    m.reactors = reactors;
                    self.versions.insert(id, self.clock);
                }
            }
            Change::Post(m) => {
                if self.deleted.contains(&m.id) {
                    return;
                }
                if self.accepted.as_ref() == Some(&m.id) {
                    self.receipt = "observed in room".into();
                    self.accepted = None;
                }
                let old = self.messages.iter().position(|a| a.id == m.id);
                if let Some(i) = old {
                    if snapshot.is_some_and(|t| self.versions.get(&m.id).is_some_and(|v| *v > t))
                        || self.messages[i].edited && !m.edited
                    {
                        return;
                    }
                } else if self.paused && self.messages.last().is_none_or(|x| x.at <= m.at) {
                    self.unread.insert(m.id.clone());
                }
                self.versions.insert(m.id.clone(), self.clock);
                if let Some(i) = old {
                    self.messages[i] = m
                } else {
                    let i = self
                        .messages
                        .partition_point(|a| (a.at, &a.id) <= (m.at, &m.id));
                    self.messages.insert(i, m);
                }
                if self.messages.len() > 400 {
                    let lost = self.messages.remove(0);
                    self.versions.remove(&lost.id);
                    self.unread.remove(&lost.id);
                }
            }
        }
        if !self.paused {
            self.pick(usize::MAX, true)
        } else if !self.messages.iter().any(|m| m.id == self.selected) {
            self.pick(0, false)
        }
    }
    pub fn find(&mut self, back: bool) -> bool {
        let n = self.messages.len();
        if !self.mentions && self.query.is_empty() {
            return false;
        }
        for step in 1..=n {
            let i = (self.index() + if back { n - step } else { step }) % n;
            let m = &self.messages[i];
            if if self.mentions {
                !self.me.is_empty() && m.mentions.contains(&self.me)
            } else {
                m.text.to_lowercase().contains(&self.query.to_lowercase())
            } {
                self.pick(i, false);
                return true;
            }
        }
        false
    }
    pub fn finish(&mut self, attempt: u64, rev: u64, result: Result<Data, Failure>) {
        if !self.pending || self.attempt != attempt {
            return;
        }
        self.pending = false;
        match result {
            Ok(Data::Accepted(id)) => {
                if self.draft.rev == rev {
                    self.draft = Editor {
                        rev: rev + 1,
                        ..Default::default()
                    };
                    self.reply = None
                }
                if self.messages.iter().any(|m| m.id == id) {
                    self.receipt = "observed in room".into()
                } else {
                    self.receipt = "CLI accepted".into();
                    self.accepted = Some(id)
                }
            }
            #[cfg(feature = "native")]
            Err(Failure::Rejected) => self.receipt = "rejected • draft kept".into(),
            Err(Failure::Unavailable) => self.receipt = "failed • draft kept".into(),
            _ => {
                self.receipt = "unknown • check history".into();
                self.retry_guard = true
            }
        }
    }
}
#[derive(Default, PartialEq, Clone, Copy, Debug)]
pub enum Mode {
    #[default]
    Normal,
    Compose,
    Search,
    Switch,
    Inbox,
    Help,
    Members,
    MemberSearch,
    Inspect,
    Reactions,
    Quit,
}
pub enum Action {
    React,
    Notifications,
    MarkAll,
    Identity,
    Direct,
    Accept,
    Invite,
    Key(KeyEvent),
    Paste(String),
    Open,
    Focus,
    Step(isize),
    Top,
    Bottom,
    Page(bool),
    Anchor(usize, usize),
    Compose(bool),
    Search,
    Switch,
    Next(bool),
    Mentions,
    Members,
    FindMember,
    Help,
    Escape,
    Quit,
    Retry,
    Drop,
    Incoming,
    CancelReply,
    Exit,
    Ignore,
}
pub enum Effect {
    Connect,
    Send(Job),
    Exit,
    None,
}
#[derive(Default)]
pub struct App {
    pub allow_reactions: bool,
    pub picker: crate::reactions::Picker,
    pub native: bool,
    pub direct: bool,
    pub exposed: bool,
    pub rooms: Vec<Room>,
    pub open: usize,
    pub highlight: usize,
    pub room_focus: bool,
    pub mode: Mode,
    pub input: Editor,
    pub demo: bool,
    pub allow: bool,
    pub outdated: bool,
    pub protected: [bool; 2],
    pub tiny: bool,
    pub private_drafts: bool,
    pub state: &'static str,
    pub note: String,
    pub generation: u64,
    pub retry: Option<u64>,
    pub attempts: u32,
    pub history_due: Option<u64>,
    pub bad: usize,
    pub overlay: usize,
    pub member_cursor: usize,
    pub page: usize,
    pub serial: u64,
    pub gap: bool,
    pub narrow: bool,
}
const HISTORY_FAILED: &str = "History delayed • retrying automatically";

impl App {
    // Preserve an earlier check requested by a send or a malformed stream frame.
    fn schedule_history(&mut self, due: u64) {
        self.history_due = Some(self.history_due.map_or(due, |t| t.min(due)));
    }

    pub fn room(&self) -> &Room {
        &self.rooms[self.open]
    }
    pub fn active(&mut self) -> &mut Room {
        &mut self.rooms[self.open]
    }
    pub fn matching_members(&self) -> Vec<usize> {
        let text = self.input.text.trim();
        let query = text.to_lowercase();
        let mut names = Vec::new();
        let mut keys = Vec::new();
        for (i, (name, key)) in self.room().roster.iter().enumerate() {
            if text.is_empty() || name.to_lowercase().contains(&query) {
                names.push(i);
            } else if key.contains(text) {
                keys.push(i);
            }
        }
        names.extend(keys);
        names
    }

    fn start_member_search(&mut self) {
        self.mode = Mode::MemberSearch;
        self.input = Editor::default();
        self.member_cursor = self.overlay;
        self.note.clear();
    }

    fn search_members(&mut self, action: Action) {
        use Action::*;
        let previous = self.input.rev;
        let ok = match action {
            Key(k) => self.input.key(k),
            Paste(s) => self.input.insert(&s),
            Step(delta) => {
                self.member_cursor = self
                    .member_cursor
                    .saturating_add_signed(delta)
                    .min(self.matching_members().len().saturating_sub(1));
                true
            }
            Open | Escape => {
                if matches!(action, Open) {
                    let matches = self.matching_members();
                    let Some(&index) = matches.get(self.member_cursor) else {
                        return;
                    };
                    self.overlay = index;
                }
                self.input = Editor::default();
                self.mode = Mode::Members;
                true
            }
            _ => return,
        };
        if self.input.rev != previous {
            self.member_cursor = 0;
        }
        if !ok {
            self.note = "16 KiB search limit".into()
        } else {
            self.note.clear()
        }
    }
    pub fn filtered(&self) -> Vec<usize> {
        self.rooms
            .iter()
            .enumerate()
            .filter(|(_, r)| {
                self.mode != Mode::Switch
                    || r.name
                        .to_lowercase()
                        .contains(&self.input.text.to_lowercase())
            })
            .map(|(i, _)| i)
            .collect()
    }
    pub fn retry_later(&mut self, now: u64, jitter: u64, f: Failure) {
        self.history_due = None;
        if f.permanent() {
            self.retry = None;
            self.state = "unavailable";
            self.note = "Check riverctl and profile • R retry".into();
            return;
        }
        self.attempts = (self.attempts + 1).min(6);
        self.retry = Some(now + (1000 << (self.attempts - 1)).min(30000) + jitter % 500);
        self.state = "reconnecting";
        self.note = match f {
            Failure::Exited(75) => "re-key • refreshing",
            Failure::Overflow => "overload • resync",
            _ => "stream lost • R retry",
        }
        .into()
    }
    pub fn receive(&mut self, e: ResultEvent, now: u64, jitter: u64) {
        if let Job::Reaction { .. } = e.job {
            let ok = matches!(e.result, Ok(Data::Reacted));
            if let Some(r) = self.rooms.iter_mut().find(|r| r.key == e.room) {
                r.reaction_pending = false;
                // A history request started before this result cannot reconcile it.
                r.clock += 1;
                r.reaction_refresh = Some(r.clock);
            }
            if self.room().key == e.room {
                self.schedule_history(now);
                if self.generation == e.generation {
                    self.note = if ok {
                        "Reaction accepted • refreshing"
                    } else {
                        "Reaction unknown • check history"
                    }
                    .into();
                }
            }
            return;
        }
        if let Job::Write { attempt, rev, .. } = e.job {
            let unknown = e.result.is_err();
            if let Some(r) = self.rooms.iter_mut().find(|r| r.key == e.room) {
                r.finish(attempt, rev, e.result);
                if self.native && r.receipt == "CLI accepted" {
                    r.receipt = "accepted • awaiting observation".into()
                }
            }
            if self.room().key == e.room {
                self.note.clear();
                self.schedule_history(now + if unknown { 0 } else { 1000 })
            }
            return;
        }
        if e.generation != self.generation || self.room().key != e.room {
            return;
        }
        match e.result {
            Ok(Data::Identity(n, k, member)) => {
                if self.active().set_identity(n, k) {
                    self.mode = Mode::Normal;
                }
                self.active().member_id = member;
            }
            Ok(Data::Members(v, ids)) => {
                self.active().roster = v;
                if self.mode == Mode::MemberSearch {
                    self.member_cursor = 0;
                }
                self.active().inbox.members = ids;
            }
            Ok(Data::Event(c)) => {
                self.active().apply(c, None);
                if self.state != "stale" {
                    self.state = "live";
                }
            }
            Ok(Data::History(t, v)) => {
                for c in v {
                    self.active().apply(c, Some(t))
                }
                if self.retry.is_none() && self.state != "unavailable" {
                    // A subscribed process can remain alive while missing messages.
                    // Count from completion so slow reads never pile up.
                    self.schedule_history(now + 30_000);
                    if self.note == HISTORY_FAILED || self.note.ends_with(" malformed • resync") {
                        self.note.clear();
                    }
                    self.state = if self.native {
                        "snapshot • gaps possible"
                    } else {
                        "live"
                    };
                    if self.attempts > 0 && self.note.is_empty() && self.room().receipt.is_empty() {
                        self.note = "refreshed • recent only".into()
                    }
                }
                self.active().retry_guard = false;
                if self.room().reaction_refresh.is_some_and(|after| t >= after) {
                    self.active().reaction_refresh = None;
                    if self.note == "Reaction accepted • refreshing" {
                        self.note.clear();
                    }
                }
            }
            Ok(Data::Bad) => {
                self.bad += 1;
                self.note = format!("{} malformed • resync", self.bad);
                self.schedule_history(now + 1500);
                self.state = "stale"
            }
            Err(f) if matches!(e.job, Job::Stream) => self.retry_later(now, jitter, f),
            #[cfg(feature = "native")]
            Err(Failure::Rejected) if self.native => {
                self.state = "unavailable";
                self.note =
                    "Check full membership keys • encrypted rooms need --transport cli".into();
            }
            Err(_) if matches!(e.job, Job::History(_)) => {
                if self.retry.is_none() && self.state != "unavailable" {
                    self.state = "stale";
                    self.note = HISTORY_FAILED.into();
                    self.schedule_history(now + 15_000);
                }
            }
            Err(_) => self.note = "identity or roster unavailable • R".into(),
            _ => (),
        }
    }
    pub fn reduce(&mut self, a: Action) -> Effect {
        use Action::*;
        if matches!(a, Exit) {
            return Effect::Exit;
        }
        if self.mode == Mode::Reactions {
            return self.reaction_key(a);
        }
        if matches!(a, React) && matches!(self.mode, Mode::Normal | Mode::Inspect) {
            self.open_reactions();
            return Effect::None;
        }
        if matches!(a, CancelReply) {
            let room = self.active();
            if room.reply.take().is_some() {
                room.draft.rev += 1;
                self.note.clear();
            }
            return Effect::None;
        }
        if self.mode == Mode::MemberSearch {
            self.search_members(a);
            return Effect::None;
        }
        if self.mode == Mode::Members && matches!(a, Search | FindMember) {
            self.start_member_search();
            return Effect::None;
        }
        if matches!(a, Escape) {
            if self.mode == Mode::Switch {
                self.highlight = self.open
            }
            self.mode = Mode::Normal;
            self.note.clear();
            return Effect::None;
        }
        if self.mode == Mode::Quit {
            return if matches!(a, Quit | Open) {
                Effect::Exit
            } else {
                Effect::None
            };
        }
        if self.mode == Mode::Inspect && matches!(a, Compose(true)) {
            self.mode = Mode::Normal;
        }
        if matches!(self.mode, Mode::Help | Mode::Members | Mode::Inspect) {
            match a {
                Step(n) => self.overlay = self.overlay.saturating_add_signed(n),
                Page(d) => {
                    self.overlay = self.overlay.saturating_add_signed(if d { 8 } else { -8 })
                }
                _ => self.mode = Mode::Normal,
            }
            if self.mode == Mode::Members {
                self.overlay = self.overlay.min(self.room().roster.len().saturating_sub(1))
            }
            return Effect::None;
        }
        let mut action = a;
        if matches!(self.mode, Mode::Search | Mode::Switch | Mode::Compose) {
            let compose = self.mode == Mode::Compose;
            let ed = if compose {
                &mut self.rooms[self.open].draft
            } else {
                &mut self.input
            };
            let ok = match action {
                Key(k) => ed.key(k),
                Paste(ref s) => ed.insert(s),
                Open if compose => {
                    if self.tiny {
                        return Effect::None;
                    }
                    if self.outdated {
                        return Effect::None;
                    }
                    let protected = self.protected[usize::from(self.room().reply.is_some())];
                    if !self.allow && !protected {
                        self.note = "Read only • see --allow-argv".into();
                        return Effect::None;
                    }
                    if self.room().retry_guard {
                        self.note = "Unknown result • R to reconcile first".into();
                        return Effect::None;
                    }
                    let r = self.active();
                    if r.draft.text.trim().is_empty() || r.pending {
                        return Effect::None;
                    }
                    let (parent, body) = match &r.reply {
                        Some(ReplyTarget::Room { id, .. }) => {
                            (Some(id.clone()), r.draft.text.clone())
                        }
                        Some(ReplyTarget::Direct { reference, .. }) => {
                            let body = format!("{reference}\n{}", r.draft.text);
                            if body.len() > crate::editor::MAX_BYTES {
                                self.note =
                                    "Reply too long • shorten text or Ctrl-U to detach".into();
                                return Effect::None;
                            }
                            (None, body)
                        }
                        None => (None, r.draft.text.clone()),
                    };
                    r.attempt += 1;
                    r.pending = true;
                    r.receipt = "pending".into();
                    r.accepted = None;
                    let j = Job::Write {
                        attempt: r.attempt,
                        protected,
                        rev: r.draft.rev,
                        parent,
                        body,
                    };
                    self.note.clear();
                    self.mode = Mode::Normal;
                    return Effect::Send(j);
                }
                Open if self.mode == Mode::Search => {
                    let q = self.input.text.clone();
                    self.active().query = q;
                    self.active().mentions = false;
                    self.mode = Mode::Normal;
                    action = Next(false);
                    true
                }
                Open | Step(_) if self.mode == Mode::Switch => {
                    let list = self.filtered();
                    if list.is_empty() {
                        return Effect::None;
                    }
                    if let Step(n) = action {
                        let i = list.iter().position(|&i| i == self.highlight).unwrap_or(0);
                        self.highlight = list[i.saturating_add_signed(n).min(list.len() - 1)];
                        return Effect::None;
                    }
                    self.mode = Mode::Normal;
                    self.room_focus = true;
                    true
                }
                _ => true,
            };
            if !ok {
                self.note = "16 KiB draft limit • paste refused".into()
            }
            if self.mode == Mode::Switch
                && let Some(i) = self.filtered().first()
            {
                self.highlight = *i
            }
            if self.mode != Mode::Normal {
                return Effect::None;
            }
        }
        self.overlay = 0;
        self.note.clear();
        match action {
            Quit => {
                if self.private_drafts
                    || self
                        .rooms
                        .iter()
                        .any(|r| !r.draft.text.is_empty() || r.pending || r.reaction_pending)
                {
                    self.mode = Mode::Quit
                } else {
                    return Effect::Exit;
                }
            }
            Focus if self.narrow => {
                self.room_focus = false;
                self.mode = Mode::Switch;
                self.input = Editor::default()
            }
            Focus => self.room_focus = !self.room_focus,
            Open if self.room_focus => {
                self.room_focus = false;
                if self.open != self.highlight {
                    self.open = self.highlight;
                    self.attempts = 0;
                    return Effect::Connect;
                }
            }
            Open => self.mode = Mode::Inspect,
            Step(n) if self.room_focus => {
                self.highlight = self
                    .highlight
                    .saturating_add_signed(n)
                    .min(self.rooms.len() - 1)
            }
            Top if self.room_focus => self.highlight = 0,
            Bottom if self.room_focus => self.highlight = self.rooms.len() - 1,
            Anchor(i, line) => {
                self.active().pick(i, false);
                self.active().line = line
            }
            Page(d) => {
                return self.reduce(Step(if d {
                    self.page as isize
                } else {
                    -(self.page as isize)
                }));
            }
            Step(n) => {
                let i = self.room().index().saturating_add_signed(n);
                self.active().pick(i, false)
            }
            Top => self.active().pick(0, false),
            Bottom => self.active().pick(usize::MAX, true),
            Compose(reply) => {
                if reply {
                    if let Some(m) = self.room().current() {
                        let preview = format!("{}: {}", m.name, label(&m.text));
                        let target = if self.direct {
                            let Some(at) = chrono::DateTime::from_timestamp_micros(m.at) else {
                                self.note = "Cannot reference an invalid message time".into();
                                return Effect::None;
                            };
                            ReplyTarget::Direct {
                                reference: format!("Re: {}", at.format("%Y-%m-%d %H:%M:%S UTC")),
                                preview,
                            }
                        } else {
                            ReplyTarget::Room {
                                id: m.id.clone(),
                                preview,
                            }
                        };
                        self.active().reply = Some(target);
                        self.active().draft.rev += 1;
                    } else {
                        self.note = "Select a message to reply".into();
                        return Effect::None;
                    }
                }
                self.mode = Mode::Compose;
                self.room_focus = false;
            }
            Search | Switch => {
                self.input = Editor::default();
                self.mode = if matches!(action, Search) {
                    Mode::Search
                } else {
                    Mode::Switch
                }
            }
            Next(_) | Mentions => {
                self.room_focus = false;
                if matches!(action, Mentions) {
                    self.active().mentions = true
                }
                let found = self.active().find(matches!(action, Next(true)));
                self.note = if !found {
                    "No match • loaded only"
                } else if self.room().mentions {
                    "Mentions • loaded only"
                } else {
                    "Search • loaded only"
                }
                .into();
            }
            Members | FindMember => {
                self.overlay = self
                    .room()
                    .roster
                    .iter()
                    .position(|(_, k)| *k != self.room().me)
                    .unwrap_or(0);
                if matches!(action, FindMember) {
                    self.start_member_search();
                } else {
                    self.mode = Mode::Members
                }
            }
            Help => self.mode = Mode::Help,
            Retry => return Effect::Connect,
            Incoming if self.demo => self.simulate("New build ready for review.", false, None),
            Drop if self.demo => {
                self.state = "reconnecting";
                self.gap = true
            }
            _ => (),
        }
        Effect::None
    }
}
