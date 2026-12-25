//! Why something an addon answered is not shown: in words for its author, with the cure. The sanitisers drop what does not fit without a
//! word, because a user must never see it; in developer mode, and in `hex-addon test`, the same answer goes through here as well. Nothing is
//! decided here: every check asks the function the sanitiser asked.

use crate::content::{check_launch, clean_text, items_of, valid_art, valid_item_key, NoLaunch, Policy, MAX_ARG, MAX_ARGS, MAX_DATA_ART};
use crate::lint::near;
use crate::store::{DownloadState, ISSUES, KINDS};
use crate::uikit;
use serde_json::{Map, Value};

type Object = Map<String, Value>;

/// Of a long list the first few mistakes are enough: the rest is the same one again.
const SHOWN: usize = 5;

/// What the checks need to know about the addon.
pub(crate) struct Around<'a> {
    pub policy: &'a Policy,
    pub games_read: bool,
    /// Is this picture in the package?
    pub has_file: &'a dyn Fn(&str) -> bool,
}

/// The lists Hex asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum List {
    Tiles,
    Games,
    StoreGames,
    Downloads,
    ProviderGames,
    Offers,
}

impl List {
    fn fields(self) -> &'static [&'static str] {
        match self {
            List::Tiles => &["id", "title", "subtitle", "art", "launch", "game"],
            List::Games => &["id", "title", "subtitle", "art", "launch"],
            List::StoreGames => &["id", "title", "subtitle", "installed", "updateAvailable", "version", "sizeBytes", "art"],
            List::Downloads => &["game", "title", "kind", "state", "bytesDone", "bytesTotal", "speedBps", "issue", "error"],
            List::ProviderGames => &["id", "title", "installed", "subtitle", "art", "launch"],
            List::Offers => &["id", "title", "url", "art", "currency", "price", "regular"],
        }
    }
    fn max(self) -> usize {
        match self {
            List::Tiles => crate::content::MAX_TILES,
            List::Games => crate::content::MAX_ITEMS,
            List::StoreGames => crate::store::MAX_GAMES,
            List::Downloads => crate::store::MAX_DOWNLOADS,
            List::ProviderGames => crate::providers::MAX_PROVIDER_GAMES,
            List::Offers => crate::providers::MAX_OFFERS,
        }
    }
}

/// `"text"`, `12, a number`: a value as its author will recognise it.
fn said(v: &Value) -> String {
    let short: String = v.to_string().chars().take(60).collect();
    match v {
        Value::Number(_) => format!("{short}, a number"),
        Value::Bool(_) => format!("{short}, not a text"),
        Value::Null => "null".into(),
        _ => short,
    }
}

/// The field its author most likely meant, when a known one is missing and another one stands there.
fn meant(o: &Object, known: &[&str], out: &mut Vec<String>) {
    const OTHER_WORDS: [(&str, &str); 14] = [
        ("name", "title"),
        ("label", "title"),
        ("image", "art"),
        ("img", "art"),
        ("cover", "art"),
        ("icon", "art"),
        ("picture", "art"),
        ("url", "launch: { url }"),
        ("link", "launch: { url }"),
        ("description", "subtitle"),
        ("size", "sizeBytes"),
        ("status", "state"),
        ("progress", "bytesDone"),
        ("message", "error"),
    ];
    for k in o.keys().filter(|k| !known.contains(&k.as_str())) {
        let field = |want: &str| want.split(':').next().unwrap_or(want).to_string();
        let word = OTHER_WORDS.iter().find(|(a, b)| a == k && known.contains(&field(b).as_str())).map(|(_, b)| (*b).to_string());
        let word = word.or_else(|| near(k, known.iter().copied()).and_then(|h| h.split('"').nth(1).map(str::to_string)));
        if let Some(w) = word.filter(|w| !o.contains_key(&field(w))) {
            out.push(format!("Hex does not know \"{k}\" here. Did you mean {w}?"));
        }
    }
}

