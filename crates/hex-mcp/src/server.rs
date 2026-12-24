//! The MCP server the app runs for AI assistants (tools only). Every call goes through one gate: rate limit, strict
//! argument check, confirmation for launching, and an audit line. Nothing here can run arbitrary code or read arbitrary files.

use crate::args::*;
use crate::audit::{tidy, AuditLog};
use crate::backend::{Backend, Decision};
use crate::limits::{Class, Limits, RateLimiter};
use rmcp::handler::server::common::{reject_cursor, schema_for_input};
use rmcp::model::*;
use rmcp::service::RequestContext;
use rmcp::{ErrorData as McpError, RoleServer, ServerHandler};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// The MCP revision this server is written for (rmcp 3.x speaks it and falls back to 2025-11-25 and older with older clients).
pub const PROTOCOL_VERSION: &str = "2026-07-28";

struct Shared {
    backend: Arc<dyn Backend>,
    limiter: Mutex<RateLimiter>,
    audit: Arc<AuditLog>,
    /// One launch question at a time: a second one waits, it never stacks dialogs.
    launch_gate: tokio::sync::Mutex<()>,
    /// After a refusal (or no answer) the next launch question waits: an assistant cannot nag with dialogs.
    cooldown_until: Mutex<Option<Instant>>,
    cooldown: std::time::Duration,
}

#[derive(Clone)]
pub struct UserServer {
    s: Arc<Shared>,
}

fn ann(title: &str, read_only: bool, open_world: bool) -> ToolAnnotations {
    // read-only tools change nothing; launch_game starts a program (not destructive, not idempotent)
    ToolAnnotations::from_raw(Some(title.to_string()), Some(read_only), Some(false), Some(read_only), Some(open_world))
}

fn tool<T: rmcp::schemars::JsonSchema + std::any::Any>(name: &'static str, description: &'static str, title: &str, read_only: bool, open_world: bool) -> Tool {
    Tool::new_with_raw(name, Some(description.into()), schema_for_input::<T>().expect("tool schema")).with_annotations(ann(title, read_only, open_world))
}

/// The tool table: name, description, schema, annotations. `friends_online` is added only when the Friends panel is on.
pub fn tools(friends: bool) -> Vec<Tool> {
    let mut v = vec![
        tool::<ListGames>("list_games", "List games in the user's Hex library (no hidden games). Filters: installed, favorite, launcher, status, collection, title text. Returns id, title, launcher, playtime in minutes, last played (unix seconds).", "List games", true, false),
        tool::<GameId>("game_info", "Details of one game by id: launcher, installed, playtime, last played, status, collections, session count and the last sessions.", "Game info", true, false),
        tool::<Recent>("recently_played", "Games played most recently, newest first.", "Recently played", true, false),
        tool::<NotPlayed>("not_played_for", "Games not played for at least N days (or never played): a backlog helper.", "Not played for", true, false),
        tool::<StatsArgs>("stats", "Play time: today / this week / this month, totals, a by-month breakdown of one year and the most played games.", "Play statistics", true, false),
        tool::<NoArgs>("wishlist_deals", "The user's store wishlist with current price, discount, the target price they set and whether it is reached (prices come from Hex's cache).", "Wishlist deals", true, true),
        tool::<SearchStore>("search_store", "Search the public game store (Steam) by name: title, price, discount, whether the user already owns it.", "Search the store", true, true),
        tool::<GameId>("launch_game", "Start an installed game. Hex always asks the user in the app first (once, or always for this assistant); without an answer nothing starts. Rate limited.", "Launch a game", false, false),
    ];
    if friends {
        v.push(tool::<NoArgs>(
            "friends_online",
            "Friends who are online or in a game right now (names, status, game title). Only when the user switched the Friends panel on.",
            "Friends online",
            true,
            true,
        ));
    }
    v
}

fn class_of(tool: &str) -> Class {
    match tool {
        "launch_game" => Class::Launch,
        "search_store" | "wishlist_deals" | "friends_online" => Class::Net,
        _ => Class::Read,
    }
}

fn ok_json(v: Value) -> CallToolResult {
    // structuredContent must be an object for older clients: lists are wrapped by the backend
    CallToolResult::structured(v)
}

