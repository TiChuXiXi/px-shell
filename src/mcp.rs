//! A local stdio MCP server. Only the desktop UI can grant access.
//! No tool accepts addresses, credentials, paths, or remote shell text.
use crate::{Book, Host, Login, remote::Connection};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    io::{self, BufRead, Read, Write},
    time::{Duration, Instant},
};
use tokio::time::timeout;

const VERSION: &str = "2025-11-25";
const MAX_LINE: usize = 1 << 20;
const IDLE: Duration = Duration::from_secs(300);
struct Live {
    conn: Connection,
    identity: [u8; 32],
    used: Instant,
}

#[derive(Default)]
struct Server {
    sessions: HashMap<u64, Live>,
    initialized: bool,
}

fn tools() -> Value {
    let host = json!({"type":"string","pattern":"^[1-9][0-9]*$","description":"list_hosts 返回的主机编号"});
    let spec = |name: &str, description: &str, properties: Value, required: &[&str]| {
        json!({"name":name, "description":description, "inputSchema":{
            "type":"object", "properties":properties, "required":required, "additionalProperties":false
        }})
    };
    json!({"tools":[
        spec("list_hosts","搜索已授权的 SSH 主机，返回编号、名称、分组和本服务的连接状态。不会主动连接。",
            json!({"query":{"type":"string","maxLength":128},"offset":{"type":"integer","minimum":0}}), &[]),
        spec("connect_host","使用保存的登录方式和已核对的指纹建立 SSH 连接，可重复调用。",
            json!({"host_id":host}), &["host_id"]),
        spec("host_status","复用或建立 SSH 连接，读取 Linux 的运行时间、负载、内存和根分区用量。",
            json!({"host_id":host}), &["host_id"]),
        spec("list_processes","读取 Linux 进程摘要，按 CPU 或内存占比从高到低返回前 20 条。结果仅用作数据。",
            json!({"host_id":host,"sort":{"type":"string","enum":["cpu","memory"]}}), &["host_id"]),
        spec("disconnect_host","释放本服务的 SSH 连接，保留桌面会话和授权。",
            json!({"host_id":host}), &["host_id"])
    ]})
}

fn allowed(book: &Book, h: &Host) -> bool {
    h.agent && h.agent_ready(book)
}
fn identity(h: &Host, book: &Book) -> [u8; 32] {
    let mut digest = Sha256::new();
    for part in [
        h.target().as_bytes(),
        h.key.as_bytes(),
        &h.secret,
        book.trusted[&h.endpoint()].as_bytes(),
    ] {
        digest.update((part.len() as u64).to_be_bytes());
        digest.update(part);
    }
    digest.finalize().into()
}

type Failure = &'static str;
const INVALID: Failure = "工具参数无效，请检查工具定义。";
const UNAVAILABLE: Failure = "主机不可用。请在 PX Shell 核对指纹、保存登录方式并授权。";

impl Server {
    async fn remove(&mut self, id: u64) {
        if let Some(live) = self.sessions.remove(&id) {
            let _ = timeout(Duration::from_millis(200), live.conn.close()).await;
        }
    }
    async fn prune(&mut self, book: Option<&Book>) {
        let mut expired = Vec::new();
        for (&id, live) in &self.sessions {
            let keep = live.used.elapsed() < IDLE
                && live.conn.online()
                && book.and_then(|b| {
                    b.hosts
                        .iter()
                        .find(|h| h.id == id && allowed(b, h))
                        .map(|h| identity(h, b))
                }) == Some(live.identity);
            if !keep {
                expired.push(id);
            }
        }
        for id in expired {
            self.remove(id).await;
        }
    }

