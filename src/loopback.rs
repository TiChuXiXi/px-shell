use super::*;
use async_channel::Receiver;

async fn until(rx: &Receiver<(usize, Event)>, predicate: impl Fn(&Event) -> bool) -> Event {
    tokio::time::timeout(Duration::from_secs(10), async {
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
