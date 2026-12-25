//! The native UI kit: addons describe a panel as a small tree of components, the host validates it and draws it with its own styles.
//! There is no markup, no CSS and no script in it: every string is plain text (set with `textContent`), images come from the package or a
//! small data: url. The tree is bounded (depth, node count, text length), so a panel can never become a wall of text or a layout hack.

use crate::content::valid_art;
use serde::Serialize;
use serde_json::Value;

pub const MAX_NODES: usize = 60;
pub const MAX_DEPTH: usize = 3;
pub const MAX_TEXT: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Tone {
    Normal,
    Good,
    Warn,
    Bad,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Node {
    /// A vertical group (the root is one too).
    Stack {
        children: Vec<Node>,
    },
    Heading {
        text: String,
    },
    Text {
        text: String,
        tone: Tone,
    },
    /// `label ... value` on one line.
    Row {
        label: String,
        value: String,
    },
    Badge {
        text: String,
        tone: Tone,
    },
    /// 0..=1.
    Progress {
        value: f64,
        label: Option<String>,
    },
    Image {
        src: String,
        alt: String,
    },
    /// Calls the panel handler again with `{ action: id }`.
    Button {
        id: String,
        label: String,
    },
    Divider,
}

fn text(o: &serde_json::Map<String, Value>, k: &str, max: usize) -> Option<String> {
    let s: String = o.get(k)?.as_str()?.chars().filter(|c| !c.is_control()).collect();
    let s = s.trim();
    (!s.is_empty()).then(|| s.chars().take(max).collect())
}

fn tone(o: &serde_json::Map<String, Value>) -> Tone {
    match o.get("tone").and_then(Value::as_str) {
        Some("good") => Tone::Good,
        Some("warn") => Tone::Warn,
        Some("bad") => Tone::Bad,
        _ => Tone::Normal,
    }
}

pub(crate) fn button_id_ok(s: &str) -> bool {
    !s.is_empty() && s.len() <= 32 && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
}

fn node(v: &Value, depth: usize, budget: &mut usize) -> Option<Node> {
    if *budget == 0 {
        return None;
    }
    let o = v.as_object()?;
    *budget -= 1;
    Some(match o.get("type")?.as_str()? {
        "stack" => {
            if depth >= MAX_DEPTH {
                return None;
            }
            let mut children = Vec::new();
            for c in o.get("children").and_then(Value::as_array).map(|a| a.as_slice()).unwrap_or(&[]) {
                if let Some(n) = node(c, depth + 1, budget) {
                    children.push(n);
                }
            }
            Node::Stack { children }
        }
        "heading" => Node::Heading { text: text(o, "text", 60)? },
        "text" => Node::Text { text: text(o, "text", MAX_TEXT)?, tone: tone(o) },
        "row" => Node::Row { label: text(o, "label", 60)?, value: text(o, "value", 80).unwrap_or_default() },
        "badge" => Node::Badge { text: text(o, "text", 24)?, tone: tone(o) },
        "progress" => {
            let n = o.get("value")?.as_f64().filter(|n| n.is_finite())?;
            Node::Progress { value: n.clamp(0.0, 1.0), label: text(o, "label", 40) }
        }
        "image" => {
            let src = o.get("src")?.as_str().filter(|s| valid_art(s))?.to_string();
            Node::Image { src, alt: text(o, "alt", 80).unwrap_or_default() }
        }
        "button" => Node::Button { id: o.get("id")?.as_str().filter(|s| button_id_ok(s))?.to_string(), label: text(o, "label", 40)? },
        "divider" => Node::Divider,
        _ => {
            *budget += 1;
            return None;
        }
    })
}

/// A panel answer: `{ ui: <node> }` or the node itself. Unknown components, bad fields and everything past the limits are dropped.
pub fn sanitize_panel(v: &Value) -> Option<Node> {
    let root = v.get("ui").unwrap_or(v);
    let mut budget = MAX_NODES;
    match node(root, 0, &mut budget)? {
        n @ Node::Stack { .. } => Some(n),
        other => Some(Node::Stack { children: vec![other] }),
    }
}

/// Buttons in a tree (the host only forwards actions that exist in the last answer).
pub fn button_ids(n: &Node) -> Vec<String> {
    match n {
        Node::Button { id, .. } => vec![id.clone()],
        Node::Stack { children } => children.iter().flat_map(button_ids).collect(),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_panel_is_reduced_to_known_components() {
        let n = sanitize_panel(&json!({ "ui": { "type": "stack", "children": [
            { "type": "heading", "text": "Hours" },
            { "type": "row", "label": "Played", "value": "12 h" },
            { "type": "progress", "value": 7, "label": "Done" },
            { "type": "badge", "text": "New", "tone": "good" },
            { "type": "image", "src": "img/a.png", "alt": "a" },
            { "type": "image", "src": "https://evil.example/x.png" },
            { "type": "html", "text": "<script>" },
            { "type": "button", "id": "open", "label": "Open" },
            { "type": "button", "id": "bad id", "label": "x" },
            { "type": "text", "text": "<b>plain</b>" } ] } }))
        .unwrap();
        let Node::Stack { children } = &n else { panic!() };
        assert_eq!(children.len(), 7);
        assert!(matches!(children[2], Node::Progress { value, .. } if value == 1.0));
        assert!(matches!(&children[6], Node::Text { text, .. } if text == "<b>plain</b>"));
        assert_eq!(button_ids(&n), ["open"]);
    }

    #[test]
    fn size_and_depth_are_bounded() {
        let many: Vec<Value> = (0..500).map(|i| json!({ "type": "text", "text": format!("t{i}") })).collect();
        let Node::Stack { children } = sanitize_panel(&json!({ "type": "stack", "children": many })).unwrap() else { panic!() };
        assert_eq!(children.len(), MAX_NODES - 1);
        let deep = json!({ "type": "stack", "children": [{ "type": "stack", "children": [{ "type": "stack", "children": [{ "type": "stack", "children": [{ "type": "text", "text": "deep" }] }] }] }] });
        let Node::Stack { children } = sanitize_panel(&deep).unwrap() else { panic!() };
        let Node::Stack { children } = &children[0] else { panic!() };
        let Node::Stack { children } = &children[0] else { panic!() };
        assert!(children.is_empty(), "the fourth level is cut");
        assert!(sanitize_panel(&json!("x")).is_none());
        assert!(matches!(sanitize_panel(&json!({ "type": "text", "text": "solo" })), Some(Node::Stack { .. })));
    }
}