/// A text field: missing, or not a text.
fn text(o: &Object, k: &str, needed: bool, out: &mut Vec<String>) {
    match o.get(k) {
        None | Some(Value::Null) if needed => out.push(format!("it has no {k}")),
        None | Some(Value::Null) => {}
        Some(v) if !v.is_string() => out.push(format!("{k} is {}: write it as a text, for example String(value)", said(v))),
        Some(v) if needed && clean_text(v, 1).is_none() => out.push(format!("{k} is empty")),
        Some(_) => {}
    }
}

fn key(o: &Object, k: &str, out: &mut Vec<String>) {
    match o.get(k) {
        None | Some(Value::Null) => out.push(format!("it has no {k}")),
        Some(Value::String(s)) if valid_item_key(s) => {}
        Some(v @ Value::String(_)) => out.push(format!("{k} is {}: use letters, digits, . _ : and -, up to 64 of them", said(v))),
        Some(v) => out.push(format!("{k} is {}: it has to be a text", said(v))),
    }
}

fn picture(v: &Value, what: &str, a: &Around, out: &mut Vec<String>) {
    match v {
        Value::Null => {}
        Value::String(s) if s.starts_with("data:") && !valid_art(s) => {
            out.push(format!("{what} is not shown: a data: url is png, jpeg, webp or gif in base64, up to {} KB of it", MAX_DATA_ART / 1024));
        }
        Value::String(s) if s.contains("://") => {
            out.push(format!(
                "{what} is not shown: Hex loads no pictures from the web. Put the picture into the add-on (\"img/a.png\"), or a small data:image/...;base64 url"
            ));
        }
        Value::String(s) if !valid_art(s) => out.push(format!("{what} is not shown: {} is not a png, jpg or webp inside the add-on", said(v))),
        Value::String(s) if !s.starts_with("data:") && !(a.has_file)(s) => out.push(format!("{what} is not shown: {s} is not in the add-on's folder")),
        Value::String(_) => {}
        _ => out.push(format!("{what} is {}: it has to be a text", said(v))),
    }
}

fn number(o: &Object, k: &str, out: &mut Vec<String>) {
    if let Some(v) = o.get(k).filter(|v| !v.is_null() && !v.is_number()) {
        out.push(format!("{k} is {}: it has to be a number", said(v)));
    }
}

fn flag(o: &Object, k: &str, out: &mut Vec<String>) {
    if let Some(v) = o.get(k).filter(|v| !v.is_null() && !v.is_boolean()) {
        out.push(format!("{k} is {}: it has to be true or false", said(v)));
    }
}

/// Why Hex would not open this target. `None`: it would.
pub(crate) fn no_launch(v: &Value, policy: &Policy) -> Option<String> {
    let why = check_launch(v, policy).err()?;
    let Some(o) = v.as_object() else { return Some(format!("launch is {}: write launch: {{ url: 'https://...' }}", said(v))) };
    if let Some(u) = o.get("url") {
        let Some(s) = u.as_str() else { return Some(format!("the url of launch is {}: it has to be a text", said(u))) };
        if why == NoLaunch::Refused {
            return Some(format!("{s} is not opened: {}", crate::links::REFUSED));
        }
        return Some(if s.starts_with("http://") || s.starts_with("https://") {
            format!("{} is not opened: a page has a public host name, no login, no spaces and up to {} characters", said(u), crate::links::MAX_LINK)
        } else {
            format!("{} is not opened: only web pages and the pages of a store's client are, never links of other programs", said(u))
        });
    }
    let Some(exe) = o.get("exe") else { return Some("launch needs a url, or exe with the permission launch.exe".into()) };
    let args = o.get("args").is_none_or(|x| x.is_null() || x.as_array().is_some_and(|l| l.len() <= MAX_ARGS && l.iter().all(Value::is_string)));
    Some(if !args {
        format!("args of launch is a list of up to {MAX_ARGS} texts, one per argument: ['-windowed', '-w', '800']")
    } else if policy.roots.is_empty() {
        "a program is started only with the permission launch.exe, inside a folder the user picked on the add-on's page".into()
    } else if !exe.as_str().is_some_and(crate::programs::valid_program) {
        format!("{} is not started: it takes the full path of a program, and never one of the system, an interpreter or an installer", said(exe))
    } else if !exe.as_str().is_some_and(|e| policy.roots.iter().any(|r| crate::programs::within(e, r))) {
        format!("{} is outside the folders the user picked for this add-on", said(exe))
    } else {
        format!("an argument of launch is longer than {MAX_ARG} characters or holds signs nobody sees")
    })
}

