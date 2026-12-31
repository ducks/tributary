//! Foreground identity and DM operations share one bounded, cancelable worker.
pub mod sidebar;
use crate::{
    Controller,
    config::Theme,
    direct::{Invitation, Route, UNKNOWN},
    editor::{Editor, label, wrap},
    identity::{Operation, Report, WARNING},
    model::{Action, App, Mode, Room},
    service::{Result, Service, Stop},
    transport::{Client, Data, Failure, Job},
    wire::{self, Change, Msg},
};
use crossterm::event::{Event, KeyCode, KeyModifiers};
use ratatui::{
    Frame,
    style::{Modifier, Style},
    text::Line,
    widgets::Paragraph,
};
use std::{
    collections::HashMap,
    thread::{self, JoinHandle},
};
enum JoinKind {
    New,
    Restore,
}
enum Reply {
    Incoming(String, Result<crate::inbox::Index>),
    Text(Result<Report>),
    Invited(Result<()>),
    Joined(Result<(String, Vec<wire::Listing>)>, String, JoinKind),
    Read(Route, Result<Vec<Msg>>),
    Sent(Route, u64, u64, Result<String>),
}
struct Worker(Stop, Option<JoinHandle<Reply>>);
impl Drop for Worker {
    fn drop(&mut self) {
        self.0.cancel();
        if let Some(h) = self.1.take() {
            let _ = h.join();
        }
    }
}
#[derive(Default, PartialEq)]
enum Panel {
    #[default]
    Closed,
    Identity,
    Backup,
    Restore,
    Create(bool),
    Accept(Invitation, String),
    Invite(usize),
}
#[derive(Default)]
pub struct Workspace {
    selection: Option<sidebar::Target>,
    jump: Option<(Route, String)>,
    checking: Option<usize>,
    opening: Option<Route>,
    exports: std::collections::HashSet<(String, String)>,
    threads: HashMap<Route, App>,
    current: Option<Route>,
    worker: Option<Worker>,
    panel: Panel,
    field: Editor,
    info: String,
    restores: HashMap<String, String>,
    scroll: usize,
    review_visible: bool,
    pub allowed: bool,
    pub protected: bool,
    pub explicit: bool,
    next: u64,
    backoff: u64,
    manual: bool,
}
impl Workspace {
    pub fn new(allowed: bool, protected: bool, explicit: bool) -> Self {
        Self {
            allowed,
            protected,
            explicit,
            ..Default::default()
        }
    }
    pub fn view<'a>(&'a self, c: &'a Controller) -> &'a App {
        self.current
            .as_ref()
            .map(|k| &self.threads[k])
            .unwrap_or(&c.app)
    }
    fn start(&mut self, c: &Controller, run: impl FnOnce(Service) -> Reply + Send + 'static) {
        let client = c.client.clone().unwrap();
        let stop = Stop::default();
        let signal = stop.clone();
        self.worker = Some(Worker(
            stop,
            Some(thread::spawn(move || {
                run(Service {
                    client: &client,
                    stop: signal,
                })
            })),
        ));
    }
    fn refresh(&mut self, c: &Controller, manual: bool) {
        if self.worker.is_some() || c.app.demo {
            return;
        }
        let Some(k) = self.current.clone() else {
            return;
        };
        self.manual = manual;
        self.threads.get_mut(&k).unwrap().state = "refreshing";
        self.start(c, move |s| {
            let result = s.messages(&k);
            Reply::Read(k, result)
        })
    }
    pub fn tick(&mut self, c: &mut Controller, now: u64) -> bool {
        c.app.private_drafts = self
            .threads
            .values()
            .any(|a| a.room().pending || !a.room().draft.text.is_empty());
        if self.opening.is_some() && self.finish_open(c, now) {
            return true;
        }
        if c.app.native {
            return false;
        }
        if c.app.room().identity_changed
            && c.app.mode == Mode::Normal
            && !self.panel()
            && self.worker.is_none()
            && self.current.is_none()
        {
            c.app.active().identity_changed = false;
            self.identity();
            self.info =
                "Identity changed. Check the full key and back up this new identity.".into();
            return true;
        }
        if let Some(w) = &mut self.worker {
            if !w.1.as_ref().unwrap().is_finished() {
                return false;
            }
            let result = w.1.take().unwrap().join().expect("River worker stopped");
            self.worker = None;
            match result {
                Reply::Incoming(owner, result) => {
                    let index = self.checking.take().unwrap();
                    let active = index == c.app.open;
                    if let Some(r) = c.app.rooms.get_mut(index).filter(|r| r.key == owner) {
                        match result {
                            Ok(index) if !active || r.me == index.me => {
                                if !active {
                                    r.set_identity(index.nick, index.me);
                                    r.roster = index.roster;
                                }
                                r.inbox.direct = index.direct;
                                r.prune_read();
                                r.inbox.status = "";
                            }
                            _ => r.inbox.status = "DM check failed",
                        }
                        r.inbox.refresh_at = Some(now + 30_000);
                    }
                }
                Reply::Invited(result) => {
                    self.panel = Panel::Closed;
                    let k = self.current.as_ref().unwrap();
                    self.threads.get_mut(k).unwrap().note = result
                        .map_or_else(str::to_owned, |()| {
                            "Invitation accepted by CLI. Refresh to check.".into()
                        });
                    self.next = now + 1000;
                }
                Reply::Text(Err(e)) => self.info = e.into(),
                Reply::Text(Ok(report)) => {
                    self.info = report.text;
                    if let Some(pair) = report.exported {
                        self.exports.insert(pair);
                    }
                }
                Reply::Joined(Err(e), msg, _) => {
                    self.info = format!("{msg}\n{e}");
                    self.panel = Panel::Identity
                }
                Reply::Joined(Ok((key, rooms)), msg, kind) => {
                    if !rooms.iter().any(|r| r.owner_key == key) {
                        self.panel = Panel::Identity;
                        self.info = format!(
                            "{msg}\nRoom missing from profile. Check membership before retrying."
                        );
                        return true;
                    }
                    for r in rooms {
                        if !c.app.rooms.iter().any(|old| old.key == r.owner_key) {
                            c.app.rooms.push(Room::new(r.owner_key, &r.name))
                        }
                    }
                    c.app.rooms.retain(|r| !r.key.is_empty());
                    if let Some(i) = c.app.rooms.iter().position(|r| r.key == key) {
                        c.app.open = i;
                        c.app.highlight = i;
                        c.app.mode = Mode::Normal;
                        self.current = None;
                        c.app.room_focus = false;
                        c.connect(now);
                        match kind {
                            JoinKind::New => {
                                self.panel = Panel::Identity;
                                self.info = msg;
                            }
                            JoinKind::Restore => {
                                self.restores.insert(key, msg);
                                self.panel = Panel::Closed;
                                self.info.clear();
                            }
                        }
                    }
                }
                Reply::Sent(k, attempt, rev, result) => {
                    let a = self.threads.get_mut(&k).unwrap();
                    let failed = result.as_ref().err().copied();
                    a.active().finish(
                        attempt,
                        rev,
                        result.map(Data::Accepted).map_err(|e| {
                            if e == UNKNOWN {
                                Failure::Timeout
                            } else {
                                Failure::Unavailable
                            }
                        }),
                    );
                    if let Some(e) = failed {
                        a.note = e.into();
                        a.state = "stale";
                        a.allow = false
                    }
                    self.next = now + 1000;
                }
                Reply::Read(k, result) => {
                    let a = self.threads.get_mut(&k).unwrap();
                    match result {
                        Ok(rows) => {
                            let visible = self.current.as_ref() == Some(&k)
                                && c.app.room().key == k.owner
                                && c.app.room().me == k.me
                                && self.panel == Panel::Closed;
                            for m in rows {
                                if visible && m.author == k.peer {
                                    c.app.active().inbox.read.insert(crate::inbox::Id(
                                        m.id.clone(),
                                        crate::inbox::Kind::Direct(k.peer.clone()),
                                    ));
                                }
                                a.active().apply(Change::Post(m), None)
                            }
                            if self.jump.as_ref().is_some_and(|(route, _)| route == &k) {
                                let (_, token) = self.jump.take().unwrap();
                                if let Some(i) = a
                                    .room()
                                    .messages
                                    .iter()
                                    .position(|m| m.id == token && m.author == k.peer)
                                {
                                    a.active().pick(i, false);
                                    if c.app.room().key == k.owner && c.app.room().me == k.me {
                                        c.app.active().inbox.read.insert(crate::inbox::Id(
                                            token,
                                            crate::inbox::Kind::Direct(k.peer.clone()),
                                        ));
                                    }
                                } else {
                                    a.note = "Message no longer available".into();
                                }
                            }
                            a.state = "snapshot";
                            a.allow = self.allowed || self.protected;
                            if self.manual {
                                a.active().retry_guard = false;
                            }
                            if a.room().receipt == "observed in room" {
                                a.active().receipt = "observed locally".into()
                            }
                            if a.note.starts_with("Refresh failed") {
                                a.note.clear()
                            }
                            self.backoff = 0;
                        }
                        Err(e) => {
                            a.note = format!("Refresh failed. {e}");
                            a.state = "stale";
                            a.allow = false;
                            self.backoff = (self.backoff + 1).min(4)
                        }
                    }
                    self.next = now + (5000 << self.backoff);
                }
            }
            return true;
        }
        if let Some(k) = &self.current {
            if c.app.demo {
                let a = self.threads.get_mut(k).unwrap();
                if a.gap && now >= self.next {
                    a.gap = false;
                    a.state = "simulated";
                    a.simulate("Reconnected. Private history refreshed.", false, None);
                    return true;
                }
            } else if self.panel == Panel::Closed
                && now >= self.next
                && (self.threads[k].mode != Mode::Compose || !self.threads[k].allow)
            {
                self.refresh(c, false);
                return true;
            }
        }
        if !self.panel()
            && !c.app.demo
            && self.opening.is_none()
            && matches!(self.view(c).mode, Mode::Normal | Mode::Inbox)
            && c.app.state == "live"
            && !c.app.room().me.is_empty()
            && let Some((index, _)) = c
                .app
                .rooms
                .iter()
                .enumerate()
                .filter(|(_, r)| {
                    !r.key.is_empty() && r.inbox.refresh_at.is_none_or(|due| now >= due)
                })
                .min_by_key(|(i, r)| (r.inbox.refresh_at.unwrap_or(0), *i != c.app.open))
        {
            self.check_room(c, index);
            return true;
        }
        false
    }
    pub fn open(&mut self, c: &mut Controller) {
        let r = c.app.room();
        let target = if c.app.mode == Mode::Members {
            r.roster.get(c.app.overlay).cloned()
        } else {
            r.current().map(|m| (m.name.clone(), m.author.clone()))
        };
        let Some((name, peer)) = target.filter(|(_, k)| {
            wire::key(k)
                && wire::key(&r.me)
                && *k != r.me
                && r.roster.iter().filter(|(_, x)| x == k).count() == 1
        }) else {
            c.app.note = "Select another verified member. R refresh".into();
            return;
        };
        // Room and recipient labels are compact. Do not allow identical
        // visible recipient fingerprints to masquerade as unique ones.
        if r.roster
            .iter()
            .any(|(_, other)| other != &peer && other.starts_with(&peer[..5]))
        {
            c.app.note = "Ambiguous recipient fingerprint. Direct action blocked.".into();
            return;
        }
        let route = Route {
            profile: profile(c).into(),
            owner: r.key.clone(),
            me: r.me.clone(),
            peer: peer.clone(),
        };
        let a = self.threads.entry(route.clone()).or_insert_with(|| {
            let mut room = Room::new(r.key.clone(), &r.name);
            room.nick = r.nick.clone();
            room.me = r.me.clone();
            room.roster = vec![(r.nick.clone(), r.me.clone()), (name.clone(), peer.clone())];
            let mut a = App {
                rooms: vec![room],
                demo: c.app.demo,
                allow: c.app.demo,
                state: "loading",
                direct: true,
                exposed: self.allowed && !self.protected,
                ..Default::default()
            };
            if a.demo {
                a.state = "simulated";
                a.simulate("Invitation to Builders   [a] review", false, None);
                a.active().messages[0].invite = Some(Invitation::Native("Builders".into()));
            }
            a
        });
        a.mode = Mode::Normal;
        if !a.demo {
            a.allow = false
        }
        self.current = Some(route);
        self.next = 0;
        self.backoff = 0;
        c.app.mode = Mode::Normal;
    }
    pub fn identity(&mut self) {
        self.panel = Panel::Identity;
        self.info.clear();
        self.scroll = 0
    }
    pub fn panel(&self) -> bool {
        self.panel != Panel::Closed
    }
    pub fn render(&mut self, c: &mut Controller, f: &mut Frame, t: Theme) {
        let area = f.area();
        let tiny = area.width < 44 || area.height < 10;
        let a = if let Some(k) = &self.current {
            let thread = self.threads.get_mut(k).unwrap();
            thread.outdated = c.app.outdated;
            thread
        } else {
            &mut c.app
        };
        a.tiny = tiny;
        a.narrow = area.width < 72;
        a.page = area.height.saturating_sub(5).max(1) as usize;
        if !self.panel() || tiny {
            crate::ui::render(f, self.view(c), t, &self.sidebar(c));
            return;
        }
        let r = c.app.room();
        let mut text = format!(
            "IDENTITY    {}\nProfile  {}\n",
            if c.app.demo { "DEMO" } else { "River" },
            label(profile(c))
        );
        if !r.key.is_empty() {
            text += &format!(
                "Room     {}    Posting as {}\nOwner    {}\nMember   {}\n",
                r.name,
                r.nick,
                r.key,
                if r.me.is_empty() { "unverified" } else { &r.me }
            );
        }
        if !r.me.is_empty() && !c.app.demo {
            text += if self.exports.contains(&(r.key.clone(), r.me.clone())) {
                "Exported this session. Restore unverified.\n"
            } else {
                "Local key from whoami. No export recorded this session.\n"
            };
        }
        let prompt = match &self.panel {
            Panel::Identity if r.key.is_empty() => concat!(
                "\nNo rooms yet\n",
                "  r   Restore a room from a River backup\n",
                "  c   Create a private room\n",
                "  C   Create a public room\n",
                "  D   Try the offline demo\n\n",
                "Coming from the browser? Use Back up identity in the room's member list."
            ),
            Panel::Identity => concat!(
                "\nRoom identity\n",
                "  b   Back up this room      r   Restore another room\n",
                "  l   List identities        ?   Recovery help\n\n",
                "Create a room\n",
                "  c   Private                C   Public"
            ),
            Panel::Backup => WARNING,
            Panel::Restore => {
                "Import into this profile via stdin. Adds one room and contacts the node. Existing identities stay. Prefer a new profile."
            }
            Panel::Create(true) => {
                "Create PRIVATE invitation-only room. Enter room name | nickname"
            }
            Panel::Create(false) => "Create PUBLIC room. Enter room name | nickname",
            Panel::Invite(i) => {
                let k = self.current.as_ref().unwrap();
                let target = &c.app.rooms[*i];
                text += &format!(
                    "INVITE via {}\nRecipient {}\nTarget {}  {}\n",
                    k.owner, k.peer, target.name, target.key
                );
                "j/k choose another room   y send a new invitation"
            }
            Panel::Accept(Invitation::Link { owner, .. }, nick) => {
                let k = self.current.as_ref().unwrap();
                text += &format!(
                    "Freenet invite from {}\nRoom owner (unverified) {owner}\nJoin as {nick} with a new room identity.\n",
                    k.peer
                );
                "Warning! Local users may see the secret invite code in riverctl process arguments.\nOnly continue on a trusted host. Press y to expose the code and join."
            }
            Panel::Accept(Invitation::Native(prefix), _) => {
                let k = self.current.as_ref().unwrap();
                text += &format!(
                    "From {} via {}\nTarget {prefix} (prefix only, unverified)\n",
                    k.peer, k.owner
                );
                "Accept newest matching invitation? y confirm"
            }
            Panel::Closed => return,
        };
        text += prompt;
        if matches!(self.panel, Panel::Backup | Panel::Restore) {
            text += "\nAbsolute file path, Enter confirms"
        }
        if self.panel == Panel::Identity
            && self.info.is_empty()
            && self.worker.is_none()
            && let Some(report) = self.restores.get(&r.key)
        {
            text += &format!("\n\nRestore report\n{report}");
        }
        if c.app.demo {
            text += "\nSIMULATION · missing backup · no disk writes"
        }
        if self.worker.is_some() {
            text += "\nWorking… Esc cancels"
        }
        if !self.info.is_empty() {
            text += &format!("\n\n{}", self.info);
        }
        if self.panel != Panel::Identity {
            text += &format!("\n{}", self.field.text);
        }
        let lines = wrap(&text, area.width as usize - 2);
        let max = area.height as usize - 1;
        self.review_visible = lines.len() <= max;
        if matches!(self.panel, Panel::Invite(_) | Panel::Accept(_, _)) && !self.review_visible {
            f.render_widget(
                Paragraph::new("Resize for invitation details. Esc back."),
                area,
            );
            return;
        }
        if matches!(
            self.panel,
            Panel::Backup | Panel::Restore | Panel::Create(_)
        ) && !self.review_visible
        {
            f.render_widget(
                Paragraph::new("Resize to review identity and destination. Esc back."),
                area,
            );
            return;
        }
        let start = if self.field.text.is_empty() {
            self.scroll.min(lines.len().saturating_sub(max))
        } else {
            lines.len().saturating_sub(max)
        };
        let lines = lines
            .iter()
            .skip(start)
            .take(max)
            .enumerate()
            .map(|(i, s)| {
                let heading = start + i == 0
                    || matches!(
                        s.as_str(),
                        "No rooms yet" | "Room identity" | "Create a room" | "Restore report"
                    );
                let line = Line::from(format!(" {s}"));
                if heading {
                    line.style(Style::default().fg(t.accent).add_modifier(Modifier::BOLD))
                } else {
                    line
                }
            })
            .collect::<Vec<_>>();
        f.render_widget(
            Paragraph::new(lines).style(Style::default().fg(t.text)),
            area,
        );
        f.render_widget(
            Paragraph::new(match self.panel {
                _ if self.worker.is_some() => " Esc cancel    Ctrl-C exit",
                Panel::Identity if r.key.is_empty() => " r restore   j/k scroll   q quit",
                Panel::Identity => " Esc open chat    j/k scroll    q quit",
                Panel::Invite(_) | Panel::Accept(_, _) => " y confirm    Esc back",
                _ => " Enter confirm    Esc back    Ctrl-C exit",
            })
            .style(Style::default().fg(t.accent).add_modifier(Modifier::BOLD)),
            ratatui::layout::Rect::new(0, area.height - 1, area.width, 1),
        );
    }
    pub fn panel_event(&mut self, c: &mut Controller, event: Event, now: u64) -> bool {
        use KeyCode::*;
        let key = match event {
            Event::Key(k) if k.kind == crossterm::event::KeyEventKind::Press => k,
            Event::Paste(s)
                if self.worker.is_none()
                    && matches!(
                        self.panel,
                        Panel::Backup | Panel::Restore | Panel::Create(_)
                    ) =>
            {
                if s.contains("BEGIN RIVER") || s.contains(['\n', '\r']) {
                    self.info = "Paste one path or room name only.".into();
                    return false;
                }
                self.field.insert(&label(&s));
                return false;
            }
            _ => return false,
        };
        if key.code == Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
            return true;
        }
        if self.worker.is_some() {
            if key.code == Esc {
                self.worker.take();
                self.current = None;
                self.info = "Canceled. Check membership before retrying.".into();
                self.panel = Panel::Identity;
            }
            return false;
        }
        if key.code == Esc {
            self.field = Editor::default();
            self.info.clear();
            self.scroll = 0;
            self.panel = match self.panel {
                Panel::Accept(_, _) | Panel::Invite(_) => Panel::Closed,
                Panel::Identity if !c.app.room().key.is_empty() => Panel::Closed,
                _ => Panel::Identity,
            };
            return false;
        }
        if self.view(c).tiny {
            return false;
        }
        let mut op = None;
        match &self.panel {
            Panel::Identity => {
                match key.code {
                    Char('q') => {
                        self.panel = Panel::Closed;
                        return c.act(Action::Quit, now);
                    }
                    Char('D') if c.app.room().key.is_empty() => {
                        c.client = None;
                        c.app = App::demo();
                        self.panel = Panel::Closed;
                        return false;
                    }
                    Char('l') => op = Some(Operation::List),
                    Char('b') if !c.app.room().me.is_empty() => self.panel = Panel::Backup,
                    Char('r') if self.explicit || c.app.demo => self.panel = Panel::Restore,
                    Char('r') => {
                        self.info =
                            "Restart with --river-config-dir pointing to a fresh profile.".into();
                        return false;
                    }
                    Char('c' | 'C') => self.panel = Panel::Create(key.code == Char('c')),
                    Char('j') | Down => {
                        self.scroll += 1;
                        return false;
                    }
                    Char('k') | Up => {
                        self.scroll = self.scroll.saturating_sub(1);
                        return false;
                    }
                    Char('?') => {
                        self.info=concat!("Restore a room backup and compare full member keys. ",
                            "A fresh invite gives a different identity. Old DMs and drafts may be unavailable.").into();
                        return false;
                    }
                    _ => return false,
                }
                self.info.clear();
                self.scroll = 0;
            }
            Panel::Invite(index) => {
                let n = c.app.rooms.len();
                let mut i = *index;
                match key.code {
                    Char('j' | 'k') | Down | Up => {
                        let step = if matches!(key.code, Char('j') | Down) {
                            1
                        } else {
                            n - 1
                        };
                        i = (i + step) % n;
                        if i == c.app.open {
                            i = (i + step) % n
                        }
                        self.panel = Panel::Invite(i)
                    }
                    Char('y') if self.review_visible => {
                        let route = self.current.clone().unwrap();
                        let target = c.app.rooms[i].key.clone();
                        if c.app.demo {
                            self.panel = Panel::Closed;
                            self.threads.get_mut(&route).unwrap().note =
                                "Simulated invitation only".into();
                        } else {
                            self.start(c, move |s| Reply::Invited(s.invite(&route, &target)))
                        }
                    }
                    _ => (),
                }
                return false;
            }
            Panel::Accept(invitation, nick) => {
                if !self.review_visible || key.code != Char('y') {
                    return false;
                }
                if c.app.demo {
                    self.identity();
                    self.info =
                        "Simulated Builders invitation. Back up each room separately.".into();
                    return false;
                }
                let k = self.current.clone().unwrap();
                let invitation = invitation.clone();
                let nick = nick.clone();
                self.start(c, move |s| join(&s, s.accept(&k, &invitation, &nick)));
                return false;
            }
            _ if key.code != Enter => {
                self.field.key(key);
                return false;
            }
            _ if !self.review_visible => return false,
            Panel::Backup => {
                op = Some(Operation::Backup {
                    room: c.app.room().key.clone(),
                    output: self.field.text.clone().into(),
                })
            }
            Panel::Restore => {
                op = Some(Operation::Restore {
                    input: self.field.text.clone().into(),
                    expected_member: None,
                })
            }
            Panel::Create(private) => {
                let Some((name, nick)) = self.field.text.split_once('|') else {
                    self.info = "Use room name | nickname".into();
                    return false;
                };
                let (n, m, p) = (name.trim().to_string(), nick.trim().to_string(), *private);
                if !c.app.demo {
                    self.start(c, move |s| join(&s, s.create(&n, &m, p)));
                }
                self.field = Editor::default();
                self.identity();
                return false;
            }
            Panel::Closed => return false,
        }
        if let Some(op) = op {
            self.field = Editor::default();
            self.identity();
            if c.app.demo {
                self.info = if matches!(op, Operation::List) {
                    c.app
                        .rooms
                        .iter()
                        .map(|r| format!("{} {} {}\n", r.name, r.nick, r.me))
                        .collect()
                } else {
                    "Simulation only. No file created or imported.".into()
                }
            } else {
                self.start(c, move |s| {
                    let result = s.identity(&op);
                    if let Ok(report) = &result
                        && let Some(k) = &report.restored
                    {
                        return Reply::Joined(
                            s.rooms().map(|rows| (k.clone(), rows)),
                            report.text.clone(),
                            JoinKind::Restore,
                        );
                    }
                    Reply::Text(result)
                })
            }
        }
        false
    }
    fn cancel_check(&mut self, c: &mut Controller) {
        if let Some(i) = self.checking.take() {
            self.worker = None;
            c.app.rooms[i].inbox.status = "";
        }
    }
    fn check_inbox(&mut self, c: &mut Controller) {
        if self.checking == Some(c.app.open) {
            return;
        }
        self.cancel_check(c);
        self.check_room(c, c.app.open);
    }
    fn check_room(&mut self, c: &mut Controller, index: usize) {
        if c.app.demo || self.worker.is_some() {
            return;
        }
        let active = index == c.app.open;
        let r = &mut c.app.rooms[index];
        if active && r.me.is_empty() {
            r.inbox.status = "R after identity loads";
            return;
        }
        let owner = r.key.clone();
        let expected = active.then(|| r.me.clone());
        r.inbox.status = "Checking DMs";
        self.checking = Some(index);
        self.start(c, move |s| {
            let result = s.dm_index(&owner, expected.as_deref());
            Reply::Incoming(owner, result)
        });
    }
    fn inbox_action(&mut self, c: &mut Controller, a: Action) {
        use crate::inbox::Kind;
        use Action::*;
        if matches!(a, Retry) {
            self.check_inbox(c);
            return;
        }
        let r = c.app.active();
        let items = r.notifications();
        let i = r.cursor(&items);
        let at = match a {
            Escape | Quit | Notifications | Focus => {
                c.app.mode = Mode::Normal;
                return;
            }
            MarkAll => {
                r.inbox.read = items.into_iter().map(|item| item.id).collect();
                return;
            }
            Open => {
                let Some(item) = items.get(i) else { return };
                if let Kind::Direct(peer) = &item.id.1 {
                    let Some(index) = r.roster.iter().position(|(_, k)| k == peer) else {
                        return;
                    };
                    self.cancel_check(c);
                    c.app.mode = Mode::Members;
                    c.app.overlay = index;
                    self.open(c);
                    c.app.mode = Mode::Normal;
                    let Some(route) = self.current.clone() else {
                        return;
                    };
                    let thread = self.threads.get_mut(&route).unwrap();
                    if let Some(i) = thread
                        .room()
                        .messages
                        .iter()
                        .position(|m| m.id == item.id.0 && m.author == route.peer)
                    {
                        thread.active().pick(i, false)
                    } else {
                        self.jump = Some((route, item.id.0.clone()));
                        return;
                    }
                } else {
                    let Some(index) = r.messages.iter().position(|m| m.id == item.id.0) else {
                        return;
                    };
                    r.pick(index, false);
                    c.app.room_focus = false;
                    c.app.mode = Mode::Normal;
                }
                c.app.active().inbox.read.insert(item.id.clone());
                return;
            }
            Top => 0,
            Bottom => usize::MAX,
            Step(n) => i.saturating_add_signed(n),
            Page(d) => i.saturating_add_signed(if d { 5 } else { -5 }),
            _ => return,
        };
        r.inbox.selected = items
            .get(at.min(items.len().saturating_sub(1)))
            .map(|item| item.id.clone());
    }
    pub fn act(&mut self, c: &mut Controller, a: Action, now: u64) -> bool {
        use Action::*;
        if matches!(a, Exit) {
            return true;
        }
        if c.app.native
            && matches!(
                a,
                Notifications
                    | Members
                    | FindMember
                    | Identity
                    | Direct
                    | Invite
                    | Accept
                    | Compose(true)
                    | Mentions
            )
        {
            c.app.note = "Native snapshots only • use --transport cli".into();
            return false;
        }
        if self.opening.is_some() {
            if matches!(a, Escape | Quit) {
                self.opening = None;
                c.app.note.clear();
            }
            return false;
        }
        if matches!(
            a,
            Identity | Direct | Retry | Switch | Accept | Invite | Compose(_)
        ) {
            self.cancel_check(c);
        }
        if self.navigate(c, &a, now) {
            return false;
        }
        let Some(k) = self.current.clone() else {
            if c.app.mode == Mode::Inbox {
                self.inbox_action(c, a);
                return false;
            }
            match a {
                Notifications if c.app.mode == Mode::Normal && !c.app.tiny => {
                    let room = c.app.active();
                    room.prune_read();
                    let items = room.notifications();
                    room.inbox.selected = items
                        .iter()
                        .find(|item| !room.inbox.read.contains(&item.id))
                        .or(items.first())
                        .map(|item| item.id.clone());
                    c.app.mode = Mode::Inbox;
                    self.check_inbox(c);
                }
                Identity if c.app.mode == Mode::Normal && self.worker.is_none() => self.identity(),
                Identity => c.app.note = "Wait for the current direct operation".into(),
                Direct if matches!(c.app.mode, Mode::Normal | Mode::Members | Mode::Inspect) => {
                    self.open(c)
                }
                _ => return c.act(a, now),
            }
            return false;
        };
        let app = self.threads.get_mut(&k).unwrap();
        if c.app.outdated
            && (matches!(a, Invite) || (app.mode == Mode::Compose && matches!(a, Open)))
        {
            return false;
        }
        if app.mode == Mode::Normal {
            match a {
                Escape | Switch | Quit => {
                    self.jump = None;
                    self.current = None;
                    if matches!(a, Switch | Quit) {
                        return c.act(a, now);
                    }
                    return false;
                }
                Retry => {
                    self.refresh(c, true);
                    return false;
                }
                Invite if !app.tiny => {
                    if self.worker.is_some() {
                        app.note = "Wait for refresh".into()
                    } else if c.app.rooms.len() < 2 {
                        app.note = "Join or create a second room first".into()
                    } else {
                        self.scroll = 0;
                        self.info.clear();
                        self.panel = Panel::Invite((c.app.open + 1) % c.app.rooms.len());
                    }
                    return false;
                }
                Accept if !app.tiny => {
                    if let Some(p) = app.room().current().and_then(|m| m.invite.clone()) {
                        if self.worker.is_none() {
                            self.scroll = 0;
                            self.info.clear();
                            self.review_visible = false;
                            self.panel = Panel::Accept(p, c.app.room().nick.clone())
                        } else {
                            app.note = "Wait for refresh".into()
                        }
                    } else {
                        app.note = "Select an incoming [a] invite".into()
                    }
                    return false;
                }
                Drop if app.demo => self.next = now + 1200,
                Focus | Members | FindMember | Compose(true) | Open | Identity | Direct
                | Mentions => {
                    return false;
                }
                _ => (),
            }
        }
        if app.mode == Mode::Compose && matches!(a, Open) {
            if app.tiny {
                return false;
            }
            if !app.allow
                || self.worker.is_some()
                || c.app.room().me != k.me
                || c.app.state != "live"
            {
                app.note = if self.worker.is_some() {
                    "Refreshing, Enter when ready"
                } else if !self.allowed && !self.protected && !app.demo {
                    "Read only. See --allow-dm-argv"
                } else {
                    "Wait for verified membership or refresh"
                }
                .into();
                return false;
            }
        }
        if let crate::model::Effect::Send(Job::Write {
            attempt, body, rev, ..
        }) = app.reduce(a)
        {
            if app.demo {
                app.simulate(&body, true, None);
                let id = app.serial.to_string();
                app.active().finish(attempt, rev, Ok(Data::Accepted(id)));
                app.active().receipt = "observed locally".into()
            } else {
                let (protected, allowed) = (self.protected, self.allowed);
                self.start(c, move |s| {
                    let result = s.send(&k, &body, protected, allowed);
                    Reply::Sent(k, attempt, rev, result)
                })
            }
        }
        false
    }
}
fn profile(c: &Controller) -> &str {
    c.client
        .as_ref()
        .map(|v: &Client| v.dir.as_str())
        .unwrap_or("in memory")
}
fn join(s: &Service, key: Result<String>) -> Reply {
    match key {
        Ok(k) => Reply::Joined(
            s.rooms().map(|rows| (k, rows)),
            "Joined. Back up this room identity now (b). Esc dismisses.".into(),
            JoinKind::New,
        ),
        Err(e) => Reply::Joined(Err(e), String::new(), JoinKind::New),
    }
}
