//! hex-e2e: end-to-end UI checks for Hex Launcher.
//! Starts the selftest build off-screen with its own fixture data, drives it over the DevTools protocol and runs the
//! built-in checks (clipping, text, focus, i18n, console, layout + screenshot diff) on every screen of tests/e2e/flows.toml.
mod app;
mod cdp;
mod diff;
mod flows;
mod known;
mod report;

use cdp::{Cdp, Res};
use flows::{Flows, Screen, Step};
use report::{Case, Finding, Shot};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const CHECKS_JS: &str = include_str!("../js/checks.js");
const ALL_CHECKS: [&str; 6] = ["clip", "text", "ellipsis", "textsize", "i18n", "focus"];

struct Opts {
    update_baseline: bool,
    filters: Vec<String>,
    exe: Option<PathBuf>,
    build: bool,
    no_build: bool,
    flows: PathBuf,
    baseline: PathBuf,
    out: PathBuf,
    /// off | warn | strict
    visual: String,
    strict: bool,
    list: bool,
    /// This run takes every n-th case, from the k-th on: `(k, n)`.
    part: (usize, usize),
    known: Option<PathBuf>,
    port: Option<u16>,
    window: (u32, u32),
    identifier: String,
}

const HELP: &str = "hex-e2e: end-to-end UI checks for Hex Launcher

usage: cargo run -p hex-e2e -- [options]
  --filter <text>       only cases whose name contains the text (repeatable)
  --update-baseline     write screenshots + layout of this run as the new baseline
  --visual <mode>       strict (default) | warn | off: what a screenshot/layout difference does
  --strict              warnings fail the run too
  --exe <path>          selftest exe (default <target>/selftest/release/hex-launcher.exe)
  --build               (re)build the selftest exe first
  --no-build            never build; fail if the exe is missing
  --flows <file>        default tests/e2e/flows.toml
  --baseline <dir>      default tests/e2e/baseline
  --out <dir>           report folder (default <target>/e2e-report)
  --window <WxH>        default 1920x1080
  --identifier <id>     app identifier of the selftest build (default local.hex.selftest.e2e)
  --port <n>            DevTools port (default: a free one)
  --part <k/n>          only every n-th case, from the k-th on: n runs beside each other do all of them
  --known <file>        findings that are known already and fail nothing (default tests/e2e/known.txt; - for none)
  --list                print the case names and exit";

fn parse_args(root: &Path, target: &Path) -> Res<Opts> {
    let mut o = Opts {
        update_baseline: false,
        filters: vec![],
        exe: None,
        build: false,
        no_build: false,
        flows: root.join("tests/e2e/flows.toml"),
        baseline: root.join("tests/e2e/baseline"),
        out: target.join("e2e-report"),
        visual: "strict".into(),
        strict: false,
        list: false,
        part: (1, 1),
        known: Some(root.join("tests/e2e/known.txt")).filter(|p| p.exists()),
        port: None,
        window: (1920, 1080),
        identifier: "local.hex.selftest.e2e".into(),
    };
    let mut a = std::env::args().skip(1);
    while let Some(k) = a.next() {
        let mut val = |name: &str| a.next().ok_or_else(|| format!("{name} needs a value"));
        match k.as_str() {
            "--update-baseline" => o.update_baseline = true,
            "--filter" => o.filters.push(val("--filter")?),
            "--exe" => o.exe = Some(val("--exe")?.into()),
            "--build" => o.build = true,
            "--no-build" => o.no_build = true,
            "--flows" => o.flows = val("--flows")?.into(),
            "--baseline" => o.baseline = val("--baseline")?.into(),
            "--out" => o.out = val("--out")?.into(),
            "--visual" => o.visual = val("--visual")?,
            "--strict" => o.strict = true,
            "--list" => o.list = true,
            "--identifier" => o.identifier = val("--identifier")?,
            "--part" => o.part = part(&val("--part")?)?,
            "--known" => o.known = Some(val("--known")?).filter(|v| v != "-").map(Into::into),
            "--port" => o.port = Some(val("--port")?.parse()?),
            "--window" => {
                let v = val("--window")?;
                let (w, h) = v.split_once('x').ok_or("--window WxH")?;
                o.window = (w.parse()?, h.parse()?);
            }
            "-h" | "--help" => {
                println!("{HELP}");
                std::process::exit(0);
            }
            other => return Err(format!("unknown option {other}\n\n{HELP}").into()),
        }
    }
    if !["strict", "warn", "off"].contains(&o.visual.as_str()) {
        return Err("--visual strict|warn|off".into());
    }
    Ok(o)
}

