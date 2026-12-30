use crate::{
    editor::{clean, label},
    service::{BAD, Result, Service},
    wire::{self, Msg},
};
use serde_json::Value;

#[derive(Clone, Hash, PartialEq, Eq)]
pub struct Route {
    pub profile: String,
    pub owner: String,
    pub me: String,
    pub peer: String,
}
pub const STALE: &str = "Identity or membership changed. Return to the room and refresh.";
pub const UNKNOWN: &str = "Unknown outcome. Refresh before another attempt.";
fn member_id(row: &Value) -> Result<&str> {
    row["member_id"]
        .as_str()
        .filter(|s| s.len() == 8 && s.bytes().all(|b| b.is_ascii_alphanumeric()))
        .ok_or(STALE)
}

// A local identity can outlive its roster entry. River owns the credentials
// and can bundle rejoining with an explicit send. Never relax peer resolution.
fn check_sender(rows: &[Value], me: &str, identity: &Value) -> Result<()> {
    if identity["verifying_key"] != me {
        return Err(STALE);
    }
    let id = member_id(identity)?;
    if rows
        .iter()
        .any(|r| r["verifying_key"] == me || r["member_id"] == id)
        && resolve(rows, me)? != id
    {
        return Err(STALE);
    }
    Ok(())
}
pub(crate) fn resolve(rows: &[Value], key: &str) -> Result<String> {
    let row = rows
        .iter()
        .find(|r| r["verifying_key"] == key)
        .ok_or(STALE)?;
    let id = member_id(row)?;
    if rows
        .iter()
        .filter(|v| v["member_id"] == id || v["verifying_key"] == key)
        .count()
        != 1
    {
        return Err("Ambiguous member ID. Direct action blocked.");
    }
    Ok(id.into())
}
pub(crate) fn token(v: &Value) -> Result<String> {
    v["purge_token"]
        .as_str()
        .filter(|s| s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .map(str::to_owned)
        .ok_or(BAD)
}
#[derive(Clone, PartialEq, Eq)]
pub enum Invitation {
    Native(String),
    Link { owner: String, code: String },
}

// The link carries a signing key and may also contain private room secrets.
impl std::fmt::Debug for Invitation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Invitation [redacted]")
    }
}

fn link_invitation(body: &str) -> Option<(Invitation, String)> {
    // River wraps the app contract in the fragment. The room owner is inside
    // the CBOR, not the contract ID. Never fetch the URL or trust it as a host.
    let mut links = body
        .split_whitespace()
        .filter(|s| s.contains("invitation="));
    let token = links
        .next()?
        .trim_matches(['<', '>', '(', ')', '[', ']', '.', ',', '!', '`', '"']);
    if links.next().is_some() || token.len() > 2100 {
        return None;
    }
    let fragment = token
        .strip_prefix("https://freenet.org/open#")
        .or_else(|| token.strip_prefix("https://freenet.org/open?via=browser#"))?;
    let (contract, code) = fragment.split_once("/?invitation=")?;
    if !wire::key(contract) || contract.bytes().all(|b| b == b'1') {
        return None;
    }
    let bytes = bs58::decode(code).into_vec().ok()?;
    let mut input = bytes.as_slice();
    let root: ciborium::Value = ciborium::from_reader(&mut input).ok()?;
    if !input.is_empty() {
        return None;
    }
    let fields = root.as_map()?;
    let unique = |name: &str| {
        let mut values = fields.iter().filter(|(key, _)| key.as_text() == Some(name));
        let (_, value) = values.next()?;
        values.next().is_none().then_some(value)
    };
    let room = unique("room")?.as_bytes()?;
    if room.len() != 32
        || unique("invitee_signing_key")?.as_bytes()?.len() != 32
        || unique("invitee")?.as_map()?.is_empty()
    {
        return None;
    }
    let owner = bs58::encode(room).into_string();
    let display = format!("Freenet invite {}…   [a] review", &owner[..8]);
    Some((
        Invitation::Link {
            owner,
            code: code.into(),
        },
        clean(&body.replacen(token, &display, 1)),
    ))
}

