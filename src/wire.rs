//! riverctl 0.2.37 and 0.2.38. Decode at the trust boundary.
use crate::editor::{clean, label};
use serde::Deserialize;
use serde_json::Value;
pub fn key(s: &str) -> bool {
    (32..=44).contains(&s.len()) && bs58::decode(s).into_vec().is_ok_and(|v| v.len() == 32)
}
pub fn id(v: &Value) -> Option<String> {
    let s = v["message_id"].as_str()?;
    s.parse::<i64>().ok()?;
    Some(s.into())
}
#[derive(Deserialize)]
pub struct Listing {
    pub owner_key: String,
    pub name: String,
}
#[derive(Default, Clone, Debug)]
pub struct Msg {
    pub invite: Option<crate::direct::Invitation>,
    pub id: String,
    pub at: i64,
    pub author: String,
    pub name: String,
    pub text: String,
    pub parent: Option<String>,
    pub edited: bool,
    pub reactors: Vec<(String, String)>,
    pub reactions: String,
    pub mentions: Vec<String>,
}
pub enum Change {
    Post(Msg),
    Remove(String),
    React(String, String, Vec<(String, String)>),
    Skip,
}
fn reactors(v: &Value) -> Vec<(String, String)> {
    let mut out = vec![];
    for (emoji, ids) in v["reactors"].as_object().into_iter().flatten().take(16) {
        let emoji = label(emoji);
        if emoji.is_empty() || emoji.len() > 64 {
            continue;
        }
        for id in ids
            .as_array()
            .into_iter()
            .flatten()
            .take(1024)
            .filter_map(Value::as_str)
        {
            if id.len() == 8 && id.bytes().all(|b| b.is_ascii_alphanumeric()) {
                out.push((emoji.clone(), id.into()));
            }
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}
fn reactions(v: &Value) -> String {
    v["reactions"]
        .as_object()
        .into_iter()
        .flatten()
        .take(16)
        .map(|(k, n)| format!(" {} {}", label(k), n.as_u64().unwrap_or(0)))
        .collect()
}
pub fn member(v: &Value) -> (String, String) {
    let k = v["verifying_key"].as_str().filter(|s| key(s)).unwrap_or("");
    (label(v["nickname"].as_str().unwrap_or("")), k.into())
}
pub fn decode(v: &Value, room: Option<&str>) -> Option<Change> {
    if let Some(k) = room {
        match v["type"].as_str()? {
            "message" | "edit" | "delete" | "reaction" => {
                if v["room"].as_str() != Some(k) {
                    return None;
                }
            }
            _ => return Some(Change::Skip),
        }
    }
    let mid = id(v)?;
    match v["type"].as_str() {
        Some("delete") => return Some(Change::Remove(mid)),
        Some("reaction") => return Some(Change::React(mid, reactions(v), reactors(v))),
        _ => (),
    }
    let text = v["content"].as_str()?;
    let mentions = v["mentions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| {
            let k = m["verifying_key"].as_str()?;
            let span = text.get(m["start"].as_u64()? as usize..m["end"].as_u64()? as usize)?;
            (span.starts_with('@') && key(k)).then(|| k.into())
        })
        .collect();
    Some(Change::Post(Msg {
        invite: None,
        id: mid,
        at: chrono::DateTime::parse_from_rfc3339(v["timestamp"].as_str()?)
            .ok()?
            .timestamp_micros(),
        author: v["author_verifying_key"]
            .as_str()
            .filter(|s| key(s))
            .unwrap_or("")
            .into(),
        name: label(v["nickname"].as_str().unwrap_or("")),
        text: clean(text),
        parent: id(&v["reply_to"]),
        edited: v["edited"].as_bool().unwrap_or(false) || v["type"] == "edit",
        reactors: reactors(v),
        reactions: reactions(v),
        mentions,
    }))
}