fn part(v: &str) -> Res<(usize, usize)> {
    let (k, n) = v.split_once('/').and_then(|(k, n)| Some((k.parse().ok()?, n.parse().ok()?))).ok_or("--part K/N")?;
    if k == 0 || k > n {
        return Err("--part K/N: K from 1 to N".into());
    }
    Ok((k, n))
}

fn safe(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' {
                c
            } else if c == '&' {
                '-'
            } else {
                '_'
            }
        })
        .collect()
}

fn variant_name(v: &str) -> &str {
    match v {
        "" => "mouse",
        "&kbd" => "kbd",
        "&pad" => "pad",
        other => other.trim_start_matches('&'),
    }
}

/// One thing to run: a screen in one variant and language, or a flow.
struct Job {
    name: String,
    screen: Option<Screen>,
    flow: Option<flows::Flow>,
    variant: String,
    lang: String,
}

fn jobs(f: &Flows, filters: &[String]) -> Vec<Job> {
    let mut v = vec![];
    for s in &f.screen {
        for lang in s.langs.clone().unwrap_or_else(|| f.defaults.langs.clone()) {
            for var in s.variants.clone().unwrap_or_else(|| f.defaults.variants.clone()) {
                v.push(Job {
                    name: format!("{}.{}.{}", s.name, variant_name(&var), lang),
                    screen: Some(s.clone()),
                    flow: None,
                    variant: var,
                    lang: lang.clone(),
                });
            }
        }
    }
    for fl in &f.flow {
        for lang in fl.langs.clone().unwrap_or_else(|| f.defaults.langs.clone()) {
            for var in fl.variants.clone().unwrap_or_else(|| f.defaults.variants.clone()) {
                v.push(Job {
                    name: format!("flow-{}.{}.{}", fl.name, variant_name(&var), lang),
                    screen: None,
                    flow: Some(fl.clone()),
                    variant: var,
                    lang: lang.clone(),
                });
            }
        }
    }
    v.retain(|j| filters.is_empty() || filters.iter().any(|x| j.name.contains(x.as_str())));
    v
}

struct Runner<'a> {
    cdp: Cdp,
    o: &'a Opts,
    flows: &'a Flows,
    base: String,
    img_dir: PathBuf,
}

fn js_str(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_default()
}

