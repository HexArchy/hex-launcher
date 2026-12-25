//! What `hex-addon test` makes up: the settings, the library and the web. The author says it in `hexaddon.test.json` next to the manifest
//! (it never goes into a package), or on the command line.

use hex_addons::lint::near;
use hex_addons::net::FetchResponse;
use hex_addons::package::TEST_FILE;
use hex_addons::FetchRequest;
use serde_json::{json, Map, Value};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;

pub enum Page {
    Text {
        status: u16,
        text: String,
    },
    /// `--online`: what the web really said.
    Real(Result<FetchResponse, String>),
    NoAnswer,
    /// There are made-up pages, and none fits.
    Unknown,
}

pub struct MadeUp {
    pub settings: Vec<(String, Value)>,
    pub games: Vec<Value>,
    web: Map<String, Value>,
    pub online: bool,
    /// How often a page with `inTurn` was asked for.
    turns: RefCell<HashMap<String, usize>>,
}

fn read(file: &Path) -> Result<Map<String, Value>, String> {
    let name = file.display();
    let text = String::from_utf8(crate::read(file)?).map_err(|_| format!("{name}: save it as UTF-8 text"))?;
    match serde_json::from_str(text.trim_start_matches('\u{feff}')) {
        Ok(Value::Object(o)) => Ok(o),
        Ok(_) => Err(format!("{name}: the file must be one JSON object: {{ ... }}")),
        Err(e) => Err(format!("{name}:{}: not valid JSON: {e}", e.line())),
    }
}

fn part(o: &Map<String, Value>, k: &str) -> Result<Map<String, Value>, String> {
    match o.get(k) {
        None => Ok(Map::new()),
        Some(Value::Object(x)) => Ok(x.clone()),
        Some(_) => Err(format!("{TEST_FILE}: \"{k}\" must be an object: {{ ... }}")),
    }
}

/// `https://api.example.com/v1/games?x=1` -> `/v1/games`.
pub fn path_of(url: &str) -> &str {
    let after = url.split_once("://").map_or(url, |x| x.1);
    after.find('/').map_or(url, |i| after[i..].split('?').next().unwrap_or("/"))
}

impl MadeUp {
    /// The test file of the folder, then what the command line says on top. `sets`: `key=value`.
    pub fn load(dir: &Path, web: Option<&str>, sets: &[&str], online: bool) -> Result<MadeUp, String> {
        const KNOWN: [&str; 4] = ["$schema", "settings", "web", "games"];
        let file = dir.join(TEST_FILE);
        let own = if file.exists() { read(&file)? } else { Map::new() };
        if let Some(k) = own.keys().find(|k| !KNOWN.contains(&k.as_str())) {
            let hint = near(k, KNOWN).unwrap_or_else(|| "It may have \"settings\", \"web\" and \"games\".".into());
            return Err(format!("{TEST_FILE}: unknown field \"{k}\". {hint}"));
        }
        let mut settings: Vec<(String, Value)> = part(&own, "settings")?.into_iter().collect();
        for s in sets {
            let (k, v) = s.split_once('=').ok_or(format!("--set takes key=value, not \"{s}\""))?;
            settings.push((k.into(), json!(v)));
        }
        let mut pages = part(&own, "web")?;
        if let Some(f) = web {
            pages.extend(read(Path::new(f))?);
        }
        let games = match own.get("games") {
            None => Vec::new(),
            Some(Value::Array(l)) if l.iter().all(Value::is_object) => l.iter().filter_map(Value::as_object).map(crate::trial::game_of).collect(),
            Some(_) => return Err(format!("{TEST_FILE}: \"games\" must be a list: [{{ \"id\": \"steam:10\", \"title\": \"Ten\", \"installed\": true }}]")),
        };
        Ok(MadeUp { settings, games: if own.contains_key("games") { games } else { library() }, web: pages, online, turns: RefCell::default() })
    }

    /// Does every page answer `{}`, because nobody wrote one?
    pub fn blank(&self) -> bool {
        !self.online && self.web.is_empty()
    }

