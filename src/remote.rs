use crate::store::Host;
use anyhow::{Context, Result, bail, ensure};
use async_channel::Sender;
use russh::{
    ChannelMsg, client,
    keys::{self, PrivateKeyWithHashAlg, PublicKeyOrCertificate},
};
use russh_sftp::{client::SftpSession, protocol::OpenFlags};
use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    sync::{mpsc, oneshot},
    time::{sleep, timeout},
};
use zeroize::Zeroizing;

pub enum Control {
    Input(Vec<u8>),
    Size(u16, u16),
    File(Op),
    Monitor(bool),
    Processes(bool),
    DiskUsage,
}
#[derive(Clone, Debug)]
pub enum Op {
    List(String),
    Read(String),
    Preview(String, u64),
    Search(Option<crate::preview::Search>),
    Write(String, String, String),
    Upload(PathBuf, String),
    Download(String, PathBuf),
    Mkdir(String),
    Rename(String, String),
    Remove(String, bool),
}
pub struct Entry {
    pub name: String,
    pub dir: bool,
    pub size: u64,
    pub mode: u32,
}
#[derive(Default, Debug, Clone)]
pub struct Stats {
    pub cpu: u64,
    pub mem: u64,
    pub disk: u64,
    pub disk_used: u64,
    pub disk_total: u64,
    pub down: u64,
    pub up: u64,
    pub ms: u128,
    pub uptime: u64,
    pub processes: Vec<String>,
    pub total_mb: u64,
    pub mem_used: u64,
    pub load: String,
}
#[derive(Debug)]
pub struct DiskUsage {
    pub directories: Vec<(String, u64)>,
    pub partial: bool,
}
pub enum Event {
    DiskUsage(Result<DiskUsage, String>),
    Trust(String, oneshot::Sender<bool>),
    Online,
    Output(Vec<u8>),
    Closed(String),
    Dir(String, Vec<Entry>),
    Document(String, String),
    Preview(String, u64, Result<crate::preview::Preview, String>),
    FileStatus(String, bool),
    Matches(u64, Result<crate::preview::Batch, String>),
    Sample(Stats),
    MonitorError(String),
    Processes(Result<Vec<Process>, String>),
}
pub type Bus = Sender<(usize, Event)>;
pub type Tx = mpsc::UnboundedSender<Control>;
type Rx = mpsc::UnboundedReceiver<Control>;
#[cfg(test)]
#[path = "loopback.rs"]
mod loopback;
#[derive(Clone)]
pub(crate) struct Link(usize, Bus);
impl Link {
    pub(crate) async fn send(&self, e: Event) {
        let _ = self.1.send((self.0, e)).await;
    }
}
struct Handler {
    link: Link,
    pin: Option<String>,
}
impl client::Handler for Handler {
    type Error = anyhow::Error;
    async fn check_server_key(&mut self, key: &PublicKeyOrCertificate) -> Result<bool> {
        let fingerprint = key
            .public_key()
            .fingerprint(keys::ssh_key::HashAlg::Sha256)
            .to_string();
        if let Some(old) = &self.pin {
            ensure!(
                old == &fingerprint,
                "服务器指纹已变更，已阻止连接。请通过可信渠道核实。原指纹 {old}，当前 {fingerprint}"
            );
            return Ok(true);
        }
        let (tx, rx) = oneshot::channel();
        self.link.send(Event::Trust(fingerprint.clone(), tx)).await;
        if rx.await.unwrap_or(false) {
            self.pin = Some(fingerprint);
            Ok(true)
        } else {
            bail!("已取消主机认证")
        }
    }
}
pub struct Login {
    pub host: Host,
    pub secret: Zeroizing<String>,
    pub pin: Option<String>,
    pub monitor: bool,
}
pub fn start(id: usize, bus: Bus, login: Option<Login>) -> Tx {
    let (tx, rx) = mpsc::unbounded_channel();
    let link = Link(id, bus);
    tokio::spawn(async move {
        let result = if let Some(cfg) = login {
            connect(link.clone(), cfg, rx).await
        } else {
            local(link.clone(), rx).await
        };
        link.send(Event::Closed(
            result
                .err()
                .map(|e| format!("{e:#}"))
                .unwrap_or_else(|| "会话已结束".into()),
        ))
        .await;
    });
    tx
}
pub(crate) struct Connection(Client);
type Client = Arc<client::Handle<Handler>>;
async fn authenticate(link: Link, login: Login) -> Result<Client> {
    let Login {
        host,
        secret,
        pin,
        monitor: _,
    } = login;
    let config = client::Config {
        keepalive_interval: Some(Duration::from_secs(20)),
        keepalive_max: 3,
        nodelay: true,
        ..Default::default()
    };
    let socket = timeout(
        Duration::from_secs(12),
        tokio::net::TcpStream::connect((host.address.as_str(), host.port)),
    )
    .await
    .context("连接超时")??;
    socket.set_nodelay(true)?;
    let mut ssh = timeout(
        Duration::from_secs(120),
        client::connect_stream(
            Arc::new(config),
            socket,
            Handler {
                link: link.clone(),
                pin,
            },
        ),
    )
    .await
    .context("密钥交换超时")??;
    let auth = timeout(Duration::from_secs(30), async {
        if host.key.is_empty() {
            Ok::<_, anyhow::Error>(
                ssh.authenticate_password(&host.user, secret.as_str())
                    .await?,
            )
        } else {
            let key =
                keys::load_secret_key(&host.key, (!secret.is_empty()).then_some(secret.as_str()))
                    .context("读取私钥失败，请检查文件或口令")?;
            let hash = ssh.best_supported_rsa_hash().await?.flatten();
            Ok(ssh
                .authenticate_publickey(&host.user, PrivateKeyWithHashAlg::new(Arc::new(key), hash))
                .await?)
        }
    })
    .await
    .context("认证超时")??;
    drop(secret);
    ensure!(
        auth.success(),
        "登录失败，请编辑连接，检查用户名、密码或私钥"
    );
    Ok(Arc::new(ssh))
}