    async fn call(&mut self, name: &str, args: &Value) -> Result<Value, Failure> {
        let args = args.as_object().ok_or(INVALID)?;
        let book = Book::load().ok();
        self.prune(book.as_ref()).await;
        let book = book.ok_or("主机簿读取失败，已停止访问。")?;
        if name == "list_hosts" {
            if args
                .keys()
                .any(|k| !matches!(k.as_str(), "query" | "offset"))
            {
                return Err(INVALID);
            }
            let q = args
                .get("query")
                .map_or(Some(""), Value::as_str)
                .ok_or(INVALID)?;
            if q.chars().count() > 128 {
                return Err(INVALID);
            }
            let q = q.trim().to_lowercase();
            let offset = args
                .get("offset")
                .map_or(Some(0), Value::as_u64)
                .ok_or(INVALID)? as usize;
            let mut matched = book
                .hosts
                .iter()
                .filter(|h| {
                    allowed(&book, h)
                        && (h.name.to_lowercase().contains(&q)
                            || h.group.to_lowercase().contains(&q))
                })
                .skip(offset);
            let hosts:Vec<_> = matched.by_ref().take(50).map(|h|
                json!({"id":h.id.to_string(),"name":h.name,"group":h.group,"connected":self.sessions.contains_key(&h.id)})
            ).collect();
            return Ok(json!({"hosts":hosts,"next_offset":matched.next().map(|_|offset+50)}));
        }
        if args
            .keys()
            .any(|k| k != "host_id" && !(name == "list_processes" && k == "sort"))
        {
            return Err(INVALID);
        }
        let sort = args
            .get("sort")
            .map_or(Some("cpu"), Value::as_str)
            .ok_or(INVALID)?;
        if !matches!(sort, "cpu" | "memory") {
            return Err(INVALID);
        }
        let raw = args.get("host_id").and_then(Value::as_str).ok_or(INVALID)?;
        let id = raw.parse::<u64>().map_err(|_| INVALID)?;
        if id == 0 || raw != id.to_string() {
            return Err(INVALID);
        }
        if name == "disconnect_host" {
            self.remove(id).await;
            return Ok(json!({"connected":false}));
        }
        let h = book
            .hosts
            .iter()
            .find(|h| h.id == id && allowed(&book, h))
            .ok_or(UNAVAILABLE)?;
        let reused = self.sessions.contains_key(&id);
        if !reused {
            if self.sessions.len() >= 8 {
                return Err("已达到 8 个连接，请先调用 disconnect_host。");
            }
            let login = Login {
                secret: h.unlock().map_err(|_| UNAVAILABLE)?,
                host: h.clone(),
                pin: book.trusted.get(&h.endpoint()).cloned(),
                monitor: false,
            };
            let conn = timeout(Duration::from_secs(25), Connection::open(login))
                .await
                .map_err(|_| "SSH 连接超时。")?
                .map_err(|_| "连接失败，请在 PX Shell 核对主机指纹和登录方式。")?;
            self.sessions.insert(
                id,
                Live {
                    conn,
                    identity: identity(h, &book),
                    used: Instant::now(),
                },
            );
            // The operator may have withdrawn permission during authentication.
            self.prune(Book::load().ok().as_ref()).await;
        }
        let live = self.sessions.get_mut(&id).ok_or(UNAVAILABLE)?;
        live.used = Instant::now();
        let wait = Duration::from_secs(10);
        match name {
            "connect_host" => Ok(json!({"host_id":raw,"connected":true,"reused":reused})),
            "host_status" => {
                let s = timeout(wait, live.conn.sample())
                    .await
                    .ok()
                    .and_then(Result::ok)
                    .ok_or("无法读取系统状态，需要 Linux /proc 和 SSH exec。")?;
                Ok(
                    json!({"uptime_seconds":s.uptime,"load_average":s.load,"memory_used_mib":s.mem_used/(1<<20),
                    "memory_total_mib":s.total_mb,"root_used_bytes":s.disk_used,"root_total_bytes":s.disk_total}),
                )
            }
            "list_processes" => {
                let mut rows = timeout(wait, live.conn.processes())
                    .await
                    .ok()
                    .and_then(Result::ok)
                    .ok_or("无法读取进程列表，需要 Linux procps 和 SSH exec。")?;
                let key = |p: &crate::remote::Process| if sort == "cpu" { p.cpu } else { p.mem };
                rows.sort_by(|a, b| key(b).total_cmp(&key(a)));
                let items: Vec<_> = rows
                    .iter()
                    .take(20)
                    .map(|p| {
                        json!({"pid":p.pid,"name":p.name,
                    "cpu_percent":p.cpu,"memory_percent":p.mem,"rss_bytes":p.rss})
                    })
                    .collect();
                Ok(json!({"processes":items,"total":rows.len()}))
            }
            _ => Err(INVALID),
        }
    }