impl Runner<'_> {
    fn wait_sel(&mut self, sel: &str, visible: bool, ms: u64) -> Res<bool> {
        let t0 = Instant::now();
        loop {
            let v = self.cdp.eval(&format!("window.__e2e.visible({})", js_str(sel)))?.as_bool().unwrap_or(false);
            if v == visible {
                return Ok(true);
            }
            if t0.elapsed() > Duration::from_millis(ms) {
                return Ok(false);
            }
            self.cdp.pump(100)?;
        }
    }

    fn navigate(&mut self, route: &str, flags: &str, lang: &str, wait_for: Option<&str>, settle: u64) -> Res<Vec<Finding>> {
        let mut out = vec![];
        self.cdp.call("Page.navigate", json!({ "url": "about:blank" }))?;
        self.cdp.pump(150)?;
        self.cdp.take_console();
        self.cdp.call("Page.navigate", json!({ "url": format!("{}#{}{}&lang={}&static", self.base, route, flags, lang) }))?;
        let t0 = Instant::now();
        loop {
            self.cdp.pump(150)?;
            if self.cdp.eval("!!window.__hexIsReady && !!window.__e2e")?.as_bool() == Some(true) {
                break;
            }
            if t0.elapsed() > Duration::from_secs(40) {
                let st = self.cdp.eval("JSON.stringify({ ready: window.__hexIsReady, e2e: typeof window.__e2e, url: location.href, fatal: (document.getElementById('fatal')||{}).textContent })").map(|v| v.to_string()).unwrap_or_default();
                let cons = self.cdp.take_console().join(" | ");
                return Err(format!("the UI did not become ready in 40 s ({st}; console: {cons})").into());
            }
        }
        if let Some(m) = &self.flows.defaults.focus_markers {
            self.cdp.eval(&format!("window.__e2e.config({{ focus: {} }})", js_str(m)))?;
        }
        if flags.contains("&pad") {
            self.cdp.eval("window.__e2e.enablePad()")?;
        }
        if let Some(sel) = wait_for {
            if !self.wait_sel(sel, true, 15_000)? {
                out.push(Finding::new("load", "error", format!("wait_for '{sel}' never became visible")));
            }
        }
        self.cdp.pump(settle)?;
        Ok(out)
    }

    fn allow_for(&self, screen: &str) -> Value {
        Value::Array(
            self.flows
                .allow
                .iter()
                .filter(|a| a.screen.as_deref().is_none_or(|s| s == screen))
                .map(|a| json!({ "check": a.check, "selector": a.selector }))
                .collect(),
        )
    }

    fn checks(&mut self, skip: &[String], screen: &str, lang: &str, focus_only: bool, only: Option<&[&str]>) -> Res<(Vec<Finding>, usize)> {
        let list: Vec<&str> = only.map_or_else(|| ALL_CHECKS.to_vec(), <[&str]>::to_vec).into_iter().filter(|c| !skip.iter().any(|s| s == c)).collect();
        let opts = json!({ "checks": list, "allow": self.allow_for(screen), "lang": lang, "focusOnly": focus_only });
        let v = self.cdp.eval(&format!("window.__e2e.run({opts})"))?;
        let findings: Vec<Finding> = serde_json::from_value(v["findings"].clone()).unwrap_or_default();
        Ok((findings, v["suppressed"].as_u64().unwrap_or(0) as usize))
    }

    fn press(&mut self, key: &str, pad: bool) -> Res<()> {
        let btn = match key {
            "ArrowLeft" => Some(14),
            "ArrowRight" => Some(15),
            "ArrowUp" => Some(12),
            "ArrowDown" => Some(13),
            "Enter" => Some(0),
            "Escape" => Some(1),
            "ContextMenu" => Some(2),
            _ => None,
        };
        match (pad, btn) {
            (true, Some(b)) => {
                self.cdp.eval(&format!("window.__e2e.padPress({b})"))?;
            }
            _ => {
                self.cdp.eval(&format!("window.__e2e.key({})", js_str(key)))?;
            }
        }
        Ok(())
    }

    fn ctx(&mut self) -> Res<Value> {
        self.cdp.eval("window.__e2e.ctx()")
    }

    /// Checks that everything on the top layer is reachable: arrow-key graph search (keyboard or fake gamepad), then the wheel over
    /// each scroll container, the right stick and, with `closes`, Back (last, since it leaves the layer). See `reach*` in js/checks.js.
    fn reach_probe(
        &mut self,
        screen: &str,
        pad: bool,
        skip: &[String],
        closes: bool,
        renav: Option<(&str, &str, &str, Option<&str>, u64)>,
    ) -> Res<(Vec<Finding>, usize)> {
        let via = if pad { "pad" } else { "kbd" };
        let mut out = vec![];
        let mut avoid: Vec<String> = vec![];
        let allow = self.allow_for(screen);
        let total = Instant::now();
        let v = loop {
            let t0 = Instant::now();
            self.cdp.eval(&format!("window.__e2e.reachStart({{ via: {}, avoid: {} }})", js_str(via), json!(avoid)))?;
            while self.cdp.eval("window.__e2e.reachStep(15000)")?.as_bool() != Some(true) {
                if t0.elapsed() > Duration::from_secs(240) {
                    out.push(Finding::new("reach", "error", "the exploration did not finish in 4 minutes"));
                    break;
                }
            }
            let v = self.cdp.eval(&format!("window.__e2e.reachFinish({allow})"))?;
            // a key that leaves the screen for good (Up on a game page is Back): load the screen again and explore without that key
            let exits: Vec<String> = v["exits"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
            match renav {
                Some((route, variant, lang, wait_for, settle)) if !exits.is_empty() && avoid.len() < 6 && total.elapsed() < Duration::from_secs(400) => {
                    avoid.extend(exits);
                    self.navigate(route, variant, lang, wait_for, settle)?;
                }
                _ => break v,
            }
        };
        let findings: Vec<Finding> = serde_json::from_value(v["findings"].clone()).unwrap_or_default();
        out.extend(findings);
        let suppressed = v["suppressed"].as_u64().unwrap_or(0) as usize;
        eprintln!("    reach {via}: {} nodes, {} steps, {} ms, {} findings", v["nodes"], v["steps"], v["ms"], out.len());
        if !skip.iter().any(|k| k == "stick") && pad {
            let s = self.cdp.eval("window.__e2e.stickProbe()")?;
            if s["applicable"] == true && s["changed"] != true {
                out.push(Finding::new("stick", "error", format!("the right stick scrolled nothing in {}", s["list"])));
            }
        }
        if !skip.iter().any(|k| k == "wheel") && !pad {
            let targets = self.cdp.eval("window.__e2e.wheelTargets()")?;
            for t in targets.as_array().cloned().unwrap_or_default() {
                let (x, y) = (t["x"].as_f64().unwrap_or(0.0), t["y"].as_f64().unwrap_or(0.0));
                self.cdp.call("Input.dispatchMouseEvent", json!({ "type": "mouseMoved", "x": x, "y": y }))?;
                for _ in 0..3 {
                    self.cdp.call("Input.dispatchMouseEvent", json!({ "type": "mouseWheel", "x": x, "y": y, "deltaX": 0, "deltaY": 160 }))?;
                    self.cdp.pump(120)?;
                }
                self.cdp.pump(300)?;
                let r = self.cdp.eval(&format!("window.__e2e.wheelCheck({})", t["k"]))?;
                let moved = r["ctx"] != t["ctx"] || r["foc"] != t["foc"];
                if r["ok"] != true && !moved {
                    out.push(Finding {
                        check: "wheel".into(),
                        severity: "error".into(),
                        msg: format!("the mouse wheel does not scroll {} (overflow-y: {})", t["desc"].as_str().unwrap_or(""), t["oy"].as_str().unwrap_or("")),
                        sel: String::new(),
                    });
                }
            }
            self.cdp.call("Input.dispatchMouseEvent", json!({ "type": "mouseMoved", "x": 0, "y": 0 }))?;
            // park the mouse: a pointer left over a list steals the focus from the next screen's keys
        }
        if closes && !skip.iter().any(|k| k == "reachback") {
            let b = self.cdp.eval(&format!("window.__e2e.reachBack({})", js_str(via)))?;
            if b["applicable"] == true && !b["left"].as_str().unwrap_or("").is_empty() {
                out.push(Finding::new("back", "error", format!("Back ({via}) did not close the layer in {} presses (state {})", b["presses"], b["left"])));
            }
        }
        Ok((out, suppressed))
    }

    /// Screenshot + layout snapshot, compared with the baseline (or written as the baseline).
    fn shot(&mut self, name: &str, check_visual: bool, has_errors: bool, defaults_threshold: (f64, f64, usize)) -> Res<(Shot, Vec<Finding>)> {
        let id = safe(name);
        let png = self.cdp.screenshot()?;
        let layout = self.cdp.eval("JSON.stringify(window.__e2e.snapshot())")?.as_str().unwrap_or("[]").to_string();
        let actual_rel = format!("img/{id}.png");
        std::fs::write(self.img_dir.join(format!("{id}.png")), &png)?;
        let mut sh = Shot { name: name.to_string(), actual: actual_rel, status: "skipped".into(), ..Default::default() };
        let mut out = vec![];
        let (bpng, blay) = (self.o.baseline.join(format!("{id}.png")), self.o.baseline.join(format!("{id}.layout.json")));
        if self.o.update_baseline && check_visual && has_errors {
            out.push(Finding::new("visual", "warn", format!("baseline for '{name}' not updated: the case has errors")));
            return Ok((sh, out));
        }
        if self.o.update_baseline && check_visual {
            std::fs::create_dir_all(&self.o.baseline)?;
            std::fs::write(&bpng, &png)?;
            std::fs::write(&blay, &layout)?;
            sh.status = "updated".into();
            return Ok((sh, out));
        }
        if !check_visual || self.o.visual == "off" {
            return Ok((sh, out));
        }
        let sev = if self.o.visual == "strict" { "error" } else { "warn" };
        if !bpng.exists() {
            sh.status = "new".into();
            out.push(Finding::new("visual", "warn", format!("no baseline for '{name}' (run with --update-baseline)")));
            return Ok((sh, out));
        }
        let base_bytes = std::fs::read(&bpng)?;
        std::fs::write(self.img_dir.join(format!("{id}.baseline.png")), &base_bytes)?;
        sh.baseline = Some(format!("img/{id}.baseline.png"));
        let (a, b) = (diff::decode(&base_bytes)?, diff::decode(&png)?);
        if (a.w, a.h) != (b.w, b.h) {
            sh.status = "size".into();
            out.push(Finding::new("visual", sev, format!("'{name}': image size {}x{} differs from baseline {}x{}", b.w, b.h, a.w, a.h)));
        } else {
            let d = diff::compare(&a, &b)?;
            sh.changed_pct = d.changed_pct;
            if d.changed_pct > defaults_threshold.0 {
                std::fs::write(self.img_dir.join(format!("{id}.diff.png")), &d.image)?;
                sh.diff = Some(format!("img/{id}.diff.png"));
                sh.status = "changed".into();
                out.push(Finding::new(
                    "visual",
                    sev,
                    format!(
                        "'{name}': {:.3}% of the picture changed ({} of {} blocks; limit {}%)",
                        d.changed_pct, d.changed_blocks, d.total_blocks, defaults_threshold.0
                    ),
                ));
            } else {
                sh.status = "ok".into();
            }
        }
        if let Ok(old) = std::fs::read_to_string(&blay) {
            let (n, notes) = layout_diff(&old, &layout, defaults_threshold.1);
            sh.layout_changed = n;
            if n > defaults_threshold.2 {
                let first = notes.first().map_or("", String::as_str);
                out.push(Finding::new("layout", sev, format!("'{name}': {n} elements moved, resized, appeared or vanished (e.g. {first})")));
            }
            sh.layout_notes = notes;
        }
        Ok((sh, out))
    }

    fn screen_case(&mut self, j: &Job) -> Res<Case> {
        let s = j.screen.as_ref().unwrap();
        let d = &self.flows.defaults;
        let pad = j.variant.contains("&pad");
        let mut c = Case { name: j.name.clone(), route: format!("{}{}", s.route, j.variant), ..Default::default() };
        let t0 = Instant::now();
        let settle = s.settle_ms.unwrap_or(d.settle_ms);
        c.findings.extend(self.navigate(&s.route, &j.variant, &j.lang, s.wait_for.as_deref(), settle)?);
        let (f, sup) = self.checks(&s.skip, &s.name, &j.lang, false, None)?;
        c.findings.extend(f);
        c.suppressed += sup;
        let (sh, f) = self.shot(&j.name, s.visual, c.errors() > 0, (d.visual_threshold, d.layout_tolerance_px, d.layout_max_changed))?;
        c.shots.push(sh);
        c.findings.extend(f);

        if !s.skip.iter().any(|k| k == "walk") {
            let keys = s.walk.clone().unwrap_or_else(|| d.walk.clone());
            let mut seen = HashSet::new();
            let mut sigs = HashSet::new();
            let mut focusables = 0;
            for k in &keys {
                self.press(k, pad)?;
                self.cdp.pump(320)?;
                let fs = self.cdp.eval("window.__e2e.focusState()")?;
                sigs.insert(fs["sig"].as_str().unwrap_or("").to_string());
                focusables = fs["focusables"].as_u64().unwrap_or(0);
                let (f, sup) = self.checks(&s.skip, &s.name, &j.lang, true, Some(&["clip", "focus"]))?;
                c.suppressed += sup;
                for x in f {
                    if seen.insert(format!("{}|{}|{}", x.check, x.sel, x.msg)) {
                        c.findings.push(Finding { msg: format!("after {k}: {}", x.msg), ..x });
                    }
                }
            }
            if !s.skip.iter().any(|k| k == "focus") && focusables >= 3 && sigs.len() <= 1 {
                c.findings.push(Finding::new(
                    "focus",
                    "error",
                    format!("the arrow keys never moved the focus ({focusables} buttons are on screen): focus trap or unreachable controls"),
                ));
            }
        }

        if s.reach && !s.skip.iter().any(|k| k == "reach") && (j.variant.contains("&kbd") || pad) {
            let (f, sup) = self.reach_probe(&s.name, pad, &s.skip, s.back.is_none(), Some((&s.route, &j.variant, &j.lang, s.wait_for.as_deref(), settle)))?;
            c.findings.extend(f);
            c.suppressed += sup;
            if s.back.is_some() {
                // the exploration left the screen somewhere else: the Back check starts from the entry state
                self.navigate(&s.route, &j.variant, &j.lang, s.wait_for.as_deref(), settle)?;
            }
        }

        if let (Some(back), false) = (&s.back, s.skip.iter().any(|k| k == "back")) {
            c.findings.extend(self.check_back(back, pad)?);
        }
        c.findings.extend(self.console_findings(&s.skip));
        c.ms = t0.elapsed().as_millis();
        Ok(c)
    }

    fn check_back(&mut self, back: &str, pad: bool) -> Res<Vec<Finding>> {
        let mut out = vec![];
        if back == "menu" {
            self.press("Escape", pad)?;
            self.cdp.pump(400)?;
            let c1 = self.ctx()?;
            if c1["menu"] != true {
                out.push(Finding::new("back", "error", format!("Back on Home did not open the exit dialog (state {c1})")));
                return Ok(out);
            }
            self.press("Escape", pad)?;
            self.cdp.pump(400)?;
            let c2 = self.ctx()?;
            if c2["menu"] == true || c2["screen"] != "home" {
                out.push(Finding::new("back", "error", format!("Back in the exit dialog did not close it (state {c2})")));
            }
            return Ok(out);
        }
        for _ in 0..4 {
            self.press("Escape", pad)?;
            self.cdp.pump(450)?;
            let c = self.ctx()?;
            if c["screen"] == back && c["overlay"] == "" && c["menu"] == false && c["sheet"] == false {
                return Ok(out);
            }
        }
        let c = self.ctx()?;
        out.push(Finding::new("back", "error", format!("4x Back did not return to '{back}' (state {c})")));
        Ok(out)
    }

    fn console_findings(&mut self, skip: &[String]) -> Vec<Finding> {
        let _ = self.cdp.pump(200);
        if skip.iter().any(|k| k == "console") {
            self.cdp.take_console();
            return vec![];
        }
        let mut seen = HashSet::new();
        self.cdp.take_console().into_iter().filter(|m| seen.insert(m.clone())).map(|m| Finding::new("console", "error", m)).collect()
    }

    fn flow_case(&mut self, j: &Job) -> Res<Case> {
        let fl = j.flow.as_ref().unwrap();
        let d = &self.flows.defaults;
        let pad = j.variant.contains("&pad");
        let mut c = Case { name: j.name.clone(), route: format!("{}{}", fl.route, j.variant), ..Default::default() };
        let t0 = Instant::now();
        c.findings.extend(self.navigate(&fl.route, &j.variant, &j.lang, None, d.settle_ms)?);
        for (i, st) in fl.steps.iter().enumerate() {
            let what = format!("step {} ({})", i + 1, step_desc(st));
            if let Err(e) = self.step(st, &fl.name, &j.name, &j.lang, pad, &fl.skip, &mut c) {
                let state = self.ctx().map(|v| v.to_string()).unwrap_or_default();
                c.findings.push(Finding::new("flow", "error", format!("{what}: {e} (state {state})")));
                break;
            }
        }
        c.findings.extend(self.console_findings(&fl.skip));
        c.ms = t0.elapsed().as_millis();
        Ok(c)
    }

    #[allow(clippy::too_many_arguments)]
    fn step(&mut self, st: &Step, flow: &str, job: &str, lang: &str, pad: bool, skip: &[String], c: &mut Case) -> Res<()> {
        let d = &self.flows.defaults;
        let thr = (d.visual_threshold, d.layout_tolerance_px, d.layout_max_changed);
        if let Some(k) = &st.key {
            self.press(k, pad)?;
            self.cdp.pump(450)?;
        }
        if let Some(sel) = &st.click {
            if self.cdp.eval(&format!("window.__e2e.click({})", js_str(sel)))? != true {
                return Err(format!("nothing to click for {sel}").into());
            }
            self.cdp.pump(450)?;
        }
        if let Some(ms) = st.sleep {
            self.cdp.pump(ms)?;
        }
        if let Some(sel) = &st.wait {
            if !self.wait_sel(sel, true, 10_000)? {
                return Err(format!("'{sel}' did not appear").into());
            }
            self.cdp.pump(300)?;
        }
        if let Some(sel) = &st.gone {
            if !self.wait_sel(sel, false, 10_000)? {
                return Err(format!("'{sel}' is still visible").into());
            }
        }
        if let Some(sel) = &st.expect {
            if !self.wait_sel(sel, true, 1500)? {
                return Err(format!("'{sel}' is not visible").into());
            }
        }
        if let Some(scr) = &st.screen {
            let x = self.ctx()?;
            if x["screen"] != scr.as_str() {
                return Err(format!("current screen is {x}, expected '{scr}'").into());
            }
        }
        if let Some(sel) = &st.focused {
            if self.cdp.eval(&format!("window.__e2e.matchesFocus({})", js_str(sel)))? != true {
                let fs = self.cdp.eval("window.__e2e.focusState()")?;
                return Err(format!("focus is not on '{sel}' (focus: {})", fs["items"]).into());
            }
        }
        if st.reach == Some(true) {
            let (f, sup) = self.reach_probe(flow, pad, skip, false, None)?;
            c.findings.extend(f);
            c.suppressed += sup;
        }
        if st.check == Some(true) {
            let (f, sup) = self.checks(skip, flow, lang, false, None)?;
            c.findings.extend(f);
            c.suppressed += sup;
        }
        if let Some(name) = &st.shot {
            let (sh, f) = self.shot(&format!("{job}.{name}"), true, c.errors() > 0, thr)?;
            c.shots.push(sh);
            c.findings.extend(f);
        }
        Ok(())
    }
}

