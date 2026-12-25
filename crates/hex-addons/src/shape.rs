//! hexaddon.json as its author sees it: the line of each field, and every value that has the wrong shape, all at once. The shapes come from the
//! schema editors use (`sdk/hexaddon.schema.json`). It only finds words: whether Hex takes the file is decided by [`crate::Manifest`].

use crate::lint::near;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::LazyLock;

static SCHEMA: LazyLock<Value> = LazyLock::new(|| serde_json::from_str(crate::author::SCHEMA).unwrap_or_default());

/// Where the fields of a JSON text stand: `contributes.homeSections.0.title` -> its line.
#[derive(Default)]
pub(crate) struct Places {
    lines: HashMap<String, usize>,
    /// `contributes.homeSections.recent` -> `contributes.homeSections.0`: the messages of Hex name an item by its id
    by_id: HashMap<String, String>,
}

impl Places {
    /// The text has been read by a JSON parser before, which is what bounds the depth and makes the scan simple.
    pub(crate) fn of(text: &str) -> Places {
        let mut s = Scan { b: text.as_bytes(), i: 0, line: 1, out: Places::default() };
        if serde_json::from_str::<serde::de::IgnoredAny>(text.trim_start_matches('\u{feff}')).is_ok() {
            s.i = if text.starts_with('\u{feff}') { 3 } else { 0 };
            s.value("");
        }
        s.out
    }

    /// The line of a field, or of the nearest thing around it that is there.
    pub(crate) fn line(&self, field: &str) -> Option<usize> {
        let mut at = String::new();
        let mut best = None;
        for step in field.split('.') {
            at = if at.is_empty() { step.to_string() } else { format!("{at}.{step}") };
            if let Some(real) = self.by_id.get(&at) {
                at.clone_from(real);
            }
            match self.lines.get(&at) {
                Some(l) => best = Some(*l),
                None => break,
            }
        }
        best
    }
}

struct Scan<'a> {
    b: &'a [u8],
    i: usize,
    line: usize,
    out: Places,
}

impl Scan<'_> {
    fn space(&mut self) -> u8 {
        while let Some(c) = self.b.get(self.i).filter(|c| c.is_ascii_whitespace()) {
            self.line += usize::from(*c == b'\n');
            self.i += 1;
        }
        self.b.get(self.i).copied().unwrap_or(0)
    }

    fn string(&mut self) -> String {
        let from = self.i;
        self.i += 1;
        while self.i < self.b.len() && self.b[self.i] != b'"' {
            self.i += if self.b[self.i] == b'\\' { 2 } else { 1 };
        }
        self.i += 1;
        self.b.get(from..self.i).and_then(|s| serde_json::from_slice(s).ok()).unwrap_or_default()
    }

    /// Reads one value; gives the text of a string back.
    fn value(&mut self, at: &str) -> Option<String> {
        let sub = |k: &str| if at.is_empty() { k.to_string() } else { format!("{at}.{k}") };
        match self.space() {
            b'"' => return Some(self.string()),
            b'{' => {
                self.i += 1;
                while self.space() == b'"' {
                    let line = self.line;
                    let k = self.string();
                    let here = sub(&k);
                    self.out.lines.insert(here.clone(), line);
                    self.space();
                    self.i += 1; // :
                    let v = self.value(&here);
                    if let Some((list, _)) = at.rsplit_once('.').filter(|(_, n)| matches!(k.as_str(), "id" | "key") && n.bytes().all(|b| b.is_ascii_digit())) {
                        self.out.by_id.entry(format!("{list}.{}", v.unwrap_or_default())).or_insert_with(|| at.to_string());
                    }
                    if self.space() == b',' {
                        self.i += 1;
                    }
                }
                self.i += 1;
            }
            b'[' => {
                self.i += 1;
                let mut n = 0;
                while !matches!(self.space(), b']' | 0) {
                    let here = sub(&n.to_string());
                    self.out.lines.insert(here.clone(), self.line);
                    self.value(&here);
                    n += 1;
                    if self.space() == b',' {
                        self.i += 1;
                    }
                }
                self.i += 1;
            }
            _ => {
                while self.b.get(self.i).is_some_and(|c| !c.is_ascii_whitespace() && !matches!(c, b',' | b']' | b'}')) {
                    self.i += 1;
                }
            }
        }
        None
    }
}

