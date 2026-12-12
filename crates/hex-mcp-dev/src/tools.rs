//! The development MCP server: tools to build the selftest, drive it off-screen and look at it. See AGENTS.md and docs/mcp.md.
use crate::checks;
use crate::repo::{self, Repo, DOCS};
use crate::session::{App, Build, Builder, IDENTIFIER};
use base64::Engine;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::*;
use rmcp::schemars::{self, JsonSchema};
use rmcp::service::RequestContext;
use rmcp::{tool, tool_handler, tool_router, ErrorData as McpError, RoleServer, ServerHandler};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Longest a single tool call may block (the build tool returns earlier and is called again to follow up).
const CALL_LIMIT: Duration = Duration::from_secs(120);

struct Inner {
    repo: Repo,
    builder: Builder,
    app: Mutex<Option<App>>,
}

#[derive(Clone)]
pub struct DevServer {
    i: Arc<Inner>,
    tool_router: rmcp::handler::server::router::tool::ToolRouter<DevServer>,
}

fn route_ok(r: &str) -> bool {
    r.len() <= 200 && r.bytes().all(|b| b.is_ascii_alphanumeric() || b"/_:.,=&-%".contains(&b))
}

fn selector_ok(s: &str) -> bool {
    !s.is_empty() && s.chars().count() <= 200 && !s.chars().any(|c| c.is_control())
}