fn step_desc(s: &Step) -> String {
    let v = json!({ "key": s.key, "click": s.click, "wait": s.wait, "gone": s.gone, "expect": s.expect, "screen": s.screen, "focused": s.focused, "shot": s.shot, "check": s.check, "sleep": s.sleep });
    v.as_object().map(|o| o.iter().filter(|(_, x)| !x.is_null()).map(|(k, x)| format!("{k}={x}")).collect::<Vec<_>>().join(" ")).unwrap_or_default()
}

/// Compares two layout snapshots ([{k,x,y,w,h}]); returns the number of differing elements and a few notes.
fn layout_diff(old: &str, new: &str, tol: f64) -> (usize, Vec<String>) {
    let parse = |s: &str| -> std::collections::HashMap<String, [f64; 4]> {
        serde_json::from_str::<Vec<Value>>(s)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|e| Some((e["k"].as_str()?.to_string(), [e["x"].as_f64()?, e["y"].as_f64()?, e["w"].as_f64()?, e["h"].as_f64()?])))
            .collect()
    };
    let (a, b) = (parse(old), parse(new));
    let mut notes = vec![];
    let mut n = 0;
    let mut keys: Vec<&String> = b.keys().collect();
    keys.sort();
    for k in keys {
        match a.get(k) {
            None => {
                n += 1;
                notes.push(format!("new element {k}"));
            }
            Some(o) => {
                let nw = b[k];
                if (0..4).any(|i| (o[i] - nw[i]).abs() > tol) {
                    n += 1;
                    notes.push(format!("{k}: {:?} -> {:?}", o.map(|v| v as i64), nw.map(|v| v as i64)));
                }
            }
        }
    }
    let mut gone: Vec<&String> = a.keys().filter(|k| !b.contains_key(*k)).collect();
    gone.sort();
    for k in gone {
        n += 1;
        notes.push(format!("vanished element {k}"));
    }
    (n, notes)
}

