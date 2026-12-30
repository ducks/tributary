//! Session-local notifications for the active room. Direct message bodies stay out of the list.
use crate::{
    editor::label,
    model::Room,
    service::{BAD, Result, Service},
    wire,
};
use std::collections::{HashMap, HashSet};

#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    Reply,
    Mention,
    Reaction(String, String),
    Direct(String),
}
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Id(pub String, pub Kind);
pub struct Item {
    pub id: Id,
    pub at: i64,
    pub title: String,
    pub preview: String,
}
pub struct Direct {
    pub incoming: bool,
    pub peer: String,
    pub token: String,
    pub at: i64,
}
#[derive(Default)]
pub struct Inbox {
    pub members: HashMap<String, String>,
    pub direct: Vec<Direct>,
    pub read: HashSet<Id>,
    pub selected: Option<Id>,
    pub refresh_at: Option<u64>,
    pub status: &'static str,
}

impl Room {
    pub fn prune_read(&mut self) {
        let posts: HashSet<_> = self.messages.iter().map(|m| &m.id).collect();
        let tokens: HashSet<_> = self.inbox.direct.iter().map(|dm| &dm.token).collect();
        self.inbox.read.retain(|id| match id.1 {
            Kind::Direct(_) => tokens.contains(&id.0),
            _ => posts.contains(&id.0),
        });
    }
    pub fn notifications(&self) -> Vec<Item> {
        if self.me.is_empty() {
            return vec![];
        }
        let mine: HashSet<_> = self
            .messages
            .iter()
            .filter(|m| m.author == self.me)
            .map(|m| m.id.as_str())
            .collect();
        let mut items = vec![];
        let names: HashMap<_, _> = self.roster.iter().map(|(name, key)| (key, name)).collect();
        for m in &self.messages {
            let mut add = |kind, title| {
                items.push(Item {
                    id: Id(m.id.clone(), kind),
                    at: m.at,
                    title,
                    preview: label(&m.text.chars().take(120).collect::<String>()),
                })
            };
            if m.author == self.me {
                for (emoji, member) in &m.reactors {
                    let key = self.inbox.members.get(member);
                    if key == Some(&self.me) {
                        continue;
                    }
                    let name = key
                        .and_then(|k| names.get(k))
                        .filter(|n| !n.is_empty())
                        .map_or(member.as_str(), |n| n.as_str());
                    add(
                        Kind::Reaction(emoji.clone(), member.clone()),
                        format!("{name} reacted {emoji}"),
                    );
                }
            } else {
                let name = if m.name.is_empty() {
                    "Someone"
                } else {
                    &m.name
                };
                let reply = m.parent.as_deref().is_some_and(|p| mine.contains(p));
                let mention = m.mentions.contains(&self.me);
                if reply {
                    let extra = if mention {
                        " and mentioned you"
                    } else {
                        " to you"
                    };
                    add(Kind::Reply, format!("{name} replied{extra}"));
                } else if mention {
                    add(Kind::Mention, format!("{name} mentioned you"));
                }
            }
        }
        for dm in self.inbox.direct.iter().filter(|dm| dm.incoming) {
            if let Some(name) = names.get(&dm.peer) {
                items.push(Item {
                    id: Id(dm.token.clone(), Kind::Direct(dm.peer.clone())),
                    at: dm.at,
                    title: format!("{name} sent a DM"),
                    preview: "Private message".into(),
                });
            }
        }
        // River supplies the original post time for reactions.
        items.sort_unstable_by(|a, b| b.at.cmp(&a.at).then(a.id.cmp(&b.id)));
        items
    }
    pub fn unread_count(&self, items: &[Item]) -> usize {
        items
            .iter()
            .filter(|item| !self.inbox.read.contains(&item.id))
            .count()
    }
    pub fn cursor(&self, items: &[Item]) -> usize {
        items
            .iter()
            .position(|item| Some(&item.id) == self.inbox.selected.as_ref())
            .unwrap_or(0)
    }
}

pub struct Index {
    pub me: String,
    pub nick: String,
    pub roster: Vec<(String, String)>,
    pub direct: Vec<Direct>,
}

impl Service<'_> {
    pub fn dm_index(&self, owner: &str, expected: Option<&str>) -> Result<Index> {
        use crate::direct::{STALE, resolve, token};
        let identity = self.who_record(owner)?;
        let (nick, me) = wire::member(&identity);
        if expected.is_some_and(|key| key != me) {
            return Err(STALE);
        }
        let roster = self.checked_roster(owner, &me, &identity)?;
        let rows = roster.as_array().ok_or(BAD)?;
        let threads = self.json(&["dm", "list", owner, "--limit", "50"])?;
        if self.who(owner)?.1 != me {
            return Err(STALE);
        }
        let mut seen = HashSet::new();
        let mut found = vec![];
        for thread in threads.as_array().ok_or(BAD)? {
            let id = thread["counterparty"].as_str().ok_or(BAD)?;
            let Some(peer) = rows
                .iter()
                .find(|r| r["member_id"] == id)
                .and_then(|r| r["verifying_key"].as_str())
                .filter(|k| wire::key(k) && *k != me && resolve(rows, k).as_deref() == Ok(id))
            else {
                continue;
            };
            for m in thread["messages"].as_array().ok_or(BAD)? {
                let incoming = match m["direction"].as_str() {
                    Some("incoming") => true,
                    Some("outgoing") => false,
                    _ => return Err(BAD),
                };
                let token = token(m)?;
                if seen.insert(token.clone()) {
                    found.push(Direct {
                        incoming,
                        peer: peer.into(),
                        token,
                        at: m["timestamp_unix"]
                            .as_i64()
                            .and_then(|t| t.checked_mul(1_000_000))
                            .ok_or(BAD)?,
                    });
                }
            }
        }
        Ok(Index {
            me,
            nick,
            roster: rows.iter().take(1024).map(wire::member).collect(),
            direct: found,
        })
    }
}