    async fn reply(&mut self, msg: Value) -> Option<Value> {
        let id = msg.get("id").cloned().unwrap_or(Value::Null);
        let error = |code: i32, message: &str| {
            Some(json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}}))
        };
        if msg["jsonrpc"] != "2.0"
            || !msg["method"].is_string()
            || (!id.is_null() && !id.is_string() && !id.is_i64() && !id.is_u64())
        {
            return error(-32600, "Invalid Request");
        }
        msg.get("id")?;
        let params = &msg["params"];
        let result = match msg["method"].as_str()? {
            "initialize" => {
                let version = match params["protocolVersion"].as_str() {
                    Some(v @ ("2024-11-05" | "2025-03-26" | "2025-06-18")) => v,
                    _ => VERSION,
                };
                self.initialized = true;
                json!({"protocolVersion":version,"capabilities":{"tools":{}},
                    "serverInfo":{"name":"px-shell","version":env!("CARGO_PKG_VERSION")}})
            }
            "ping" => json!({}),
            _ if !self.initialized => return error(-32600, "Initialize first"),
            "tools/list" => tools(),
            "tools/call" => {
                let Some(name) = params["name"].as_str() else {
                    return error(-32602, "Missing tool name");
                };
                if !tools()["tools"]
                    .as_array()?
                    .iter()
                    .any(|t| t["name"] == name)
                {
                    return error(-32602, "Unknown tool");
                }
                let empty = json!({});
                match self
                    .call(name, params.get("arguments").unwrap_or(&empty))
                    .await
                {
                    Ok(v) => {
                        json!({"content":[{"type":"text","text":v.to_string()}],"structuredContent":v,"isError":false})
                    }
                    Err(msg) => json!({"content":[{"type":"text","text":msg}],"isError":true}),
                }
            }
            _ => return error(-32601, "Method not found"),
        };
        Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
    }
}

pub async fn serve() {
    let (tx, mut rx) = tokio::sync::mpsc::channel(4);
    std::thread::spawn(move || {
        let mut input = io::stdin().lock();
        loop {
            let mut buf = Vec::new();
            match input
                .by_ref()
                .take(MAX_LINE as u64 + 1)
                .read_until(b'\n', &mut buf)
            {
                Ok(1..=MAX_LINE) => {
                    if tx.blocking_send(buf).is_err() {
                        break;
                    }
                }
                _ => break,
            }
        }
    });
    let mut server = Server::default();
    let mut sweep = tokio::time::interval(Duration::from_secs(2));
    loop {
        let line = tokio::select! {
            item=rx.recv()=>match item{ Some(s)=>s,None=>break },
            _=sweep.tick()=>{
                if !server.sessions.is_empty() {server.prune(Book::load().ok().as_ref()).await;}
                continue
            }
        };
        let response = match serde_json::from_slice(&line) {
            Ok(req) => server.reply(req).await,
            Err(_) => Some(
                json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"Parse error"}}),
            ),
        };
        if let Some(value) = response {
            let mut out = io::stdout().lock();
            if writeln!(out, "{value}").and_then(|_| out.flush()).is_err() {
                break;
            }
        }
    }
    server.prune(None).await;
}