impl Connection {
    pub async fn open(login: Login) -> Result<Self> {
        ensure!(login.pin.is_some(), "缺少已确认的指纹");
        let (tx, _) = async_channel::bounded(1);
        Ok(Self(authenticate(Link(0, tx), login).await?))
    }
    pub fn online(&self) -> bool {
        !self.0.is_closed()
    }
    pub async fn close(&self) {
        let _ = self
            .0
            .disconnect(russh::Disconnect::ByApplication, "", "")
            .await;
    }
    pub async fn sample(&self) -> Result<Stats> {
        let text = collect_text(&self.0, SAMPLE, 65536).await?;
        parse_stats(&text, &mut Counters::default(), 1.)
    }
    pub async fn processes(&self) -> Result<Vec<Process>> {
        process_list(&collect_text(&self.0, PROCESSES, 8 << 20).await?)
    }
}

async fn connect(link: Link, login: Login, mut rx: Rx) -> Result<()> {
    let monitor = login.monitor;
    let ssh = authenticate(link.clone(), login).await?;
    let mut shell = ssh.channel_open_session().await?;
    shell
        .request_pty(true, "xterm-256color", 96, 26, 0, 0, &[])
        .await?;
    shell.request_shell(true).await?;
    let mut replies = 0;
    let (ops, mut jobs) = mpsc::unbounded_channel();
    let (enabled, watch) = tokio::sync::watch::channel(monitor);
    let worker = async {
        let ch = ssh.channel_open_session().await?;
        ch.request_subsystem(true, "sftp").await?;
        let ftp = SftpSession::new(ch.into_stream()).await?;
        ftp.set_timeout(30);
        let mut path = ".".to_string();
        if let Err(e) = list(&ftp, &link, &mut path, ".").await {
            link.send(Event::FileStatus(format!("{e:#}"), true)).await
        }
        // Poll a cancellable search alongside normal SFTP operations. Dropping
        // the session, closing the reader or starting another query stops it.
        let mut search: std::pin::Pin<Box<dyn Future<Output = ()> + Send + '_>> =
            Box::pin(std::future::pending());
        loop {
            let op = tokio::select! {
                _=&mut search=>{search=Box::pin(std::future::pending());continue}
                next=jobs.recv()=>match next{Some(op)=>op,None=>break},
            };
            if let Op::Search(request) = op {
                let ftp = &ftp;
                let link = &link;
                search = Box::pin(async move {
                    if let Some(request) = request {
                        let id = request.id;
                        if let Err(e) = crate::preview::scan(ftp, request, link).await {
                            link.send(Event::Matches(id, Err(format!("{e:#}")))).await;
                        }
                    }
                });
                continue;
            }
            if let Err(e) = operate(&ftp, &link, &mut path, op).await {
                link.send(Event::FileStatus(format!("操作失败 · {e:#}"), true))
                    .await
            }
        }
        Ok::<_, anyhow::Error>(())
    };
    let files = async {
        if let Err(e) = worker.await {
            link.send(Event::FileStatus(format!("SFTP 不可用 · {e:#}"), true))
                .await
        }
        std::future::pending::<()>().await;
    };
    let stats = observe(&ssh, &link, watch);
    let (show_processes, process_watch) = tokio::sync::watch::channel(false);
    let processes = observe_processes(&ssh, &link, process_watch);
    let (scan, mut requests) = mpsc::channel::<()>(1);
    let disk = async {
        while requests.recv().await.is_some() {
            let result = timeout(Duration::from_secs(45), disk_usage(&ssh))
                .await
                .context("目录统计超时")
                .and_then(|x| x)
                .map_err(|e| format!("{e:#}"));
            link.send(Event::DiskUsage(result)).await;
        }
    };
    tokio::pin!(files, stats, disk, processes);
    loop {
        tokio::select! {
            _=&mut files,if replies>=2 => unreachable!(),
            _=&mut stats,if replies>=2 => unreachable!(),
            _=&mut processes,if replies>=2 => unreachable!(),
            _=&mut disk,if replies>=2 => unreachable!(),
            event=shell.wait()=>match event{
                Some(ChannelMsg::Data{data})|Some(ChannelMsg::ExtendedData{data,..})=>link.send(Event::Output(data.to_vec())).await,
                Some(ChannelMsg::Success)=>{replies+=1;if replies==2{link.send(Event::Online).await}}
                Some(ChannelMsg::Failure)=>bail!("服务器拒绝分配交互终端"),
                None|Some(ChannelMsg::Close|ChannelMsg::Eof)=>break,
                _=>{}
            },
            ctrl=rx.recv()=>match ctrl{
                Some(Control::Input(buf))=>shell.data_bytes(buf).await?,
                Some(Control::Size(w,h))=>shell.window_change(w.into(),h.into(),0,0).await?,
                Some(Control::File(op))=>{if ops.send(op).is_err(){link.send(Event::FileStatus("SFTP 未连接".into(),true)).await}},
                Some(Control::DiskUsage)=>{let _=scan.try_send(());},
                Some(Control::Processes(on))=>{let _=show_processes.send(on);},
                Some(Control::Monitor(on))=>{let _=enabled.send(on);},
                None=>break
            }
        }
    }
    let _ = ssh
        .disconnect(russh::Disconnect::ByApplication, "", "")
        .await;
    Ok(())
}
async fn list(ftp: &SftpSession, link: &Link, path: &mut String, next: &str) -> Result<()> {
    let new = ftp.canonicalize(next).await?;
    let mut items = Vec::new();
    for file in ftp.read_dir(&new).await? {
        let name = file.file_name();
        if !valid_name(&name) {
            continue;
        }
        let meta = file.metadata();
        items.push(Entry {
            name,
            dir: file.file_type().is_dir(),
            size: meta.len(),
            mode: meta.permissions.unwrap_or(0) & 0o7777,
        });
    }
    items.sort_by(|a, b| b.dir.cmp(&a.dir).then_with(|| a.name.cmp(&b.name)));
    path.clone_from(&new);
    link.send(Event::Dir(new, items)).await;
    Ok(())
}
pub fn valid_name(s: &str) -> bool {
    !s.is_empty()
        && s != "."
        && s != ".."
        && !s.contains(['/', '\\', '\0'])
        && !s.contains(char::is_control)
}
pub fn join(path: &str, name: &str) -> String {
    format!("{}/{}", path.trim_end_matches('/'), name)
}
pub fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}
pub fn human(n: u64) -> String {
    if n >= 1 << 30 {
        format!("{:.1} GB", n as f64 / 1073741824.)
    } else if n >= 1 << 20 {
        format!("{:.1} MB", n as f64 / 1048576.)
    } else if n >= 1024 {
        format!("{:.1} KB", n as f64 / 1024.)
    } else {
        format!("{n} B")
    }
}
async fn text(ftp: &SftpSession, path: &str) -> Result<String> {
    let mut buf = Vec::new();
    ftp.open(path)
        .await?
        .take(crate::preview::EDIT_LIMIT + 1)
        .read_to_end(&mut buf)
        .await?;
    ensure!(
        buf.len() <= crate::preview::EDIT_LIMIT as usize && !buf.contains(&0),
        "仅可编辑 128 KiB 以内的 UTF-8 文本，请选择预览或下载"
    );
    String::from_utf8(buf).context("文件不是 UTF-8 文本")
}
async fn copy<R: AsyncReadExt + Unpin, W: AsyncWriteExt + Unpin>(
    mut from: R,
    mut to: W,
    link: &Link,
    size: u64,
) -> Result<()> {
    let mut buf = vec![0; 65536];
    let mut n = 0;
    let mut last = Instant::now();
    loop {
        let len = from.read(&mut buf).await?;
        if len == 0 {
            break;
        }
        ensure!(n + len as u64 <= size, "文件大小已变化，请刷新后重试");
        to.write_all(&buf[..len]).await?;
        n += len as u64;
        if last.elapsed().as_millis() >= 160 {
            link.send(Event::FileStatus(
                format!("{} / {}", human(n), human(size)),
                false,
            ))
            .await;
            last = Instant::now();
        }
    }
    to.flush().await?;
    to.shutdown().await?;
    ensure!(n == size, "文件大小已变化，请检查目标文件");
    Ok(())
}
async fn operate(ftp: &SftpSession, link: &Link, path: &mut String, op: Op) -> Result<()> {
    match op {
        Op::Search(_) => unreachable!("handled by SFTP worker"),
        Op::List(next) => return list(ftp, link, path, &next).await,
        Op::Preview(name, page) => {
            let result = crate::preview::read(ftp, &name, page)
                .await
                .map_err(|e| format!("{e:#}"));
            link.send(Event::Preview(name, page, result)).await;
            return Ok(());
        }
        Op::Read(name) => {
            let content = text(ftp, &name).await?;
            link.send(Event::Document(name, content)).await;
            return Ok(());
        }
        Op::Write(name, old, data) => {
            ensure!(
                text(ftp, &name).await? == old,
                "远端文件有变化，请重新打开后再修改"
            );
            ensure!(
                data.len() <= crate::preview::EDIT_LIMIT as usize,
                "编辑内容过长"
            );
            let mut file = ftp.create(&name).await?;
            file.write_all(data.as_bytes()).await?;
            file.shutdown().await?;
        }
        Op::Upload(local, remote) => {
            let file = tokio::fs::File::open(local).await?;
            let size = file.metadata().await?.len();
            let to = ftp
                .open_with_flags(
                    remote,
                    OpenFlags::WRITE | OpenFlags::CREATE | OpenFlags::EXCLUDE,
                )
                .await
                .context("无法创建文件，请检查权限或是否重名")?;
            copy(file, to, link, size).await?;
        }
        Op::Download(remote, local) => {
            ensure!(
                !tokio::fs::try_exists(&local).await?,
                "请选择未被占用的新文件名"
            );
            let from = ftp.open(remote).await?;
            let size = from
                .metadata()
                .await?
                .size
                .context("服务器未提供文件大小")?;
            let parent = local.parent().context("请选择下载目录")?.to_path_buf();
            let temp = tokio::task::spawn_blocking(move || {
                tempfile::Builder::new()
                    .prefix(".px-")
                    .suffix(".part")
                    .tempfile_in(parent)
            })
            .await??;
            let (file, part) = temp.into_parts();
            copy(from, tokio::fs::File::from_std(file), link, size).await?;
            tokio::task::spawn_blocking(move || part.persist_noclobber(local))
                .await?
                .context("目标文件已存在或无法保存，请换一个文件名")?;
        }
        Op::Mkdir(name) => ftp.create_dir(name).await?,
        Op::Rename(old, new) => {
            ensure!(!ftp.try_exists(&new).await?, "名称已存在");
            ftp.rename(old, new).await?
        }
        Op::Remove(name, dir) => {
            if dir {
                ftp.remove_dir(name).await?
            } else {
                ftp.remove_file(name).await?
            }
        }
    }
    link.send(Event::FileStatus("操作完成".into(), true)).await;
    list(ftp, link, path, &path.clone()).await
}

