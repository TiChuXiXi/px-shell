use super::*;
use async_channel::Receiver;

async fn until(rx: &Receiver<(usize, Event)>, predicate: impl Fn(&Event) -> bool) -> Event {
    tokio::time::timeout(Duration::from_secs(120), async {
        loop {
            let (_, event) = rx.recv().await.unwrap();
            if predicate(&event) {
                return event;
            }
            match event {
                Event::Closed(s) => panic!("unexpected close: {s}"),
                Event::FileStatus(s, true) if s != "操作完成" => panic!("SFTP: {s}"),
                _ => {}
            }
        }
    })
    .await
    .expect("fixture timed out")
}

#[tokio::test]
#[ignore = "start scripts/fixture.py and set PX_FIXTURE first"]
async fn loopback() {
    let dir = std::path::PathBuf::from(std::env::var_os("PX_FIXTURE").unwrap());
    let host = Host::parse("pilot@127.0.0.1:22471").unwrap();
    let login = |pin: Option<String>| Login {
        host: host.clone(),
        secret: Zeroizing::new("px-local-fixture".into()),
        pin,
        monitor: true,
    };
    let (bus, rx) = async_channel::bounded(128);
    let client = start(0, bus, Some(login(None)));
    let Event::Trust(fp, reply) = until(&rx, |e| matches!(e, Event::Trust(..))).await else {
        unreachable!()
    };
    let actual = keys::load_secret_key(dir.join("host-key"), None)
        .unwrap()
        .public_key()
        .fingerprint(keys::ssh_key::HashAlg::Sha256)
        .to_string();
    assert_eq!(actual, fp);
    reply.send(true).unwrap();
    let mut ready = (false, false, false);
    while ready != (true, true, true) {
        match until(&rx, |e| {
            matches!(e, Event::Online | Event::Dir(..) | Event::Sample(_))
        })
        .await
        {
            Event::Online => ready.0 = true,
            Event::Dir(path, entries) => {
                assert_eq!(path, "/");
                assert!(entries.iter().any(|x| x.name == "config" && x.dir));
                ready.1 = true
            }
            Event::Sample(s) => {
                assert_eq!(s.total_mb, 8192);
                ready.2 = true
            }
            _ => unreachable!(),
        }
    }
    client.send(Control::Size(110, 35)).unwrap();
    client.send(Control::Input(b"whoami\r".to_vec())).unwrap();
    until(
        &rx,
        |e| matches!(e,Event::Output(s) if String::from_utf8_lossy(s).contains("pilot\r\n")),
    )
    .await;
    let name = format!("/roundtrip-{}", std::process::id());
    let src = dir.join("upload.txt");
    let dst = dir.join(format!("out-{}.txt", std::process::id()));
    let bytes = "天空と海 ✦\r\n".repeat(4096);
    std::fs::write(&src, &bytes).unwrap();
    let file = join(&name, "upload.txt");
    let renamed = join(&name, "完成.txt");
    let op = |o: Op| client.send(Control::File(o)).unwrap();
    let done = || until(&rx, |e| matches!(e, Event::Dir(..)));
    op(Op::Mkdir(name.clone()));
    done().await;
    op(Op::Upload(src.clone(), file.clone()));
    done().await;
    op(Op::Upload(src, file.clone()));
    until(
        &rx,
        |e| matches!(e,Event::FileStatus(s,true) if s.contains("失败")),
    )
    .await;
    op(Op::Download(file.clone(), dst.clone()));
    done().await;
    assert_eq!(std::fs::read(&dst).unwrap(), bytes.as_bytes());
    std::fs::remove_file(dst).unwrap();
    op(Op::Rename(file, renamed.clone()));
    done().await;
    op(Op::Read(renamed.clone()));
    until(&rx, |e| matches!(e,Event::Document(_,data) if data==&bytes)).await;
    op(Op::Write(renamed.clone(), "stale".into(), "fail".into()));
    until(
        &rx,
        |e| matches!(e,Event::FileStatus(s,true) if s.contains("变化")),
    )
    .await;
    op(Op::Write(renamed.clone(), bytes, "OK".into()));
    done().await;
    op(Op::Read(renamed.clone()));
    until(&rx, |e| matches!(e,Event::Document(_,data) if data=="OK")).await;
    op(Op::Remove(renamed, false));
    done().await;
    op(Op::Remove(name, true));
    done().await;
    drop(client);
    until(&rx, |e| matches!(e, Event::Closed(_))).await;
    let (bus, rx) = async_channel::bounded(32);
    let mut config = login(Some(fp));
    config.host.key = dir.join("pilot-key").display().to_string();
    config.secret.clear();
    let ssh = start(1, bus, Some(config));
    until(&rx, |e| matches!(e, Event::Online)).await;
    drop(ssh);
    let (bus, rx) = async_channel::bounded(32);
    let _blocked = start(2, bus, Some(login(Some("SHA256:invalid".into()))));
    until(
        &rx,
        |e| matches!(e,Event::Closed(s) if s.contains("指纹已变更")),
    )
    .await;
}

