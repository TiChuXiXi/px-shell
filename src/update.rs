use super::*;
use anyhow::{Context as _, Result, ensure};
use semver::Version;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Write},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};
use view::*;

const VERSION: &str = env!("CARGO_PKG_VERSION");
const LIMIT: usize = 64 * 1024 * 1024;
#[derive(Clone, Debug)]
pub struct Package {
    version: Version,
    sha256: String,
}
#[derive(Default)]
pub enum Update {
    #[default]
    Idle,
    Checking,
    Available(Package),
    Downloading,
    Ready(Package),
    Note(String),
    Failed(String),
}
// The public release manifest is also available when the unauthenticated
// API is rate-limited. Only use a version number and digest from it.
fn package(raw: &[u8], current: &str) -> Result<Option<Package>> {
    let text = std::str::from_utf8(raw)?;
    let records = || {
        text.lines().filter_map(|line| {
            let (hash, name) = line.split_once("  ")?;
            Some((hash, name))
        })
    };
    let mut tags = records().filter_map(|(_, file)| {
        file.strip_prefix("PX-Shell-v")?
            .strip_suffix("-Windows-x64.zip")
    });
    let version = Version::parse(tags.next().context("缺少 Windows 版本号")?)?;
    ensure!(
        tags.next().is_none() && version.pre.is_empty() && version.build.is_empty(),
        "仅支持正式版清单"
    );
    if version <= Version::parse(current)? {
        return Ok(None);
    }
    let key = format!("PX-Shell-v{version}-Windows-x64-Setup.exe");
    let mut hashes = records().filter_map(|(hash, name)| (name == key).then_some(hash));
    let hash = hashes.next().context("新版安装包尚未就绪")?;
    ensure!(
        hashes.next().is_none() && hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()),
        "安装包校验值无效"
    );
    Ok(Some(Package {
        version,
        sha256: hash.to_ascii_lowercase(),
    }))
}
fn cache() -> Result<PathBuf> {
    if std::env::var_os("PX_SHELL_HOME").is_some() {
        return Ok(store::folder().join("updates"));
    }
    Ok(
        PathBuf::from(std::env::var_os("LOCALAPPDATA").context("缺少本地应用目录")?)
            .join("PX Shell")
            .join("updates"),
    )
}
fn check() -> Result<Update> {
    let manifest = https(
        "/TiChuXiXi/px-shell/releases/latest/download/SHA256SUMS.txt",
        65536,
    )?;
    Ok(match package(&manifest, VERSION)? {
        Some(p) => Update::Available(p),
        None => Update::Note("没有更新的正式版".into()),
    })
}
fn download(p: Package) -> Result<Update> {
    // Build the path locally from a stable, strictly parsed version.
    let v = &p.version;
    let bytes = https(
        &format!("/TiChuXiXi/px-shell/releases/download/v{v}/PX-Shell-v{v}-Windows-x64-Setup.exe"),
        LIMIT,
    )?;
    stage(&p, &bytes, &cache()?)?;
    Ok(Update::Ready(p))
}
const INSTALLER: &str = "PX-Shell-Setup.exe";
fn stage(p: &Package, bytes: &[u8], folder: &Path) -> Result<()> {
    ensure!(
        (1..=LIMIT).contains(&bytes.len()) && format!("{:x}", Sha256::digest(bytes)) == p.sha256,
        "下载校验失败，已放弃此安装包"
    );
    fs::create_dir_all(folder)?;
    let mut f = tempfile::NamedTempFile::new_in(folder)?;
    f.write_all(bytes)?;
    f.as_file().sync_all()?;
    f.persist(folder.join(INSTALLER))?;
    Ok(())
}
fn locked_package(p: &Package, path: &Path) -> Result<fs::File> {
    let mut f = fs::OpenOptions::new().read(true).share_mode(1).open(path)?;
    ensure!(
        (1..=LIMIT as u64).contains(&f.metadata()?.len()),
        "安装包大小不符"
    );
    let mut hash = Sha256::new();
    io::copy(&mut f, &mut hash)?;
    ensure!(
        format!("{:x}", hash.finalize()) == p.sha256,
        "安装包已变化，请重新下载"
    );
    Ok(f)
}
fn install(p: &Package) -> Result<()> {
    let path = cache()?.join(INSTALLER);
    let _locked = locked_package(p, &path)?;
    std::process::Command::new(&path).spawn()?;
    Ok(())
}