// One read-only exec channel per sample. No path, terminal text or user input is interpolated.
const SAMPLE: &str = r#"LC_ALL=C; export LC_ALL
awk '/^cpu /{printf "%.0f %.0f\n",$2+$3+$4+$5+$6+$7+$8+$9,$5+$6}' /proc/stat
awk '/^MemTotal:/{t=$2}/^MemAvailable:/{a=$2}END{print t,a}' /proc/meminfo
df -Pk / | awk 'NR==2{print $2,$3}'
awk 'NR>2 && $1!="lo:"{r+=$2;t+=$10}END{printf "%.0f %.0f\n",r,t}' /proc/net/dev
cut -d. -f1 /proc/uptime
cut -d' ' -f1-3 /proc/loadavg
ps -eo comm:16,pcpu,pmem --sort=-pcpu | head -7"#;
#[derive(Default)]
struct Counters {
    total: u64,
    idle: u64,
    rx: u64,
    tx: u64,
}
fn parse_stats(raw: &str, prev: &mut Counters, seconds: f64) -> Result<Stats> {
    let mut lines = raw.lines();
    let mut values = lines
        .by_ref()
        .take(5)
        .flat_map(str::split_whitespace)
        .map(str::parse::<u64>);
    let mut next = || -> Result<u64> { Ok(values.next().context("缺少 Linux 系统指标")??) };
    let (total, idle, mem, avail, disk_total, disk_used, rx, tx, uptime) = (
        next()?,
        next()?,
        next()?,
        next()?,
        next()?,
        next()?,
        next()?,
        next()?,
        next()?,
    );
    ensure!(mem > 0, "未提供内存数据");
    let dt = total.saturating_sub(prev.total).max(1);
    let cpu = 100u64.saturating_sub(idle.saturating_sub(prev.idle).saturating_mul(100) / dt);
    let rate = |a: u64, b: u64| {
        if prev.total == 0 {
            0
        } else {
            (a.saturating_sub(b) as f64 / seconds.max(0.1)) as u64
        }
    };
    let s = Stats {
        cpu,
        mem: 100u64.saturating_sub(avail.saturating_mul(100) / mem),
        disk: percent(disk_used, disk_total),
        disk_used: disk_used.saturating_mul(1024),
        disk_total: disk_total.saturating_mul(1024),
        down: rate(rx, prev.rx),
        up: rate(tx, prev.tx),
        ms: 0,
        uptime,
        total_mb: mem / 1024,
        mem_used: mem.saturating_sub(avail).saturating_mul(1024),
        load: lines.next().unwrap_or_default().into(),
        processes: lines.skip(1).take(6).map(str::to_string).collect(),
    };
    *prev = Counters {
        total,
        idle,
        rx,
        tx,
    };
    Ok(s)
}
pub fn percent(used: u64, total: u64) -> u64 {
    if total == 0 {
        return 0;
    }
    ((u128::from(used) * 100 + u128::from(total) / 2) / u128::from(total)).min(100) as u64
}
fn parse_disk(raw: &str, partial: bool) -> Result<DiskUsage> {
    let mut directories: Vec<_> = raw
        .lines()
        .filter_map(|line| {
            let (n, name) = line.split_once(char::is_whitespace)?;
            let name = name.trim_start();
            let base = name.strip_prefix('/')?;
            if base.is_empty() || base.contains('/') || base.contains(char::is_control) {
                return None;
            }
            Some((name.to_owned(), n.parse::<u64>().ok()?.checked_mul(1024)?))
        })
        .collect();
    ensure!(
        !directories.is_empty(),
        "没有可用的目录统计，请检查 du 支持和读取权限"
    );
    directories.sort_by_key(|(_, size)| std::cmp::Reverse(*size));
    Ok(DiskUsage {
        directories,
        partial,
    })
}
// Only on request, stay on the root filesystem. The scan uses its own channel.
async fn disk_usage(ssh: &Client) -> Result<DiskUsage> {
    let mut channel = ssh.channel_open_session().await?;
    channel.exec(true,"LC_ALL=C; export LC_ALL; if command -v timeout >/dev/null; then timeout 40 du -kx -d 1 /; else du -kx -d 1 /; fi").await?;
    let mut data = Vec::new();
    let mut partial = false;
    while let Some(msg) = channel.wait().await {
        match msg {
            ChannelMsg::Data { data: buf } => {
                ensure!(data.len() + buf.len() <= 1024 * 1024, "目录列表过大");
                data.extend_from_slice(&buf);
            }
            ChannelMsg::ExtendedData { .. } => partial = true,
            ChannelMsg::ExitStatus { exit_status } => partial |= exit_status != 0,
            ChannelMsg::Failure => bail!("服务器禁止目录统计"),
            ChannelMsg::Close => break,
            _ => {}
        }
    }
    parse_disk(&String::from_utf8_lossy(&data), partial)
}

