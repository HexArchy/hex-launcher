//! Scenarios and budgets (docs/performance.md keeps the same numbers).
use crate::cdp::Res;
use crate::run::{js_str, Run};
use serde_json::{json, Value};
use std::collections::BTreeMap;

// ---- budgets
pub const P95_FACTOR: f64 = 1.1; // p95 frame time <= one refresh interval (+10 % and 0.5 ms for vsync jitter)
pub const P95_SLACK_MS: f64 = 0.5;
pub const MAX_FRAME_MS: f64 = 50.0; // no frame longer than this in a transition
pub const INPUT_P95_MS: f64 = 50.0;
pub const LONG_TASK_MS: f64 = 50.0;
pub const IDLE_CPU_PCT: f64 = 0.5; // of one core, whole process tree, 60 s
pub const SOAK_GROWTH_PCT: f64 = 5.0;
pub const STEP_MS: f64 = 50.0; // one key press / sort change in a very large library, to the end of the next frame
pub const BIG_TILES: f64 = 80.0; // tiles in the DOM however many games match
pub const RSS_CAP_MB: f64 = 700.0; // app + all WebView2 processes with a 250-game library on Home
pub const GPU_DEDICATED_CAP_MB: f64 = 400.0;

#[derive(Default, Clone)]
pub struct Row {
    pub name: String,
    pub group: String,
    pub m: BTreeMap<String, f64>,
    pub fails: Vec<String>,
    pub warns: Vec<String>,
    pub notes: Vec<String>,
    pub detail: Value,
}

impl Row {
    pub fn new(name: &str, group: &str) -> Row {
        Row { name: name.into(), group: group.into(), ..Default::default() }
    }
    pub fn set(&mut self, k: &str, v: f64) {
        self.m.insert(k.into(), (v * 100.0).round() / 100.0);
    }
    pub fn get(&self, k: &str) -> Option<f64> {
        self.m.get(k).copied()
    }
}