fn text(v: &Value) -> ContentBlock {
    ContentBlock::text(serde_json::to_string_pretty(v).unwrap_or_default())
}
fn ok(v: Value) -> Result<CallToolResult, McpError> {
    Ok(CallToolResult::structured(v))
}
fn fail(msg: impl Into<String>) -> Result<CallToolResult, McpError> {
    Ok(CallToolResult::error(vec![ContentBlock::text(msg.into())]))
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BuildArgs {
    /// How long to wait for the build before answering "still running" (call again to follow up). Default 45.
    #[schemars(range(min = 0, max = 55))]
    pub wait_secs: Option<u32>,
}

#[derive(Debug, Deserialize, JsonSchema, Clone, Copy)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    Ru,
    En,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LaunchArgs {
    /// Start route, the text after '#' (see list_routes), e.g. "home/0" or "settings/mcp". Default: the home screen.
    #[schemars(length(max = 200))]
    pub route: Option<String>,
    /// Window width in px (default 1920).
    #[schemars(range(min = 640, max = 3840))]
    pub width: Option<u32>,
    /// Window height in px (default 1080).
    #[schemars(range(min = 360, max = 2160))]
    pub height: Option<u32>,
    /// UI language for this run (default: the app's own setting).
    pub lang: Option<Lang>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NavigateArgs {
    /// Route: the text after '#', see list_routes. Letters, digits and / _ : . , = & - % only.
    #[schemars(length(min = 1, max = 200))]
    pub route: String,
}

#[derive(Debug, Deserialize, JsonSchema, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub enum Key {
    ArrowUp,
    ArrowDown,
    ArrowLeft,
    ArrowRight,
    Enter,
    Escape,
    Home,
    End,
    PageUp,
    PageDown,
    Tab,
    ContextMenu,
    /// Gamepad: A (accept)
    PadA,
    /// Gamepad: B (back)
    PadB,
    /// Gamepad: X (menu)
    PadX,
    /// Gamepad: Y (search)
    PadY,
    /// Gamepad: left bumper (previous tab)
    PadLb,
    /// Gamepad: right bumper (next tab)
    PadRb,
    /// Gamepad: left trigger (page up)
    PadLt,
    /// Gamepad: right trigger (page down)
    PadRt,
    PadUp,
    PadDown,
    PadLeft,
    PadRight,
    /// Gamepad: Start (settings)
    PadStart,
    /// Gamepad: View/Select (filters)
    PadSelect,
}

impl Key {
    /// The keyboard event that triggers the same command in ui/js/input.js.
    fn event(self) -> Value {
        use Key::*;
        let (key, ctrl) = match self {
            ArrowUp | PadUp => ("ArrowUp", false),
            ArrowDown | PadDown => ("ArrowDown", false),
            ArrowLeft | PadLeft => ("ArrowLeft", false),
            ArrowRight | PadRight => ("ArrowRight", false),
            Enter | PadA => ("Enter", false),
            Escape | PadB => ("Escape", false),
            Home => ("Home", false),
            End => ("End", false),
            PageUp | PadLt => ("PageUp", false),
            PageDown | PadRt => ("PageDown", false),
            Tab => ("Tab", false),
            ContextMenu | PadX => ("ContextMenu", false),
            PadY => ("k", true),
            PadLb => ("ArrowLeft", true),
            PadRb => ("ArrowRight", true),
            PadStart => (",", true),
            PadSelect => ("F2", false),
        };
        json!({ "key": key, "ctrl": ctrl })
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PressArgs {
    /// Keys / gamepad buttons in order (1 to 20).
    #[schemars(length(min = 1, max = 20))]
    pub keys: Vec<Key>,
    /// Pause after each key in ms (default 220).
    #[schemars(range(min = 0, max = 2000))]
    pub delay_ms: Option<u32>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ShotArgs {
    /// Extra wait before the picture, ms (default 300).
    #[schemars(range(min = 0, max = 5000))]
    pub settle_ms: Option<u32>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DomArgs {
    /// CSS selector (read only: nothing is changed in the page).
    #[schemars(length(min = 1, max = 200))]
    pub selector: String,
    /// Max elements (default 10).
    #[schemars(range(min = 1, max = 30))]
    pub limit: Option<u32>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TextArgs {
    /// CSS selector of one element (default: the whole app).
    #[schemars(length(max = 200))]
    pub selector: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Check {
    /// cut-off text and elements outside the window
    Clipping,
    /// is something clearly focused
    Focus,
    /// ru/en key parity, untranslated or broken texts on screen
    I18n,
    /// console errors and uncaught exceptions since the last look
    Console,
    /// every backend command has a mock in ui/mock*.js
    MockParity,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ChecksArgs {
    /// Which checks to run (default: all).
    #[schemars(length(max = 5))]
    pub checks: Option<Vec<Check>>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StopArgs {
    /// Also cancel a running build.
    pub build: Option<bool>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NoArgs {}

impl DevServer {
    pub fn new(repo: Repo) -> DevServer {
        let builder = Builder::new(&repo);
        DevServer { i: Arc::new(Inner { repo, builder, app: Mutex::new(None) }), tool_router: Self::tool_router() }
    }

    /// Runs `f` on a blocking thread with the running app, or says there is none.
    async fn with_app<T: Send + 'static>(&self, f: impl FnOnce(&mut App, &Repo) -> Result<T, String> + Send + 'static) -> Result<T, String> {
        let i = self.i.clone();
        let job = tokio::task::spawn_blocking(move || {
            let mut g = i.app.lock().unwrap_or_else(|p| p.into_inner());
            let Some(app) = g.as_mut() else { return Err("the app is not running: call launch first".to_string()) };
            if !app.alive() {
                *g = None;
                return Err("the app has exited: call launch again".to_string());
            }
            f(app, &i.repo)
        });
        match tokio::time::timeout(CALL_LIMIT, job).await {
            Ok(Ok(r)) => r,
            Ok(Err(_)) => Err("internal error".into()),
            Err(_) => Err("timed out".into()),
        }
    }
}

fn e2s(e: Box<dyn std::error::Error>) -> String {
    e.to_string()
}

#[tool_router]
impl DevServer {
    #[tool(
        description = "Build the selftest app (cargo build --release -p hex-app, own target dir and Tauri identifier local.hex.selftest.mcp). Returns after at most wait_secs: call again to follow a build that is still running.",
        annotations(title = "Build the selftest", read_only_hint = false, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn build_selftest(&self, Parameters(a): Parameters<BuildArgs>) -> Result<CallToolResult, McpError> {
        let i = self.i.clone();
        let started = match tokio::task::spawn_blocking({
            let i = i.clone();
            move || i.builder.start(&i.repo).map_err(e2s)
        })
        .await
        {
            Ok(Ok(s)) => s,
            Ok(Err(e)) => return fail(e),
            Err(_) => return fail("internal error"),
        };
        let deadline = tokio::time::Instant::now() + Duration::from_secs(a.wait_secs.unwrap_or(45).min(55) as u64);
        while matches!(i.builder.status(), Build::Running { .. }) && tokio::time::Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        let st = i.builder.status();
        let (state, secs, code) = match &st {
            Build::Running { since } => ("running", since.elapsed().as_secs(), None),
            Build::Done { secs } => ("done", *secs, None),
            Build::Failed { code, secs } => ("failed", *secs, *code),
            Build::Idle => ("idle", 0, None),
        };
        let v = json!({ "state": state, "startedNow": started, "secs": secs, "exitCode": code, "exe": i.repo.exe().to_string_lossy(), "logTail": i.builder.tail(if state == "failed" { 40 } else { 8 }) });
        if state == "failed" {
            Ok(CallToolResult::error(vec![text(&v)]))
        } else {
            ok(v)
        }
    }

    #[tool(
        description = "Start the selftest app off-screen (far outside every monitor, no taskbar button, never activated) with its own empty data folder, dry-run launches, no accounts/updates/art, and a loopback DevTools port. Replaces a running instance of its own.",
        annotations(title = "Launch off-screen", read_only_hint = false, destructive_hint = false, idempotent_hint = false, open_world_hint = false)
    )]
    async fn launch(&self, Parameters(a): Parameters<LaunchArgs>) -> Result<CallToolResult, McpError> {
        let mut route = a.route.unwrap_or_default();
        if !route_ok(&route) {
            return fail("route: letters, digits and / _ : . , = & - % only, up to 200 characters");
        }
        if let Some(l) = a.lang {
            route.push_str(if route.is_empty() { "home/0" } else { "" });
            route.push_str(match l {
                Lang::Ru => "&lang=ru",
                Lang::En => "&lang=en",
            });
        }
        let size = (a.width.unwrap_or(1920).clamp(640, 3840), a.height.unwrap_or(1080).clamp(360, 2160));
        let i = self.i.clone();
        let job = tokio::task::spawn_blocking(move || {
            let mut g = i.app.lock().unwrap_or_else(|p| p.into_inner());
            *g = None; // drops (kills) our previous child, nobody else's
            let app = App::start(&i.repo, &route, size).map_err(e2s)?;
            let v = json!({ "running": true, "pid": app.pid, "debugPort": app.port, "route": app.route, "window": [size.0, size.1], "dataDir": app.data.to_string_lossy() });
            *g = Some(app);
            Ok::<Value, String>(v)
        });
        match tokio::time::timeout(CALL_LIMIT, job).await {
            Ok(Ok(Ok(v))) => ok(v),
            Ok(Ok(Err(e))) => fail(e),
            _ => fail("the app did not start in time"),
        }
    }

    #[tool(
        description = "Open a route in the running app (the text after '#', see list_routes) and wait for it to settle.",
        annotations(title = "Navigate", read_only_hint = false, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn navigate(&self, Parameters(a): Parameters<NavigateArgs>) -> Result<CallToolResult, McpError> {
        let route = a.route.trim_start_matches('#').to_string();
        if !route_ok(&route) || route.is_empty() {
            return fail("route: letters, digits and / _ : . , = & - % only, up to 200 characters");
        }
        let r = self
            .with_app(move |app, _| {
                app.cdp.eval(&checks::navigate(&serde_json::to_string(&route).unwrap_or_default())).map_err(e2s)?;
                std::thread::sleep(Duration::from_millis(400));
                app.settle(1200).map_err(e2s)?;
                app.cdp.eval(checks::state_probe()).map_err(e2s)
            })
            .await;
        match r {
            Ok(v) => ok(v),
            Err(e) => fail(e),
        }
    }

    #[tool(
        description = "Press keyboard keys and gamepad buttons in sequence (the same events the app's input layer listens to). Returns the page state after the last key.",
        annotations(title = "Press keys", read_only_hint = false, destructive_hint = false, idempotent_hint = false, open_world_hint = false)
    )]
    async fn press(&self, Parameters(a): Parameters<PressArgs>) -> Result<CallToolResult, McpError> {
        if a.keys.is_empty() || a.keys.len() > 20 {
            return fail("keys: 1 to 20");
        }
        let spec = Value::Array(a.keys.iter().map(|k| k.event()).collect()).to_string();
        let delay = a.delay_ms.unwrap_or(220).min(2000);
        let r = self
            .with_app(move |app, _| {
                app.cdp.eval(&checks::press(&spec, delay)).map_err(e2s)?;
                app.cdp.pump(250).map_err(e2s)?;
                app.cdp.eval(checks::state_probe()).map_err(e2s)
            })
            .await;
        match r {
            Ok(v) => ok(v),
            Err(e) => fail(e),
        }
    }

    #[tool(
        description = "PNG screenshot of the app's own page (DevTools Page.captureScreenshot, never the screen).",
        annotations(title = "Screenshot", read_only_hint = true, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn screenshot(&self, Parameters(a): Parameters<ShotArgs>) -> Result<CallToolResult, McpError> {
        let wait = a.settle_ms.unwrap_or(300).min(5000) as u64;
        let r = self
            .with_app(move |app, _| {
                app.cdp.pump(wait).map_err(e2s)?;
                app.cdp.screenshot().map_err(e2s)
            })
            .await;
        match r {
            Ok(png) => Ok(CallToolResult::success(vec![ContentBlock::image(base64::engine::general_purpose::STANDARD.encode(png), "image/png")])),
            Err(e) => fail(e),
        }
    }

    #[tool(
        description = "Read elements of the page by CSS selector: path, visible text, rectangle, visibility and a few safe attributes. Read only.",
        annotations(title = "Read the DOM", read_only_hint = true, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn read_dom(&self, Parameters(a): Parameters<DomArgs>) -> Result<CallToolResult, McpError> {
        if !selector_ok(&a.selector) {
            return fail("selector: 1 to 200 characters");
        }
        let js = checks::read_dom(&serde_json::to_string(&a.selector).unwrap_or_default(), a.limit.unwrap_or(10).clamp(1, 30));
        match self.with_app(move |app, _| app.cdp.eval(&js).map_err(e2s)).await {
            Ok(v) => ok(v),
            Err(e) => fail(e),
        }
    }

    #[tool(
        description = "Visible text of one element (or the whole app), up to 6000 characters.",
        annotations(title = "Read text", read_only_hint = true, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn read_text(&self, Parameters(a): Parameters<TextArgs>) -> Result<CallToolResult, McpError> {
        let sel = a.selector.unwrap_or_else(|| "#app".into());
        if !selector_ok(&sel) {
            return fail("selector: 1 to 200 characters");
        }
        let js = checks::read_text(&serde_json::to_string(&sel).unwrap_or_default());
        match self.with_app(move |app, _| app.cdp.eval(&js).map_err(e2s)).await {
            Ok(v) => ok(v),
            Err(e) => fail(e),
        }
    }

    #[tool(
        description = "Basic UI checks on the current screen: clipping, focus, i18n (ru/en key parity from the source, broken or untranslated texts on screen), console errors, mock parity. The e2e branch will extend these.",
        annotations(title = "Run checks", read_only_hint = true, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn run_checks(&self, Parameters(a): Parameters<ChecksArgs>) -> Result<CallToolResult, McpError> {
        let want = |c: Check| a.checks.as_ref().map(|v| v.contains(&c)).unwrap_or(true);
        let (clip, foc, i18n, cons, parity) = (want(Check::Clipping), want(Check::Focus), want(Check::I18n), want(Check::Console), want(Check::MockParity));
        let r = self
            .with_app(move |app, repo| {
                let mut out = serde_json::Map::new();
                if clip {
                    out.insert("clipping".into(), app.cdp.eval(&checks::clipping()).map_err(e2s)?);
                }
                if foc {
                    out.insert("focus".into(), app.cdp.eval(&checks::focus()).map_err(e2s)?);
                }
                if i18n {
                    let mut v = app.cdp.eval(&checks::i18n_runtime()).map_err(e2s)?;
                    let (ru, en) = repo::i18n_keys(&repo.read("crates/hex-app/ui/js/i18n.js")?);
                    v["missingInEn"] = json!(ru.difference(&en).take(50).collect::<Vec<_>>());
                    v["missingInRu"] = json!(en.difference(&ru).take(50).collect::<Vec<_>>());
                    v["keys"] = json!({ "ru": ru.len(), "en": en.len() });
                    out.insert("i18n".into(), v);
                }
                if cons {
                    app.cdp.pump(300).map_err(e2s)?;
                    out.insert("console".into(), json!({ "errors": app.cdp.take_console() }));
                }
                if parity {
                    let mut mocks = Vec::new();
                    if let Ok(rd) = std::fs::read_dir(repo.ui()) {
                        for e in rd.flatten() {
                            let n = e.file_name().to_string_lossy().to_string();
                            if n.starts_with("mock") && n.ends_with(".js") {
                                if let Ok(s) = repo.read(&format!("crates/hex-app/ui/{n}")) {
                                    mocks.push(s);
                                }
                            }
                        }
                    }
                    let gaps = repo::mock_gaps(&repo.read("crates/hex-app/src/main.rs")?, &mocks);
                    out.insert("mockParity".into(), json!({ "commandsWithoutMock": gaps }));
                }
                Ok::<Value, String>(Value::Object(out))
            })
            .await;
        match r {
            Ok(mut v) => {
                let n = v.as_object().map(|o| o.values().map(count_findings).sum::<usize>()).unwrap_or(0);
                v["totalFindings"] = json!(n);
                ok(v)
            }
            Err(e) => fail(e),
        }
    }

    #[tool(
        description = "Routes the app understands (#view/...&flags), read from ui/js/hashstate.js. Pass the text after '#' to launch or navigate.",
        annotations(title = "List routes", read_only_hint = true, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn list_routes(&self, Parameters(_): Parameters<NoArgs>) -> Result<CallToolResult, McpError> {
        match self.i.repo.read("crates/hex-app/ui/js/hashstate.js") {
            Ok(s) => ok(repo::routes(&s)),
            Err(e) => fail(e),
        }
    }

    #[tool(
        description = "State of the build and of the running app.",
        annotations(title = "Status", read_only_hint = true, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn status(&self, Parameters(_): Parameters<NoArgs>) -> Result<CallToolResult, McpError> {
        let b = match self.i.builder.status() {
            Build::Idle => json!("idle"),
            Build::Running { since } => json!({ "running": since.elapsed().as_secs() }),
            Build::Done { secs } => json!({ "done": secs }),
            Build::Failed { code, .. } => json!({ "failed": code }),
        };
        let i = self.i.clone();
        let app = tokio::task::spawn_blocking(move || {
            let mut g = i.app.lock().unwrap_or_else(|p| p.into_inner());
            match g.as_mut() {
                Some(a) => {
                    if a.alive() {
                        json!({ "running": true, "pid": a.pid, "route": a.route })
                    } else {
                        json!({ "running": false })
                    }
                }
                None => json!({ "running": false }),
            }
        })
        .await
        .unwrap_or(json!({}));
        ok(json!({ "build": b, "exeBuilt": self.i.repo.exe().is_file(), "identifier": IDENTIFIER, "app": app, "repo": self.i.repo.root.to_string_lossy() }))
    }

    #[tool(
        description = "Stop the app this server started (only that process). With build=true a running selftest build is cancelled too.",
        annotations(title = "Stop", read_only_hint = false, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn stop(&self, Parameters(a): Parameters<StopArgs>) -> Result<CallToolResult, McpError> {
        let i = self.i.clone();
        let build = a.build.unwrap_or(false);
        let was = tokio::task::spawn_blocking(move || {
            if build {
                i.builder.stop();
            }
            let mut g = i.app.lock().unwrap_or_else(|p| p.into_inner());
            g.take().is_some()
        })
        .await
        .unwrap_or(false);
        ok(json!({ "stopped": was }))
    }
}

fn count_findings(v: &Value) -> usize {
    match v {
        Value::Object(o) => o
            .iter()
            .map(|(k, x)| {
                if matches!(k.as_str(), "findings" | "errors" | "commandsWithoutMock" | "missingInEn" | "missingInRu") {
                    x.as_array().map(|a| a.len()).unwrap_or(0)
                } else {
                    count_findings(x)
                }
            })
            .sum(),
        _ => 0,
    }
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for DevServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().enable_resources().build())
            .with_server_info(Implementation::new("hex-mcp-dev", env!("CARGO_PKG_VERSION")))
            .with_instructions("Development helper for the Hex Launcher repository. Typical run: build_selftest (repeat until done), launch (route), screenshot, press, run_checks, stop. Resources hex://docs/* hold AGENTS.md and the UI rules: read them before changing the UI.")
    }

    async fn list_resources(&self, _request: Option<PaginatedRequestParams>, _context: RequestContext<RoleServer>) -> Result<ListResourcesResult, McpError> {
        Ok(ListResourcesResult::with_all_items(DOCS.iter().map(|(uri, _, title)| Resource::new(*uri, *title).with_mime_type("text/markdown")).collect()))
    }

    async fn read_resource(&self, request: ReadResourceRequestParams, _context: RequestContext<RoleServer>) -> Result<ReadResourceResponse, McpError> {
        let Some((uri, rel, _)) = DOCS.iter().find(|(u, _, _)| *u == request.uri) else {
            return Err(McpError::resource_not_found("resource_not_found", Some(json!({ "uri": request.uri }))));
        };
        match self.i.repo.read(rel) {
            Ok(t) => Ok(ReadResourceResult::new(vec![ResourceContents::text(t, *uri).with_mime_type("text/markdown")]).into()),
            Err(e) => Err(McpError::internal_error(e, None)),
        }
    }
}