fn entry(what: List, o: &Object, a: &Around, out: &mut Vec<String>) {
    let id = if what == List::Downloads { "game" } else { "id" };
    key(o, id, out);
    text(o, "title", what != List::Downloads, out);
    match what {
        List::Tiles | List::Games => {
            text(o, "subtitle", false, out);
            picture(o.get("art").unwrap_or(&Value::Null), "art", a, out);
            match o.get("launch") {
                None if what == List::Games => out.push("it has no launch: a game of the library needs what starts it".into()),
                None => {}
                Some(l) => out.extend(no_launch(l, a.policy)),
            }
            match o.get("game").filter(|_| what == List::Tiles) {
                None | Some(Value::Null) => {}
                Some(_) if !a.games_read => out.push("game needs the permission games.read".into()),
                Some(Value::String(s)) if valid_item_key(s) => {}
                Some(v) => out.push(format!("game is {}: take the id of a game as hex.games.list() gives it", said(v))),
            }
        }
        List::StoreGames | List::ProviderGames => {
            for k in ["installed", "updateAvailable"] {
                flag(o, k, out);
            }
            text(o, "subtitle", false, out);
            text(o, "version", false, out);
            number(o, "sizeBytes", out);
            match o.get("art") {
                Some(Value::Object(set)) => {
                    for (k, v) in set.iter().filter(|(k, _)| ["cover", "square", "hero", "logo", "icon"].contains(&k.as_str())) {
                        picture(v, &format!("art.{k}"), a, out);
                    }
                }
                Some(v) => picture(v, "art", a, out),
                None => {}
            }
            if o.get("updateAvailable") == Some(&Value::Bool(true)) && o.get("installed") != Some(&Value::Bool(true)) {
                out.push("updateAvailable counts only with installed: true".into());
            }
            if let Some(l) = o.get("launch").filter(|_| what == List::ProviderGames) {
                out.extend(no_launch(l, a.policy));
            }
        }
        List::Downloads => {
            let word = |k: &str, known: &[&str], out: &mut Vec<String>| {
                if let Some(v) = o.get(k).filter(|v| !v.is_null() && !v.as_str().is_some_and(|s| known.contains(&s))) {
                    out.push(format!("{k} is {}: one of {}", said(v), known.join(", ")));
                }
            };
            if o.get("state").is_none_or(Value::is_null) {
                out.push(format!("it has no state: one of {}", DownloadState::NAMES.join(", ")));
            }
            word("state", &DownloadState::NAMES, out);
            word("kind", &KINDS, out);
            word("issue", &ISSUES, out);
            for k in ["bytesDone", "bytesTotal", "speedBps"] {
                number(o, k, out);
            }
            let failed = o.get("state").and_then(Value::as_str) == Some("failed");
            for k in ["issue", "error"] {
                if !failed && o.get(k).is_some_and(|v| !v.is_null()) {
                    out.push(format!("{k} is shown only with state: 'failed'"));
                }
            }
        }
        List::Offers => {
            picture(o.get("art").unwrap_or(&Value::Null), "art", a, out);
            number(o, "price", out);
            number(o, "regular", out);
            if let Some(u) = o.get("url").filter(|u| !u.is_null()) {
                match u.as_str() {
                    Some(s) if s.starts_with("https://") => out.extend(no_launch(&serde_json::json!({ "url": s }), a.policy)),
                    _ => out.push(format!("url is {}: the page of an offer starts with https://", said(u))),
                }
            }
            let currency = o.get("currency").and_then(Value::as_str).is_some_and(|c| c.len() == 3 && c.bytes().all(|b| b.is_ascii_uppercase()));
            if o.get("price").is_some_and(Value::is_number) && !currency {
                out.push("a price is shown only with currency, three capital letters: currency: 'EUR'".into());
            }
        }
    }
    meant(o, what.fields(), out);
}