/// Metrics + budget verdicts of one measured window (`v` is what `Run::measure` returned).
pub fn frame_row(name: &str, v: &Value, refresh_ms: f64) -> Row {
    let mut r = Row::new(name, "transition");
    let f = &v["frames"];
    let g = |x: &Value| x.as_f64().unwrap_or(0.0);
    for (k, s) in [
        ("frames", "n"),
        ("p50", "p50"),
        ("p95", "p95"),
        ("p99", "p99"),
        ("max", "max"),
        ("over16_7", "over16_7"),
        ("over33", "over33"),
        ("over50", "over50"),
        ("missed", "missed"),
        ("hz", "hz"),
    ] {
        r.set(k, g(&f[s]));
    }
    r.set("lat_n", g(&v["inputLatency"]["n"]));
    r.set("lat_p50", g(&v["inputLatency"]["p50"]));
    r.set("lat_p95", g(&v["inputLatency"]["p95"]));
    r.set("lat_max", g(&v["inputLatency"]["max"]));
    let lts = v["longTasks"].as_array().cloned().unwrap_or_default();
    r.set("longtasks", lts.len() as f64);
    r.set("longtask_max", lts.iter().map(|t| g(&t["ms"])).fold(0.0, f64::max));
    for (k, s) in [
        ("layouts", "layouts"),
        ("layout_ms", "layoutMs"),
        ("style_recalcs", "styleRecalcs"),
        ("style_ms", "styleMs"),
        ("script_ms", "scriptMs"),
        ("task_ms", "taskMs"),
        ("nodes", "nodes"),
        ("listeners", "listeners"),
        ("heap_mb", "heapMB"),
    ] {
        r.set(k, g(&v["cdp"][s]));
    }
    r.set("raf_per_s", g(&v["rafPerSec"]));
    r.set("mutations", g(&v["mutBatches"]));
    if let Some(f) = v["focus"].as_str() {
        r.notes.push(format!("focus at end: {f}"));
    }
    let limit = refresh_ms * P95_FACTOR + P95_SLACK_MS;
    if r.get("frames").unwrap_or(0.0) < 10.0 {
        r.fails.push("fewer than 10 frames were produced".into());
    }
    if r.get("p95").unwrap_or(0.0) > limit {
        r.fails.push(format!("p95 frame {:.1} ms > {:.1} ms (refresh {:.2} ms)", r.get("p95").unwrap_or(0.0), limit, refresh_ms));
    }
    if r.get("over50").unwrap_or(0.0) > 0.0 {
        r.fails.push(format!("{} frame(s) over {MAX_FRAME_MS} ms (max {:.0})", r.get("over50").unwrap_or(0.0), r.get("max").unwrap_or(0.0)));
    }
    if r.get("lat_n").unwrap_or(0.0) >= 5.0 && r.get("lat_p95").unwrap_or(0.0) >= INPUT_P95_MS {
        r.fails.push(format!("input latency p95 {:.0} ms >= {INPUT_P95_MS} ms", r.get("lat_p95").unwrap_or(0.0)));
    }
    if r.get("longtask_max").unwrap_or(0.0) > LONG_TASK_MS {
        r.fails.push(format!("{} long task(s) (> {LONG_TASK_MS} ms), longest {:.0} ms", lts.len(), r.get("longtask_max").unwrap_or(0.0)));
    }
    if let Some(e) = v["external"].as_array() {
        if !e.is_empty() {
            r.fails.push(format!("the external opener was called {} time(s) during the window", e.len()));
        }
    }
    let bad: Vec<String> = v["animations"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .filter(|a| a["bad"].as_array().is_some_and(|b| !b.is_empty()))
        .map(|a| {
            format!(
                "{} {} [{}]",
                a["name"].as_str().unwrap_or(""),
                a["sel"].as_str().unwrap_or(""),
                a["bad"].as_array().unwrap().iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(",")
            )
        })
        .collect();
    if !bad.is_empty() {
        r.warns.push(format!("animates non-compositor properties: {}", bad.join("; ")));
    }
    if let Some(t) = v.get("trace") {
        if t["thrashingScripts"].as_u64().unwrap_or(0) > 0 {
            r.fails.push(format!("layout thrash: {} script task(s) force layout more than once", t["thrashingScripts"]));
        }
        r.set("forced_layouts", t["forcedLayouts"].as_f64().unwrap_or(0.0));
    }
    r.detail = v.clone();
    r
}

fn walk(run: &mut Run, pad: bool) -> Res<()> {
    for k in ["ArrowDown", "ArrowRight", "ArrowRight", "ArrowDown", "ArrowLeft", "ArrowUp"] {
        if pad {
            run.pad_tap(k, 260)?;
        } else {
            run.tap(k, 260)?;
        }
    }
    Ok(())
}

pub type Scenario = fn(&mut Run, f64) -> Res<Vec<Row>>;

pub fn home_keys(run: &mut Run, hz: f64) -> Res<Vec<Row>> {
    run.go("home/0", 2000)?;
    if std::env::var("HEX_PERF_COLD").is_err() {
        // the first move after load costs one 65 ms GPU task (driver warm-up); HEX_PERF_COLD=1 measures it
        run.tap("ArrowRight", 400)?;
        run.tap("ArrowLeft", 800)?;
    }
    let v = run.measure("home-keys", |r| {
        r.hold("ArrowRight", 3000)?;
        r.hold("ArrowLeft", 3000)?;
        for _ in 0..10 {
            r.tap("ArrowRight", 160)?;
        }
        for _ in 0..10 {
            r.tap("ArrowLeft", 160)?;
        }
        Ok(())
    })?;
    Ok(vec![frame_row("home-keys", &v, hz)])
}

pub fn home_pad(run: &mut Run, hz: f64) -> Res<Vec<Row>> {
    run.pad = true;
    run.go("home/0&pad", 2000)?;
    let v = run.measure("home-pad", |r| {
        r.pad_hold("ArrowRight", 3000)?;
        r.pad_hold("ArrowLeft", 3000)?;
        for _ in 0..10 {
            r.pad_tap("ArrowRight", 160)?;
        }
        for _ in 0..10 {
            r.pad_tap("ArrowLeft", 160)?;
        }
        Ok(())
    })?;
    run.pad = false;
    Ok(vec![frame_row("home-pad", &v, hz)])
}

pub fn home_rows(run: &mut Run, hz: f64) -> Res<Vec<Row>> {
    run.go("home/0&rows", 2200)?;
    let v = run.measure("home-rows", |r| {
        for _ in 0..8 {
            r.tap("ArrowDown", 380)?;
        }
        for _ in 0..8 {
            r.tap("ArrowUp", 380)?;
        }
        r.hold("ArrowDown", 2500)?;
        r.hold("ArrowUp", 2500)?;
        Ok(())
    })?;
    Ok(vec![frame_row("home-rows", &v, hz)])
}

pub fn library_scroll(run: &mut Run, hz: f64) -> Res<Vec<Row>> {
    run.go("library/all", 2500)?;
    let v = run.measure("library-scroll", |r| {
        r.wheel(120.0, 60, 16)?;
        r.wheel(-120.0, 60, 16)?;
        r.hold("ArrowDown", 3000)?;
        r.hold("ArrowUp", 3000)?;
        Ok(())
    })?;
    let snap = run.cdp.eval("__perf.snapshot()")?;
    let mut row = frame_row("library-scroll", &v, hz);
    row.set("tiles_nodes", snap["nodes"].as_f64().unwrap_or(0.0));
    row.detail["snapshot"] = snap;
    Ok(vec![row])
}

pub fn big_library(run: &mut Run, hz: f64) -> Res<Vec<Row>> {
    let mut rows = library_scroll(run, hz)?;
    rows[0].name = "big-library".into();
    Ok(rows)
}

/// Times single steps: each `js` runs in the page, the time ends after the next frame. `tiles` counts the tiles of `scope` after every step.
fn step_row(run: &mut Run, name: &str, scope: &str, steps: &[(&str, String)]) -> Res<Row> {
    let mut r = Row::new(name, "steps");
    let (mut worst, mut tiles) = (0.0f64, 0.0f64);
    for (label, js) in steps {
        let ms = run.cdp.eval(&format!("__perf.step(async()=>{{{js}}})"))?.as_f64().unwrap_or(0.0);
        run.cdp.pump(500)?;
        let n = run.cdp.eval(&format!("document.querySelectorAll({}).length", js_str(&format!("{scope} .lcell"))))?.as_f64().unwrap_or(0.0);
        r.set(&format!("ms_{label}"), ms);
        r.notes.push(format!("{label} {ms:.0}"));
        worst = worst.max(ms);
        tiles = tiles.max(n);
    }
    r.set("worst_ms", worst);
    r.set("tiles", tiles);
    if worst > STEP_MS {
        r.fails.push(format!("a step took {worst:.0} ms > {STEP_MS} ms"));
    }
    if tiles > BIG_TILES {
        r.fails.push(format!("{tiles} tiles in the DOM > {BIG_TILES}"));
    }
    Ok(r)
}

pub fn big_sort(run: &mut Run) -> Res<Vec<Row>> {
    run.go("library/all", 2500)?;
    let steps: Vec<_> =
        ["name", "time", "size", "recent"].map(|s| (s, format!("const m=await import('/js/state.js');return()=>m.set({{sort:'{s}'}})"))).to_vec();
    Ok(vec![step_row(run, "big-sort", "#library", &steps)?])
}

pub fn big_search(run: &mut Run) -> Res<Vec<Row>> {
    run.go("home/0", 2000)?;
    run.tap("ctrl+k", 900)?;
    let steps: Vec<_> = ["p", "pe", "perf game 1", "meridain", "zqx"]
        .map(|q| (q, format!("const i=document.querySelector('.s-input');return()=>{{i.value={};i.dispatchEvent(new Event('input'))}}", js_str(q))))
        .to_vec();
    Ok(vec![step_row(run, "big-search", "#search", &steps)?])
}

pub fn game_page(run: &mut Run, hz: f64) -> Res<Vec<Row>> {
    run.go("home/0", 2000)?;
    let v = run.measure("game-page", |r| {
        for _ in 0..6 {
            r.tap("Enter", 900)?;
            r.tap("Escape", 900)?;
        }
        Ok(())
    })?;
    Ok(vec![frame_row("game-page", &v, hz)])
}

pub fn store(run: &mut Run, hz: f64) -> Res<Vec<Row>> {
    run.go("store/wishlist", 2000)?;
    let v = run.measure("store", |r| {
        r.tap("ArrowUp", 300)?;
        for _ in 0..3 {
            r.tap("ArrowRight", 700)?;
        }
        for _ in 0..3 {
            r.tap("ArrowLeft", 700)?;
        }
        r.tap("ArrowRight", 700)?;
        r.tap("ArrowDown", 400)?;
        r.hold("ArrowDown", 2000)?;
        r.hold("ArrowUp", 2000)?;
        r.wheel(120.0, 30, 16)?;
        Ok(())
    })?;
    Ok(vec![frame_row("store", &v, hz)])
}

pub fn screens(run: &mut Run, hz: f64) -> Res<Vec<Row>> {
    let mut rows = vec![];
    for (name, route) in [("trophies", "trophies"), ("stats", "stats"), ("settings", "settings"), ("settings-sub", "settings/notifications")] {
        run.go(route, 1800)?;
        let v = run.measure(name, |r| {
            walk(r, false)?;
            r.hold("ArrowDown", 1500)?;
            r.hold("ArrowUp", 1500)?;
            Ok(())
        })?;
        rows.push(frame_row(name, &v, hz));
    }
    Ok(rows)
}

pub fn overlays(run: &mut Run, hz: f64) -> Res<Vec<Row>> {
    run.go("home/0", 2000)?;
    let v = run.measure("overlays", |r| {
        for _ in 0..6 {
            r.tap("ctrl+k", 800)?;
            r.tap("Escape", 600)?;
        }
        for _ in 0..4 {
            r.tap("Escape", 700)?; // Back on Home: the exit dialog
            r.tap("Escape", 600)?;
        }
        Ok(())
    })?;
    Ok(vec![frame_row("overlays", &v, hz)])
}

/// Built-in trailer player on a real Steam trailer (public CDN). Checks: it plays, seeks, closes, frees the video, and never calls the external opener.
pub fn trailer(run: &mut Run, hz: f64, url: &str) -> Res<Vec<Row>> {
    run.go("home/0", 1500)?;
    run.tap("ArrowRight", 300)?; // a key press = user activation (autoplay)
    run.cdp.eval("(async()=>{const {createViewer}=await import('/js/parts/viewer.js');const v=createViewer();document.body.append(v.el);window.__viewer=v;return true})()")?;
    let before = crate::app::sample(run.pid)?;
    let mut ok = json!(null);
    let mut played = 0.0;
    let v = run.measure("trailer", |r| {
        r.cdp.eval(&format!("(async()=>{{window.__viewer.open('video',[{{name:'t',dash:{}}}],0);const w=window.__viewer.el.querySelector('video');for(let i=0;i<500;i++){{if(w&&w.currentTime>1.5)return true;if(window.__viewer.el.querySelector('.vfail'))return false;await new Promise(x=>setTimeout(x,50))}}return false}})()", js_str(url))).map(|x| ok = x)?;
        if ok.as_bool() == Some(true) {
            r.cdp.pump(3000)?;
            r.cdp.eval("window.__viewer.command('right')")?;
            r.cdp.pump(2500)?;
            r.cdp.eval("window.__viewer.command('accept')")?; // play / pause
            r.cdp.pump(600)?;
            r.cdp.eval("window.__viewer.command('accept')")?;
            r.cdp.pump(1500)?;
            played = r.cdp.eval("window.__viewer.el.querySelector('video')?.currentTime||0")?.as_f64().unwrap_or(0.0);
        }
        Ok(())
    })?;
    let during = crate::app::sample(run.pid)?;
    let mut row = frame_row("trailer", &v, hz);
    row.group = "trailer".into();
    if ok.as_bool() != Some(true) {
        let why = run.cdp.eval("window.__viewer.el.querySelector('.vfail')?.textContent||'did not start in 25 s'")?;
        row.fails.push(format!("the built-in player did not play the trailer ({why}). Offline? use --trailer-url"));
    }
    run.cdp.eval("window.__viewer.close()")?;
    run.cdp.pump(1500)?;
    let left = run.cdp.eval("document.getElementsByTagName('video').length + document.getElementsByTagName('iframe').length")?.as_f64().unwrap_or(0.0);
    run.gc()?;
    run.cdp.pump(5000)?;
    let after = crate::app::sample(run.pid)?;
    row.set("played_s", played);
    row.set("rss_before_mb", before.rss_mb);
    row.set("rss_playing_mb", during.rss_mb);
    row.set("rss_closed_mb", after.rss_mb);
    row.set("gpu_playing_mb", during.gpu_dedicated_mb);
    row.set("gpu_closed_mb", after.gpu_dedicated_mb);
    if left > 0.0 {
        row.fails.push(format!("{left} <video>/<iframe> element(s) left in the DOM after close"));
    }
    // the first trailer of a session loads Chromium's media stack (decoders, media cache, GPU video path) and keeps it: that is a one-off,
    // reported, with a looser cap. What the player itself leaks shows in a second cycle, which must add almost nothing.
    if after.rss_mb > before.rss_mb + 260.0 {
        row.fails.push(format!(
            "RSS after closing the first player is {:.0} MB above the start ({:.0} -> {:.0})",
            after.rss_mb - before.rss_mb,
            before.rss_mb,
            after.rss_mb
        ));
    }
    run.cdp.eval(&format!("(async()=>{{window.__viewer.open('video',[{{name:'t',dash:{}}}],0);const w=window.__viewer.el.querySelector('video');for(let i=0;i<300;i++){{if(w&&w.currentTime>1.5)break;await new Promise(x=>setTimeout(x,50))}}await new Promise(x=>setTimeout(x,3000));window.__viewer.close();return true}})()", js_str(url)))?;
    run.cdp.pump(1500)?;
    run.gc()?;
    run.cdp.pump(5000)?;
    let again = crate::app::sample(run.pid)?;
    row.set("rss_closed_2nd_mb", again.rss_mb);
    if again.rss_mb > after.rss_mb + 60.0 {
        row.fails.push(format!(
            "RSS after the second trailer is {:.0} MB above the first ({:.0} -> {:.0}): the player leaks",
            again.rss_mb - after.rss_mb,
            after.rss_mb,
            again.rss_mb
        ));
    }
    let ext = run.cdp.eval("__perf.external()")?;
    if ext.as_array().is_some_and(|a| !a.is_empty()) {
        row.fails.push(format!("the trailer called the external opener: {ext}"));
    }
    Ok(vec![row])
}

pub const TRANSITIONS: &[(&str, Scenario)] = &[
    ("home-keys", home_keys),
    ("home-pad", home_pad),
    ("home-rows", home_rows),
    ("library-scroll", library_scroll),
    ("game-page", game_page),
    ("store", store),
    ("screens", screens),
    ("overlays", overlays),
];
