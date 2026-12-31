//! JSON lines only on private pipes in the isolated benchmark. No diagnostics with values.
use super::*;
use crate::transport::Pool;
use serde_json::{Value, json};
use std::{
    io::{self, BufRead, IsTerminal, Read, Write},
    path::Path,
};
const ERROR: &str = "Native lab failed. Check isolation, room and disposable membership.";
pub(super) fn isolate(c: &Client) -> Result<File, String> {
    let err = "Native requires a disposable Berth namespace and explicit private profile. Use --transport cli elsewhere.";
    let net = std::fs::read_to_string("/proc/net/dev").map_err(|_| err)?;
    let dir = Path::new(&c.dir).canonicalize().map_err(|_| err)?;
    let home = std::env::var_os("HOME").ok_or(err)?;
    if !net
        .lines()
        .skip(2)
        .map(|l| l.split(':').next().unwrap_or("").trim())
        .eq(["lo"])
        || ![2, 3].iter().any(|n| {
            c.url == format!("ws://127.0.0.1:750{n}/v1/contract/command?encodingProtocol=native")
        })
        || dir.parent() != Some(Path::new(&home))
        || !dir.is_dir()
        || !Path::new(&home).join(".tributary-disposable").is_file()
    {
        return Err(err.into());
    }
    let lock = File::open(dir).map_err(|_| err)?;
    lock.try_lock()
        .map_err(|_| "Profile already owned by another native worker")?;
    Ok(lock)
}

fn line() -> Result<Vec<u8>, String> {
    let mut bytes = vec![];
    io::stdin()
        .lock()
        .take(131073)
        .read_until(b'\n', &mut bytes)
        .map_err(|_| ERROR)?;
    if bytes.len() > 131072 {
        return Err(ERROR.into());
    }
    Ok(bytes)
}

async fn probe(scope: &Scope) -> Result<(), String> {
    let api = scope.connect().await.map_err(|_| ERROR)?;
    let owner = scope.listing(&api).await.map_err(|_| ERROR)?.owner_vk;
    let start = Instant::now();
    api.get_room(&owner, false).await.map_err(|_| ERROR)?;
    let cold = start.elapsed();
    let start = Instant::now();
    api.get_room(&owner, false).await.map_err(|_| ERROR)?;
    let warm = start.elapsed();
    let events = Default::default();
    let pending = api.subscribe_and_stream(
        &owner,
        15,
        0,
        0,
        riverctl::output::OutputFormat::Json,
        &events,
    );
    tokio::pin!(pending);
    let read = async {
        tokio::time::sleep(Duration::from_millis(1100)).await;
        let start = Instant::now();
        let status = timeout(Duration::from_secs(5), api.get_room(&owner, false)).await;
        let state = match status {
            Ok(Ok(_)) => "ok",
            Ok(Err(_)) => "error",
            Err(_) => "timeout",
        };
        println!(
            "{}",
            json!({"control_ms":warm.as_millis(),"first_ms":cold.as_millis(),"concurrent_ms":start.elapsed().as_millis(),"read":state})
        );
        Ok(())
    };
    tokio::select! {
        _ = &mut pending => Err("subscription ended before read".into()),
        result = read => result,
    }
}

pub fn run(mode: &str, args: &Args, c: &Client) -> Result<(), String> {
    if args.river_config_dir.is_none()
        || args.node_url.is_none()
        || io::stdin().is_terminal()
        || io::stdout().is_terminal()
    {
        return Err("Use make native-lab".into());
    }
    if mode != "session" {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|_| ERROR)?;
        return runtime.block_on(async {
            timeout(DEADLINE, async {
                if mode == "contention" {
                    return probe(&Scope::checked(args, c)?).await;
                }
                let _lock = isolate(c)?;
                let input = line()?;
                let code = std::str::from_utf8(&input).map_err(|_| ERROR)?.trim();
                let api = ApiClient::new(&c.url, Config::default(), Some(&c.dir))
                    .await
                    .map_err(|_| ERROR)?;
                if !api.list_rooms().await.map_err(|_| ERROR)?.is_empty() {
                    return Err(ERROR.into());
                }
                api.accept_invitation(code, "Observer")
                    .await
                    .map_err(|_| ERROR)?;
                Ok(())
            })
            .await
            .map_err(|_| ERROR)?
        });
    }
    let scope = Scope::checked(args, c)?;
    let owner = scope.owner.clone();
    let mut pool = Pool::native(scope);
    let mut generation = 1;
    loop {
        let bytes = line()?;
        if bytes.is_empty() {
            break;
        }
        let value: Value = serde_json::from_slice(&bytes).map_err(|_| ERROR)?;
        let job = match value["op"].as_str() {
            Some("read") => Job::History(0),
            Some("reconnect") => {
                pool.cancel_reads();
                generation += 1;
                Job::History(0)
            }
            Some("send") => Job::Write {
                body: value["body"].as_str().ok_or(ERROR)?.to_owned(),
                parent: None,
                protected: true,
                attempt: 1,
                rev: 1,
            },
            _ => return Err(ERROR.into()),
        };
        pool.start(c, owner.clone(), generation, job)
            .map_err(|_| ERROR)?;
        let result = loop {
            if let Some(e) = pool.poll().pop() {
                break e.result;
            }
            thread::sleep(Duration::from_millis(1));
        };
        let out = match result {
            Ok(Data::History(_, rows)) => {
                let messages = rows.into_iter().filter_map(|change| {
                    let Change::Post(m) = change else { return None };
                    Some(json!({
                        "message_id": m.id,
                        "content": m.text,
                        "author_verifying_key": m.author
                    }))
                });
                Value::Array(messages.collect())
            }
            Ok(Data::Accepted(id)) => json!({"message_id":id}),
            Err(Failure::Rejected | Failure::Unavailable) => json!({"error":"rejected"}),
            _ => json!({"error":"unknown"}),
        };
        println!("{out}");
        io::stdout().flush().map_err(|_| ERROR)?;
    }
    Ok(())
}