/// The notes about one list, the first few of them. Empty: Hex shows it as it was given.
pub(crate) fn list(what: List, v: &Value, a: &Around) -> Vec<String> {
    if !v.is_array() && !v.get("items").is_some_and(Value::is_array) {
        let got = match v {
            Value::Null => "nothing (is a return missing?)".into(),
            Value::Object(o) if !o.is_empty() => format!("an object with {}", o.keys().take(5).cloned().collect::<Vec<_>>().join(", ")),
            _ => said(v),
        };
        return vec![format!("the answer is not a list: Hex takes [...] or {{ items: [...] }}, and got {got}")];
    }
    let (all, mut out, mut seen) = (items_of(v), Vec::new(), std::collections::HashSet::new());
    let mut more = 0;
    for (i, x) in all.iter().enumerate() {
        let mut own = Vec::new();
        let id = x.get(if what == List::Downloads { "game" } else { "id" }).and_then(Value::as_str);
        match x.as_object() {
            Some(o) => entry(what, o, a, &mut own),
            None => own.push(format!("it is {}, not an object", said(x))),
        }
        if id.is_some_and(|s| !seen.insert(s)) {
            own.push("the same id twice: only the first one is kept".into());
        }
        if own.is_empty() {
            continue;
        }
        if out.len() >= SHOWN {
            more += 1;
            continue;
        }
        let name = id.or_else(|| x.get("title").and_then(Value::as_str)).map(|s| format!(" ({})", s.chars().take(40).collect::<String>())).unwrap_or_default();
        out.push(format!("entry {}{name}: {}", i + 1, own.join("; ")));
    }
    if more > 0 {
        out.push(format!("and {more} more entries with a mistake"));
    }
    if all.len() > what.max() {
        out.push(format!("{} entries: Hex takes the first {}", all.len(), what.max()));
    }
    out
}

/// The answer to something the user pressed: `{ toast }`, `{ launch }`, `{ play }`, or nothing.
pub(crate) fn answer(v: &Value, policy: &Policy, may_play: bool) -> Vec<String> {
    let mut out = Vec::new();
    match v {
        Value::Null => {}
        Value::Object(o) => {
            text(o, "toast", false, &mut out);
            if let Some(l) = o.get("launch").filter(|l| !l.is_null()) {
                out.extend(no_launch(l, policy));
            }
            match o.get("play") {
                None | Some(Value::Null) => {}
                Some(_) if !may_play => out.push("play needs the permission games.read".into()),
                Some(Value::String(s)) if valid_item_key(s) => {}
                Some(p) => out.push(format!("play is {}: take the id of a game as hex.games.list() gives it", said(p))),
            }
            for k in o.keys().filter(|k| !["toast", "launch", "play"].contains(&k.as_str())) {
                out.push(format!("Hex does not know \"{k}\" here: an answer is {{ toast }}, {{ launch }}, {{ play }} or nothing"));
            }
        }
        _ => out.push(format!("the answer is {}: Hex takes {{ toast }}, {{ launch }}, {{ play }} or nothing", said(v))),
    }
    out
}

