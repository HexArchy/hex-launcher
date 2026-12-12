//! Static check of the UI stylesheets: what is animated (transitions, keyframes) and where `will-change` is used.
//! Rule (AGENTS.md): animate only `transform` and `opacity`. Layout properties are errors, paint-only ones (colour, shadow, filter) warnings.
use serde_json::{json, Value};
use std::path::Path;

const OK: &[&str] = &["transform", "opacity", "translate", "scale", "rotate", "visibility"];
const PAINT: &[&str] = &[
    "background",
    "background-color",
    "color",
    "border-color",
    "box-shadow",
    "outline",
    "outline-color",
    "outline-offset",
    "fill",
    "stroke",
    "filter",
    "backdrop-filter",
    "text-shadow",
    "caret-color",
    "stroke-dashoffset",
    "stroke-dasharray",
    "background-position",
    "clip-path",
    "mask-position",
];
const ALL: &str = "all";

#[derive(Default)]
pub struct Findings {
    pub errors: Vec<String>,
    pub warns: Vec<String>,
    pub will_change: Vec<String>,
    pub backdrop: Vec<String>,
}

fn strip_comments(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find("/*") {
        out.push_str(&rest[..i]);
        rest = match rest[i..].find("*/") {
            Some(j) => &rest[i + j + 2..],
            None => "",
        };
    }
    out.push_str(rest);
    out
}

/// Property names of a `transition` value ("opacity .2s ease, transform 1s" -> opacity, transform).
fn transition_props(v: &str) -> Vec<String> {
    let mut out = vec![];
    let mut depth = 0;
    let mut cur = String::new();
    let mut parts = vec![];
    for c in v.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => {
                parts.push(std::mem::take(&mut cur));
                continue;
            }
            _ => {}
        }
        cur.push(c);
    }
    parts.push(cur);
    for p in parts {
        let first = p.split_whitespace().next().unwrap_or("");
        if first.is_empty() || first == "none" || first.chars().next().is_some_and(|c| c.is_ascii_digit() || c == '.') || first.starts_with("var(") {
            continue;
        }
        out.push(first.to_string());
    }
    out
}

pub fn lint(css_dir: &Path) -> Findings {
    let mut f = Findings::default();
    let Ok(rd) = std::fs::read_dir(css_dir) else { return f };
    let mut files: Vec<_> = rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "css")).collect();
    files.sort();
    for path in files {
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let text = strip_comments(&std::fs::read_to_string(&path).unwrap_or_default());
        // walk rules: selector { decls } (keyframes nest one level)
        let b = text.as_bytes();
        let (mut i, mut depth, mut start) = (0usize, 0, 0usize);
        let mut kf_name: Option<String> = None;
        let mut kf_depth = 0;
        let mut sel_stack: Vec<String> = vec![];
        while i < b.len() {
            match b[i] {
                b'{' => {
                    let head = text[start..i].trim().to_string();
                    if head.starts_with("@keyframes") {
                        kf_name = Some(head.trim_start_matches("@keyframes").trim().to_string());
                        kf_depth = depth + 1;
                    }
                    sel_stack.push(head);
                    depth += 1;
                    start = i + 1;
                }
                b'}' => {
                    let body = &text[start..i];
                    let sel = sel_stack.pop().unwrap_or_default();
                    depth -= 1;
                    for decl in body.split(';') {
                        let Some((k, v)) = decl.split_once(':') else { continue };
                        let (k, v) = (k.trim(), v.trim().trim_end_matches("!important").trim());
                        let line = text[..start].matches('\n').count() + 1;
                        let at = format!("{name}:{line} {sel}");
                        if k == "will-change" && v != "auto" {
                            f.will_change.push(format!("{at}  will-change: {v}"));
                        }
                        if matches!(k, "backdrop-filter" | "-webkit-backdrop-filter") {
                            f.backdrop.push(format!("{at}  {k}: {v}"));
                        }
                        let mut props: Vec<String> = vec![];
                        if k == "transition" {
                            props = transition_props(v);
                        } else if k == "transition-property" {
                            props = v.split(',').map(|s| s.trim().to_string()).collect();
                        } else if let (Some(kf), true) = (&kf_name, depth >= kf_depth) {
                            if !matches!(k, "animation-timing-function") {
                                props.push(k.to_string());
                            }
                            let _ = kf;
                        }
                        for p in props {
                            let p = p.as_str();
                            if OK.contains(&p) || p.starts_with("--") || p == "none" {
                                continue;
                            }
                            if p == ALL {
                                f.errors.push(format!("{at}  {k}: all (everything animates, including layout)"));
                            } else if PAINT.contains(&p) {
                                f.warns.push(format!("{at}  animates {p} (paint, not compositor-only)"));
                            } else {
                                f.errors.push(format!("{at}  animates {p} (layout / unknown)"));
                            }
                        }
                    }
                    if kf_name.is_some() && depth < kf_depth {
                        kf_name = None;
                    }
                    start = i + 1;
                }
                b';' if depth == 0 => start = i + 1,
                _ => {}
            }
            i += 1;
        }
    }
    f
}

pub fn to_json(f: &Findings) -> Value {
    json!({ "errors": f.errors, "warnings": f.warns, "willChange": f.will_change, "backdropFilter": f.backdrop })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transition_lists_are_split_on_top_level_commas() {
        assert_eq!(transition_props("opacity .2s ease, transform var(--d) cubic-bezier(.2,0,0,1), width 1s"), vec!["opacity", "transform", "width"]);
        assert!(transition_props("none").is_empty());
    }

    #[test]
    fn finds_layout_animation_and_will_change() {
        let d = std::env::temp_dir().join(format!("hex-perf-lint-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("a.css"), ".a { transition: width .2s, opacity .2s, color 1s; will-change: transform }\n@keyframes k { from { left: 0; opacity: 0 } to { left: 9px; opacity: 1 } }\n.b { animation: k 1s }").unwrap();
        let f = lint(&d);
        assert!(f.errors.iter().any(|e| e.contains("width")), "{:?}", f.errors);
        assert!(f.errors.iter().any(|e| e.contains("left")), "{:?}", f.errors);
        assert!(f.warns.iter().any(|e| e.contains("color")));
        assert_eq!(f.will_change.len(), 1);
        let _ = std::fs::remove_dir_all(&d);
    }
}