// Request comm only, never command lines or process environments.
const PROCESSES: &str = "LC_ALL=C ps -e -o pid=,user:32=,stat=,pcpu=,pmem=,rss=,etime=,comm=";
#[derive(Debug)]
pub struct Process {
    pub pid: u32,
    pub user: String,
    pub state: String,
    pub cpu: f64,
    pub mem: f64,
    pub rss: u64,
    pub elapsed: String,
    pub name: String,
}
fn process_list(raw: &str) -> Result<Vec<Process>> {
    fn parse(line: &str) -> Option<Process> {
        let mut p = line.split_whitespace();
        let pid = p.next()?.parse().ok()?;
        let user = p.next()?.into();
        let state = p.next()?.into();
        let cpu: f64 = p.next()?.parse().ok()?;
        let mem: f64 = p.next()?.parse().ok()?;
        let rss = p.next()?.parse::<u64>().ok()?.checked_mul(1024)?;
        let elapsed = p.next()?.into();
        let name = p.collect::<Vec<_>>().join(" ");
        if name.is_empty() || !cpu.is_finite() || !mem.is_finite() || cpu < 0. || mem < 0. {
            return None;
        }
        Some(Process {
            pid,
            user,
            state,
            cpu,
            mem,
            rss,
            elapsed,
            name,
        })
    }
    let list: Vec<_> = raw.lines().filter_map(parse).collect();
    ensure!(
        !list.is_empty(),
        "无法读取进程，请确认远端支持 procps 的 ps -e -o"
    );
    Ok(list)
}
async fn observe_processes(ssh: &Client, link: &Link, mut on: tokio::sync::watch::Receiver<bool>) {
    loop {
        if !*on.borrow_and_update() {
            if on.changed().await.is_err() {
                return;
            }
            continue;
        }
        let result = timeout(
            Duration::from_secs(10),
            collect_text(ssh, PROCESSES, 8 << 20),
        )
        .await
        .context("进程采集超时")
        .and_then(|r| r)
        .and_then(|s| process_list(&s))
        .map_err(|e| format!("{e:#}"));
        let wait = if result.is_ok() { 3 } else { 15 };
        if *on.borrow() {
            link.send(Event::Processes(result)).await;
        }
        tokio::select! {r=on.changed()=>if r.is_err(){return},_=sleep(Duration::from_secs(wait))=>{}}
    }
}
async fn collect_text(ssh: &Client, command: &'static str, limit: usize) -> Result<String> {
    let mut ch = ssh.channel_open_session().await?;
    ch.exec(true, command).await?;
    let mut data = Vec::new();
    while let Some(msg) = ch.wait().await {
        match msg {
            ChannelMsg::Data { data: buf } => {
                data.extend_from_slice(&buf);
                ensure!(data.len() <= limit, "监控输出过大")
            }
            ChannelMsg::Failure => bail!("服务器禁用了 exec"),
            ChannelMsg::Eof | ChannelMsg::Close => break,
            _ => {}
        }
    }
    Ok(String::from_utf8_lossy(&data).to_string())
}
async fn observe(ssh: &Client, link: &Link, mut on: tokio::sync::watch::Receiver<bool>) {
    let mut prev = Counters::default();
    let mut last = Instant::now();
    loop {
        if !*on.borrow_and_update() {
            let _ = on.changed().await;
            continue;
        }
        let start = Instant::now();
        let data = timeout(Duration::from_secs(8), collect_text(ssh, SAMPLE, 65536)).await;
        let wait = if let Ok(Ok(mut s)) = data
            .map(|r| r.and_then(|text| parse_stats(&text, &mut prev, last.elapsed().as_secs_f64())))
        {
            s.ms = start.elapsed().as_millis();
            last = Instant::now();
            link.send(Event::Sample(s)).await;
            3
        } else {
            link.send(Event::MonitorError("需要 Linux /proc 与 exec 支持".into()))
                .await;
            30
        };
        tokio::select! {_=on.changed()=>{},_=sleep(Duration::from_secs(wait))=>{}}
    }
}