/// The answer of a launch hook: `{ toast }` or nothing.
pub(crate) fn hook(v: &Value) -> Vec<String> {
    let mut out = Vec::new();
    match v {
        Value::Null => {}
        Value::Object(o) => {
            text(o, "toast", false, &mut out);
            for k in o.keys().filter(|k| *k != "toast") {
                out.push(format!("Hex does not know \"{k}\" here: the answer of a hook is {{ toast }} or nothing"));
            }
        }
        _ => out.push(format!("the answer is {}: Hex takes {{ toast }} or nothing", said(v))),
    }
    out
}

pub(crate) fn metadata(v: &Value, a: &Around) -> Vec<String> {
    const FIELDS: [&str; 6] = ["description", "developer", "publisher", "release", "genres", "art"];
    let mut out = Vec::new();
    let Some(o) = v.as_object() else {
        if !v.is_null() {
            out.push(format!("the answer is {}: Hex takes {{ {} }}", said(v), FIELDS.join(", ")));
        }
        return out;
    };
    for k in &FIELDS[..4] {
        text(o, k, false, &mut out);
    }
    match o.get("genres") {
        None | Some(Value::Null) => {}
        Some(Value::Array(l)) if l.iter().all(Value::is_string) => {}
        Some(g) => out.push(format!("genres is {}: a list of texts, ['Puzzle', 'Racing']", said(g))),
    }
    for (k, p) in o.get("art").and_then(Value::as_object).into_iter().flatten() {
        picture(p, &format!("art.{k}"), a, &mut out);
    }
    for k in o.keys().filter(|k| !FIELDS.contains(&k.as_str())) {
        out.push(format!("Hex does not show \"{k}\": the fields are {}. Anything else is a panel (gamePanels)", FIELDS.join(", ")));
    }
    out
}

/// `{ cover, square, hero, logo, icon }` of a provider.
pub(crate) fn art(v: &Value, a: &Around) -> Vec<String> {
    const FIELDS: [&str; 5] = ["cover", "square", "hero", "logo", "icon"];
    let mut out = Vec::new();
    match v {
        Value::Null => {}
        Value::Object(o) => {
            for (k, p) in o {
                if FIELDS.contains(&k.as_str()) {
                    picture(p, k, a, &mut out);
                } else {
                    out.push(format!("Hex does not know \"{k}\" here: the pictures are {}", FIELDS.join(", ")));
                }
            }
        }
        _ => out.push(format!("the answer is {}: Hex takes {{ {} }}", said(v), FIELDS.join(", "))),
    }
    out
}

