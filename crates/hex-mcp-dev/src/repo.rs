//! The repository this server works in: found once at start, every path is built from it (no path ever comes from a tool call),
//! plus the read-only source checks (routes, i18n keys, mock parity).
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

pub struct Repo {
    pub root: PathBuf,
    /// Where the selftest build and the run data go (`HEX_MCP_TARGET_DIR`, default `<repo>/target/mcp-selftest`).
    pub target: PathBuf,
}

/// The only documents served as resources: (uri, relative path, title).
pub const DOCS: [(&str, &str, &str); 3] = [
    ("hex://docs/agents", "AGENTS.md", "AGENTS.md: guide for coding agents"),
    ("hex://docs/ui-rules", "docs/ui-rules.md", "UI rules"),
    ("hex://docs/architecture", "docs/ARCHITECTURE.md", "Architecture"),
];

fn is_repo(p: &Path) -> bool {
    std::fs::read_to_string(p.join("Cargo.toml")).map(|s| s.contains("crates/hex-app")).unwrap_or(false) && p.join("crates/hex-app/ui").is_dir()
}

impl Repo {
    /// `HEX_REPO`, else the current directory or the nearest parent that is the Hex repository.
    pub fn find() -> Result<Repo, String> {
        let start = match std::env::var_os("HEX_REPO").filter(|v| !v.is_empty()) {
            Some(p) => PathBuf::from(p),
            None => std::env::current_dir().map_err(|e| e.to_string())?,
        };
        let mut dir = start.canonicalize().map_err(|e| format!("{}: {e}", start.display()))?;
        loop {
            if is_repo(&dir) {
                break;
            }
            if !dir.pop() {
                return Err(format!("{} is not inside the Hex Launcher repository (set HEX_REPO)", start.display()));
            }
        }
        let root = strip_unc(dir);
        let target = match std::env::var_os("HEX_MCP_TARGET_DIR").filter(|v| !v.is_empty()) {
            Some(t) => {
                let t = PathBuf::from(t);
                if t.is_absolute() {
                    t
                } else {
                    root.join(t)
                }
            }
            None => root.join("target").join("mcp-selftest"),
        };
        Ok(Repo { root, target })
    }

    pub fn exe(&self) -> PathBuf {
        self.target.join("release").join("hex-launcher.exe")
    }
    pub fn run_dir(&self) -> PathBuf {
        self.target.join("mcp-run")
    }
    pub fn ui(&self) -> PathBuf {
        self.root.join("crates/hex-app/ui")
    }

    /// Reads a file under the repo root (relative, no `..`), at most 2 MB.
    pub fn read(&self, rel: &str) -> Result<String, String> {
        if rel.contains("..") || Path::new(rel).is_absolute() {
            return Err("path outside the repository".into());
        }
        let p = self.root.join(rel);
        let c = p.canonicalize().map_err(|e| format!("{rel}: {e}"))?;
        if !strip_unc(c.clone()).starts_with(&self.root) {
            return Err("path outside the repository".into());
        }
        if std::fs::metadata(&c).map(|m| m.len() > 2 * 1024 * 1024).unwrap_or(true) {
            return Err(format!("{rel}: missing or too large"));
        }
        std::fs::read_to_string(&c).map_err(|e| format!("{rel}: {e}"))
    }
}

fn strip_unc(p: PathBuf) -> PathBuf {
    let s = p.to_string_lossy();
    match s.strip_prefix(r"\\?\") {
        Some(rest) => PathBuf::from(rest),
        None => p,
    }
}

/// Routes of the design-time hash syntax, read from `ui/js/hashstate.js` (its header comment lists them).
pub fn routes(hashstate_js: &str) -> serde_json::Value {
    let mut header: Vec<&str> = hashstate_js.lines().map_while(|l| l.strip_prefix("//")).map(str::trim).collect();
    let flags = header.iter().position(|l| l.starts_with("Flags after &")).map_or("", |i| header.remove(i)).to_string();
    let mut header = header.into_iter();
    let syntax = header.next().unwrap_or("").to_string();
    // a line each for screens that need more words
    let more: Vec<&str> = header.collect();
    let mut views = BTreeSet::new();
    for l in hashstate_js.lines() {
        let mut rest = l;
        while let Some(i) = rest.find("view === '") {
            let tail = &rest[i + 10..];
            if let Some(j) = tail.find('\'') {
                views.insert(tail[..j].to_string());
                rest = &tail[j..];
            } else {
                break;
            }
        }
    }
    let examples: Vec<String> = syntax
        .split(", #")
        .map(|s| s.trim().trim_start_matches('#').trim_start_matches("Design-time only (mock backend): #").trim_end_matches('.').to_string())
        .filter(|s| !s.is_empty())
        .collect();
    serde_json::json!({ "views": views, "examples": examples, "syntax": syntax, "more": more, "flags": flags, "note": "navigate(route) takes the text after '#', e.g. settings/mcp or home/0&lang=en" })
}