impl Desk {
    fn fetch_update(&mut self, cx: &mut Cx, package: Option<Package>) {
        if matches!(self.update, Update::Checking | Update::Downloading) {
            return;
        }
        self.update = if package.is_some() {
            Update::Downloading
        } else {
            Update::Checking
        };
        cx.spawn(async move |weak, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    if let Some(p) = package {
                        download(p)
                    } else {
                        check()
                    }
                })
                .await;
            let _ = weak.update(cx, |d, cx| {
                d.update = result.unwrap_or_else(|e| Update::Failed(format!("{e:#}")));
                cx.notify();
            });
        })
        .detach();
    }
    pub fn updates(&self, cx: &Cx) -> Div {
        let (status, c) = match &self.update {
            Update::Idle => ("手动检查 GitHub 正式版，安装后沿用当前主机簿".into(), SUB),
            Update::Note(s) => (s.clone(), MINT),
            Update::Checking => ("正在检查 GitHub 正式版…".into(), SUB),
            Update::Available(p) => (format!("可更新至 v{} · 安装版", p.version), GOLD),
            Update::Downloading => ("正在下载安装包并校验 SHA-256…".into(), SUB),
            Update::Ready(p) => (format!("v{} 校验通过，请先关闭会话再安装", p.version), MINT),
            Update::Failed(e) => (format!("更新失败 · {e}"), RED),
        };
        let mut controls = row()
            .gap(px(10.))
            .child(title(format!("PX Shell   v{VERSION}")))
            .child(label(status, c, 13.).flex_1().truncate());
        controls = match &self.update {
            Update::Checking | Update::Downloading => controls,
            Update::Available(p) => {
                let p = p.clone();
                controls.child(btn("下载安装包", GOLD, cx, move |d, _, cx| {
                    d.fetch_update(cx, Some(p.clone()))
                }))
            }
            Update::Ready(_) => controls.child(btn("退出并安装", MINT, cx, |d, _, cx| {
                if !d.tabs.is_empty() {
                    d.say("请先关闭所有会话，避免中断连接和传输");
                    return;
                }
                if let Update::Ready(p) = &d.update {
                    match install(p) {
                        Ok(()) => cx.quit(),
                        Err(e) => d.update = Update::Failed(e.to_string()),
                    }
                }
            })),
            _ => controls.child(btn("检查更新", self.accent(), cx, |d, _, cx| {
                d.fetch_update(cx, None)
            })),
        };
        panel()
            .flex_shrink_0()
            .p(px(17.))
            .gap(px(10.))
            .child(controls)
            .when(
                !matches!(self.update, Update::Downloading | Update::Checking),
                |s| {
                    let Some(file) = cache().ok().map(|p| p.join(INSTALLER)) else {
                        return s;
                    };
                    let Ok(meta) = file.metadata() else {
                        return s;
                    };
                    s.child(
                        row()
                            .child(label(
                                format!("更新缓存   {}", remote::human(meta.len())),
                                SUB,
                                13.,
                            ))
                            .child(space())
                            .child(text_btn("清理安装包", GOLD, cx, move |d, _, _| {
                                match fs::remove_file(&file) {
                                    Ok(()) => d.update = Update::Idle,
                                    Err(e) => d.say(format!("清理失败 · {e}")),
                                }
                            })),
                    )
                },
            )
    }
}

// Synchronous, bounded WinHTTP requests run on the background executor.
fn https(path: &str, limit: usize) -> Result<Vec<u8>> {
    use std::ptr::{null, null_mut};
    use windows_sys::{Win32::Networking::WinHttp::*, core::w};
    struct Handle(*mut std::ffi::c_void);
    impl Handle {
        fn new(ptr: *mut std::ffi::c_void) -> io::Result<Self> {
            if ptr.is_null() {
                Err(io::Error::last_os_error())
            } else {
                Ok(Self(ptr))
            }
        }
    }
    impl Drop for Handle {
        fn drop(&mut self) {
            // SAFETY: Each non-null WinHTTP handle has one owner.
            unsafe {
                WinHttpCloseHandle(self.0);
            }
        }
    }
    fn ok(n: i32) -> io::Result<()> {
        if n == 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    }
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<_>>();
    let host = wide("github.com");
    let path = wide(path);
    // SAFETY: The UTF-16 arguments live across all synchronous calls. Body
    // and status buffers are writable and have the specified byte lengths.
    unsafe {
        let session = Handle::new(WinHttpOpen(
            w!("PX-Shell-Updater"),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ))?;
        ok(WinHttpSetTimeouts(session.0, 10000, 10000, 15000, 30000))?;
        let connection = Handle::new(WinHttpConnect(session.0, host.as_ptr(), 443, 0))?;
        let r = Handle::new(WinHttpOpenRequest(
            connection.0,
            w!("GET"),
            path.as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        ok(WinHttpSendRequest(r.0, null(), 0, null(), 0, 0, 0))?;
        ok(WinHttpReceiveResponse(r.0, null_mut()))?;
        let mut status = 0u32;
        let mut len = 4;
        ok(WinHttpQueryHeaders(
            r.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            (&mut status as *mut u32).cast(),
            &mut len,
            null_mut(),
        ))?;
        ensure!(status == 200, "GitHub HTTP {status}");
        let mut bytes = Vec::new();
        let mut tmp = vec![0u8; 65536];
        loop {
            let mut n = 0;
            ok(WinHttpReadData(
                r.0,
                tmp.as_mut_ptr().cast(),
                tmp.len() as u32,
                &mut n,
            ))?;
            if n == 0 {
                break;
            }
            ensure!(bytes.len() + n as usize <= limit, "下载超过大小限制");
            bytes.extend_from_slice(&tmp[..n as usize]);
        }
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[::core::prelude::v1::test]
    fn update_verifies_release_and_staged_file() {
        let dir = tempfile::tempdir().unwrap();
        let hash = format!("{:x}", Sha256::digest(b"abc"));
        let raw = format!(
            "{hash}  PX-Shell-v0.10.0-Windows-x64.zip\r\n{hash}  PX-Shell-v0.10.0-Windows-x64-Setup.exe\r\n"
        );
        let p = package(raw.as_bytes(), "0.9.9").unwrap().unwrap();
        assert!(package(raw.as_bytes(), "0.10.0").unwrap().is_none());
        for invalid in [
            raw.replace("0.10.0", "0.11.0-beta"),
            raw.replace("Setup", "Other"),
            raw.replace(&hash, "wrong"),
            raw.repeat(2),
        ] {
            assert!(package(invalid.as_bytes(), "0.9.9").is_err());
        }
        let path = dir.path().join(INSTALLER);
        assert!(stage(&p, b"abd", dir.path()).is_err());
        assert!(!path.exists());
        stage(&p, b"abc", dir.path()).unwrap();
        assert!(locked_package(&p, &path).is_ok());
        fs::write(&path, b"abd").unwrap();
        assert!(locked_package(&p, &path).is_err());
    }
}