fn decode(v: &Value, route: &Route, id: &str) -> Result<Vec<Msg>> {
    let mut out = vec![];
    for thread in v.as_array().ok_or(BAD)? {
        if thread["counterparty"] != id {
            return Err(BAD);
        }
        let name = label(thread["counterparty_nickname"].as_str().unwrap_or("peer"));
        for m in thread["messages"].as_array().ok_or(BAD)? {
            let incoming = match m["direction"].as_str() {
                Some("incoming") => true,
                Some("outgoing") => false,
                _ => return Err(BAD),
            };
            let body = m["body"].as_str().ok_or(BAD)?;
            let invite = if incoming && m["is_invitation"] == true {
                body.strip_prefix("[Invitation to room ")
                    .and_then(|s| s.split_once("…]"))
                    .map(|(prefix, _)| prefix)
                    .filter(|s| s.len() == 8 && s.bytes().all(|b| b.is_ascii_alphanumeric()))
                    .map(str::to_owned)
            } else {
                None
            };
            let (invite, text) = if let Some(p) = invite {
                let summary = format!("Invitation to {p}…   [a] review");
                (Some(Invitation::Native(p)), summary)
            } else if incoming && body.contains("freenet.org/open") && body.contains("invitation=")
            {
                match link_invitation(body) {
                    Some((link, summary)) => (Some(link), summary),
                    None => (
                        None,
                        "Invalid or ambiguous Freenet invitation. Ask for one link.".into(),
                    ),
                }
            } else if !incoming && body == "<sent: ciphertext only>" {
                (None, "[sent copy unavailable on this device]".into())
            } else {
                (None, clean(body))
            };
            out.push(Msg {
                id: token(m)?,
                author: if incoming {
                    route.peer.clone()
                } else {
                    route.me.clone()
                },
                name: name.clone(),
                text,
                invite,
                at: m["timestamp_unix"]
                    .as_i64()
                    .and_then(|t| t.checked_mul(1000000))
                    .ok_or(BAD)?,
                ..Default::default()
            });
        }
    }
    Ok(out)
}
impl Service<'_> {
    pub(crate) fn dm_roster(&self, owner: &str, me: &str) -> Result<Value> {
        let identity = self.who_record(owner)?;
        self.checked_roster(owner, me, &identity)
    }
    pub(crate) fn checked_roster(&self, owner: &str, me: &str, identity: &Value) -> Result<Value> {
        if identity["verifying_key"] != me {
            return Err(STALE);
        }
        let roster = self.json(&["member", "list", owner])?;
        check_sender(roster.as_array().ok_or(BAD)?, me, identity)?;
        Ok(roster)
    }
    fn verify(&self, r: &Route) -> Result<String> {
        if r.profile != self.client.dir || r.me == r.peer || !wire::key(&r.peer) {
            return Err(STALE);
        }
        let roster = self.dm_roster(&r.owner, &r.me)?;
        let id = resolve(roster.as_array().ok_or(BAD)?, &r.peer)?;
        if self.who(&r.owner)?.1 != r.me {
            return Err(STALE);
        }
        Ok(id)
    }
    pub fn messages(&self, r: &Route) -> Result<Vec<Msg>> {
        let id = self.verify(r)?;
        let v = self.json(&["dm", "list", &r.owner, "--with", &r.peer, "--limit", "200"])?;
        if self.who(&r.owner)?.1 != r.me {
            return Err(STALE);
        }
        decode(&v, r, &id)
    }
    pub fn send(&self, r: &Route, body: &str, protected: bool, allowed: bool) -> Result<String> {
        let id = self.verify(r)?;
        let v = if protected {
            self.raw(
                &["dm", "send", &r.owner, &r.peer, "--stdin"],
                Some(body.as_bytes().to_vec()),
                65536,
            )
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
        } else if allowed {
            self.json(&["dm", "send", &r.owner, &r.peer, "--", body])
                .ok()
        } else {
            return Err("Private sending disabled");
        }
        .ok_or(UNKNOWN)?;
        if v["status"] != "success" || v["recipient"] != id {
            return Err(UNKNOWN);
        }
        token(&v).map_err(|_| UNKNOWN)
    }
    pub fn invite(&self, r: &Route, target: &str) -> Result<()> {
        if r.owner == target || !wire::key(target) {
            return Err("Choose another room");
        }
        self.who(target)?;
        let id = self.verify(r)?;
        let v = self
            .json(&["dm", "invite", &r.owner, &r.peer, "--room", target])
            .map_err(|_| UNKNOWN)?;
        if v["recipient"] != id || v["status"] != "success" {
            return Err(UNKNOWN);
        }
        Ok(())
    }
    pub fn accept(&self, r: &Route, invitation: &Invitation, nick: &str) -> Result<String> {
        let id = self.verify(r)?;
        if nick.trim().is_empty() {
            return Err("Set a nickname before accepting");
        }
        let rooms = self.rooms()?;
        let prefix = match invitation {
            Invitation::Link { owner, code } => {
                if rooms.iter().any(|room| &room.owner_key == owner) {
                    return Err("Already joined this room");
                }
                // Only reached after an explicit per-link argv disclosure and confirmation.
                let result = self.json(&["invite", "accept", code, "--nickname", nick]);
                if result
                    .as_ref()
                    .is_ok_and(|v| v["status"] != "success" || v["room_owner_key"] != *owner)
                {
                    return Err(UNKNOWN);
                }
                if !self
                    .rooms()
                    .map_err(|_| UNKNOWN)?
                    .iter()
                    .any(|room| &room.owner_key == owner)
                {
                    return Err(
                        "Join unconfirmed. Check membership and the invite before retrying.",
                    );
                }
                self.who(owner)?;
                return Ok(owner.clone());
            }
            Invitation::Native(prefix) => prefix,
        };
        if rooms.iter().any(|room| room.owner_key.starts_with(prefix)) {
            return Err("Already joined or ambiguous room prefix");
        }
        let result = self.json(&[
            "dm",
            "accept",
            &r.owner,
            "--from",
            &id,
            "--room",
            prefix,
            "--nickname",
            nick,
        ]);
        let refreshed = self.rooms().map_err(|_| UNKNOWN)?;
        let mut matches = refreshed
            .iter()
            .filter(|room| room.owner_key.starts_with(prefix));
        let key = &matches
            .next()
            .ok_or("No matching membership. Invitation ambiguous or unavailable.")?
            .owner_key;
        if matches.next().is_some() || result.is_ok_and(|v| v["room_owner_key"] != *key) {
            return Err(UNKNOWN);
        }
        self.who(key)?;
        Ok(key.clone())
    }
    pub fn create(&self, name: &str, nick: &str, private: bool) -> Result<String> {
        if name.trim().is_empty() || nick.trim().is_empty() {
            return Err("Room and nickname required");
        }
        let mut args = vec!["room", "create", "--name", name, "--nickname", nick];
        if private {
            args.push("--private")
        }
        let v = self.json(&args).map_err(|_| UNKNOWN)?;
        let key = v["owner_key"].as_str().ok_or(UNKNOWN)?;
        self.who(key)?;
        Ok(key.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn only_an_absent_sender_can_skip_roster_resolution() {
        let local = json!({"verifying_key":"me","member_id":"ABCDEFGH"});
        let peer = json!({"verifying_key":"peer","member_id":"BCDEFGHJ"});
        assert!(check_sender(std::slice::from_ref(&peer), "me", &local).is_ok());
        assert!(check_sender(&[local.clone(), peer.clone()], "me", &local).is_ok());
        assert!(check_sender(&[], "me", &peer).is_err());
        assert!(check_sender(&[], "me", &json!({"verifying_key":"me"})).is_err());
        for bad in [
            json!({"verifying_key":"me","member_id":"BROKEN"}),
            json!({"verifying_key":"me","member_id":"12345678"}),
            json!({"verifying_key":"other","member_id":"ABCDEFGH"}),
            json!({"verifying_key":null,"member_id":"ABCDEFGH"}),
        ] {
            assert!(check_sender(&[bad], "me", &local).is_err());
        }
        assert!(check_sender(&[local.clone(), local.clone()], "me", &local).is_err());
        assert!(resolve(&[local], "peer").is_err());
    }
    #[test]
    fn collisions_and_routes() {
        let rows = [
            json!({"member_id":"ABCDEFGH","nickname":"Same","verifying_key":"x"}),
            json!({"member_id":"ABCDEFGH","nickname":"Same","verifying_key":"y"}),
        ];
        assert!(resolve(&rows, "x").is_err());
        assert!(resolve(&rows, "z").is_err());
        let route = Route {
            profile: "a".into(),
            owner: "1".into(),
            peer: "x".into(),
            me: "y".into(),
        };
        let mut keys = std::collections::HashSet::from([route.clone()]);
        for other in [
            Route {
                profile: "b".into(),
                ..route.clone()
            },
            Route {
                owner: "2".into(),
                ..route.clone()
            },
            Route {
                me: "z".into(),
                ..route.clone()
            },
            Route {
                peer: "z".into(),
                ..route.clone()
            },
        ] {
            assert!(keys.insert(other))
        }
    }
    #[test]
    fn freenet_link_requires_one_incoming_invitation() {
        use ciborium::Value::{Bytes, Map, Text};
        let fields = Map(vec![
            (Text("room".into()), Bytes(vec![3; 32])),
            (Text("invitee_signing_key".into()), Bytes(vec![7; 32])),
            (
                Text("invitee".into()),
                Map(vec![(Text("member".into()), Map(vec![]))]),
            ),
        ]);
        let mut bytes = vec![];
        ciborium::into_writer(&fields, &mut bytes).unwrap();
        let code = bs58::encode(bytes).into_string();
        let contract = bs58::encode([4; 32]).into_string();
        let url = format!("https://freenet.org/open#{contract}/?invitation={code}");
        let (invite, text) = link_invitation(&format!("Join here: <{url}>")).unwrap();
        assert!(text.contains("Join here:") && text.contains("[a] review"));
        assert!(!text.contains(&code) && !format!("{invite:?}").contains(&code));
        assert!(
            matches!(invite,Invitation::Link{owner,..} if owner==bs58::encode([3;32]).into_string())
        );
        for bad in [
            format!("{url} {url}"),
            url.replace(".org/", ".org.example/"),
            url.replace(&code, "abc"),
            url.replace(&contract, "invalid"),
            format!("{url}&invitation={code}"),
        ] {
            assert!(link_invitation(&bad).is_none());
        }
        let r = Route {
            profile: "a".into(),
            owner: "b".into(),
            peer: "x".into(),
            me: "y".into(),
        };
        let data = json!([{"counterparty":"ABCDEFGH","messages":[{"body":url,"timestamp_unix":100,"purge_token":"a".repeat(32),"direction":"outgoing"}]}]);
        assert!(decode(&data, &r, "ABCDEFGH").unwrap()[0].invite.is_none());
    }
    #[test]
    fn invitation_requires_structure_and_direction() {
        let route = Route {
            profile: "a".into(),
            owner: "1".into(),
            peer: "x".into(),
            me: "y".into(),
        };
        for (direction, flag, actionable) in [
            ("incoming", true, true),
            ("outgoing", true, false),
            ("incoming", false, false),
        ] {
            let mut data = json!([{"counterparty":"ABCDEFGH","messages":[{"body":"[Invitation to room abcdefgh…]","is_invitation":flag,"timestamp_unix":100,"purge_token":"a".repeat(32),"direction":direction}]}]);
            assert!(decode(&data, &route, "OTHERMAN").is_err());
            let messages = decode(&data, &route, "ABCDEFGH").unwrap();
            assert_eq!(messages[0].invite.is_some(), actionable);
            if direction == "outgoing" {
                data[0]["messages"][0]["body"] = json!("<sent: ciphertext only>");
                assert!(
                    decode(&data, &route, "ABCDEFGH").unwrap()[0]
                        .text
                        .contains("unavailable")
                );
            }
        }
    }
}
