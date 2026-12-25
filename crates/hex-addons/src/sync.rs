//! Keeps what authors read (`docs/addons.md`, `sdk/hexaddon.d.ts`, `sdk/hexaddon.schema.json`) in step with what the code does: names of
//! methods, handlers, events, permissions and error codes, and the limits. A failure here means: change the document too.

use crate::perms::{self, Permission, EVENTS, HOST_METHODS, METHODS};
use crate::{content, net, package, providers, ratelimit, storage, store, theme, uikit};
use serde_json::Value;
use std::collections::BTreeSet;
use std::sync::LazyLock;

static GUIDE: LazyLock<String> = LazyLock::new(|| include_str!("../../../docs/addons.md").replace("\r\n", "\n"));
static TYPES: LazyLock<String> = LazyLock::new(|| include_str!("../../../sdk/hexaddon.d.ts").replace("\r\n", "\n"));
const SCHEMA: &str = include_str!("../../../sdk/hexaddon.schema.json");
static FRAME: LazyLock<String> = LazyLock::new(|| include_str!("../../hex-app/ui/addon-runtime/frame.js").replace("\r\n", "\n"));
const CASES: &str = include_str!("../tests/manifests.json");

/// The guide as one line, so that a sentence may break anywhere.
fn guide() -> String {
    GUIDE.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn between<'a>(text: &'a str, from: &str, to: &str) -> &'a str {
    let t = text.split_once(from).unwrap_or_else(|| panic!("no {from:?}")).1;
    t.split_once(to).unwrap_or_else(|| panic!("no {to:?} after {from:?}")).0
}

/// Every `'word'` of a piece of JavaScript or TypeScript.
fn quoted(text: &str) -> BTreeSet<String> {
    let code: String = text.lines().map(|l| l.split("/**").next().unwrap_or("").split("//").next().unwrap_or("").to_string() + "\n").collect();
    code.split('\'').skip(1).step_by(2).map(str::to_string).collect()
}

fn set<'a>(it: impl IntoIterator<Item = &'a str>) -> BTreeSet<String> {
    it.into_iter().map(str::to_string).collect()
}

fn strings(v: &Value) -> BTreeSet<String> {
    v.as_array().expect("a list").iter().map(|x| x.as_str().expect("a string").to_string()).collect()
}

/// Permissions without a parameter (`net:` and `override:` have one).
fn plain_permissions() -> Vec<&'static str> {
    crate::lint::PERMISSIONS.to_vec()
}

#[test]
fn handlers_and_events() {
    let g = guide();
    let handlers = quoted(&between(&TYPES, "interface HexHandlers {", "\n}").replace("request:", "\n"));
    assert_eq!(handlers.iter().filter(|h| h.contains('.')).cloned().collect::<BTreeSet<_>>(), set(HOST_METHODS), "hexaddon.d.ts, HexHandlers");
    assert_eq!(quoted(between(&FRAME, "const HOST_METHODS = [", "];")), set(HOST_METHODS), "frame.js");
    let events: Vec<&str> = EVENTS.iter().map(|(n, _)| *n).collect();
    assert_eq!(quoted(between(&TYPES, "interface HexEvents {", "\n}")), set(events.iter().copied()), "hexaddon.d.ts, HexEvents");
    let schema: Value = serde_json::from_str(SCHEMA).unwrap();
    assert_eq!(strings(&schema["properties"]["contributes"]["properties"]["events"]["items"]["enum"]), set(events.iter().copied()), "schema, events");
    for h in HOST_METHODS {
        assert!(g.contains(&format!("`{h}`")), "the guide does not name the handler {h}");
    }
    for (e, p) in &EVENTS {
        assert!(g.contains(&format!("| `{e}` | `{p}` |")), "the guide does not say that {e} needs {p}");
    }
}

#[test]
fn methods_of_hex() {
    let g = guide();
    for m in METHODS {
        // (what the guide writes, the member in hexaddon.d.ts)
        let (call, member) = match m {
            "log" => ("hex.log.debug / info / warn / error(".to_string(), "log"),
            "host.info" => ("hex.info(".to_string(), "info"),
            _ => (format!("hex.{m}("), m.rsplit('.').next().unwrap()),
        };
        assert!(g.contains(&call), "the guide does not name {call}");
        let api = between(&TYPES, "interface HexApi {", "\n}\n");
        assert!([format!("{member}("), format!("{member}<"), format!("{member}:")].iter().any(|x| api.contains(x)), "hexaddon.d.ts has no {member}");
        assert!(perms::method_need(m).is_some(), "{m}");
        if perms::method_since(m) > 1 && m != "permissions.list" {
            let row = GUIDE.lines().find(|l| l.contains(&format!("| `{}", call.trim_end_matches('(')))).unwrap_or_else(|| panic!("no row for {call}"));
            assert!(row.contains("(API 2)"), "the guide does not say (API 2) at {call}");
        }
    }
}

