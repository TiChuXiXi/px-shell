use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use zeroize::Zeroizing;

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
pub fn folder() -> PathBuf {
    std::env::var_os("PX_SHELL_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("PX Shell")
        })
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Protocol {
    #[default]
    Ssh,
    Rdp,
}
impl Protocol {
    pub fn port(self) -> u16 {
        match self {
            Self::Ssh => 22,
            Self::Rdp => 3389,
        }
    }
}
#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Host {
    pub protocol: Protocol,
    pub fullscreen: bool,
    pub id: u64,
    pub name: String,
    pub group: String,
    pub address: String,
    pub port: u16,
    pub user: String,
    pub key: String,
    pub note: String,
    pub favorite: bool,
    pub agent: bool,
    pub last: u64,
    pub visits: u64,
    pub secret: Vec<u8>,
}
impl Host {
    pub fn agent_ready(&self, book: &Book) -> bool {
        self.protocol == Protocol::Ssh
            && self.id != 0
            && self.validate().is_ok()
            && (!self.key.is_empty() || !self.secret.is_empty())
            && book
                .trusted
                .get(&self.endpoint())
                .is_some_and(|s| !s.is_empty())
    }
    pub fn endpoint(&self) -> String {
        format!("[{}]:{}", self.address.to_lowercase(), self.port)
    }
    pub fn socket(&self) -> String {
        if self.address.contains(':') {
            format!("[{}]:{}", self.address, self.port)
        } else {
            format!("{}:{}", self.address, self.port)
        }
    }
    pub fn target(&self) -> String {
        match self.protocol {
            Protocol::Ssh => format!("{}@{}", self.user, self.socket()),
            Protocol::Rdp => format!("rdp://{}", self.socket()),
        }
    }
    pub fn validate(&self) -> Result<()> {
        ensure!(
            !self.address.is_empty()
                && !self.address.contains(['/', '@', '\\', '[', ']'])
                && !self.address.contains(char::is_whitespace),
            "请填写主机名或 IP 地址"
        );
        if self.protocol == Protocol::Rdp {
            ensure!(
                self.user.is_empty() && self.secret.is_empty() && self.key.is_empty(),
                "远程桌面凭据由 Windows 管理"
            );
            ensure!(
                self.address.parse::<std::net::IpAddr>().is_ok()
                    || self
                        .address
                        .chars()
                        .all(|c| c.is_alphanumeric() || matches!(c, '.' | '-' | '_')),
                "无效的远程桌面地址"
            );
        } else {
            ensure!(
                !self.user.is_empty() && !self.user.contains(char::is_control),
                "请填写登录用户名"
            );
        }
        ensure!(self.port > 0, "端口范围为 1–65535");
        Ok(())
    }
    pub fn parse(text: &str) -> Result<Self> {
        let raw = text.trim().trim_end_matches('/');
        let (protocol, user, addr) = if let Some(addr) = raw.strip_prefix("rdp://") {
            (Protocol::Rdp, "", addr)
        } else {
            let s = raw.strip_prefix("ssh://").unwrap_or(raw);
            let (user, addr) = s.rsplit_once('@').unwrap_or(("root", s));
            (Protocol::Ssh, user, addr)
        };
        let (addr, port) = if let Some(ip) = addr.strip_prefix('[') {
            let (ip, rest) = ip.split_once(']').context("IPv6 地址缺少 ]")?;
            (
                ip,
                if rest.is_empty() {
                    protocol.port()
                } else {
                    rest.strip_prefix(':').context("地址格式错误")?.parse()?
                },
            )
        } else if addr.matches(':').count() == 1 {
            let (ip, p) = addr.split_once(':').unwrap();
            (ip, p.parse().context("端口格式错误")?)
        } else {
            (addr, protocol.port())
        };
        let h = Self {
            protocol,
            address: addr.into(),
            port,
            user: user.into(),
            name: addr.into(),
            group: "默认".into(),
            ..Default::default()
        };
        h.validate()?;
        Ok(h)
    }
    fn entropy(&self) -> String {
        format!("px-shell/v1/{}/{}", self.target(), self.key)
    }
    pub fn remember(&mut self, password: &str) -> Result<()> {
        self.secret = if password.is_empty() {
            vec![]
        } else {
            protect(password.as_bytes(), &self.entropy(), true)?
        };
        Ok(())
    }
    pub fn unlock(&self) -> Result<Zeroizing<String>> {
        if self.secret.is_empty() {
            return Ok(Zeroizing::default());
        }
        let data = protect(&self.secret, &self.entropy(), false)
            .context("无法从 Windows 解锁凭据，请重新输入")?;
        Ok(Zeroizing::new(String::from_utf8(data)?))
    }
}