fn fail(text: impl Into<String>) -> CallToolResult {
    CallToolResult::error(vec![ContentBlock::text(text.into())])
}

fn parse<T: serde::de::DeserializeOwned>(args: Option<serde_json::Map<String, Value>>) -> Result<T, String> {
    serde_json::from_value(Value::Object(args.unwrap_or_default())).map_err(|e| format!("invalid arguments: {e}"))
}

impl UserServer {
    pub fn new(backend: Arc<dyn Backend>, audit: Arc<AuditLog>, limits: Limits) -> UserServer {
        UserServer {
            s: Arc::new(Shared {
                backend,
                limiter: Mutex::new(RateLimiter::new(limits.clone())),
                audit,
                launch_gate: tokio::sync::Mutex::new(()),
                cooldown_until: Mutex::new(None),
                cooldown: limits.launch_cooldown,
            }),
        }
    }

    async fn blocking<T: Send + 'static>(&self, f: impl FnOnce(Arc<dyn Backend>) -> T + Send + 'static) -> Result<T, String> {
        let b = self.s.backend.clone();
        tokio::task::spawn_blocking(move || f(b)).await.map_err(|_| "the app could not answer".to_string())
    }

    /// Runs one tool. Returns the result and the audit outcome.
    async fn run(&self, client: &str, name: &str, args: Option<serde_json::Map<String, Value>>) -> (CallToolResult, &'static str) {
        macro_rules! args {
            ($t:ty) => {{
                match parse::<$t>(args) {
                    Ok(a) => a,
                    Err(e) => return (fail(e), "invalid"),
                }
            }};
        }
        macro_rules! checked {
            ($e:expr) => {
                if let Err(e) = $e {
                    return (fail(format!("invalid arguments: {e}")), "invalid");
                }
            };
        }
        macro_rules! answer {
            ($r:expr) => {
                match $r {
                    Ok(Ok(v)) => (ok_json(v), "ok"),
                    Ok(Err(e)) | Err(e) => (fail(e), "error"),
                }
            };
        }
        match name {
            "list_games" => {
                let a = args!(ListGames);
                checked!(a.check());
                answer!(self.blocking(move |b| b.list_games(&a)).await)
            }
            "game_info" => {
                let a = args!(GameId);
                checked!(a.check());
                answer!(self.blocking(move |b| b.game_info(&a.id)).await)
            }
            "recently_played" => {
                let a = args!(Recent);
                checked!(a.check());
                answer!(self.blocking(move |b| b.recently_played(a.limit.unwrap_or(10) as usize)).await)
            }
            "not_played_for" => {
                let a = args!(NotPlayed);
                checked!(a.check());
                answer!(self.blocking(move |b| b.not_played_for(a.days, a.limit.unwrap_or(20) as usize, a.installed.unwrap_or(true))).await)
            }
            "stats" => {
                let a = args!(StatsArgs);
                checked!(a.check());
                answer!(self.blocking(move |b| b.stats(a.year, a.tz_offset_min.unwrap_or(0))).await)
            }
            "wishlist_deals" => {
                let _ = args!(NoArgs);
                answer!(self.blocking(|b| b.wishlist_deals()).await)
            }
            "search_store" => {
                let a = args!(SearchStore);
                checked!(a.check());
                answer!(self.blocking(move |b| b.search_store(a.term.trim(), a.limit.unwrap_or(10) as usize)).await)
            }
            "friends_online" => {
                let _ = args!(NoArgs);
                if !self.s.backend.friends_enabled() {
                    return (fail("The Friends panel is switched off in Hex."), "error");
                }
                answer!(self.blocking(|b| b.friends_online()).await)
            }
            "launch_game" => {
                let a = args!(GameId);
                checked!(a.check());
                self.launch(client, a.id).await
            }
            _ => (fail(format!("unknown tool: {name}")), "invalid"),
        }
    }

    async fn launch(&self, client: &str, id: String) -> (CallToolResult, &'static str) {
        let _one_at_a_time = self.s.launch_gate.lock().await;
        let (c, i, sh) = (client.to_string(), id.clone(), self.s.clone());
        // Err carries the message for the assistant and the audit outcome.
        let asked = self
            .blocking(move |b| -> Result<(), (&'static str, &'static str)> {
                let Some(title) = b.game_title(&i) else { return Err(("no such installed game (use list_games with installed=true for ids)", "error")) };
                if b.client_trusted(&c) {
                    return Ok(());
                }
                if sh.cooldown_until.lock().unwrap_or_else(|p| p.into_inner()).is_some_and(|t| Instant::now() < t) {
                    return Err(("The user just declined a launch request; wait a bit before asking again.", "denied"));
                }
                let d = b.confirm_launch(&c, &i, &title);
                if matches!(d, Decision::Deny | Decision::Timeout) {
                    *sh.cooldown_until.lock().unwrap_or_else(|p| p.into_inner()) = Some(Instant::now() + sh.cooldown);
                }
                match d {
                    Decision::Once => Ok(()),
                    Decision::Always => {
                        b.trust_client(&c);
                        Ok(())
                    }
                    Decision::Deny => Err(("The user declined to start this game.", "denied")),
                    Decision::Timeout => Err(("The user did not answer in the app in time; nothing was started.", "denied")),
                }
            })
            .await;
        match asked {
            Ok(Ok(())) => {
                let i = id.clone();
                match self.blocking(move |b| b.launch(&i)).await {
                    Ok(Ok(())) => (ok_json(json!({ "launched": true, "id": id })), "ok"),
                    Ok(Err(e)) | Err(e) => (fail(format!("Hex could not start the game: {e}")), "error"),
                }
            }
            Ok(Err((msg, outcome))) => (fail(msg), outcome),
            Err(e) => (fail(e), "error"),
        }
    }
}

