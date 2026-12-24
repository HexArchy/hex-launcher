//! End to end over a real MCP session (in memory and over the real named pipe): schemas, argument checks, confirmation gating,
//! rate limit, audit, and the token handshake.
use hex_mcp::args::ListGames;
use hex_mcp::limits::{Limit, Limits};
use hex_mcp::{AuditLog, Backend, Decision, UserServer};
use rmcp::model::*;
use rmcp::ServiceExt;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

struct Fake {
    friends: AtomicBool,
    answer: Mutex<Decision>,
    asked: AtomicUsize,
    launched: Mutex<Vec<String>>,
    listed: AtomicUsize,
    trusted: Mutex<Vec<String>>,
    closed: AtomicBool,
}
impl Fake {
    fn new(answer: Decision) -> Arc<Fake> {
        Arc::new(Fake {
            friends: AtomicBool::new(false),
            answer: Mutex::new(answer),
            asked: AtomicUsize::new(0),
            launched: Mutex::new(vec![]),
            listed: AtomicUsize::new(0),
            trusted: Mutex::new(vec![]),
            closed: AtomicBool::new(false),
        })
    }
}
impl Backend for Fake {
    fn closed(&self) -> Option<&'static str> {
        self.closed.load(Ordering::SeqCst).then_some("locked")
    }
    fn list_games(&self, _: &ListGames) -> Result<Value, String> {
        self.listed.fetch_add(1, Ordering::SeqCst);
        Ok(json!({ "total": 1, "games": [{ "id": "steam:1", "title": "Hades" }] }))
    }
    fn game_info(&self, _: &str) -> Result<Value, String> {
        Ok(json!({}))
    }
    fn recently_played(&self, _: usize) -> Result<Value, String> {
        Ok(json!({ "games": [] }))
    }
    fn not_played_for(&self, _: u32, _: usize, _: bool) -> Result<Value, String> {
        Ok(json!({ "games": [] }))
    }
    fn stats(&self, _: Option<i32>, _: i32) -> Result<Value, String> {
        Ok(json!({}))
    }
    fn wishlist_deals(&self) -> Result<Value, String> {
        Ok(json!({ "items": [] }))
    }
    fn search_store(&self, _: &str, _: usize) -> Result<Value, String> {
        Ok(json!({ "items": [] }))
    }
    fn friends_enabled(&self) -> bool {
        self.friends.load(Ordering::SeqCst)
    }
    fn friends_online(&self) -> Result<Value, String> {
        Ok(json!({ "friends": [] }))
    }
    fn game_title(&self, id: &str) -> Option<String> {
        (id == "steam:1").then(|| "Hades".to_string())
    }
    fn client_trusted(&self, c: &str) -> bool {
        self.trusted.lock().unwrap().iter().any(|x| x == c)
    }
    fn trust_client(&self, c: &str) {
        self.trusted.lock().unwrap().push(c.to_string());
    }
    fn confirm_launch(&self, _: &str, _: &str, _: &str) -> Decision {
        self.asked.fetch_add(1, Ordering::SeqCst);
        *self.answer.lock().unwrap()
    }
    fn launch(&self, id: &str) -> Result<(), String> {
        self.launched.lock().unwrap().push(id.to_string());
        Ok(())
    }
}

type Client = rmcp::service::RunningService<rmcp::RoleClient, ClientConfig>;

async fn connect(fake: Arc<Fake>, limits: Limits) -> (Client, Arc<AuditLog>) {
    let audit = Arc::new(AuditLog::memory());
    let server = UserServer::new(fake, audit.clone(), limits);
    let (a, b) = tokio::io::duplex(64 * 1024);
    tokio::spawn(async move {
        if let Ok(s) = server.serve(a).await {
            let _ = s.waiting().await;
        }
    });
    let cfg = ClientConfig::new(ClientCapabilities::default(), Implementation::new("test-client", "1.0"));
    (cfg.serve(b).await.expect("initialize"), audit)
}

fn call(name: &'static str, args: Value) -> CallToolRequestParams {
    let r = CallToolRequestParams::new(name);
    match args {
        Value::Object(o) => r.with_arguments(o),
        _ => r,
    }
}

fn is_err(r: &CallToolResult) -> bool {
    r.is_error == Some(true)
}

fn text(r: &CallToolResult) -> String {
    r.content.iter().filter_map(|c| c.as_text().map(|t| t.text.clone())).collect::<Vec<_>>().join(" ")
}