/// Keys of the `ru` and `en` dictionaries in `ui/js/i18n.js`: (ru, en).
pub fn i18n_keys(i18n_js: &str) -> (BTreeSet<String>, BTreeSet<String>) {
    let (mut ru, mut en) = (BTreeSet::new(), BTreeSet::new());
    let mut cur: Option<&mut BTreeSet<String>> = None;
    for l in i18n_js.lines() {
        if l.starts_with("const ru = {") {
            cur = Some(&mut ru);
            continue;
        }
        if l.starts_with("const en = {") {
            cur = Some(&mut en);
            continue;
        }
        if l.starts_with("};") {
            cur = None;
            continue;
        }
        if let Some(set) = cur.as_deref_mut() {
            let mut rest = l.trim_start();
            // every `'key':` at the start of an entry (entries share lines)
            while let Some(i) = rest.find("': ") {
                let head = &rest[..i];
                if let Some(s) = head.rfind('\'') {
                    let k = &head[s + 1..];
                    if !k.is_empty()
                        && k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'_' || b == b'-')
                        && k.contains('.')
                        && (s == 0 || head[..s].trim_end().ends_with(',') || head[..s].trim().is_empty())
                    {
                        set.insert(k.to_string());
                    }
                }
                rest = &rest[i + 3..];
                // skip the value string so keys inside texts are not read
                if let Some(q) = rest.strip_prefix('\'') {
                    let mut esc = false;
                    let mut end = None;
                    for (n, c) in q.char_indices() {
                        if esc {
                            esc = false;
                            continue;
                        }
                        if c == '\\' {
                            esc = true;
                            continue;
                        }
                        if c == '\'' {
                            end = Some(n);
                            break;
                        }
                    }
                    match end {
                        Some(n) => rest = &q[n + 1..],
                        None => break,
                    }
                }
            }
        }
    }
    (ru, en)
}

/// Backend commands in `main.rs` (`generate_handler!`) that no `ui/mock*.js` mentions: the mock must answer every command.
pub fn mock_gaps(main_rs: &str, mocks: &[String]) -> Vec<String> {
    let start = main_rs.find("generate_handler![").map(|i| i + 18).unwrap_or(0);
    let body = &main_rs[start..];
    let body = &body[..body.find("])").unwrap_or(body.len())];
    let mut gaps = Vec::new();
    for line in body.lines() {
        let l = line.trim().trim_end_matches(',');
        let Some(name) = l.rsplit("::").next().filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')) else { continue };
        if !mocks.iter().any(|m| m.contains(name)) {
            gaps.push(name.to_string());
        }
    }
    gaps
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routes_come_from_the_header_and_the_view_checks() {
        let js = "// Design-time only (mock backend): #home/<n>, #stats, #settings[/<page>].\n// #settings/phone&phon: the phone\n// Flags after &: pad / kbd, lang=en.\nif (view === 'home' || view === 'page') {}\nelse if (view === 'settings') {}";
        let r = routes(js);
        assert_eq!(r["views"], serde_json::json!(["home", "page", "settings"]));
        assert!(r["flags"].as_str().unwrap().contains("lang=en"));
        assert_eq!(r["more"], serde_json::json!(["#settings/phone&phon: the phone"]));
        let r = routes(include_str!("../../hex-app/ui/js/hashstate.js"));
        let flags = r["flags"].as_str().unwrap();
        assert!(["pad / kbd", "lang=en", "scale=125"].iter().all(|f| flags.contains(f)), "{flags}");
        assert!(r["more"].as_array().unwrap().iter().any(|l| l.as_str().unwrap().contains("#settings/phone&phon")));
    }

    #[test]
    fn i18n_key_reader() {
        let js = "const ru = {\n  // c\n  'a.b': 'x', 'a.c': 'text with 'quote' no', 'a.d': 'y',\n  'z.q': 'it\\'s',\n};\nconst en = {\n  'a.b': 'x', 'a.d': 'y',\n};\n";
        let (ru, en) = i18n_keys(js);
        assert!(ru.contains("a.b") && ru.contains("a.d") && ru.contains("z.q"));
        assert_eq!(en.len(), 2);
    }

    #[test]
    fn mock_parity() {
        let main = "generate_handler![\n  commands::get_library,\n  shop::shop_home,\n  diag::ui_log,\n])";
        assert_eq!(mock_gaps(main, &["get_library: () => 1, shop_home".to_string()]), vec!["ui_log"]);
    }
}
