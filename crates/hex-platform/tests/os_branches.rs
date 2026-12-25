//! Code that differs between operating systems belongs into hex-platform (docs/platform.md). This test counts what other crates do by
//! themselves and fails when a file gets more of it than `os_branches.txt` allows. When a file has less, lower the number there.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Crates that are not part of the app the user gets.
const TOOLS: &[&str] = &["hex-platform", "hex-e2e", "hex-perf", "hex-dev", "hex-mcp-dev", "hex-setup"];
const MARKS: &[&str] = &[
    "cfg(windows)",
    "cfg(unix)",
    "cfg(not(windows))",
    "cfg(not(unix))",
    "cfg!(windows)",
    "cfg!(unix)",
    "cfg!(not(windows))",
    "target_os",
    "winreg::",
    "windows_sys::",
];

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            sources(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") && !p.file_stem().is_some_and(|s| s == "tests" || s.to_string_lossy().ends_with("_tests")) {
            out.push(p);
        }
    }
}

/// Lines with a mark, before the test module and outside of comments.
fn count(text: &str) -> usize {
    let end = ["#[cfg(test)]\nmod ", "#[cfg(test)]\npub mod ", "#[cfg(test)]\npub(crate) mod ", "#[cfg(all(test"]
        .iter()
        .filter_map(|m| text.find(m))
        .min()
        .unwrap_or(text.len());
    let code = &text[..end];
    code.lines().filter(|l| !l.trim_start().starts_with("//") && MARKS.iter().any(|m| l.contains(m))).count()
}

#[test]
fn no_new_os_code_outside_of_the_platform_layer() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut files = Vec::new();
    for c in std::fs::read_dir(crates).unwrap().flatten() {
        if !TOOLS.contains(&c.file_name().to_string_lossy().as_ref()) {
            sources(&c.path().join("src"), &mut files);
        }
    }
    assert!(files.len() > 50, "the sources were not found");
    let allowed: BTreeMap<&str, usize> = include_str!("os_branches.txt")
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .map(|l| {
            let mut p = l.splitn(3, ' ');
            let (file, n, why) = (p.next().unwrap(), p.next().unwrap().parse().unwrap(), p.next().unwrap_or_default());
            assert!(why.len() > 10, "{file}: say why it stays");
            (file, n)
        })
        .collect();
    let mut wrong = Vec::new();
    for f in files {
        let name = f.strip_prefix(crates).unwrap().to_string_lossy().replace('\\', "/");
        let n = count(&std::fs::read_to_string(&f).unwrap().replace("\r\n", "\n"));
        let max = allowed.get(name.as_str()).copied().unwrap_or(0);
        if n > max {
            wrong.push(format!("{name} {n} (allowed: {max})"));
        }
    }
    assert!(
        wrong.is_empty(),
        "New OS code outside of hex-platform. Move it behind a capability, or change os_branches.txt with a reason:\n{}",
        wrong.join("\n")
    );
}
