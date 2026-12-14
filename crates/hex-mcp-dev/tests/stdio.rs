//! The dev server over real stdio, in both lifecycles: the 2026-07-28 `server/discover` one and the legacy `initialize` one.
//! Nothing here builds or starts the app: only schemas, refusals and the read-only tools.
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

fn meta() -> Value {
    json!({ "io.modelcontextprotocol/protocolVersion": "2026-07-28", "io.modelcontextprotocol/clientCapabilities": {}, "io.modelcontextprotocol/clientInfo": { "name": "test", "version": "1" } })
}

/// Sends the requests, closes stdin, returns the answers by id.
fn talk(requests: Vec<Value>) -> std::collections::HashMap<u64, Value> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_hex-mcp-dev"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .env_remove("HEX_REPO")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("start hex-mcp-dev");
    let mut stdin = child.stdin.take().unwrap();
    for r in requests {
        writeln!(stdin, "{r}").unwrap();
    }
    drop(stdin);
    let out = BufReader::new(child.stdout.take().unwrap());
    let mut map = std::collections::HashMap::new();
    for line in out.lines().map_while(Result::ok) {
        if let Ok(v) = serde_json::from_str::<Value>(&line) {
            if let Some(id) = v["id"].as_u64() {
                map.insert(id, v);
            }
        }
    }
    let _ = child.wait();
    map
}

fn req(id: u64, method: &str, params: Value) -> Value {
    let mut p = params;
    p["_meta"] = meta();
    json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": p })
}

#[test]
fn speaks_the_latest_revision_and_lists_strict_tools() {
    let a = talk(vec![req(1, "server/discover", json!({})), req(2, "tools/list", json!({}))]);
    assert!(a[&1]["result"]["supportedVersions"].as_array().unwrap().iter().any(|v| v == "2026-07-28"));
    let tools = a[&2]["result"]["tools"].as_array().unwrap();
    for n in ["build_selftest", "launch", "navigate", "press", "screenshot", "read_dom", "read_text", "run_checks", "list_routes", "status", "stop"] {
        assert!(tools.iter().any(|t| t["name"] == n), "{n}");
    }
    for t in tools {
        assert_eq!(t["inputSchema"]["additionalProperties"], json!(false), "{}", t["name"]);
        assert!(t["annotations"]["readOnlyHint"].is_boolean() && t["annotations"]["destructiveHint"] == json!(false), "{}", t["name"]);
        assert!(t["description"].as_str().unwrap().len() > 20);
    }
    // there is no raw evaluate / shell / path tool
    for t in tools {
        let n = t["name"].as_str().unwrap();
        assert!(!["eval", "evaluate", "exec", "shell", "run", "read_file", "write_file"].contains(&n), "{n}");
        let props = t["inputSchema"]["properties"].to_string();
        assert!(!props.contains("\"path\"") && !props.contains("\"command\"") && !props.contains("\"script\"") && !props.contains("\"expression\""), "{n}");
    }
}

#[test]
fn legacy_clients_still_work() {
    let init = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": { "name": "old", "version": "1" } } });
    let a = talk(vec![init, json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }), json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" })]);
    assert_eq!(a[&1]["result"]["serverInfo"]["name"], "hex-mcp-dev");
    assert!(a[&2]["result"]["tools"].as_array().unwrap().len() >= 10);
}

#[test]
fn refuses_bad_input_before_touching_anything() {
    let call = |id, name: &str, args: Value| req(id, "tools/call", json!({ "name": name, "arguments": args }));
    let a = talk(vec![
        call(1, "launch", json!({ "route": "home/0'; alert(1)//" })),
        call(2, "launch", json!({ "route": "x".repeat(201) })),
        call(3, "launch", json!({ "width": 100000 })),
        call(4, "launch", json!({ "exe": "C:/Windows/System32/cmd.exe" })),
        call(5, "navigate", json!({ "route": "" })),
        call(6, "press", json!({ "keys": [] })),
        call(7, "press", json!({ "keys": ["Delete"] })),
        call(8, "read_dom", json!({ "selector": "" })),
        call(9, "screenshot", json!({})),
        call(10, "eval", json!({ "js": "1" })),
    ]);
    for id in 1..=8u64 {
        assert!(a[&id]["result"]["isError"] == json!(true) || a[&id].get("error").is_some(), "call {id} must be refused: {}", a[&id]);
    }
    // nothing is running: the page tools say so instead of starting anything
    assert_eq!(a[&9]["result"]["isError"], json!(true));
    assert!(a[&9]["result"]["content"][0]["text"].as_str().unwrap().contains("not running"));
    assert!(a[&10].get("error").is_some(), "unknown tool is a protocol error");
}

#[test]
fn docs_are_resources_and_only_those() {
    let a = talk(vec![
        req(1, "resources/list", json!({})),
        req(2, "resources/read", json!({ "uri": "hex://docs/ui-rules" })),
        req(3, "resources/read", json!({ "uri": "file:///C:/Windows/win.ini" })),
        req(4, "resources/read", json!({ "uri": "hex://docs/../../Cargo.toml" })),
    ]);
    assert_eq!(a[&1]["result"]["resources"].as_array().unwrap().len(), 3);
    assert!(a[&2]["result"]["contents"][0]["text"].as_str().unwrap().contains("UI rules"));
    assert!(a[&3].get("error").is_some() && a[&4].get("error").is_some());
}

#[test]
fn routes_come_from_the_source() {
    let a = talk(vec![req(1, "tools/call", json!({ "name": "list_routes", "arguments": {} }))]);
    let v = &a[&1]["result"]["structuredContent"];
    assert!(v["views"].as_array().unwrap().iter().any(|x| x == "settings"));
}