#[tokio::test]
#[ignore = "start scripts/fixture.py and set PX_FIXTURE first"]
async fn large_files() {
    use std::io::{Read, Seek, SeekFrom, Write};
    let dir = PathBuf::from(std::env::var_os("PX_FIXTURE").unwrap());
    let remote = tempfile::tempdir_in(dir.join("sftp")).unwrap();
    let local = tempfile::tempdir_in(&dir).unwrap();
    let path = |name: &str| {
        format!(
            "/{}/{name}",
            remote.path().file_name().unwrap().to_str().unwrap()
        )
    };
    let pin = keys::load_secret_key(dir.join("host-key"), None)
        .unwrap()
        .public_key()
        .fingerprint(keys::ssh_key::HashAlg::Sha256)
        .to_string();
    let (bus, rx) = async_channel::bounded(128);
    let client = start(
        5,
        bus,
        Some(Login {
            host: Host::parse("pilot@127.0.0.1:22471").unwrap(),
            secret: Zeroizing::new("px-local-fixture".into()),
            pin: Some(pin),
            monitor: false,
        }),
    );
    until(&rx, |e| matches!(e, Event::Dir(..))).await;
    let op = |o| client.send(Control::File(o)).unwrap();
    let mut data = vec![0; 1 << 20];
    let mut input = std::fs::File::create(remote.path().join("large")).unwrap();
    for n in 0..150 {
        data.fill(n);
        input.write_all(&data).unwrap()
    }
    drop(input);
    let output = local.path().join("下载.bin");
    op(Op::Download(path("large"), output.clone()));
    until(&rx, |e| matches!(e, Event::Dir(..))).await;
    op(Op::Download(path("large"), output.clone()));
    until(
        &rx,
        |e| matches!(e,Event::FileStatus(s,true) if s.contains("失败")),
    )
    .await;
    let mut file = std::fs::File::open(&output).unwrap();
    assert_eq!(file.metadata().unwrap().len(), 150 << 20);
    for n in 0..150 {
        file.read_exact(&mut data).unwrap();
        assert!(data.iter().all(|b| *b == n));
    }
    assert_eq!(std::fs::read_dir(local.path()).unwrap().count(), 1);

    let size = 1u64 << 30;
    let mut log = std::fs::File::create(remote.path().join("log")).unwrap();
    log.set_len(size).unwrap();
    for index in [0, 8192, 16383] {
        log.seek(SeekFrom::Start(index * 65536)).unwrap();
        let mut bytes = format!("page {index} ");
        while bytes.len() + 8 <= 65536 {
            bytes.push_str("天空\r\n");
        }
        bytes.push_str(&".".repeat(65536 - bytes.len()));
        log.write_all(bytes.as_bytes()).unwrap();
    }
    for index in [0, 8192, 16383] {
        op(Op::Preview(path("log"), index));
        let Event::Preview(_, _, page) = until(&rx, |e| matches!(e, Event::Preview(..))).await
        else {
            unreachable!()
        };
        let page = page.unwrap();
        assert_eq!(page.total, size);
        assert!(page.text.starts_with(&format!("page {index} ")));
        assert_eq!(page.text.len(), 65536);
    }
    log.set_len(size + 1).unwrap();
    op(Op::Preview(path("log"), 0));
    until(
        &rx,
        |e| matches!(e,Event::Preview(_,_,Err(s)) if s.contains("下载")),
    )
    .await;
}