#[tokio::test]
async fn tools_have_strict_schemas_and_honest_annotations() {
    let fake = Fake::new(Decision::Deny);
    let (c, _) = connect(fake.clone(), Limits::default()).await;
    let tools = c.list_all_tools().await.unwrap();
    let names: Vec<_> = tools.iter().map(|t| t.name.to_string()).collect();
    for n in ["list_games", "game_info", "recently_played", "not_played_for", "stats", "wishlist_deals", "search_store", "launch_game"] {
        assert!(names.iter().any(|x| x == n), "{n} listed");
    }
    assert!(!names.iter().any(|n| n == "friends_online"), "hidden while the Friends panel is off");
    for t in &tools {
        let s = Value::Object((*t.input_schema).clone());
        assert_eq!(s["type"], "object", "{}", t.name);
        assert_eq!(s["additionalProperties"], json!(false), "{}: unknown fields must be refused", t.name);
        let a = t.annotations.as_ref().expect("annotations");
        let ro = t.name != "launch_game";
        assert_eq!(a.read_only_hint, Some(ro), "{}", t.name);
        assert_eq!(a.destructive_hint, Some(false), "{}", t.name);
    }
    let list = tools.iter().find(|t| t.name == "list_games").unwrap();
    let props = &list.input_schema["properties"];
    assert_eq!(props["limit"]["maximum"], 100);
    assert_eq!(props["text"]["maxLength"], 80);
    // no tool takes a path, a command or a URL
    for t in &tools {
        let s = Value::Object((*t.input_schema).clone()).to_string().to_lowercase();
        for bad in ["path", "command", "url", "exe", "script"] {
            assert!(!s.contains(&format!("\"{bad}\"")), "{} has a {bad} argument", t.name);
        }
    }
    fake.friends.store(true, Ordering::SeqCst);
    assert!(c.list_all_tools().await.unwrap().iter().any(|t| t.name == "friends_online"), "listed once the panel is on");
}

#[tokio::test]
async fn bad_arguments_never_reach_the_app() {
    let fake = Fake::new(Decision::Deny);
    let (c, _) = connect(fake.clone(), Limits::default()).await;
    for args in [
        json!({ "limit": 101 }),
        json!({ "limit": 0 }),
        json!({ "limit": -1 }),
        json!({ "text": "x".repeat(81) }),
        json!({ "exe": "C:/x.exe" }),
        json!({ "status": "bogus" }),
        json!({ "source": "../etc" }),
        json!({ "limit": "5" }),
    ] {
        let r = c.call_tool(call("list_games", args.clone())).await.unwrap();
        assert!(is_err(&r), "{args} must be refused: {}", text(&r));
    }
    assert!(is_err(&c.call_tool(call("search_store", json!({ "term": "" }))).await.unwrap()));
    assert!(is_err(&c.call_tool(call("not_played_for", json!({ "days": 0 }))).await.unwrap()));
    assert!(is_err(&c.call_tool(call("launch_game", json!({}))).await.unwrap()), "id is required");
    assert_eq!(fake.listed.load(Ordering::SeqCst), 0);
    let ok = c.call_tool(call("list_games", json!({ "limit": 5, "installed": true }))).await.unwrap();
    assert!(!is_err(&ok));
    assert_eq!(fake.listed.load(Ordering::SeqCst), 1);
    assert!(c.call_tool(call("run_command", json!({}))).await.is_err(), "unknown tool is a protocol error");
}