/// The tree of a panel: every piece that is not drawn, by its place in it.
pub(crate) fn panel(v: &Value, a: &Around) -> Vec<String> {
    const TYPES: [&str; 9] = ["stack", "heading", "text", "row", "badge", "progress", "image", "button", "divider"];
    fn walk(v: &Value, at: &str, depth: usize, count: &mut usize, a: &Around, out: &mut Vec<String>) {
        let mut own = Vec::new();
        let Some(o) = v.as_object() else {
            out.push(format!("{at} is {}, not {{ type: ... }}", said(v)));
            return;
        };
        let kind = o.get("type").and_then(Value::as_str).unwrap_or_default();
        if !TYPES.contains(&kind) {
            let got = o.get("type").map_or("it has no type".into(), |t| format!("type is {}", said(t)));
            let hint = near(kind, TYPES).unwrap_or_else(|| format!("One of {}", TYPES.join(", ")));
            out.push(format!("{at} is not drawn: {got}. {hint}"));
            return;
        }
        *count += 1;
        match kind {
            "stack" => {
                if depth >= uikit::MAX_DEPTH {
                    out.push(format!("{at} is not drawn: stacks go {} deep", uikit::MAX_DEPTH));
                    return;
                }
                match o.get("children") {
                    Some(Value::Array(c)) => {
                        for (i, x) in c.iter().enumerate() {
                            walk(x, &format!("{at}.children[{i}]"), depth + 1, count, a, out);
                        }
                    }
                    _ => own.push("a stack needs children: [...]".into()),
                }
            }
            "heading" | "text" | "badge" => text(o, "text", true, &mut own),
            "row" => {
                text(o, "label", true, &mut own);
                text(o, "value", false, &mut own);
            }
            "progress" => match o.get("value").and_then(Value::as_f64) {
                None => own.push(format!("value is {}: a number from 0 to 1", o.get("value").map_or("missing".into(), said))),
                Some(n) if !(0.0..=1.0).contains(&n) => own.push(format!("value is {n}: it goes from 0 to 1, so 40 % is 0.4")),
                _ => {}
            },
            "image" => picture(o.get("src").unwrap_or(&Value::Null), "src", a, &mut own),
            "button" => {
                text(o, "label", true, &mut own);
                if !o.get("id").and_then(Value::as_str).is_some_and(uikit::button_id_ok) {
                    own.push(format!("id is {}: letters, digits, . _ and -, up to 32", o.get("id").map_or("missing".into(), said)));
                }
            }
            _ => {}
        }
        let known: &[&str] = match kind {
            "stack" => &["type", "children"],
            "heading" => &["type", "text"],
            "text" | "badge" => &["type", "text", "tone"],
            "row" => &["type", "label", "value"],
            "progress" => &["type", "value", "label"],
            "image" => &["type", "src", "alt"],
            "button" => &["type", "id", "label"],
            _ => &["type"],
        };
        // only when the piece is lost: a field too many does no harm
        if !own.is_empty() {
            const OTHER: [&str; 9] = ["text", "value", "label", "title", "name", "url", "art", "action", "items"];
            let free: Vec<&str> = known.iter().copied().filter(|k| !o.contains_key(*k)).collect();
            for k in o.keys().filter(|k| !known.contains(&k.as_str())) {
                let hint = near(k, free.iter().copied())
                    .or_else(|| (OTHER.contains(&k.as_str()) && free.len() == 1).then(|| format!("Did you mean \"{}\"?", free[0])));
                own.extend(hint.map(|h| format!("Hex does not know \"{k}\" here. {h}")));
            }
        }
        if let Some(t) = o.get("tone").filter(|t| !t.as_str().is_some_and(|t| ["good", "warn", "bad", "normal"].contains(&t))) {
            own.push(format!("tone is {}: good, warn or bad", said(t)));
        }
        if !own.is_empty() {
            out.push(format!("{at} ({kind}): {}", own.join("; ")));
        }
    }
    if v.is_null() {
        return Vec::new(); // nothing to say about this game
    }
    let root = v.get("ui").unwrap_or(v);
    let (mut out, mut count) = (Vec::new(), 0);
    if root.get("type").is_none() {
        return vec![format!("the answer is {}: Hex takes {{ ui: {{ type: 'stack', children: [...] }} }}, or null when there is nothing to show", said(v))];
    }
    walk(root, "ui", 0, &mut count, a, &mut out);
    out.truncate(SHOWN);
    if count > uikit::MAX_NODES {
        out.push(format!("{count} pieces: Hex draws the first {}", uikit::MAX_NODES));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::{sanitize_items, ItemRules};
    use serde_json::json;

    const NONE: Policy = Policy { roots: Vec::new(), answers_for: Vec::new() };

    fn around(f: impl Fn(&Around) -> Vec<String>) -> String {
        f(&Around { policy: &NONE, games_read: false, has_file: &|p| p == "img/a.png" }).join("\n")
    }

    fn has(text: &str, needles: &[&str]) {
        for n in needles {
            assert!(text.contains(n), "{n:?} in\n{text}");
        }
    }

    #[test]
    fn each_entry_says_what_is_wrong_and_the_cure() {
        let v = json!([
            { "id": "pebble 1", "title": "A" }, { "id": 5, "title": 7 }, { "id": "c", "name": "C" }, { "id": "d", "title": "D", "art": "https://x.example.com/a.png" },
            { "id": "d", "title": "D", "art": "img/b.png", "launch": { "url": "steam://run/730" }, "game": "steam:730" }, { "id": "e" }
        ]);
        let t = around(|a| list(List::Tiles, &v, a));
        has(&t, &["entry 1 (pebble 1): id is \"pebble 1\": use letters", "id is 5, a number", "title is 7, a number", "Did you mean title?"]);
        has(&t, &["no pictures from the web", "img/b.png is not in", "does more than show a page", "games.read", "same id twice", "and 1 more"]);
    }

    #[test]
    fn a_wrong_shape_is_named() {
        has(&around(|a| list(List::Games, &Value::Null, a)), &["is a return missing?"]);
        has(&around(|a| list(List::Games, &json!({ "games": [] }), a)), &["an object with games"]);
        has(&around(|a| list(List::Games, &json!([{ "id": "a", "title": "A" }]), a)), &["it has no launch"]);
        assert!(around(|a| list(List::Tiles, &json!([]), a)).is_empty());
    }

    #[test]
    fn downloads_and_offers() {
        let t = around(|a| list(List::Downloads, &json!([{ "game": "a", "state": "running" }, { "game": "b", "status": "done", "bytesDone": "5" }]), a));
        has(&t, &["state is \"running\": one of queued", "it has no state", "Did you mean state?", "bytesDone is \"5\": it has to be a number"]);
        let t = around(|a| list(List::Offers, &json!([{ "id": "a", "title": "A", "price": 5, "url": "http://a.example.com" }]), a));
        has(&t, &["only with currency", "starts with https://"]);
    }

    #[test]
    fn answers_and_panels() {
        let t = answer(&json!({ "text": "hi", "play": "steam:1", "launch": { "url": "mystore://x" } }), &NONE, false).join("\n");
        has(&t, &["\"text\"", "games.read", "never links of other programs"]);
        assert!(answer(&Value::Null, &NONE, false).is_empty() && hook(&json!({ "toast": "a" })).is_empty());
        has(&answer(&json!({ "launch": { "exe": "C:\\G\\a.exe" } }), &NONE, false).join(""), &["launch.exe"]);
        let tree = json!({ "ui": { "type": "stack", "children": [
            { "type": "row", "label": "Hours", "value": 12 }, { "type": "progress", "value": 40 }, { "type": "buton", "id": "a", "label": "A" }, { "type": "button", "id": "a b", "label": "A" }] } });
        let t = around(|a| panel(&tree, a));
        has(&t, &["ui.children[0] (row): value is 12, a number", "40 % is 0.4", "Did you mean \"button\"?", "id is \"a b\""]);
        has(&around(|a| panel(&json!([1]), a)), &["{ ui:"]);
        assert!(around(|a| panel(&Value::Null, a)).is_empty());
        has(&around(|a| metadata(&json!({ "series": "X", "genres": "RPG" }), a)), &["\"series\"", "genres is"]);
    }

    /// What is kept as it is has no note; what loses anything has one.
    #[test]
    fn the_notes_and_the_sanitiser_agree() {
        let rules = ItemRules { require_launch: false, policy: &NONE, allow_game: false, max: 30 };
        for (v, clean) in [
            (json!({ "id": "a", "title": "A", "art": "img/a.png", "launch": { "url": "https://example.com/a" } }), true),
            (json!({ "id": "a", "title": "A", "extra": 1 }), true),
            (json!({ "id": "a", "title": "A", "art": "../a.png" }), false),
            (json!({ "id": "a", "title": "A", "launch": { "url": "https://127.0.0.1/" } }), false),
            (json!({ "id": "a", "title": "\u{200b}" }), false),
            (json!({ "id": "a/b", "title": "A" }), false),
        ] {
            let l = json!([v]);
            let kept = sanitize_items(&l, rules);
            let whole = kept.first().is_some_and(|k| k.art.is_some() == v.get("art").is_some() && k.launch.is_some() == v.get("launch").is_some());
            assert_eq!(whole, clean, "{v}");
            assert_eq!(around(|a| list(List::Tiles, &l, a)).is_empty(), clean, "{v}");
        }
    }
}