fn build_exe(root: &Path, selftest: &Path, identifier: &str) -> Res<()> {
    eprintln!("hex-e2e: building the selftest exe (release, identifier {identifier}) ...");
    let st = std::process::Command::new("cargo")
        .args(["build", "--release", "-p", "hex-app", "--target-dir"])
        .arg(selftest)
        .env("TAURI_CONFIG", json!({ "identifier": identifier }).to_string())
        .current_dir(root)
        .status()?;
    if !st.success() {
        return Err("selftest build failed".into());
    }
    Ok(())
}

fn real_main() -> Res<i32> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize()?;
    let target = std::env::var_os("CARGO_TARGET_DIR").map(PathBuf::from).unwrap_or_else(|| root.join("target"));
    let o = parse_args(&root, &target)?;
    let flows = flows::parse(&std::fs::read_to_string(&o.flows).map_err(|e| format!("{}: {e}", o.flows.display()))?).map_err(|e| format!("flows file: {e}"))?;
    let list: Vec<Job> = jobs(&flows, &o.filters).into_iter().skip(o.part.0 - 1).step_by(o.part.1).collect();
    let known = known::read(o.known.as_deref())?;
    if o.list {
        for j in &list {
            println!("{}", j.name);
        }
        return Ok(0);
    }
    if list.is_empty() {
        return Err("no case matches the filter".into());
    }

    let selftest = target.join("selftest");
    let exe = o.exe.clone().unwrap_or_else(|| selftest.join("release/hex-launcher.exe"));
    if o.build || (!exe.exists() && !o.no_build && o.exe.is_none()) {
        build_exe(&root, &selftest, &o.identifier)?;
    }
    if !exe.exists() {
        return Err(format!("{} does not exist (use --build)", exe.display()).into());
    }

    prepare_out(&o.out, &root)?;
    let img_dir = o.out.join("img");
    std::fs::create_dir_all(&img_dir)?;
    let work = o.out.join("work");
    std::fs::create_dir_all(&work)?;
    let port = o.port.map(Ok).unwrap_or_else(app::free_port)?;
    eprintln!("hex-e2e: starting {} on DevTools port {port} ({} cases)", exe.display(), list.len());
    let mut app = app::App::start(&exe, &root.join("tests/e2e/fixture"), &work, o.window, port)?;

    let mut cdp = Cdp::connect(port, Duration::from_secs(90))
        .map_err(|e| format!("{e}; the app {}, its log:\n{}", if app.alive() { "runs" } else { "has ended" }, app::App::log(&work)))?;
    for m in ["Page.enable", "Runtime.enable", "Log.enable"] {
        cdp.call(m, json!({}))?;
    }
    cdp.call("Emulation.setFocusEmulationEnabled", json!({ "enabled": true }))?;
    cdp.call("Emulation.setDeviceMetricsOverride", json!({ "width": o.window.0, "height": o.window.1, "deviceScaleFactor": 1, "mobile": false }))?;
    cdp.call("Page.addScriptToEvaluateOnNewDocument", json!({ "source": CHECKS_JS }))?;
    let base = cdp.page_url.split('#').next().unwrap_or_default().to_string();
    let mut r = Runner { cdp, o: &o, flows: &flows, base, img_dir };

    let mut cases = vec![];
    for (i, j) in list.iter().enumerate() {
        if !app.alive() {
            return Err("the app exited during the run".into());
        }
        let res = if j.screen.is_some() { r.screen_case(j) } else { r.flow_case(j) };
        let mut c = res.unwrap_or_else(|e| Case { name: j.name.clone(), findings: vec![Finding::new("run", "error", e.to_string())], ..Default::default() });
        eprintln!("[{}/{}] {:<44} {} errors, {} warnings", i + 1, list.len(), c.name, c.errors(), c.warns());
        known::mark(&known, &mut c);
        cases.push(c);
    }
    drop(r);
    drop(app);

    // said after the report is written: the findings are still there to read
    let kept = app::library_kept(&root.join("tests/e2e/fixture"), &work);
    let _ = std::fs::remove_dir_all(&work);
    std::fs::write(o.out.join("index.html"), report::html(&cases, "Hex Launcher UI tests"))?;
    std::fs::write(o.out.join("report.json"), serde_json::to_string_pretty(&cases_json(&cases))?)?;
    std::fs::write(o.out.join("known-new.txt"), known::lines(&cases))?;
    let (errs, warns): (usize, usize) = cases.iter().fold((0, 0), |a, c| (a.0 + c.errors(), a.1 + c.warns()));
    for c in cases.iter().filter(|c| !c.findings.is_empty()) {
        println!("{}", c.name);
        for f in &c.findings {
            println!("  [{}] {}: {}{}", f.severity, f.check, f.msg, if f.sel.is_empty() { String::new() } else { format!("  <{}>", f.sel) });
        }
    }
    println!("\n{} cases, {errs} errors, {warns} warnings. Report: {}", cases.len(), o.out.join("index.html").display());
    if o.update_baseline {
        println!("baseline written to {}", o.baseline.display());
    }
    kept?;
    Ok(i32::from(errs > 0 || (o.strict && warns > 0)))
}