#[tokio::test]
async fn launching_is_always_confirmed_in_the_app() {
    let fake = Fake::new(Decision::Deny);
    let (c, audit) =
        connect(fake.clone(), Limits { launch: Limit { max: 100, window: Duration::from_secs(600) }, launch_cooldown: Duration::ZERO, ..Limits::default() })
            .await;
    let r = c.call_tool(call("launch_game", json!({ "id": "steam:1" }))).await.unwrap();
    assert!(is_err(&r));
    assert_eq!(fake.asked.load(Ordering::SeqCst), 1);
    assert!(fake.launched.lock().unwrap().is_empty(), "declined: nothing starts");

    *fake.answer.lock().unwrap() = Decision::Timeout;
    assert!(is_err(&c.call_tool(call("launch_game", json!({ "id": "steam:1" }))).await.unwrap()));
    assert!(fake.launched.lock().unwrap().is_empty(), "no answer: nothing starts");

    let r = c.call_tool(call("launch_game", json!({ "id": "steam:404" }))).await.unwrap();
    assert!(is_err(&r), "unknown game");
    assert_eq!(fake.asked.load(Ordering::SeqCst), 2, "no question for a game that does not exist");

    *fake.answer.lock().unwrap() = Decision::Once;
    assert!(!is_err(&c.call_tool(call("launch_game", json!({ "id": "steam:1" }))).await.unwrap()));
    assert!(!is_err(&c.call_tool(call("launch_game", json!({ "id": "steam:1" }))).await.unwrap()));
    assert_eq!(fake.asked.load(Ordering::SeqCst), 4, "asked again every time");
    assert_eq!(fake.launched.lock().unwrap().len(), 2);

    *fake.answer.lock().unwrap() = Decision::Always;
    assert!(!is_err(&c.call_tool(call("launch_game", json!({ "id": "steam:1" }))).await.unwrap()));
    let asked = fake.asked.load(Ordering::SeqCst);
    assert!(!is_err(&c.call_tool(call("launch_game", json!({ "id": "steam:1" }))).await.unwrap()));
    assert_eq!(fake.asked.load(Ordering::SeqCst), asked, "stored 'always allow' skips the question");
    assert_eq!(fake.trusted.lock().unwrap().as_slice(), ["test-client"]);

    let outcomes: Vec<String> = audit.recent(20).into_iter().filter(|e| e.tool == "launch_game").map(|e| e.outcome).collect();
    assert!(outcomes.contains(&"denied".to_string()) && outcomes.contains(&"ok".to_string()), "{outcomes:?}");
}

#[tokio::test]
async fn rate_limit_and_audit() {
    let fake = Fake::new(Decision::Once);
    let limits =
        Limits { read: Limit { max: 3, window: Duration::from_secs(60) }, launch: Limit { max: 1, window: Duration::from_secs(600) }, ..Limits::default() };
    let (c, audit) = connect(fake.clone(), limits).await;
    for _ in 0..3 {
        assert!(!is_err(&c.call_tool(call("list_games", json!({}))).await.unwrap()));
    }
    let r = c.call_tool(call("list_games", json!({}))).await.unwrap();
    assert!(is_err(&r) && text(&r).contains("Too many"), "{}", text(&r));
    assert_eq!(fake.listed.load(Ordering::SeqCst), 3, "a limited call never reaches the app");

    assert!(!is_err(&c.call_tool(call("launch_game", json!({ "id": "steam:1" }))).await.unwrap()));
    assert!(is_err(&c.call_tool(call("launch_game", json!({ "id": "steam:1" }))).await.unwrap()), "launch budget is smaller");
    assert_eq!(fake.launched.lock().unwrap().len(), 1);

    let log = audit.recent(50);
    assert!(log.iter().all(|e| e.client == "test-client"));
    assert!(log.iter().any(|e| e.outcome == "limited"));
    assert_eq!(log.iter().filter(|e| e.tool == "list_games" && e.outcome == "ok").count(), 3);
}

#[tokio::test]
async fn friends_tool_is_gated_by_the_setting() {
    let fake = Fake::new(Decision::Deny);
    let (c, _) = connect(fake.clone(), Limits::default()).await;
    assert!(is_err(&c.call_tool(call("friends_online", json!({}))).await.unwrap()), "off: refused even when called by name");
    fake.friends.store(true, Ordering::SeqCst);
    assert!(!is_err(&c.call_tool(call("friends_online", json!({}))).await.unwrap()));
}

#[tokio::test]
async fn a_locked_or_a_childs_profile_answers_no_tool() {
    let fake = Fake::new(Decision::Once);
    let (c, _) = connect(fake.clone(), Limits::default()).await;
    fake.friends.store(true, Ordering::SeqCst);
    fake.closed.store(true, Ordering::SeqCst);
    let tools = c.list_all_tools().await.unwrap();
    assert!(tools.len() > 5);
    for t in tools {
        let name: &'static str = Box::leak(t.name.to_string().into_boxed_str());
        let r = c.call_tool(call(name, json!({ "id": "steam:1", "query": "a" }))).await.unwrap();
        assert!(is_err(&r) && format!("{r:?}").contains("locked"), "{}", t.name);
    }
    assert_eq!((fake.listed.load(Ordering::SeqCst), fake.asked.load(Ordering::SeqCst)), (0, 0));
    assert!(fake.launched.lock().unwrap().is_empty());
}

// ---- the token handshake and the real pipe

#[cfg(windows)]
mod pipe {
    use super::*;
    use hex_mcp::auth;
    use hex_mcp::pipe::{client_handshake, listen, server_handshake};
    use std::sync::RwLock;
    use tokio::net::windows::named_pipe::ClientOptions;

