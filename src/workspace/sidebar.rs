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
    pub room: Option<String>,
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
                room: None,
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
        let mut peers = vec![];
        for room in &c.app.rooms {
            if room.me.is_empty() {
                continue;
            }
            let room_name = if room.name.is_empty()
                || c.app
                    .rooms
                    .iter()
                    .any(|x| x.name == room.name && x.key != room.key)
            {
                format!("#{} {}", room.key.get(..5).unwrap_or("?"), room.name)
            } else {
                room.name.clone()
            };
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
            peers.extend(room.roster.iter().filter_map(|(name, key)| {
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
                    &room.key,
                    key,
                    Entry {
                        room: Some(room_name.clone()),
                        target: Target::Peer(route),
                        name,
                        marker: if flag.is_empty() && unread { "!" } else { flag },
                    },
                ))
            }));
        }
        peers.sort_by_key(|(at, room, key, _)| (*at, *room, *key));
        bar.entries
            .extend(peers.into_iter().map(|(_, _, _, entry)| entry));
        if c.app.native {
            bar.status = "CLI only";
        } else if self.checking.is_some() {
            bar.status = "Checking DMs";
        }
        bar
    }

    // Connecting clears the local key. Never reinterpret a selection under
    // the new identity, even if its roster contains the same nickname.
    pub(super) fn finish_open(&mut self, c: &mut Controller, now: u64) -> bool {
        let Some(route) = &self.opening else {
            return false;
        };
        let room = c.app.room();
        if room.key == route.owner
            && room.me.is_empty()
            && now.saturating_sub(c.started) < 45_000
            && c.app.retry.is_none()
            && c.app.state != "unavailable"
        {
            c.app.note = "Opening DM… Esc cancels".into();
            return false;
        }
        let route = self.opening.take().unwrap();
        if room.key != route.owner
            || room.me != route.me
            || route.profile != profile(c)
            || room.identity_changed
        {
            c.app.note = "DM identity unavailable or changed. Refresh the room.".into();
        } else if let Some(index) = room.roster.iter().position(|(_, key)| key == &route.peer) {
            c.app.note.clear();
            c.app.mode = Mode::Members;
            c.app.overlay = index;
            self.open(c);
            c.app.mode = Mode::Normal;
        } else {
            c.app.note = "DM member unavailable. Refresh the room.".into();
        }
        true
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
                self.cancel_check(c);
                self.jump = None;
                self.current = None;
                match target {
                    Target::Channel(index) => {
                        c.app.highlight = index;
                        c.app.room_focus = true;
                        c.act(Open, now);
                    }
                    Target::Peer(route) => {
                        if let Some(i) = c
                            .app
                            .rooms
                            .iter()
                            .position(|r| r.key == route.owner && r.me == route.me)
                        {
                            if i != c.app.open {
                                c.app.highlight = i;
                                c.app.room_focus = true;
                                c.act(Open, now);
                            }
                            self.opening = Some(route);
                            self.finish_open(c, now);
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::App;
    #[test]
    fn changed_identity_cannot_open_a_stale_dm_selection() {
        let mut c = Controller {
            app: App::demo(),
            ..Default::default()
        };
        let mut desk = Workspace::default();
        let r = c.app.room();
        desk.opening = Some(Route {
            profile: profile(&c).into(),
            owner: r.key.clone(),
            me: r.me.clone(),
            peer: r.roster[1].1.clone(),
        });
        c.app.active().me.clear();
        assert!(!desk.finish_open(&mut c, 10));
        c.app.active().me = bs58::encode([73; 32]).into_string();
        assert!(desk.finish_open(&mut c, 20));
        assert!(desk.current.is_none() && desk.threads.is_empty());
        assert!(c.app.note.contains("identity"));
    }
}