fn cases_json(cases: &[Case]) -> Value {
    json!({ "cases": cases.iter().map(|c| json!({ "name": c.name, "route": c.route, "errors": c.errors(), "warnings": c.warns(), "suppressed": c.suppressed, "findings": c.findings, "shots": c.shots })).collect::<Vec<_>>() })
}

fn main() {
    match real_main() {
        Ok(code) => std::process::exit(code),
        Err(e) => {
            eprintln!("hex-e2e: {e}");
            std::process::exit(2);
        }
    }
}

/// Empties only what a previous run wrote into `out`; refuses a folder that holds the repo or the current directory.
fn prepare_out(out: &Path, root: &Path) -> Res<()> {
    std::fs::create_dir_all(out)?;
    let abs = out.canonicalize()?;
    let cwd = std::env::current_dir().ok().and_then(|c| c.canonicalize().ok());
    if root.starts_with(&abs) || cwd.is_some_and(|c| c.starts_with(&abs)) {
        return Err(format!("--out {} contains the repository or the current directory; pick a separate report folder", abs.display()).into());
    }
    for d in ["img", "work"] {
        let _ = std::fs::remove_dir_all(abs.join(d));
    }
    for f in ["index.html", "report.json", "known-new.txt"] {
        let _ = std::fs::remove_file(abs.join(f));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_diff_tolerates_small_moves_and_reports_the_rest() {
        let a = r#"[{"k":"a","x":10,"y":10,"w":100,"h":40},{"k":"b","x":0,"y":0,"w":5,"h":5}]"#;
        let b = r#"[{"k":"a","x":11,"y":10,"w":100,"h":40},{"k":"c","x":0,"y":0,"w":5,"h":5}]"#;
        let (n, notes) = layout_diff(a, b, 2.0);
        assert_eq!(n, 2, "{notes:?}");
        let (n, _) = layout_diff(a, a, 0.0);
        assert_eq!(n, 0);
        assert_eq!(layout_diff(a, r#"[{"k":"a","x":20,"y":10,"w":100,"h":40},{"k":"b","x":0,"y":0,"w":5,"h":5}]"#, 2.0).0, 1);
    }

    #[test]
    fn the_parts_make_the_whole() {
        let all: Vec<usize> = (0..147).collect();
        let mut got: Vec<usize> = (1..=8).flat_map(|k| all.iter().copied().skip(part(&format!("{k}/8")).unwrap().0 - 1).step_by(8)).collect();
        got.sort_unstable();
        assert_eq!(got, all);
        assert!(["0/3", "4/3", "1", "a/b", "1/0"].iter().all(|v| part(v).is_err()));
    }

    #[test]
    fn case_names_and_filters() {
        let f = flows::parse("[defaults]\nlangs=['ru','en']\nvariants=['','&pad']\n[[screen]]\nname='home'\nroute='home/0'").unwrap();
        let all = jobs(&f, &[]);
        assert_eq!(all.len(), 4);
        assert_eq!(all[1].name, "home.pad.ru");
        assert_eq!(jobs(&f, &["pad.en".into()]).len(), 1);
        assert_eq!(safe("a b&c.d"), "a_b-c.d");
    }
}
