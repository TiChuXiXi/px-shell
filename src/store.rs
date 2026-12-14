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

#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Host {
    pub id: u64,
    pub name: String,
    pub group: String,
    pub address: String,
    pub port: u16,
    pub user: String,
    pub key: String,
    pub note: String,
    pub favorite: bool,
    pub last: u64,
    pub visits: u64,
    pub secret: Vec<u8>,
}
impl Host {
    pub fn endpoint(&self) -> String {
        format!("[{}]:{}", self.address.to_lowercase(), self.port)
    }
    pub fn target(&self) -> String {
        format!(
            "{}@{}:{}",
            self.user,
            if self.address.contains(':') {
                format!("[{}]", self.address)
            } else {
                self.address.clone()
            },
            self.port
        )
    }
    pub fn validate(&self) -> Result<()> {
        ensure!(
            !self.address.is_empty()
                && !self.address.contains(['/', '@', '\\', '[', ']'])
                && !self.address.contains(char::is_whitespace),
            "请填写主机名或 IP 地址"
        );
        ensure!(
            !self.user.is_empty() && !self.user.contains(char::is_control),
            "请填写登录用户名"
        );
        ensure!(self.port > 0, "端口范围为 1–65535");
        Ok(())
    }
    pub fn parse(text: &str) -> Result<Self> {
        let s = text
            .trim()
            .trim_start_matches("ssh://")
            .trim_end_matches('/');
        let (user, addr) = s.rsplit_once('@').unwrap_or(("root", s));
        let (addr, port) = if let Some(ip) = addr.strip_prefix('[') {
            let (ip, rest) = ip.split_once(']').context("IPv6 地址缺少 ]")?;
            (
                ip,
                if rest.is_empty() {
                    22
                } else {
                    rest.strip_prefix(':').context("地址格式错误")?.parse()?
                },
            )
        } else if addr.matches(':').count() == 1 {
            let (ip, p) = addr.split_once(':').unwrap();
            (ip, p.parse().context("端口格式错误")?)
        } else {
            (addr, 22)
        };
        let h = Self {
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
    pub fn put(&mut self, mut h: Host) -> u64 {
        if h.id == 0 {
            h.id = self.next_id;
            self.next_id += 1
        }
        let id = h.id;
        if let Some(old) = self.hosts.iter_mut().find(|x| x.id == id) {
            *old = h
        } else {
            self.hosts.push(h)
        }
        id
    }
    pub fn import(&mut self, path: &Path) -> Result<usize> {
        let mut list = vec![];
        if path.is_dir() {
            read_final(path, path, 0, &mut list)?
        } else {
            let data = fs::read_to_string(path)?;
            let mut item = None::<Host>;
            for line in data.lines().chain(["Host *"]) {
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
        let before = self.hosts.len();
        for h in list {
            if h.validate().is_ok() && !self.hosts.iter().any(|x| x.target() == h.target()) {
                self.put(h);
            }
        }
        Ok(self.hosts.len() - before)
    }
}
fn read_final(root: &Path, path: &Path, depth: usize, out: &mut Vec<Host>) -> Result<()> {
    if depth > 10 || out.len() > 10000 {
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
        let Ok(doc) = serde_json::from_slice::<serde_json::Value>(&fs::read(entry.path())?) else {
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
            name: get("name"),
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
        out.push(h);
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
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
    fn dpapi() {
        let mut h = Host::parse("test@example.org").unwrap();
        h.remember("a test phrase").unwrap();
        assert_eq!(h.unlock().unwrap().as_str(), "a test phrase");
        assert!(!serde_json::to_string(&h).unwrap().contains("a test phrase"));
        h.address = "other".into();
        assert!(h.unlock().is_err());
    }
    #[test]
    fn migration() {
        let temp = std::env::temp_dir().join(format!("px-import-{}", std::process::id()));
        fs::create_dir_all(&temp).unwrap();
        let path = temp.join("test_connect_config.json");
        fs::write(&path,r#"{"name":"a","host":"demo.test","type":100,"port":222,"user_name":"demo","password":"never-import"}"#).unwrap();
        let other = temp.join("other_connect_config.json");
        fs::write(
            &other,
            r#"{"host":"remote-desktop.test","conection_type":101}"#,
        )
        .unwrap();
        let mut b = Book::default();
        assert_eq!(b.import(&temp).unwrap(), 1);
        assert_eq!(b.import(&temp).unwrap(), 0);
        assert_eq!(b.hosts[0].target(), "demo@demo.test:222");
        assert!(b.hosts[0].secret.is_empty());
        fs::remove_file(path).unwrap();
        fs::remove_file(other).unwrap();
        fs::remove_dir(temp).unwrap();
    }
}
