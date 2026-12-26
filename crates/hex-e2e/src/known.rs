//! Findings that stood there before a change (`tests/e2e/known.txt`): they are reported and fail nothing, so what fails is new.
//! One in a line: case, check and element, with tabs between. Texts in quotes are left out of the element, a title may be another one.
use crate::cdp::Res;
use crate::report::{Case, Finding};
use std::collections::{BTreeSet, HashSet};
use std::path::Path;

fn bare(sel: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for c in sel.chars() {
        match c {
            '"' => inside = !inside,
            c if !inside => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn key(case: &str, f: &Finding) -> String {
    // without an element the words are all there is; their numbers change from run to run
    let of = if f.sel.is_empty() { bare(&f.msg).chars().filter(|c| !c.is_ascii_digit()).collect() } else { bare(&f.sel) };
    format!("{case}\t{}\t{of}", f.check)
}

pub fn read(file: Option<&Path>) -> Res<HashSet<String>> {
    let Some(file) = file else { return Ok(HashSet::new()) };
    let text = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
    Ok(text.lines().map(str::trim_end).filter(|l| !l.is_empty() && !l.starts_with('#')).map(String::from).collect())
}

pub fn mark(known: &HashSet<String>, c: &mut Case) {
    let name = c.name.clone();
    c.findings.iter_mut().filter(|f| f.severity == "error" && known.contains(&key(&name, f))).for_each(|f| f.severity = "known".into());
}

/// What would have to be in the file for this run to pass.
pub fn lines(cases: &[Case]) -> String {
    let all: BTreeSet<String> = cases.iter().flat_map(|c| c.findings.iter().filter(|f| f.severity == "error").map(|f| key(&c.name, f))).collect();
    all.into_iter().map(|l| l + "\n").collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_known_finding_fails_nothing_and_a_new_one_does() {
        let f = |check: &str, sel: &str, msg: &str| Finding { sel: sel.into(), ..Finding::new(check, "error", msg) };
        let mut c = Case {
            name: "home.kbd.ru".into(),
            findings: vec![f("reach", "button.tile \"Hades\"", "x 12"), f("focus", "", "after 3 keys")],
            ..Default::default()
        };
        let text = lines(std::slice::from_ref(&c));
        assert_eq!(text, "home.kbd.ru\tfocus\tafter  keys\nhome.kbd.ru\treach\tbutton.tile\n");
        let known: HashSet<String> = text.lines().map(String::from).collect();
        c.findings = vec![f("reach", "button.tile \"Celeste\"", "x 99"), f("focus", "", "after 7 keys"), f("clip", "button.tile", "cut")];
        mark(&known, &mut c);
        assert_eq!(c.errors(), 1, "{:?}", c.findings);
        assert_eq!(lines(&[c]), "home.kbd.ru\tclip\tbutton.tile\n");
        assert!(read(None).unwrap().is_empty() && read(Some(Path::new("not there"))).is_err());
    }
}