/// A value of the wrong shape: its field, what is wrong, the cure.
pub(crate) type Wrong = (String, String, Option<String>);

/// Everything in the manifest that does not have the shape of the schema. Limits, names and permissions are not looked at: the manifest
/// parser says those better.
pub(crate) fn wrong(v: &Value) -> Vec<Wrong> {
    let mut out = Vec::new();
    walk(v, &SCHEMA, "", &mut out);
    out
}

fn kind(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "true or false",
        Value::Number(_) => "a number",
        Value::String(_) => "a text",
        Value::Array(_) => "a list",
        Value::Object(_) => "an object",
    }
}

/// What many look for first, and "did you mean tasks" does not help them.
const NO_PAGE: &str = "An add-on has no tab or page of its own. Take homeSections (a row on Home), gamePanels (a block in Manage game) or commands (buttons on the page of the add-on).";

fn walk(v: &Value, schema: &Value, at: &str, out: &mut Vec<Wrong>) {
    let sub = |k: &str| if at.is_empty() { k.to_string() } else { format!("{at}.{k}") };
    if let Some(name) = schema["$ref"].as_str().and_then(|r| r.strip_prefix("#/definitions/")) {
        return walk(v, &SCHEMA["definitions"][name], at, out);
    }
    if schema["oneOf"].is_array() {
        // the only choice there is: a text, or one per language
        let fits = v.is_string() || v.as_object().is_some_and(|o| !o.is_empty() && o.values().all(Value::is_string));
        if !fits {
            let cure = "Write \"a text\", or one per language: { \"en\": \"...\", \"ru\": \"...\" }";
            out.push((at.into(), format!("is {}, and has to be a text", kind(v)), Some(cure.into())));
        }
        return;
    }
    if let Some(known) = schema["enum"].as_array().filter(|k| k.iter().all(Value::is_string) && at != "contributes.events") {
        if !known.contains(v) {
            let names: Vec<&str> = known.iter().filter_map(Value::as_str).collect();
            let hint = v.as_str().and_then(|s| near(s, names.iter().copied()));
            out.push((at.into(), format!("is {v}, and has to be one of: {}", names.join(", ")), hint));
        }
        return;
    }
    let (want, fits, cure) = match schema["type"].as_str() {
        Some("object") => ("an object", v.is_object(), Some("Write { ... }")),
        Some("array") => ("a list", v.is_array(), Some("Put it into square brackets: [ ... ]")),
        Some("string") => ("a text", v.is_string(), Some("Put it into double quotes")),
        Some("integer") => ("a whole number", v.is_u64() || v.is_i64(), Some("Write it without quotes and without a fraction")),
        Some("number") => ("a number", v.is_number(), Some("Write it without quotes")),
        Some("boolean") => ("true or false", v.is_boolean(), Some("Write it without quotes")),
        _ => return,
    };
    if !fits {
        out.push((at.into(), format!("is {}, and has to be {want}", kind(v)), cure.map(String::from)));
        return;
    }
    match v {
        Value::Object(o) => {
            let known = schema["properties"].as_object();
            let names = || known.into_iter().flat_map(|p| p.keys().map(String::as_str));
            for (k, x) in o {
                match known.and_then(|p| p.get(k)) {
                    Some(s) => walk(x, s, &sub(k), out),
                    None if schema["additionalProperties"] == Value::Bool(false) => {
                        let page = at == "contributes" && ["tab", "tabs", "page", "pages", "view", "views", "screen", "screens"].contains(&k.as_str());
                        let hint = page
                            .then(|| NO_PAGE.to_string())
                            .or_else(|| near(k, names().filter(|n| !o.contains_key(*n))))
                            .or_else(|| (known?.len() <= 12).then(|| format!("Known here: {}", names().collect::<Vec<_>>().join(", "))));
                        out.push((sub(k), "unknown field".into(), hint));
                    }
                    None => walk(x, &schema["additionalProperties"], &sub(k), out),
                }
            }
            for k in schema["required"].as_array().into_iter().flatten().filter_map(Value::as_str).filter(|k| !o.contains_key(*k)) {
                out.push((sub(k), "required field is missing".into(), example(k).map(|e| format!("Add \"{k}\": {e}"))));
            }
        }
        // what a permission may be is said better elsewhere
        Value::Array(a) => a.iter().enumerate().for_each(|(i, x)| walk(x, &schema["items"], &sub(&i.to_string()), out)),
        _ => {}
    }
}

