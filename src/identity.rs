use crate::{
    service::{BAD, Result, Service},
    wire,
};
use serde_json::Value;
use std::{
    ffi::CString,
    fs::{File, OpenOptions},
    io::{Read, Write},
    os::unix::{ffi::OsStrExt, fs::OpenOptionsExt, io::AsRawFd},
    path::{Path, PathBuf},
};
pub const WARNING: &str =
    "Unencrypted room key. Anyone with this file can act as you. Use an encrypted vault.";
const INVALID: &str = "Invalid or incomplete River backup";
const UNSAFE: &str = "Use a new absolute path in a private directory outside the checkout";
const LIMIT: u64 = 1024 * 1024;
#[derive(clap::Subcommand)]
pub enum Command {
    /// Inspect room identities or transfer a native River backup
    #[command(subcommand)]
    Identity(Operation),
}
#[derive(clap::Subcommand, Clone)]
pub enum Operation {
    List,
    Status {
        #[arg(long)]
        room: String,
    },
    Backup {
        #[arg(long)]
        room: String,
        #[arg(long)]
        output: PathBuf,
    },
    /// Import via stdin without overwriting a room. This contacts the node.
    Restore {
        #[arg(long)]
        input: PathBuf,
        #[arg(long)]
        expected_member: Option<String>,
    },
}
// Structural check only. River remains responsible for validating membership.
fn validate(bytes: &[u8]) -> Result<(String, String)> {
    let s = std::str::from_utf8(bytes).map_err(|_| INVALID)?.trim();
    let body = s
        .strip_prefix("-----BEGIN RIVER IDENTITY-----")
        .and_then(|s| s.strip_suffix("-----END RIVER IDENTITY-----"))
        .ok_or(INVALID)?;
    let encoded: Vec<_> = body.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    // Base58 decoding is quadratic. Bound work independently of the pipe limit.
    if !(100..=65536).contains(&encoded.len()) {
        return Err(INVALID);
    }
    let payload = bs58::decode(encoded).into_vec().map_err(|_| INVALID)?;
    let mut reader = payload.as_slice();
    let root: ciborium::Value = ciborium::from_reader(&mut reader).map_err(|_| INVALID)?;
    fn field<'a>(value: &'a ciborium::Value, k: &str) -> Result<&'a ciborium::Value> {
        let mut matches = value
            .as_map()
            .ok_or(INVALID)?
            .iter()
            .filter(|(key, _)| key.as_text() == Some(k));
        let (_, v) = matches.next().ok_or(INVALID)?;
        if matches.next().is_some() {
            return Err(INVALID);
        }
        Ok(v)
    }
    fn key(v: &ciborium::Value) -> Result<&[u8]> {
        v.as_bytes()
            .filter(|x| x.len() == 32)
            .map(Vec::as_slice)
            .ok_or(INVALID)
    }
    if !reader.is_empty() || field(&root, "invite_chain")?.as_array().is_none() {
        return Err(INVALID);
    }
    key(field(&root, "signing_key")?)?;
    let owner = key(field(&root, "room_owner")?)?;
    let member = field(field(&root, "authorized_member")?, "member")?;
    let me = key(field(member, "member_vk")?)?;
    Ok((
        bs58::encode(owner).into_string(),
        bs58::encode(me).into_string(),
    ))
}
fn input(path: &Path) -> Result<(Vec<u8>, String, String)> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .map_err(|_| INVALID)?;
    if !file.metadata().map_err(|_| INVALID)?.is_file() {
        return Err(INVALID);
    }
    let mut bytes = vec![];
    file.take(LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| INVALID)?;
    let (owner, me) = validate(&bytes)?;
    Ok((bytes, owner, me))
}
fn destination(path: &Path) -> Result<(File, CString)> {
    if !path.is_absolute() {
        return Err(UNSAFE);
    }
    let parent = path.parent().ok_or(UNSAFE)?;
    let dir = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_DIRECTORY)
        .open(parent)
        .map_err(|_| UNSAFE)?;
    let real =
        std::fs::read_link(format!("/proc/self/fd/{}", dir.as_raw_fd())).map_err(|_| UNSAFE)?;
    if real != parent || real.ancestors().any(|a| a.join(".git").exists()) {
        return Err(UNSAFE);
    }
    Ok((
        dir,
        CString::new(path.file_name().ok_or(UNSAFE)?.as_bytes()).map_err(|_| UNSAFE)?,
    ))
}
fn save(dir: File, name: CString, token: &str) -> Result<()> {
    const WRITE: &str = "Backup failed. Check free space and anonymous file support";
    // Linux anonymous inode. No pathname exists until the complete file is synced.
    let mut tmp = OpenOptions::new()
        .write(true)
        .mode(0o600)
        .custom_flags(libc::O_TMPFILE)
        .open(format!("/proc/self/fd/{}", dir.as_raw_fd()))
        .map_err(|_| WRITE)?;
    tmp.write_all(token.as_bytes())
        .and_then(|_| tmp.sync_all())
        .map_err(|_| WRITE)?;
    let src = CString::new(format!("/proc/self/fd/{}", tmp.as_raw_fd())).unwrap();
    // SAFETY: both C strings and the two referenced file descriptors are live.
    if unsafe {
        libc::linkat(
            libc::AT_FDCWD,
            src.as_ptr(),
            dir.as_raw_fd(),
            name.as_ptr(),
            libc::AT_SYMLINK_FOLLOW,
        )
    } != 0
    {
        return Err("Cannot create backup. Existing files are never replaced");
    }
    dir.sync_all()
        .map_err(|_| "Backup linked but directory sync failed")
}
pub struct Report {
    pub text: String,
    pub restored: Option<String>,
    pub exported: Option<(String, String)>,
}
impl From<String> for Report {
    fn from(text: String) -> Self {
        Self {
            text,
            restored: None,
            exported: None,
        }
    }
}
impl Service<'_> {
    pub fn identity(&self, op: &Operation) -> Result<Report> {
        match op {
            Operation::List => self.list().map(Report::from),
            Operation::Status { room } => self.status(room).map(Report::from),
            Operation::Backup { room, output } => {
                let (dir, name) = destination(output)?;
                let (_, me) = self.who(room)?;
                let raw = self.raw(&["identity", "export", room], None, LIMIT)?;
                let v: Value = serde_json::from_slice(&raw).map_err(|_| INVALID)?;
                if v["room"] != *room {
                    return Err(INVALID);
                }
                let token = v["token"].as_str().ok_or(INVALID)?;
                let (owner, member) = validate(token.as_bytes())?;
                if owner != *room || member != me {
                    return Err(INVALID);
                }
                if self.who(room)?.1 != me {
                    return Err("Identity changed during export");
                }
                self.stop.check()?;
                save(dir, name, token)?;
                Ok(Report {
                    text: format!(
                        "Export completed. Restore unverified.\nOwner {room}\nMember {me}"
                    ),
                    exported: Some((room.clone(), me)),
                    restored: None,
                })
            }
            Operation::Restore {
                input: path,
                expected_member,
            } => {
                if expected_member.as_ref().is_some_and(|k| !wire::key(k)) {
                    return Err("Expected a full member key");
                }
                let (bytes, owner, member) = input(path)?;
                if expected_member.as_ref().is_some_and(|k| k != &member) {
                    return Err("Backup belongs to a different member. Import canceled.");
                }
                let raw = self.raw(&["identity","import"],Some(bytes),65536).map_err(|_| {
                    "Import uncertain. Check membership. Existing identities cannot be replaced."
                })?;
                let v: Value = serde_json::from_slice(&raw).map_err(|_| BAD)?;
                let key = v["room"].as_str().filter(|s| wire::key(s)).ok_or(BAD)?;
                if v["status"] != "imported" || key != owner {
                    return Err(BAD);
                }
                let (_, me) = self
                    .who(key)
                    .map_err(|_| "Imported. Identity and room access unverified.")?;
                if me != member {
                    return Err("Imported key differs from backup. Keep the original profile.");
                }
                let comparison = match expected_member {
                    Some(k) if k == &me => "Original member key matches",
                    Some(_) => {
                        return Err("Imported but member key differs. Keep the original profile.");
                    }
                    None => "Member matches backup. Compare with original full key",
                };
                let access = match self.json(&["message", "list", key, "--limit", "20"]) {
                    Ok(Value::Array(rows)) => format!(
                        "Room read succeeded. {} recent posts available.",
                        rows.len()
                    ),
                    _ => "Room access and history unverified.".into(),
                };
                Ok(Report {
                    text: format!("Imported. {comparison}\nOwner {key}\nMember {me}\n{access}"),
                    exported: None,
                    restored: Some(key.into()),
                })
            }
        }
    }
}