impl ServerHandler for UserServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("hex-launcher", env!("CARGO_PKG_VERSION")))
            .with_instructions("Hex Launcher: the user's own game library, stats and store wishlist, read-only, plus launch_game which the user confirms in the app every time (unless they chose \"always allow\"). Game ids come from list_games.")
    }

    async fn list_tools(&self, request: Option<PaginatedRequestParams>, context: RequestContext<RoleServer>) -> Result<ListToolsResult, McpError> {
        reject_cursor(request.as_ref())?;
        let new = context.protocol_version().is_some_and(|v| v >= ProtocolVersion::V_2026_07_28);
        let friends = self.s.backend.friends_enabled();
        Ok(ListToolsResult {
            result_type: Some(ResultType::COMPLETE),
            tools: tools(friends),
            meta: None,
            next_cursor: None,
            // the list depends on a setting the user can flip: do not let clients keep it
            ttl_ms: new.then_some(0),
            cache_scope: new.then_some(CacheScope::Private),
        })
    }

    fn get_tool(&self, name: &str) -> Option<Tool> {
        tools(self.s.backend.friends_enabled()).into_iter().find(|t| t.name == name)
    }

    async fn call_tool(&self, request: CallToolRequestParams, context: RequestContext<RoleServer>) -> Result<CallToolResponse, McpError> {
        let name = request.name.to_string();
        let client = context.client_info().map(|i| tidy(&i.name, 40)).filter(|n| !n.is_empty()).unwrap_or_else(|| "unknown client".into());
        let note = request.arguments.as_ref().map(|a| tidy(&Value::Object(a.clone()).to_string(), 100)).filter(|s| s != "{}").unwrap_or_default();
        if !tools(true).iter().any(|t| t.name == name) {
            self.s.audit.record(&client, &tidy(&name, 40), "invalid", "unknown tool");
            return Err(McpError::invalid_params(format!("unknown tool: {}", tidy(&name, 40)), None));
        }
        if let Some(why) = self.s.backend.closed() {
            self.s.audit.record(&client, &name, "denied", "");
            return Ok(fail(why.to_string()).into());
        }
        // One budget for every connection: the client-reported name is not an identity.
        let verdict = self.s.limiter.lock().unwrap_or_else(|p| p.into_inner()).check("*", class_of(&name), Instant::now());
        if let Err(wait) = verdict {
            self.s.audit.record(&client, &name, "limited", &note);
            return Ok(fail(format!("Too many calls: try again in {} s.", wait.as_secs())).into());
        }
        let (result, outcome) = self.run(&client, &name, request.arguments).await;
        self.s.audit.record(&client, &name, outcome, &note);
        Ok(result.into())
    }
}