#[test]
fn permissions() {
    let schema: Value = serde_json::from_str(SCHEMA).unwrap();
    let any = schema["properties"]["permissions"]["items"]["anyOf"].as_array().unwrap();
    let consts: BTreeSet<String> = any.iter().filter_map(|x| x["const"].as_str()).map(str::to_string).collect();
    assert_eq!(consts, set(plain_permissions()), "schema, permissions");
    assert_eq!(quoted(between(&TYPES, "type HexPermission =", ";")), set(plain_permissions()), "hexaddon.d.ts, HexPermission");
    let overrides: BTreeSet<String> = providers::BUILTIN.iter().map(|b| format!("override:{}", b.id)).collect();
    assert_eq!(any.iter().find(|x| !x["enum"].is_null()).map(|x| strings(&x["enum"])), Some(overrides), "schema, override:");
    assert_eq!(
        strings(&schema["properties"]["overrides"]["items"]["enum"]),
        providers::BUILTIN.iter().map(|b| b.id.to_string()).collect(),
        "schema, overrides"
    );
    for name in plain_permissions() {
        let p = Permission::parse(name).unwrap_or_else(|| panic!("lint.rs names {name}, perms.rs does not"));
        let row = GUIDE.lines().find(|l| l.starts_with(&format!("| `{name}` |"))).unwrap_or_else(|| panic!("no row for the permission {name}"));
        let risk = format!("{:?}", p.risk()).to_lowercase();
        assert!(row.split('|').nth(2).unwrap().contains(&risk), "the guide says another risk for {name} ({risk})");
        assert_eq!(row.contains("(API 2)"), p.since() == 2, "the guide and the API number of {name}");
    }
}

#[test]
fn error_codes() {
    // every code a call can fail with is written as ApiError::new("code", ...)
    let host = include_str!("host.rs").split("#[cfg(test)]").next().unwrap();
    let mut codes: BTreeSet<String> =
        host.split("ApiError::new(").skip(1).filter_map(|x| x.trim_start().strip_prefix('"')).map(|x| x.split('"').next().unwrap().to_string()).collect();
    codes.remove("link_refused"); // answers a launch, never a call of the add-on
    codes.insert("failed".into());
    assert_eq!(quoted(between(&TYPES, "type HexErrorCode =", ";\n")), codes, "hexaddon.d.ts, HexErrorCode");
    let list = between(&GUIDE, "whose `code` is one of", ";");
    for c in &codes {
        assert!(list.contains(&format!("`{c}`")), "the guide does not name the code {c}");
    }
}