    #[tokio::test]
    async fn handshake_rejects_a_wrong_token_and_a_fake_server() {
        let good = auth::generate_token();
        let bad = auth::generate_token();
        // right token on both sides
        let (a, b) = tokio::io::duplex(4096);
        let ((mut ar, mut aw), (mut br, mut bw)) = (tokio::io::split(a), tokio::io::split(b));
        let (s, c) = tokio::join!(server_handshake(&mut ar, &mut aw, &good), client_handshake(&mut br, &mut bw, &good));
        assert!(s && c.is_ok());
        // client holds a revoked token
        let (a, b) = tokio::io::duplex(4096);
        let ((mut ar, mut aw), (mut br, mut bw)) = (tokio::io::split(a), tokio::io::split(b));
        let (s, c) = tokio::join!(server_handshake(&mut ar, &mut aw, &good), client_handshake(&mut br, &mut bw, &bad));
        assert!(!s && c.is_err(), "the app refuses a wrong token");
        // a squatter that only echoes "OK" without knowing the token is not trusted by the client
        let (a, b) = tokio::io::duplex(4096);
        let ((mut ar, mut aw), (mut br, mut bw)) = (tokio::io::split(a), tokio::io::split(b));
        let squatter = async {
            use tokio::io::AsyncWriteExt;
            aw.write_all(format!("{} {}\n", auth::HELLO, auth::random_hex(16)).as_bytes()).await.unwrap();
            let _ = auth::read_line(&mut ar).await;
            aw.write_all(format!("OK {}\n", "0".repeat(64)).as_bytes()).await.unwrap();
        };
        let (_, c) = tokio::join!(squatter, client_handshake(&mut br, &mut bw, &good));
        assert!(c.unwrap_err().contains("not Hex's"), "the companion refuses a pipe that cannot prove the token");
    }

    #[tokio::test]
    async fn real_pipe_serves_mcp_after_the_handshake_only() {
        let name = format!(r"\\.\pipe\hex-mcp-test-{}", auth::random_hex(6));
        let token = auth::generate_token();
        let shared = Arc::new(RwLock::new(token.clone()));
        let fake = Fake::new(Decision::Deny);
        let server = UserServer::new(fake, Arc::new(AuditLog::memory()), Limits::default());
        let listener = listen(name.clone(), shared.clone(), server).expect("pipe");
        assert!(
            listen(name.clone(), shared.clone(), UserServer::new(Fake::new(Decision::Deny), Arc::new(AuditLog::memory()), Limits::default())).is_err(),
            "the name is taken: a second owner is refused"
        );

        // a wrong token gets nothing
        let p = ClientOptions::new().open(&name).unwrap();
        let (mut r, mut w) = tokio::io::split(p);
        assert!(client_handshake(&mut r, &mut w, &auth::generate_token()).await.is_err());

        // the right token gets a working MCP session
        let p = ClientOptions::new().open(&name).unwrap();
        let (mut r, mut w) = tokio::io::split(p);
        client_handshake(&mut r, &mut w, &token).await.expect("handshake");
        let cfg = ClientConfig::new(ClientCapabilities::default(), Implementation::new("pipe-client", "1"));
        let c = cfg.serve((r, w)).await.expect("initialize over the pipe");
        let info = c.peer_info().expect("server info");
        assert_eq!(info.server_info.as_ref().map(|i| i.name.as_str()), Some("hex-launcher"));
        assert!(c.list_all_tools().await.unwrap().iter().any(|t| t.name == "list_games"));

        // rotating the token locks the old one out for the next connection
        *shared.write().unwrap() = auth::generate_token();
        let p = ClientOptions::new().open(&name).unwrap();
        let (mut r, mut w) = tokio::io::split(p);
        assert!(client_handshake(&mut r, &mut w, &token).await.is_err(), "revoked token");

        // switched off: nobody can connect any more
        listener.stop();
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(ClientOptions::new().open(&name).is_err());
    }
}

#[tokio::test]
async fn a_refusal_silences_the_next_question_for_a_while() {
    let fake = Fake::new(Decision::Deny);
    let (c, _) = connect(fake.clone(), Limits::default()).await;
    assert!(is_err(&c.call_tool(call("launch_game", json!({ "id": "steam:1" }))).await.unwrap()));
    assert!(is_err(&c.call_tool(call("launch_game", json!({ "id": "steam:1" }))).await.unwrap()));
    assert_eq!(fake.asked.load(Ordering::SeqCst), 1, "no second dialog right after a refusal");
}