    pub fn about(&self) -> String {
        if self.online {
            "the real one (--online)".into()
        } else if self.web.is_empty() {
            format!("made up: every page answers {{}}. Write your own answers into {TEST_FILE}, or ask the real web with --online")
        } else {
            format!("made up: {} in {TEST_FILE} or --web", if self.web.len() == 1 { "1 page".into() } else { format!("{} pages", self.web.len()) })
        }
    }

    /// The page for a request: the longest key that is a part of the address. A key may name the method: `POST /games`.
    pub fn answer(&self, req: &FetchRequest) -> Page {
        if self.online {
            return Page::Real(hex_addons::net::execute(req));
        }
        if self.web.is_empty() {
            return Page::Text { status: 200, text: "{}".into() };
        }
        let fits = |k: &str| match k.split_once(' ') {
            Some((m, part)) if m == "GET" || m == "POST" => m == req.method && req.url.contains(part.trim()),
            _ => req.url.contains(k),
        };
        let Some((key, v)) = self.web.iter().filter(|(k, _)| fits(k)).max_by_key(|(k, _)| k.len()) else { return Page::Unknown };
        let v = match v.get("inTurn").and_then(Value::as_array).filter(|l| !l.is_empty()) {
            Some(l) => {
                let mut t = self.turns.borrow_mut();
                let n = t.entry(key.clone()).or_default();
                *n += 1;
                &l[(*n - 1).min(l.len() - 1)]
            }
            None => v,
        };
        let text = |v: &Value| v.as_str().map_or_else(|| v.to_string(), str::to_string);
        match (v, v.get("status").and_then(Value::as_u64), v.get("body")) {
            (Value::Null, ..) => Page::NoAnswer,
            (_, Some(status), Some(body)) => Page::Text { status: u16::try_from(status).unwrap_or(500), text: text(body) },
            _ => Page::Text { status: 200, text: text(v) },
        }
    }
}

/// The library of somebody who has nothing special.
fn library() -> Vec<Value> {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let day = |n: u64| now.saturating_sub(n * 86400);
    vec![
        json!({ "id": "steam:10", "title": "Ten", "source": "steam", "installed": true, "lastPlayed": day(400), "playtimeSeconds": 100, "favorite": false }),
        json!({ "id": "epic:two", "title": "Two", "source": "epic", "installed": true, "lastPlayed": day(1), "playtimeSeconds": 9000, "favorite": true }),
        json!({ "id": "gog:3", "title": "Three", "source": "gog", "installed": false, "lastPlayed": null, "playtimeSeconds": 0, "favorite": false }),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(method: &str, url: &str) -> FetchRequest {
        FetchRequest { url: url.into(), host: "a.example.com".into(), method: method.into(), headers: Vec::new(), body: None }
    }

    #[test]
    fn the_longest_part_wins_and_pages_come_in_turn() {
        let web = json!({ "/games": [1], "/games/pebble": { "status": 404, "body": "gone" }, "POST /games": "posted", "/down": null, "/queue": { "inTurn": [1, 2] } });
        let m = MadeUp { settings: vec![], games: vec![], web: web.as_object().unwrap().clone(), online: false, turns: RefCell::default() };
        let ask = |method, path: &str| match m.answer(&req(method, &format!("https://a.example.com{path}"))) {
            Page::Text { status, text } => format!("{status} {text}"),
            Page::NoAnswer => "none".into(),
            Page::Unknown => "unknown".into(),
            Page::Real(_) => "real".into(),
        };
        assert_eq!(ask("GET", "/games?x=1"), "200 [1]");
        assert_eq!(ask("GET", "/games/pebble"), "404 gone");
        assert_eq!(ask("POST", "/games"), "200 posted");
        assert_eq!((ask("GET", "/down"), ask("GET", "/up")), ("none".into(), "unknown".into()));
        assert_eq!([ask("GET", "/queue"), ask("GET", "/queue"), ask("GET", "/queue")], ["200 1", "200 2", "200 2"]);
        assert_eq!(path_of("https://a.example.com/v1/a?b=c"), "/v1/a");
    }
}