fn example(field: &str) -> Option<&'static str> {
    Some(match field {
        "id" => "\"my-row\"",
        "title" | "name" | "label" => "\"The name people see\"",
        "key" => "\"myKey\"",
        "type" => "\"toggle\", or \"number\", \"choice\", \"text\"",
        "when" => "\"before\", or \"after\"",
        "kind" => "\"deals\"",
        "everyMinutes" => "60",
        "image" => "\"img/picture.jpg\"",
        "capabilities" => "[\"library\"]",
        "vars" => "{ \"--accent\": \"120 160 255\" }",
        "value" => "\"a\"",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn fields_have_lines_by_number_and_by_id() {
        let t = "\u{feff}{\n \"id\": \"a\\\"b\",\n \"contributes\": {\n  \"tasks\": [\n   { \"id\": \"x\" },\n   { \"id\": \"y\",\n     \"everyMinutes\": 5 } ] },\n \"permissions\": [ \"a\",\n  \"b\" ] }";
        let p = Places::of(t);
        for (field, line) in
            [("id", 2), ("contributes.tasks.0", 5), ("contributes.tasks.y.everyMinutes", 7), ("contributes.tasks.y.nothing", 6), ("permissions.1", 9)]
        {
            assert_eq!(p.line(field), Some(line), "{field}");
        }
        assert_eq!(p.line("nope"), None);
        assert_eq!(Places::of("{ \"a\": ").line("a"), None);
    }

    #[test]
    fn every_wrong_shape_is_named_with_a_cure() {
        let v = json!({ "id": "a.b", "name": 5, "version": 1, "contributes": {
            "stores": { "id": "a" },
            "tasks": [{ "id": "t", "everyMinutes": "60" }, { "everyMinute": 60 }],
            "tabs": [],
            "settings": [{ "key": "k", "type": "string", "titel": "K" }] } });
        let t = wrong(&v).into_iter().map(|(f, m, h)| format!("{f} {m} {}\n", h.unwrap_or_default())).collect::<String>();
        for n in [
            "name is a number, and has to be a text",
            "version is a number",
            "contributes.stores is an object, and has to be a list Put it into square brackets",
            "contributes.tasks.0.everyMinutes is a text, and has to be a whole number",
            "contributes.tasks.1.everyMinute unknown field Did you mean \"everyMinutes\"?",
            "contributes.tasks.1.id required field is missing",
            "contributes.settings.0.type is \"string\", and has to be one of: toggle, number, choice, text",
            "contributes.settings.0.label required",
            "contributes.tabs unknown field An add-on has no tab",
            "author required",
        ] {
            assert!(t.contains(n), "{n:?} in\n{t}");
        }
    }

    /// The shapes are hints, so they must never find fault with a manifest Hex takes.
    #[test]
    fn what_hex_takes_has_the_right_shape() {
        let all: Value = serde_json::from_str(include_str!("../tests/manifests.json")).unwrap();
        for g in all["good"].as_array().unwrap() {
            let mut m = all["base"].clone();
            crate::sync::merge(&mut m, &g[1]);
            assert!(wrong(&m).is_empty(), "{}: {:?}", g[0], wrong(&m));
        }
    }
}
