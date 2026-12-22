#![cfg_attr(not(test), windows_subsystem = "windows")]
mod agent;
mod dashboard;
mod dialogs;
mod input;
mod mcp;
mod native;
mod pixel;
mod preview;
mod reader;
mod remote;
mod sessions;
mod store;
mod terminal;
mod update;
mod view;

use dashboard::{Board, Pane};
use gpui::{prelude::*, *};
use input::Editor;
use remote::{Bus, Control, Event, Login, Op, Stats};
use std::{
    collections::{BTreeSet, HashMap, VecDeque},
    sync::Arc,
    time::{Duration, Instant},
};
use store::{Book, Host, Protocol, now};
use terminal::Terminal;
use zeroize::{Zeroize, Zeroizing};

type Cx<'a> = Context<'a, Desk>;
const SEARCH: usize = 8;
const BAR: usize = 9;
const PROCESS_FILTER: usize = 10;
const NAME: usize = 0;
const ADDR: usize = 1;
const PORT: usize = 2;
const USER: usize = 3;
const PASS: usize = 4;
const KEY: usize = 5;
const GROUP: usize = 6;
const NOTE: usize = 7;

#[derive(Clone, Copy, PartialEq)]
enum Page {
    All,
    Stars,
    Recent,
    Snips,
    Agent,
    Settings,
}
#[derive(Clone, PartialEq)]
enum Dialog {
    Host(u64),
    Group(Option<String>),
    DropGroup(String),
    ChooseGroup(u64),
    MoveHost(u64),
    Delete(u64),
    Import,
    Trust(usize, String),
    Snippet(Option<usize>),
    DropSnippet(usize),
    Path,
    NewDir,
    Rename(String),
    Remove(String, bool),
    Edit(String),
    Preview(String, u64),
    Paste(String),
    Close(usize),
    Quit,
    PickSnippet,
    Forget(String),
    Grant(u64),
    Batch,
    Find,
    Activity,
}
struct Tab {
    id: usize,
    host: Option<Host>,
    title: String,
    term: Terminal,
    online: bool,
    error: String,
    path: String,
    files: Vec<remote::Entry>,
    selected: Option<usize>,
    file_status: String,
    board: Board,
    stats: Stats,
    samples: VecDeque<Stats>,
    monitor_error: String,
    disk_usage: Option<Result<remote::DiskUsage, String>>,
    scanning: bool,
    disk_open: bool,
    show_files: bool,
    show_monitor: bool,
    show_hidden: bool,
    activity: VecDeque<String>,
    history: Vec<String>,
    draft: String,
    start: Instant,
}
impl Tab {
    fn send(&self, c: Control) {
        let _ = self.term.tx.send(c);
    }
    fn record(&mut self, s: String) {
        self.activity.push_front(s);
        self.activity.truncate(100)
    }
    fn op(&mut self, o: Op) {
        match &o {
            Op::Download(path, _) => self.record(format!("↓  下载   {path}")),
            Op::Upload(_, path) => self.record(format!("↑  上传   {path}")),
            Op::Write(path, ..) => self.record(format!("编辑   {path}")),
            Op::Mkdir(path) => self.record(format!("新建目录   {path}")),
            Op::Rename(old, new) => self.record(format!("改名   {old} → {new}")),
            Op::Remove(path, _) => self.record(format!("删除   {path}")),
            _ => {}
        }
        self.file_status = "正在处理…".into();
        self.send(Control::File(o))
    }
}
type Question = (usize, String, tokio::sync::oneshot::Sender<bool>);
struct Desk {
    focus: FocusHandle,
    update: update::Update,
    book: Book,
    read_only: bool,
    picking: bool,
    selected_host: Option<u64>,
    images: HashMap<&'static str, Arc<RenderImage>>,
    receiver: Bus,
    seq: usize,
    tabs: Vec<Tab>,
    active: Option<usize>,
    page: Page,
    group: String,
    filter: String,
    dialog: Option<Dialog>,
    edit: Editor,
    protocol: Protocol,
    fullscreen: bool,
    remember: bool,
    key_mode: bool,
    original: String,
    preview: Option<preview::Preview>,
    reader: reader::Reader,
    search_id: u64,
    trust: VecDeque<Question>,
    toast: String,
    until: Instant,
    warning: String,
    frame: u64,
    history_at: usize,
    batch: BTreeSet<usize>,
    file_height: f32,
    drag_height: Option<f32>,
    tab_first: usize,
}
impl Desk {
    fn new(w: &mut Window, cx: &mut Cx) -> Self {
        let focus = cx.focus_handle();
        focus.focus(w);
        let (sender, rx) = async_channel::bounded(512);
        cx.spawn(async move |weak, cx| {
            while let Ok(first) = rx.recv().await {
                if weak
                    .update(cx, |this, cx| {
                        this.handle(first);
                        for _ in 0..96 {
                            let Ok(e) = rx.try_recv() else { break };
                            this.handle(e)
                        }
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
                cx.background_executor()
                    .timer(Duration::from_millis(9))
                    .await;
            }
        })
        .detach();
        cx.spawn(async move |weak, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(120))
                    .await;
                if weak
                    .update(cx, |this, cx| {
                        this.frame = this.frame.wrapping_add(1);
                        let hide = !this.toast.is_empty() && Instant::now() >= this.until;
                        if hide {
                            this.toast.clear()
                        }
                        if this.edit.clear_stale_mark()
                            || hide
                            || (this.book.motion
                                && this.dialog.is_none()
                                && (this.active.is_none() || this.frame.is_multiple_of(2)))
                            || this.frame.is_multiple_of(9)
                        {
                            cx.notify()
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        let load = Book::load();
        let read_only = load.is_err();
        let mut desk = Self {
            focus,
            update: Default::default(),
            book: load.unwrap_or_default(),
            read_only,
            picking: false,
            selected_host: None,
            images: view::images(),
            receiver: sender,
            seq: 0,
            tabs: vec![],
            active: None,
            page: Page::All,
            group: String::new(),
            filter: String::new(),
            dialog: None,
            edit: Editor::default(),
            protocol: Protocol::Ssh,
            fullscreen: false,
            remember: false,
            key_mode: false,
            original: String::new(),
            preview: None,
            reader: Default::default(),
            search_id: 0,
            trust: VecDeque::new(),
            toast: String::new(),
            until: Instant::now(),
            warning: String::new(),
            frame: 0,
            history_at: 0,
            batch: BTreeSet::new(),
            file_height: 226.,
            drag_height: None,
            tab_first: 0,
        };
        if !native::install(w) {
            desk.say("无法初始化 Windows 输入法适配")
        }
        if read_only {
            desk.say("主机簿读取失败，为保护原文件，本次不写入配置")
        }
        desk
    }
    fn say(&mut self, msg: impl Into<String>) {
        self.toast = msg.into();
        self.until = Instant::now() + Duration::from_secs(5)
    }
    fn save(&mut self) {
        if self.read_only {
            self.say("主机簿读取失败，当前为只读模式");
            return;
        }
        if let Err(e) = self.book.save() {
            self.say(format!("配置保存失败 · {e}"))
        }
    }
    fn handle(&mut self, (id, e): (usize, Event)) {
        let Some(idx) = self.tabs.iter().position(|x| x.id == id) else {
            return;
        };
        let t = &mut self.tabs[idx];
        match e {
            Event::Trust(fp, tx) => {
                self.trust.push_back((id, fp, tx));
                self.ask_trust()
            }
            Event::Online => {
                t.online = true;
                t.start = Instant::now();
                let (r, c) = t.term.parser.screen().size();
                t.send(Control::Size(c, r));
                if let Some(host) = &t.host
                    && let Some(h) = self.book.hosts.iter_mut().find(|h| h.id == host.id)
                {
                    h.visits += 1;
                    h.last = now();
                    self.save()
                }
            }
            Event::Output(bytes) => t.term.output(&bytes),
            Event::Closed(s) => {
                t.board.pane = Pane::Terminal;
                if self.active == Some(idx) && self.edit.active == Some(PROCESS_FILTER) {
                    self.edit.blur();
                }
                t.online = false;
                t.error = s;
                if self.active == Some(idx) && matches!(self.dialog, Some(Dialog::Preview(..))) {
                    self.warning = "会话已断开，请重新连接".into();
                    self.reader.running = false;
                }
                self.trust.retain(|q| q.0 != id);
                if matches!(self.dialog,Some(Dialog::Trust(i,_)) if i==id) {
                    self.dismiss()
                }
            }
            Event::Dir(path, items) => {
                t.path = path;
                t.files = items;
                t.selected = None;
                if t.file_status == "正在处理…" {
                    t.file_status.clear()
                }
            }
            Event::FileStatus(s, done) => {
                t.file_status = s.clone();
                if done {
                    t.record(s.clone())
                }
                if done && self.active == Some(idx) {
                    if s == "SFTP 未连接" && matches!(self.dialog, Some(Dialog::Preview(..))) {
                        self.reader.running = false;
                        self.warning = s.clone();
                    }
                    self.say(s)
                }
            }
            Event::Matches(token, batch) => {
                if self.active == Some(idx)
                    && self.reader.running
                    && token == self.search_id
                    && matches!(self.dialog, Some(Dialog::Preview(..)))
                {
                    self.reader.receive(batch)
                }
            }
            Event::Preview(path, index, result) => {
                t.file_status.clear();
                if self.active == Some(idx) && self.dialog == Some(Dialog::Preview(path, index)) {
                    match result {
                        Ok(page) => self.preview = Some(page),
                        Err(e) => self.warning = e,
                    }
                }
            }
            Event::Document(name, data) => {
                t.file_status.clear();
                if self.active == Some(idx) && self.dialog.is_none() {
                    self.open(Dialog::Edit(name));
                    self.edit.set(0, data.replace("\r\n", "\n"));
                    self.original = data;
                    self.edit.focus(0);
                    self.edit.move_to(0, false)
                } else {
                    self.say("请回到原会话重新打开文件")
                }
            }
            Event::Processes(list) => {
                if t.board.pane == Pane::Processes && !t.board.paused {
                    t.board.receive(list);
                }
            }
            Event::Sample(s) => {
                t.monitor_error.clear();
                t.stats = s.clone();
                t.samples.push_back(s);
                if t.samples.len() > 48 {
                    t.samples.pop_front();
                }
            }
            Event::DiskUsage(result) => {
                t.scanning = false;
                t.disk_usage = Some(result);
            }
            Event::MonitorError(e) => t.monitor_error = e,
        }
    }
    fn ask_trust(&mut self) {
        if !self.picking
            && self.dialog.is_none()
            && let Some((id, fp, _)) = self.trust.front()
        {
            self.open(Dialog::Trust(*id, fp.clone()));
        }
    }
    fn trust_key(&mut self, allow: bool) {
        if let Some((id, fp, tx)) = self.trust.pop_front() {
            let mut ok = allow;
            if ok
                && let Some(h) = self
                    .tabs
                    .iter()
                    .find(|t| t.id == id)
                    .and_then(|t| t.host.as_ref())
            {
                if self
                    .book
                    .trusted
                    .get(&h.endpoint())
                    .is_some_and(|v| v != &fp)
                {
                    ok = false;
                    self.say("指纹冲突，已拒绝连接")
                } else if !tx.is_closed() {
                    self.book.trusted.insert(h.endpoint(), fp);
                    self.save()
                }
            }
            let _ = tx.send(ok);
        }
        self.dismiss()
    }
    fn open(&mut self, d: Dialog) {
        self.edit.clear_form();
        self.warning.clear();
        self.preview = None;
        self.dialog = Some(d);
    }
    fn dismiss(&mut self) {
        if matches!(self.dialog, Some(Dialog::Preview(..))) {
            self.stop_search();
            self.reader = Default::default()
        }
        self.preview = None;
        self.dialog = None;
        self.warning.clear();
        self.edit.clear_form();
        self.original.clear();
        self.ask_trust();
    }
    fn cancel(&mut self) {
        if let Some(Dialog::ChooseGroup(id)) = self.dialog {
            self.dialog = Some(Dialog::Host(id));
            self.edit.focus(GROUP);
            return;
        }
        if matches!(self.dialog, Some(Dialog::Trust(..))) {
            self.trust_key(false)
        } else {
            self.dismiss()
        }
    }
    fn switch(&mut self, index: Option<usize>) {
        if let Some(i) = self.active {
            self.tabs[i].board.filter = std::mem::take(&mut self.edit.values[PROCESS_FILTER]);
            if self.tabs[i].board.pane == Pane::Processes {
                self.tabs[i].send(Control::Processes(false));
            }
            self.tabs[i].draft = std::mem::take(&mut self.edit.values[BAR])
        }
        self.edit.blur();
        self.active = index;
        self.edit.values[BAR].clear();
        self.history_at = 0;
        if let Some(i) = index {
            self.edit.values[PROCESS_FILTER] = std::mem::take(&mut self.tabs[i].board.filter);
            if self.tabs[i].board.pane == Pane::Processes && !self.tabs[i].board.paused {
                self.tabs[i].send(Control::Processes(true));
            }
            self.edit.values[BAR] = std::mem::take(&mut self.tabs[i].draft);
            self.tab_first = i.saturating_sub(1)
        }
    }
    fn page(&mut self, page: Page) {
        self.switch(None);
        self.selected_host = None;
        self.page = page;
        self.group.clear();
        self.edit.values[SEARCH].clear();
        self.filter.clear();
    }
    fn request_close(&mut self, i: usize) {
        if self.tabs[i].online {
            self.open(Dialog::Close(i))
        } else {
            self.close(i)
        }
    }
    fn close(&mut self, i: usize) {
        let id = self.tabs[i].id;
        self.trust.retain(|q| q.0 != id);
        let next = self.active.map(|v| {
            if v > i || (v == i && v + 1 == self.tabs.len()) {
                v.saturating_sub(1)
            } else {
                v
            }
        });
        self.switch(None);
        self.tabs.remove(i);
        self.tab_first = self.tab_first.min(self.tabs.len().saturating_sub(1));
        self.switch(next.filter(|i| *i < self.tabs.len()))
    }
    fn launch(&mut self, login: Option<Login>) {
        self.seq += 1;
        let host = login.as_ref().map(|l| l.host.clone());
        let title = host
            .as_ref()
            .map(|h| h.name.clone())
            .unwrap_or_else(|| "PowerShell".into());
        let remote = host.is_some();
        let tx = remote::start(self.seq, self.receiver.clone(), login);
        self.tabs.push(Tab {
            id: self.seq,
            host,
            title,
            online: false,
            term: Terminal::new(tx),
            error: String::new(),
            path: ".".into(),
            files: vec![],
            selected: None,
            file_status: String::new(),
            board: Board::default(),
            stats: Stats::default(),
            samples: VecDeque::new(),
            monitor_error: String::new(),
            disk_usage: None,
            scanning: false,
            disk_open: false,
            show_files: remote,
            show_monitor: remote && self.book.monitor,
            show_hidden: true,
            activity: VecDeque::new(),
            history: vec![],
            draft: String::new(),
            start: Instant::now(),
        });
        self.switch(Some(self.tabs.len() - 1))
    }
    fn host(&self, id: u64) -> Option<Host> {
        self.book.hosts.iter().find(|h| h.id == id).cloned()
    }
    fn form(&mut self, h: Host) {
        self.open(Dialog::Host(h.id));
        self.protocol = h.protocol;
        self.fullscreen = h.fullscreen;
        self.key_mode = !h.key.is_empty();
        self.remember = !h.secret.is_empty();
        let pass = String::new();
        let first = if h.address.is_empty() || h.protocol == Protocol::Rdp {
            ADDR
        } else if h.id == 0 {
            USER
        } else {
            PASS
        };
        for (i, value) in [
            h.name,
            h.address,
            h.port.to_string(),
            h.user,
            pass.to_string(),
            h.key,
            h.group,
            h.note,
        ]
        .into_iter()
        .enumerate()
        {
            self.edit.set(i, value)
        }
        self.edit.focus(first)
    }
    fn choose_protocol(&mut self, p: Protocol) {
        if self.protocol == p {
            return;
        }
        if self.edit.values[PORT].is_empty()
            || self.edit.values[PORT] == self.protocol.port().to_string()
        {
            self.edit.set(PORT, p.port().to_string())
        }
        self.protocol = p;
        self.edit.focus(ADDR);
    }
    fn new_host(&mut self) {
        self.form(Host {
            user: "root".into(),
            port: 22,
            group: if self.group.is_empty() {
                "默认".into()
            } else {
                self.group.clone()
            },
            ..Default::default()
        })
    }
    fn connect(&mut self, id: u64) {
        if let Some(h) = self.host(id) {
            if h.protocol == Protocol::Rdp {
                match native::open_desktop(&h) {
                    Ok(()) => {
                        if let Some(x) = self.book.hosts.iter_mut().find(|x| x.id == id) {
                            x.last = now();
                            x.visits = x.visits.saturating_add(1);
                        }
                        self.say("已打开 Windows 远程桌面");
                        self.save()
                    }
                    Err(e) => self.say(format!("无法打开远程桌面 · {e}")),
                }
                return;
            }
            match h.unlock() {
                Ok(secret) if !secret.is_empty() || !h.key.is_empty() => {
                    let pin = self.book.trusted.get(&h.endpoint()).cloned();
                    self.launch(Some(Login {
                        host: h,
                        secret,
                        pin,
                        monitor: self.book.monitor,
                    }))
                }
                _ => self.form(h),
            }
        }
    }
    fn quick(&mut self) {
        let q = self.edit.values[SEARCH].trim();
        let hits = self.visible();
        let explicit = q.contains('@') || q.contains("://");
        if !q.is_empty()
            && let Some(h) = hits
                .iter()
                .find(|h| h.name.eq_ignore_ascii_case(q) || h.target().eq_ignore_ascii_case(q))
                .or_else(|| {
                    if hits.len() == 1 && !explicit {
                        hits.first()
                    } else {
                        None
                    }
                })
        {
            self.connect(h.id);
            return;
        }
        if !q.is_empty() && hits.len() > 1 && !explicit {
            self.say("找到多个结果，请双击目标主机");
            return;
        }
        if q.is_empty() {
            self.new_host();
            return;
        }
        match Host::parse(q) {
            Ok(h) => self.form(h),
            Err(e) => self.say(e.to_string()),
        }
    }
    fn submit_host(&mut self, connect: bool) -> anyhow::Result<()> {
        let Some(Dialog::Host(id)) = self.dialog else {
            return Ok(());
        };
        let v = &self.edit.values;
        let mut h = self.host(id).unwrap_or_default();
        h.address = v[ADDR].trim().into();
        h.protocol = self.protocol;
        let rdp = h.protocol == Protocol::Rdp;
        h.fullscreen = rdp && self.fullscreen;
        h.user = if rdp {
            String::new()
        } else {
            v[USER].trim().into()
        };
        h.port = v[PORT]
            .trim()
            .parse()
            .map_err(|_| anyhow::anyhow!("端口范围为 1–65535"))?;
        h.name = if v[NAME].trim().is_empty() {
            h.address.clone()
        } else {
            v[NAME].trim().into()
        };
        h.group = if v[GROUP].trim().is_empty() {
            "默认".into()
        } else {
            v[GROUP].trim().into()
        };
        h.note = v[NOTE].trim().into();
        h.key = if !rdp && self.key_mode {
            v[KEY].trim().to_string()
        } else {
            String::new()
        };
        h.validate()?;
        if rdp {
            let id = self.book.put(h);
            self.dismiss();
            self.page(Page::All);
            self.save();
            if connect {
                self.connect(id)
            }
            return Ok(());
        }
        anyhow::ensure!(!self.key_mode || !h.key.is_empty(), "请选择私钥");
        let mut secret = Zeroizing::new(v[PASS].clone());
        if self.remember && secret.is_empty() && !h.secret.is_empty() {
            secret = h
                .unlock()
                .map_err(|_| anyhow::anyhow!("连接信息已变更，请重新输入凭据或取消记住凭据"))?;
        }
        h.remember(if self.remember { &secret } else { "" })?;
        h.id = self.book.put(h.clone());
        self.dismiss();
        self.page(Page::All);
        self.save();
        if connect {
            let pin = self.book.trusted.get(&h.endpoint()).cloned();
            self.launch(Some(Login {
                host: h,
                secret,
                pin,
                monitor: self.book.monitor,
            }))
        }
        Ok(())
    }
    fn visible(&self) -> Vec<&Host> {
        self.visible_indices()
            .into_iter()
            .map(|i| &self.book.hosts[i])
            .collect()
    }
    fn visible_indices(&self) -> Vec<usize> {
        let q = self.edit.values[SEARCH].trim().to_lowercase();
        let mut list: Vec<_> = self
            .book
            .hosts
            .iter()
            .enumerate()
            .filter(|(_, h)| {
                (self.group.is_empty() || self.group == h.group)
                    && (self.page != Page::Stars || h.favorite)
                    && (self.page != Page::Recent || h.last != 0)
                    && (q.is_empty()
                        || [&h.name, &h.group, &h.address, &h.user, &h.note, &h.target()]
                            .iter()
                            .any(|x| x.to_lowercase().contains(&q)))
            })
            .map(|(i, _)| i)
            .collect();
        list.sort_by_key(|&i| {
            let h = &self.book.hosts[i];
            std::cmp::Reverse((self.page != Page::Recent && h.favorite, h.last, h.id))
        });
        list
    }
    fn run_bar(&mut self) {
        let Some(i) = self.active else { return };
        let cmd = std::mem::take(&mut self.edit.values[BAR]);
        if cmd.trim().is_empty() {
            return;
        }
        let t = &mut self.tabs[i];
        if t.history.last() != Some(&cmd) {
            t.history.push(cmd.clone());
            if t.history.len() > 100 {
                t.history.remove(0);
            }
        }
        t.term.input(format!("{cmd}\r").into_bytes());
        self.history_at = 0;
        self.edit.focus(BAR);
    }
    fn complete(&mut self) {
        if let Some(i) = self.active {
            let q = &self.edit.values[BAR];
            if let Some(found) = self.tabs[i]
                .history
                .iter()
                .rev()
                .chain(self.book.snippets.iter().map(|x| &x.1))
                .find(|s| s.starts_with(q) && *s != q)
            {
                self.edit.set(BAR, found.clone());
                self.edit.focus(BAR);
            }
        }
    }
    fn theme(&mut self, i: usize) {
        self.book.theme = i % 3;
        self.save()
    }
    fn accent(&self) -> u32 {
        [0x71ebcb, 0x7bd9ff, 0xc4a1ff][self.book.theme]
    }
}
fn main() {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(4)
        .enable_all()
        .build()
        .unwrap();
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--mcp")) {
        rt.block_on(mcp::serve());
        rt.shutdown_timeout(Duration::from_millis(300));
        return;
    }
    let _guard = rt.enter();
    Application::new().run(|cx: &mut App| {
        let screen = cx
            .primary_display()
            .map(|d| d.bounds().size)
            .unwrap_or(size(px(1440.), px(880.)));
        let bounds = Bounds::centered(
            None,
            size(
                px(1360.).min(screen.width - px(42.)),
                px(860.).min(screen.height - px(80.)),
            ),
            cx,
        );
        cx.on_window_closed(|cx| {
            if cx.windows().is_empty() {
                cx.quit()
            }
        })
        .detach();
        cx.open_window(
            WindowOptions {
                titlebar: Some(TitlebarOptions {
                    title: Some("PX Shell".into()),
                    appears_transparent: true,
                    ..Default::default()
                }),
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(930.), px(620.))),
                app_id: Some("PX.Shell".into()),
                ..Default::default()
            },
            |w, cx| {
                let desk = cx.new(|cx| Desk::new(w, cx));
                let weak = desk.downgrade();
                w.on_window_should_close(cx, move |_, cx| {
                    weak.update(cx, |d, cx| {
                        if d.tabs.iter().any(|t| t.online) {
                            if d.dialog.is_none() {
                                d.open(Dialog::Quit);
                                cx.notify()
                            }
                            false
                        } else {
                            true
                        }
                    })
                    .unwrap_or(true)
                });
                desk
            },
        )
        .unwrap();
        cx.activate(true);
    });
    drop(_guard);
    rt.shutdown_timeout(Duration::from_millis(300));
}