async fn local(link: Link, mut rx: Rx) -> Result<()> {
    use portable_pty::{CommandBuilder, PtySize, native_pty_system};
    use std::io::{Read, Write};
    let size = |cols, rows| PtySize {
        cols,
        rows,
        pixel_width: 0,
        pixel_height: 0,
    };
    let pair = native_pty_system().openpty(size(96, 26))?;
    let mut cmd = CommandBuilder::new("powershell.exe");
    cmd.args(["-NoLogo", "-NoProfile"]);
    if let Some(dir) = std::env::var_os("USERPROFILE") {
        cmd.cwd(dir)
    }
    let mut child = pair.slave.spawn_command(cmd)?;
    drop(pair.slave);
    let mut input = pair.master.take_writer()?;
    let mut reader = pair.master.try_clone_reader()?;
    link.send(Event::Online).await;
    let mut read = tokio::task::spawn_blocking(move || {
        let mut buf = [0; 16384];
        while let Ok(n) = reader.read(&mut buf) {
            if n == 0
                || link
                    .1
                    .send_blocking((link.0, Event::Output(buf[..n].to_vec())))
                    .is_err()
            {
                break;
            }
        }
    });
    loop {
        tokio::select! {
            _=&mut read=>break,
            _=sleep(Duration::from_millis(250))=>{if child.try_wait()?.is_some(){break}}
            msg=rx.recv()=>match msg{
                Some(Control::Input(b))=>{if input.write_all(&b).is_err(){break}},
                Some(Control::Size(w,h))=>{let _=pair.master.resize(size(w,h));}
                None=>break,_=>{}
            }
        }
    }
    let _ = child.kill();
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stats_delta() {
        let mut last = Counters::default();
        let _ = parse_stats(
            "100 10\n1024 512\n100 40\n10 30\n70\n0 0 0\nheader\nx",
            &mut last,
            1.,
        )
        .unwrap();
        let s = parse_stats(
            "200 90\n1024 512\n100 40\n90 70\n72\n0 0 0\nheader\nx",
            &mut last,
            2.,
        )
        .unwrap();
        assert_eq!((s.cpu, s.mem, s.down, s.up, s.disk), (20, 50, 40, 20, 40));
    }
    #[test]
    fn processes_keep_names_and_multicore_percent() {
        let rows=process_list(" 45 root S 146.3 4.5 4096 01:02 worker pool\n12 admin R 2 0.2 10 2-01:20:30 星港\n1 user S NaN 1 1 00:01 x").unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].name, "worker pool");
        assert_eq!(rows[0].cpu, 146.3);
        assert_eq!(rows[0].rss, 4 << 20);
        assert_eq!(rows[1].name, "星港");
        assert!(process_list("ps: unknown option").is_err());
    }
    #[test]
    fn directory_stats() {
        let usage = parse_disk("10\t/var lib\n30\t/opt\n2\t/opt/sub\n42\t/\n", true).unwrap();
        assert_eq!(
            usage.directories,
            vec![("/opt".into(), 30720), ("/var lib".into(), 10240)]
        );
        assert!(usage.partial);
        assert_eq!(percent(30, 42), 71);
        assert!(parse_disk("du: unknown option", false).is_err());
    }
    #[test]
    fn paths() {
        assert_eq!(join("/", "bin"), "/bin");
        assert!(!valid_name("../test"));
        assert!(!valid_name(".."));
        assert_eq!(quote("a'b"), "'a'\\''b'");
    }
}