#[test]
fn the_shape_of_the_schema() {
    let schema: Value = serde_json::from_str(SCHEMA).unwrap();
    let keys = |v: &Value| v.as_object().unwrap().keys().cloned().collect::<BTreeSet<String>>();
    let c = &schema["properties"]["contributes"]["properties"];
    // the parser names the fields it knows when it meets another one
    let known = |json: &str| {
        let e = crate::Manifest::read(json).unwrap_err().message;
        e.split('`').skip(3).step_by(2).map(String::from).collect::<BTreeSet<_>>()
    };
    assert_eq!(keys(&schema["properties"]), known(r#"{ "zz": 0 }"#), "top level");
    assert_eq!(keys(c), known(r#"{ "contributes": { "zz": 0 } }"#), "contributes");
    assert_eq!(strings(&c["stores"]["items"]["properties"]["capabilities"]["items"]["enum"]), set(store::CAPABILITIES), "stores");
    let provider = providers::Capability::ALL.iter().filter(|c| c.overridable()).map(|c| c.key());
    assert_eq!(strings(&c["provider"]["properties"]["capabilities"]["items"]["enum"]), set(provider), "provider");
    assert_eq!(keys(&c["themes"]["items"]["properties"]["vars"]["properties"]), set(theme::ALLOWED.iter().map(|(n, _)| *n)), "themes");
    assert_eq!(quoted(between(&TYPES, "type HexDownloadIssue =", ";")), set(store::ISSUES), "hexaddon.d.ts, HexDownloadIssue");
    assert_eq!(quoted(between(&TYPES, "type HexDownloadKind =", ";")), set(store::KINDS), "hexaddon.d.ts, HexDownloadKind");
}

#[test]
fn limits() {
    let g = guide();
    let kb = |n: usize| n / 1024;
    let mb = |n: u64| n / 1024 / 1024;
    let rate = ratelimit::RATES;
    let every = |per_sec: f64| (1.0 / per_sec).round() as u32;
    for s in [
        format!("{} files, {} MB per file, {} MB in total", package::MAX_FILES, mb(package::MAX_FILE), mb(package::MAX_TOTAL)),
        format!("entry script up to {} KB", kb(package::MAX_ENTRY)),
        format!("{} keys, {} KB per value, {} KB in total", storage::MAX_KEYS, kb(storage::MAX_VALUE_BYTES), kb(storage::MAX_TOTAL_BYTES)),
        format!("up to {} characters", storage::MAX_KEY_LEN),
        format!("body up to {} KB", kb(net::MAX_BODY_OUT)),
        format!("cut at {} KB", kb(net::MAX_BODY_IN)),
        format!("The url has up to {} characters", net::MAX_URL),
        format!("cut at {} characters, `subtitle` at {}", content::MAX_TITLE, content::MAX_SUBTITLE),
        format!("up to {} KB of base64", kb(content::MAX_DATA_ART)),
        format!("up to {}, {} characters each", content::MAX_ARGS, content::MAX_ARG),
        format!("A link has up to {} characters", crate::links::MAX_LINK),
        format!("answer `{{ items: [game, ...] }}` up to {}", content::MAX_ITEMS),
        format!("up to {} games, shown as", providers::MAX_PROVIDER_GAMES),
        format!("at most {} nodes, stacks up to {} deep", uikit::MAX_NODES, uikit::MAX_DEPTH),
        format!("{} calls/s (burst {}), of them {} writes/s (burst {})", rate.any.1, rate.any.0, rate.write.1, rate.write.0),
        format!("notifications a burst of {} then 1 per {} s", rate.notify.0, every(rate.notify.1)),
        format!("1 fetch per {} s (burst {})", every(rate.net.1), rate.net.0),
        format!("{}/s (burst {})", rate.log.1, rate.log.0),
        format!("{}/s (burst {})", rate.text.1, rate.text.0),
        format!("{} keys, {} characters per text", crate::texts::MAX_KEYS, crate::texts::MAX_TEXT),
        format!("asks Hex to request your rows, games and stores again; a burst of {}, then one per {} s", rate.refresh.0, every(rate.refresh.1)),
    ] {
        assert!(g.contains(&s), "the guide does not say {s:?}");
    }
    let t = TYPES.replace("\n   *", "").replace("  ", " ");
    for s in [
        format!("A burst of {}, then one per {} s", rate.refresh.0, every(rate.refresh.1)),
        format!("{} keys, {} KB per value, {} KB in total", storage::MAX_KEYS, kb(storage::MAX_VALUE_BYTES), kb(storage::MAX_TOTAL_BYTES)),
        format!("Up to {} KB, POST only", kb(net::MAX_BODY_OUT)),
        format!("longer than {} KB", kb(net::MAX_BODY_IN)),
        format!("url up to {} KB", kb(content::MAX_DATA_ART)),
    ] {
        assert!(t.contains(&s), "hexaddon.d.ts does not say {s:?}");
    }
}

/// The same manifests are judged by the editor schema in `tests/js/addonsdk.test.mjs`.
pub(crate) fn merge(a: &mut Value, patch: &Value) {
    let Value::Object(p) = patch else {
        *a = patch.clone();
        return;
    };
    if !a.is_object() {
        *a = serde_json::json!({});
    }
    let o = a.as_object_mut().unwrap();
    for (k, v) in p {
        if v.is_null() {
            o.remove(k);
        } else {
            merge(o.entry(k.clone()).or_insert(Value::Null), v);
        }
    }
}

#[test]
fn hex_and_the_schema_agree_on_manifests() {
    let cases: Value = serde_json::from_str(CASES).unwrap();
    for (list, good) in [("good", true), ("bad", false), ("hexOnly", false)] {
        for case in cases[list].as_array().unwrap() {
            let mut m = cases["base"].clone();
            merge(&mut m, &case[1]);
            let r = crate::manifest::Manifest::parse(&m.to_string());
            assert_eq!(r.is_ok(), good, "{list}: {}: {:?}", case[0], r.err());
        }
    }
}
