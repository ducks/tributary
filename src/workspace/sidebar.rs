//! Navigation is keyed by destination so a refreshed DM list cannot retarget Enter.
use super::{Workspace, profile};
use crate::{
    Controller,
    direct::Route,
    inbox::{Id, Kind},
    model::{Action, App, Mode, Room},
};
use std::collections::HashMap;

#[derive(Clone, PartialEq, Eq)]
pub enum Target {
    Channel(usize),
    Peer(Route),
}

pub struct Entry {
    pub target: Target,
    pub name: String,
    pub marker: &'static str,
}

pub struct Sidebar {
    pub entries: Vec<Entry>,
    pub channels: usize,
    pub active: Target,
    pub focus: Option<Target>,
    pub status: &'static str,
}

fn marker(r: &Room) -> &'static str {
    if r.pending {
        "+"
    } else if !r.draft.text.is_empty() {
        "*"
    } else {
        ""
    }
}

impl Sidebar {
    pub fn rooms(app: &App) -> Self {
        let entries = app
            .rooms
            .iter()
            .enumerate()
            .map(|(i, r)| Entry {
                target: Target::Channel(i),
                name: r.name.clone(),
                marker: marker(r),
            })
            .collect();
        Self {
            entries,
            channels: app.rooms.len(),
            active: Target::Channel(app.open),
            focus: app.room_focus.then_some(Target::Channel(app.highlight)),
            status: app.room().inbox.status,
        }
    }
}

impl Workspace {
    pub fn sidebar(&self, c: &Controller) -> Sidebar {
        let mut bar = Sidebar::rooms(&c.app);
        bar.focus = self.selection.clone();
        if let Some(route) = &self.current {
            bar.active = Target::Peer(route.clone());
        }
        let room = c.app.room();
        if room.me.is_empty() {
            return bar;
        }
        let mut activity = HashMap::new();
        for dm in &room.inbox.direct {
            let (time, unread) = activity.entry(&dm.peer).or_insert((i64::MIN, false));
            *time = (*time).max(dm.at);
            *unread |= dm.incoming
                && !room
                    .inbox
                    .read
                    .contains(&Id(dm.token.clone(), Kind::Direct(dm.peer.clone())));
        }
        for (k, thread) in &self.threads {
            if k.owner == room.key && k.me == room.me && k.profile == profile(c) {
                let time = thread.room().messages.last().map_or(i64::MIN, |m| m.at);
                let entry = activity.entry(&k.peer).or_insert((time, false));
                entry.0 = entry.0.max(time);
            }
        }
        let mut peers: Vec<_> = room
            .roster
            .iter()
            .filter_map(|(name, key)| {
                let &(at, unread) = activity.get(key)?;
                let route = Route {
                    profile: profile(c).into(),
                    owner: room.key.clone(),
                    me: room.me.clone(),
                    peer: key.clone(),
                };
                let flag = self.threads.get(&route).map_or("", |a| marker(a.room()));
                let name =
                    if name.is_empty() || room.roster.iter().any(|(n, k)| n == name && k != key) {
                        format!("{}#{}", name, key.get(..5).unwrap_or("?"))
                    } else {
                        name.clone()
                    };
                Some((
                    std::cmp::Reverse(at),
                    key,
                    Entry {
                        target: Target::Peer(route),
                        name,
                        marker: if flag.is_empty() && unread { "!" } else { flag },
                    },
                ))
            })
            .collect();
        peers.sort_by_key(|(at, key, _)| (*at, *key));
        bar.entries.extend(peers.into_iter().map(|(_, _, row)| row));
        bar
    }

    pub fn navigating(&self) -> bool {
        self.selection.is_some()
    }

    pub(super) fn navigate(&mut self, c: &mut Controller, action: &Action, now: u64) -> bool {
        use Action::*;
        if self.view(c).mode != Mode::Normal {
            self.selection = None;
            return false;
        }
        if matches!(action, Focus | Escape) && self.navigating() {
            self.selection = None;
            return true;
        }
        if matches!(action, Focus) {
            self.selection = Some(self.sidebar(c).active);
            return true;
        }
        let Some(target) = self.selection.clone() else {
            return false;
        };
        let bar = self.sidebar(c);
        let Some(i) = bar.entries.iter().position(|entry| entry.target == target) else {
            self.selection = None;
            return true;
        };
        let next = match action {
            Step(n) => i.saturating_add_signed(*n),
            Page(d) => {
                if *d {
                    i + self.view(c).page
                } else {
                    i.saturating_sub(self.view(c).page)
                }
            }
            Top => 0,
            Bottom => usize::MAX,
            Open => {
                self.selection = None;
                if target == bar.active {
                    return true;
                }
                if self.checking {
                    self.worker = None;
                    self.checking = false;
                    c.app.active().inbox.status = "";
                    c.app.active().inbox.refresh_at = Some(now + 30_000);
                }
                self.jump = None;
                self.current = None;
                match target {
                    Target::Channel(index) => {
                        c.app.highlight = index;
                        c.app.room_focus = true;
                        c.act(Open, now);
                    }
                    Target::Peer(route) => {
                        if let Some(index) = c
                            .app
                            .room()
                            .roster
                            .iter()
                            .position(|(_, key)| key == &route.peer)
                        {
                            c.app.mode = Mode::Members;
                            c.app.overlay = index;
                            self.open(c);
                            c.app.mode = Mode::Normal;
                        }
                    }
                }
                return true;
            }
            _ => {
                self.selection = None;
                return false;
            }
        };
        self.selection = Some(bar.entries[next.min(bar.entries.len() - 1)].target.clone());
        true
    }
}
