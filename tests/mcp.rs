//! Exercise the actual Windows-subsystem binary through redirected pipes.
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Write},
    path::PathBuf,
    process::{Child, ChildStdout, Command, Stdio},
};

struct Client {
    child: Child,
    output: BufReader<ChildStdout>,
    dir: tempfile::TempDir,
}
impl Drop for Client {
    fn drop(&mut self) {
        self.child.stdin.take();
        let _ = self.child.wait();
    }
}
impl Client {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_px-shell"))
            .arg("--mcp")
            .env("PX_SHELL_HOME", dir.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let output = BufReader::new(child.stdout.take().unwrap());
        Self { child, output, dir }
    }
    fn save(&self, book: &Value) {
        std::fs::write(self.dir.path().join("book.json"), book.to_string()).unwrap()
    }
    fn send(&mut self, request: Value) {
        writeln!(self.child.stdin.as_mut().unwrap(), "{request}").unwrap()
    }
    fn request(&mut self, method: &str, params: Value) -> Value {
        self.send(json!({"jsonrpc":"2.0","method":method,"params":params,"id":"ticket"}));
        let mut line = String::new();
        assert!(self.output.read_line(&mut line).unwrap() > 0);
        for hidden in [
            "fixture-secret",
            "hidden-key",
            "sensitive-note",
            "private-host",
            "excluded-group",
            "127.0.0.1",
            "pilot-key",
        ] {
            assert!(!line.contains(hidden), "response leaked {hidden}");
        }
        let value: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(value["id"], "ticket");
        value
    }
    fn init(&mut self) {
        let reply=self.request("initialize",json!({"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"qa","version":"1"}}));
        assert_eq!(reply["result"]["protocolVersion"], "2025-06-18");
        self.send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}))
    }
    fn call(&mut self, name: &str, args: Value) -> Value {
        self.request("tools/call", json!({"name":name,"arguments":args}))["result"].clone()
    }
}

#[test]
fn stdio_and_permissions() {
    let mut client = Client::new();
    assert_eq!(
        client.request("tools/list", json!({}))["error"]["code"],
        -32600
    );
    client.init();
    assert_eq!(
        client.request("tools/list", json!({}))["result"]["tools"]
            .as_array()
            .unwrap()
            .len(),
        5
    );
    assert_eq!(
        client.request("tools/call", json!({"name":"exec","arguments":{}}))["error"]["code"],
        -32602
    );
    assert_eq!(
        client.call("list_hosts", json!({}))["structuredContent"]["hosts"],
        json!([])
    );
    let mut base = json!({"id":1,"name":"星港","address":"127.0.0.1","port":22471,"user":"pilot","group":"测试",
        "note":"sensitive-note","key":"hidden-key","agent":true});
    let mut hosts = vec![base.clone()];
    base["id"] = json!(2);
    base["name"] = json!("private-host");
    base["group"] = json!("excluded-group");
    base["agent"] = json!(false);
    hosts.push(base.clone());
    base["agent"] = json!(true);
    base["id"] = json!(3);
    base["address"] = json!("untrusted");
    hosts.push(base.clone());
    base["id"] = json!(4);
    base["address"] = json!("127.0.0.1");
    base["key"] = json!("");
    hosts.push(base.clone());
    client.save(&json!({"hosts":hosts,"trusted":{"[127.0.0.1]:22471":"pin"},"snippets":[["private","fixture-secret"]]}));
    let result = client.call("list_hosts", json!({"query":"星"}));
    assert_eq!(
        result["structuredContent"]["hosts"],
        json!([{"id":"1","name":"星港","group":"测试","connected":false}])
    );
    assert_eq!(
        client.call("list_hosts", json!({"offset":1}))["structuredContent"]["hosts"],
        json!([])
    );
    for args in [
        json!({"host_id":"2"}),
        json!({"host_id":"3"}),
        json!({"host_id":"4"}),
        json!({"host_id":"1","command":"pwd"}),
        json!({"host_id":1}),
    ] {
        assert_eq!(client.call("connect_host", args)["isError"], true);
    }
    std::fs::write(client.dir.path().join("book.json"), b"{").unwrap();
    assert_eq!(client.call("list_hosts", json!({}))["isError"], true);
}

#[test]
#[ignore = "start scripts/fixture.py and set PX_FIXTURE first"]
fn reuse_and_revoke() {
    let mut client = Client::new();
    let fixture = PathBuf::from(std::env::var_os("PX_FIXTURE").unwrap());
    let fp = russh::keys::load_secret_key(fixture.join("host-key"), None)
        .unwrap()
        .public_key()
        .fingerprint(russh::keys::ssh_key::HashAlg::Sha256)
        .to_string();
    let mut book = json!({"hosts":[{"id":7,"name":"星港","address":"127.0.0.1","port":22471,"user":"pilot","group":"测试",
        "key":fixture.join("pilot-key"),"agent":true}],"trusted":{"[127.0.0.1]:22471":fp}});
    client.save(&book);
    client.init();
    let args = json!({"host_id":"7"});
    for reuse in [false, true] {
        assert_eq!(
            client.call("connect_host", args.clone())["structuredContent"]["reused"],
            reuse
        );
    }
    let status = client.call("host_status", args.clone());
    let stats = &status["structuredContent"];
    assert_eq!(stats["memory_total_mib"], 8192);
    assert!((1..8192).contains(&stats["memory_used_mib"].as_u64().unwrap()));
    assert_eq!(stats["root_used_bytes"], 48_u64 << 30);
    let processes = client.call("list_processes", json!({"host_id":"7","sort":"memory"}));
    assert_eq!(processes["structuredContent"]["total"], 91);
    assert_eq!(processes["structuredContent"]["processes"][0]["pid"], 805);
    book["hosts"][0]["agent"] = json!(false);
    client.save(&book);
    assert_eq!(client.call("host_status", args.clone())["isError"], true);
    book["hosts"][0]["agent"] = json!(true);
    client.save(&book);
    assert_eq!(
        client.call("connect_host", args.clone())["structuredContent"]["reused"],
        false
    );
    book["trusted"]["[127.0.0.1]:22471"] = json!("changed");
    client.save(&book);
    assert_eq!(client.call("connect_host", args.clone())["isError"], true);
    assert_eq!(
        client.call("disconnect_host", args)["structuredContent"]["connected"],
        false
    );
}