// Use the current Windows user's DPAPI key. The connection identity is additional entropy.
#[repr(C)]
struct Blob {
    len: u32,
    ptr: *mut u8,
}
impl Blob {
    fn from(s: &[u8]) -> Self {
        Self {
            len: s.len() as u32,
            ptr: s.as_ptr().cast_mut(),
        }
    }
}
#[link(name = "crypt32")]
unsafe extern "system" {
    fn CryptProtectData(
        a: *const Blob,
        b: usize,
        c: *const Blob,
        d: usize,
        e: usize,
        f: u32,
        g: *mut Blob,
    ) -> i32;
    fn CryptUnprotectData(
        a: *const Blob,
        b: usize,
        c: *const Blob,
        d: usize,
        e: usize,
        f: u32,
        g: *mut Blob,
    ) -> i32;
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn LocalFree(p: *mut u8) -> *mut u8;
}
fn protect(input: &[u8], binding: &str, encrypt: bool) -> Result<Vec<u8>> {
    let mut out = Blob {
        len: 0,
        ptr: std::ptr::null_mut(),
    };
    let proc = if encrypt {
        CryptProtectData
    } else {
        CryptUnprotectData
    };
    // SAFETY: DPAPI borrows both non-empty input slices for this call and returns a
    // LocalAlloc buffer of exactly out.len bytes on success. Free it once copied.
    unsafe {
        if proc(
            &Blob::from(input),
            0,
            &Blob::from(binding.as_bytes()),
            0,
            0,
            1,
            &mut out,
        ) == 0
        {
            return Err(std::io::Error::last_os_error().into());
        }
        ensure!(!out.ptr.is_null(), "DPAPI 未返回数据");
        let slice = std::slice::from_raw_parts_mut(out.ptr, out.len as usize);
        let data = slice.to_vec();
        zeroize::Zeroize::zeroize(slice);
        LocalFree(out.ptr);
        Ok(data)
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Book {
    pub hosts: Vec<Host>,
    pub groups: std::collections::BTreeSet<String>,
    pub trusted: BTreeMap<String, String>,
    pub snippets: Vec<(String, String)>,
    pub theme: usize,
    pub font: u8,
    pub monitor: bool,
    pub motion: bool,
    pub next_id: u64,
}
impl Default for Book {
    fn default() -> Self {
        Self {
            hosts: vec![],
            groups: Default::default(),
            trusted: BTreeMap::new(),
            snippets: [
                ("系统概况", "uname -a && uptime"),
                ("磁盘空间", "df -h"),
                ("内存分布", "free -h"),
                (
                    "进程占用",
                    "ps -eo pid,user,comm,%cpu,%mem --sort=-%cpu | head -15",
                ),
                ("目录大小", "du -sh ./* | sort -h | tail"),
                ("容器状态", "docker ps"),
                ("系统日志", "journalctl -n 60 --no-pager"),
            ]
            .map(|(a, b)| (a.into(), b.into()))
            .into(),
            theme: 0,
            font: 16,
            monitor: true,
            motion: true,
            next_id: 1,
        }
    }
}
impl Book {
    pub fn load() -> Result<Self> {
        let path = folder().join("book.json");
        if !path.try_exists()? {
            return Ok(Self::default());
        }
        let mut book: Self = serde_json::from_slice(&fs::read(path)?)?;
        let highest = book.hosts.iter().map(|h| h.id).max().unwrap_or(0);
        book.next_id = book
            .next_id
            .max(highest.checked_add(1).context("主机编号超出范围")?);
        for h in &mut book.hosts {
            if h.group.is_empty() {
                h.group = "默认".into()
            }
            book.groups.insert(h.group.clone());
        }
        book.theme %= 3;
        book.font = book.font.clamp(12, 24);
        Ok(book)
    }
    pub fn save(&self) -> Result<()> {
        let dir = folder();
        fs::create_dir_all(&dir)?;
        let tmp = dir.join(format!("book.{}.tmp", std::process::id()));
        fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        fs::rename(tmp, dir.join("book.json"))?;
        Ok(())
    }
    pub fn group_counts(&self) -> BTreeMap<String, usize> {
        let mut map: BTreeMap<_, _> = self.groups.iter().map(|g| (g.clone(), 0)).collect();
        map.insert("默认".to_string(), 0);
        for h in &self.hosts {
            *map.entry(h.group.clone()).or_default() += 1;
        }
        map
    }
    pub fn change_group(&mut self, old: Option<&str>, new: Option<&str>) -> Result<()> {
        let groups = self.group_counts();
        if let Some(from) = old {
            ensure!(
                from != "默认" && groups.contains_key(from),
                "不能更改默认分组或不存在的分组"
            );
        }
        if let Some(to) = new {
            ensure!(
                !to.trim().is_empty() && !to.contains(char::is_control),
                "请输入有效的分组名称"
            );
            ensure!(Some(to) == old || !groups.contains_key(to), "该分组已存在");
        }
        if let Some(from) = old {
            self.groups.remove(from);
            for h in self.hosts.iter_mut().filter(|h| h.group == from) {
                h.group = new.unwrap_or("默认").into()
            }
        }
        if let Some(to) = new {
            self.groups.insert(to.into());
        }
        Ok(())
    }
    pub fn put(&mut self, mut h: Host) -> u64 {
        self.groups.insert(h.group.clone());
        if h.id == 0 {
            // A duplicate or an import never inherits permission from the original.
            h.agent = false;
            h.id = self.next_id;
            self.next_id += 1;
            let id = h.id;
            self.hosts.push(h);
            return id;
        }
        let id = h.id;
        if let Some(old) = self.hosts.iter_mut().find(|x| x.id == id) {
            if old.target() != h.target()
                || old.key != h.key
                || (h.key.is_empty() && h.secret.is_empty())
            {
                h.agent = false;
            }
            *old = h
        } else {
            self.hosts.push(h)
        }
        id
    }
    pub fn read_import(path: &Path) -> Result<Vec<Host>> {
        let mut list = vec![];
        if path.is_dir() {
            read_final(path, path, 0, &mut list)?
        } else {
            ensure!(
                fs::metadata(path)?.len() <= 16 * 1024 * 1024,
                "请选择 OpenSSH config 文本文件"
            );
            let data = fs::read_to_string(path)?;
            let mut item = None::<Host>;
            for line in data
                .trim_start_matches('\u{feff}')
                .lines()
                .chain(["Host *"])
            {
                let line = line.split('#').next().unwrap().trim();
                let Some((key, val)) = line.split_once([' ', '\t', '=']) else {
                    continue;
                };
                let val = val.trim_start_matches([' ', '=', '\t']).trim_matches('"');
                match key.to_ascii_lowercase().as_str() {
                    "host" | "match" => {
                        if let Some(h) = item.take() {
                            list.push(h)
                        }
                        if key.eq_ignore_ascii_case("host") && !val.contains(['*', '?', '!', ' ']) {
                            item = Host::parse(val).ok().map(|mut h| {
                                h.group = "OpenSSH".into();
                                h.user = std::env::var("USERNAME").unwrap_or_default();
                                h
                            });
                        }
                    }
                    key => {
                        if let Some(ref mut h) = item {
                            match key {
                                "hostname" => h.address = val.to_owned(),
                                "user" => h.user = val.to_owned(),
                                "port" => h.port = val.parse().unwrap_or(0),
                                "identityfile" => {
                                    h.key = val.replacen(
                                        "~/",
                                        &format!(
                                            "{}/",
                                            std::env::var("USERPROFILE").unwrap_or_default()
                                        ),
                                        1,
                                    )
                                }
                                _ => {}
                            }
                        }
                    }
                }
            }
        }
        Ok(list)
    }
    pub fn merge(&mut self, list: Vec<Host>) -> usize {
        let mut existing: std::collections::HashSet<_> =
            self.hosts.iter().map(Host::target).collect();
        let before = self.hosts.len();
        for h in list {
            if h.validate().is_ok() && existing.insert(h.target()) {
                self.put(h);
            }
        }
        self.hosts.len() - before
    }
}
fn read_final(root: &Path, path: &Path, depth: usize, out: &mut Vec<Host>) -> Result<()> {
    if depth > 10 {
        bail!("目录过大，请选择 FinalShell 的 conn 文件夹")
    }
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_symlink() {
            continue;
        }
        if kind.is_dir() {
            read_final(root, &entry.path(), depth + 1, out)?;
            continue;
        }
        if !entry
            .file_name()
            .to_string_lossy()
            .ends_with("_connect_config.json")
            || entry.metadata()?.len() > 2_000_000
        {
            continue;
        }
        let data = fs::read(entry.path())?;
        let Ok(doc) = serde_json::from_slice::<serde_json::Value>(
            data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&data),
        ) else {
            continue;
        };
        let kind = ["conection_type", "connection_type", "type"]
            .iter()
            .find_map(|key| doc[*key].as_i64());
        if kind.is_some_and(|x| x != 100 && x != 0)
            || doc["delete_time"].as_i64().is_some_and(|x| x > 0)
        {
            continue;
        }
        let get = |key: &str| doc[key].as_str().unwrap_or("").trim().to_owned();
        let mut h = Host {
            address: get("host"),
            name: get("name").replace(['\n', '\r'], " "),
            note: get("description").replace(['\n', '\r'], " "),
            port: doc["port"]
                .as_u64()
                .and_then(|v| v.try_into().ok())
                .or_else(|| get("port").parse().ok())
                .unwrap_or(22),
            user: get("user_name"),
            group: path.strip_prefix(root)?.to_string_lossy().to_string(),
            ..Default::default()
        };
        if h.user.is_empty() {
            h.user = "root".into()
        }
        if h.name.is_empty() {
            h.name = h.address.clone()
        }
        if h.group.is_empty() {
            h.group = "FinalShell".into()
        }
        ensure!(out.len() < 10000, "目录过大，请分批导入主机");
        out.push(h);
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn agent_access_is_opt_in_and_bound_to_the_target() {
        let mut book = Book::default();
        let mut host = Host::parse("pilot@localhost").unwrap();
        host.key = "test-key".into();
        host.agent = true;
        book.put(host);
        assert!(!book.hosts[0].agent);
        assert!(!book.hosts[0].agent_ready(&book));
        book.trusted.insert(book.hosts[0].endpoint(), "pin".into());
        assert!(book.hosts[0].agent_ready(&book));
        book.hosts[0].agent = true;
        let mut changed = book.hosts[0].clone();
        changed.name = "new name".into();
        book.put(changed.clone());
        assert!(book.hosts[0].agent);
        changed.port += 1;
        book.put(changed);
        assert!(!book.hosts[0].agent);
        let old: Host = serde_json::from_str(r#"{"address":"old"}"#).unwrap();
        assert!(!old.agent);
    }
    #[test]
    fn endpoints() {
        assert_eq!(
            Host::parse("ssh://dev@[::1]:2200").unwrap().target(),
            "dev@[::1]:2200"
        );
        assert!(Host::parse("example.org:0").is_err());
        assert!(Host::parse("a@").is_err());
    }
    #[test]
    fn desktop_and_legacy_profiles() {
        let legacy: Host =
            serde_json::from_str(r#"{"address":"host","port":22,"user":"dev"}"#).unwrap();
        assert_eq!(legacy.target(), "dev@host:22");
        let mut profile = Host::parse("rdp://office.test").unwrap();
        profile.fullscreen = true;
        let saved = serde_json::to_vec(&profile).unwrap();
        let restored: Host = serde_json::from_slice(&saved).unwrap();
        assert!(restored.fullscreen);
        assert_eq!(restored.protocol, Protocol::Rdp);
        assert!(restored.secret.is_empty() && restored.key.is_empty());
        assert_eq!(
            Host::parse("rdp://office.test").unwrap().target(),
            "rdp://office.test:3389"
        );
        assert_eq!(
            Host::parse("rdp://[::1]:3391").unwrap().target(),
            "rdp://[::1]:3391"
        );
        for bad in [
            "rdp://user@host",
            "rdp://host /f",
            "rdp://host:0",
            "rdp://a:12:34",
            "rdp://test\\file",
        ] {
            assert!(Host::parse(bad).is_err(), "{bad}");
        }
    }
    #[test]
    fn dpapi() {
        let mut h = Host::parse("test@example.org").unwrap();
        h.remember("a test phrase").unwrap();
        assert_eq!(h.unlock().unwrap().as_str(), "a test phrase");
        assert!(!serde_json::to_string(&h).unwrap().contains("a test phrase"));
        h.address = "other".into();
        assert!(h.unlock().is_err());
    }
    #[test]
    fn large_import_skips_duplicate_and_invalid_records() {
        let mut book = Book::default();
        let list: Vec<_> = (0..10000)
            .map(|n| Host::parse(&format!("demo@host-{n}")).unwrap())
            .collect();
        assert_eq!(book.merge(list.clone()), 10000);
        assert_eq!(book.merge(list), 0);
        assert_eq!(book.merge(vec![Host::default()]), 0);
        assert_eq!(book.hosts[9999].id, 10000);
    }
    #[test]
    fn group_lifecycle_preserves_profiles() {
        let mut b = Book::default();
        b.change_group(None, Some("运维")).unwrap();
        let mut b: Book = serde_json::from_slice(&serde_json::to_vec(&b).unwrap()).unwrap();
        assert_eq!(b.group_counts()["运维"], 0);
        for host in ["dev@localhost", "rdp://office"] {
            let mut h = Host::parse(host).unwrap();
            h.group = "运维".into();
            b.put(h);
        }
        assert!(b.change_group(Some("运维"), Some("默认")).is_err());
        b.change_group(Some("运维"), Some("实验室")).unwrap();
        assert_eq!(b.group_counts()["实验室"], 2);
        b.change_group(Some("实验室"), None).unwrap();
        assert_eq!(b.group_counts()["默认"], 2);
        assert!(!b.group_counts().contains_key("实验室"));
        assert!(b.change_group(Some("默认"), None).is_err());
    }
    #[test]
    fn migration() {
        let temp = std::env::temp_dir().join(format!("px-import-{}", std::process::id()));
        fs::create_dir_all(&temp).unwrap();
        let path = temp.join("test_connect_config.json");
        fs::write(&path,r#"{"name":"a","host":"demo.test","type":100,"port":222,"user_name":"demo","password":"never-import"}"#).unwrap();
        let original = fs::read(&path).unwrap();
        fs::write(&path, [b"\xef\xbb\xbf".as_slice(), &original].concat()).unwrap();
        let other = temp.join("other_connect_config.json");
        fs::write(
            &other,
            r#"{"host":"remote-desktop.test","conection_type":101}"#,
        )
        .unwrap();
        let mut b = Book::default();
        assert_eq!(b.merge(Book::read_import(&temp).unwrap()), 1);
        assert_eq!(b.merge(Book::read_import(&temp).unwrap()), 0);
        assert_eq!(b.hosts[0].target(), "demo@demo.test:222");
        assert!(b.hosts[0].secret.is_empty());
        fs::remove_file(path).unwrap();
        fs::remove_file(other).unwrap();
        fs::remove_dir(temp).unwrap();
    }
}
