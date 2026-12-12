//! Result types and the HTML / JSON report.
use serde::{Deserialize, Serialize};
use std::fmt::Write;

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Finding {
    pub check: String,
    /// error | warn | info
    pub severity: String,
    pub msg: String,
    #[serde(default)]
    pub sel: String,
}

impl Finding {
    pub fn new(check: &str, severity: &str, msg: impl Into<String>) -> Finding {
        Finding { check: check.into(), severity: severity.into(), msg: msg.into(), sel: String::new() }
    }
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Shot {
    pub name: String,
    /// images relative to the report folder
    pub actual: String,
    pub baseline: Option<String>,
    pub diff: Option<String>,
    /// ok | changed | new | updated | size | skipped
    pub status: String,
    pub changed_pct: f64,
    pub layout_changed: usize,
    pub layout_notes: Vec<String>,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Case {
    pub name: String,
    pub route: String,
    pub findings: Vec<Finding>,
    pub shots: Vec<Shot>,
    pub suppressed: usize,
    pub ms: u128,
}

impl Case {
    pub fn errors(&self) -> usize {
        self.findings.iter().filter(|f| f.severity == "error").count()
    }
    pub fn warns(&self) -> usize {
        self.findings.iter().filter(|f| f.severity == "warn").count()
    }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

pub fn html(cases: &[Case], title: &str) -> String {
    let (e, w): (usize, usize) = cases.iter().fold((0, 0), |a, c| (a.0 + c.errors(), a.1 + c.warns()));
    let mut s = String::new();
    let _ = write!(
        s,
        "<!doctype html><meta charset=utf-8><title>{t}</title><style>\
body{{font:14px/1.45 Segoe UI,sans-serif;background:#111;color:#ddd;margin:24px}}h1{{font-weight:500}}\
.ok{{color:#7c7}}.bad{{color:#f77}}.warn{{color:#eb6}}a{{color:#9cf}}table{{border-collapse:collapse}}td,th{{padding:3px 10px;text-align:left}}\
section{{border-top:1px solid #333;margin-top:18px;padding-top:8px}}code{{color:#9ab}}\
.imgs{{display:flex;gap:10px;flex-wrap:wrap}}figure{{margin:0}}figcaption{{font-size:12px;color:#999}}img{{width:420px;border:1px solid #333}}\
li{{margin:2px 0}}small{{color:#889}}</style><h1>{t}</h1><p>{n} cases, <span class={ec}>{e} errors</span>, <span class=warn>{w} warnings</span></p><table>",
        t = esc(title),
        n = cases.len(),
        ec = if e > 0 { "bad" } else { "ok" },
    );
    for c in cases {
        let _ = write!(
            s,
            "<tr><td><a href=\"#{id}\">{n}</a><td class={cl}>{e} err<td class=warn>{w} warn<td>{m} ms",
            id = esc(&c.name),
            n = esc(&c.name),
            cl = if c.errors() > 0 { "bad" } else { "ok" },
            e = c.errors(),
            w = c.warns(),
            m = c.ms
        );
    }
    s.push_str("</table>");
    for c in cases {
        let _ = write!(s, "<section id=\"{id}\"><h2>{n} <small>#{r}</small></h2>", id = esc(&c.name), n = esc(&c.name), r = esc(&c.route));
        if c.suppressed > 0 {
            let _ = write!(s, "<small>{} findings hidden by [[allow]] in flows.toml</small>", c.suppressed);
        }
        if !c.findings.is_empty() {
            s.push_str("<ul>");
            for f in &c.findings {
                let cl = match f.severity.as_str() {
                    "error" => "bad",
                    "warn" => "warn",
                    _ => "",
                };
                let _ = write!(
                    s,
                    "<li class={cl}><b>{ck}</b> {m}{sel}",
                    ck = esc(&f.check),
                    m = esc(&f.msg),
                    sel = if f.sel.is_empty() { String::new() } else { format!(" <code>{}</code>", esc(&f.sel)) }
                );
            }
            s.push_str("</ul>");
        }
        for sh in &c.shots {
            let _ = write!(
                s,
                "<p>shot <b>{}</b>: {} ({:.3}% blocks changed, {} layout changes)</p>",
                esc(&sh.name),
                esc(&sh.status),
                sh.changed_pct,
                sh.layout_changed
            );
            for n in sh.layout_notes.iter().take(12) {
                let _ = write!(s, "<small>layout: {}</small><br>", esc(n));
            }
            s.push_str("<div class=imgs>");
            if let Some(b) = &sh.baseline {
                let _ = write!(s, "<figure><a href=\"{b}\"><img src=\"{b}\"></a><figcaption>baseline</figcaption></figure>");
            }
            let _ = write!(s, "<figure><a href=\"{a}\"><img src=\"{a}\"></a><figcaption>actual</figcaption></figure>", a = sh.actual);
            if let Some(d) = &sh.diff {
                let _ = write!(s, "<figure><a href=\"{d}\"><img src=\"{d}\"></a><figcaption>changed blocks in red</figcaption></figure>");
            }
            s.push_str("</div>");
        }
        s.push_str("</section>");
    }
    s
}
