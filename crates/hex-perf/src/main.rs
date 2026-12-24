//! hex-perf: repeatable performance harness for Hex Launcher (docs/performance.md).
//! Drives the selftest build over the DevTools protocol (frame pacing, long tasks, input latency, layout cost, heap, DOM, listeners, trace)
//! and reads the Windows process counters of the app and every WebView2 process it owns (RSS, private bytes, GPU memory, CPU).
mod app;
mod cdp;
mod fixture;
mod lint;
mod run;
mod scen;
mod trace;

use app::{App, Launch};
use cdp::Res;
use run::Run;
use scen::Row;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const TRAILER_URL: &str =
    "https://video.akamai.steamstatic.com/store_trailers/1245620/468149/7d588828f80907ca97efdcb1e6ef72b4ce2b1d0d/1750650511/dash_h264.mpd?t=1654109241";

struct Opts {
    names: Vec<String>,
    exe: Option<PathBuf>,
    data: Option<PathBuf>,
    out: PathBuf,
    label: String,
    compare: Option<PathBuf>,
    soak_min: f64,
    idle_secs: u64,
    games: usize,
    big_games: usize,
    trace: bool,
    strict: bool,
    port: Option<u16>,
    identifier: String,
    trailer_url: String,
    window: (u32, u32),
    list: bool,
    keep: bool,
    cores: u32,
    reps: usize,
}

const ALL: &[&str] = &[
    "lint",
    "start-cold",
    "start-warm",
    "home-keys",
    "home-pad",
    "home-rows",
    "library-scroll",
    "game-page",
    "store",
    "screens",
    "overlays",
    "trailer",
    "big-library",
    "big-sort",
    "big-search",
    "idle-visible",
    "idle-visible-nopad",
    "idle-hidden",
    "idle-anim",
    "idle-behind-game",
    "idle-minimised",
    "idle-foreign-full",
    "soak",
];
/// These put real windows on the main screen and take the foreground: never part of the default or of `all`, only by name.
const ON_SCREEN: &[&str] = &["idle-behind-game", "idle-minimised", "idle-foreign-full"];
const DEFAULT: &[&str] = &[
    "lint",
    "start-cold",
    "start-warm",
    "home-keys",
    "home-pad",
    "home-rows",
    "library-scroll",
    "game-page",
    "store",
    "screens",
    "overlays",
    "trailer",
    "big-library",
    "big-sort",
    "big-search",
    "idle-visible",
    "idle-visible-nopad",
    "idle-hidden",
];

fn parse_args(target: &Path) -> Res<Opts> {
    let mut o = Opts {
        names: vec![],
        exe: None,
        data: std::env::var_os("HEX_PERF_DATA").map(PathBuf::from),
        out: target.join("perf-report"),
        label: "run".into(),
        compare: None,
        soak_min: 20.0,
        idle_secs: 60,
        games: 150,
        big_games: 5000,
        trace: false,
        strict: false,
        port: None,
        identifier: "local.hex.selftest.perf".into(),
        trailer_url: TRAILER_URL.into(),
        window: (1920, 1080),
        list: false,
        keep: false,
        cores: 0,
        reps: 1,
    };
    let mut a = std::env::args().skip(1);
    while let Some(x) = a.next() {
        let mut val = |n: &str| a.next().ok_or_else(|| format!("{n} needs a value"));
        match x.as_str() {
            "--exe" => o.exe = Some(val("--exe")?.into()),
            "--data" => o.data = Some(val("--data")?.into()),
            "--out" => o.out = val("--out")?.into(),
            "--label" => o.label = val("--label")?,
            "--compare" => o.compare = Some(val("--compare")?.into()),
            "--soak-min" => o.soak_min = val("--soak-min")?.parse()?,
            "--idle-secs" => o.idle_secs = val("--idle-secs")?.parse()?,
            "--games" => o.games = val("--games")?.parse()?,
            "--big-games" => o.big_games = val("--big-games")?.parse()?,
            "--port" => o.port = Some(val("--port")?.parse()?),
            "--identifier" => o.identifier = val("--identifier")?,
            "--trailer-url" => o.trailer_url = val("--trailer-url")?,
            "--window" => {
                let v = val("--window")?;
                let (w, h) = v.split_once('x').ok_or("--window WxH")?;
                o.window = (w.parse()?, h.parse()?);
            }
            "--trace" => o.trace = true,
            "--strict" => o.strict = true,
            "--list" => o.list = true,
            "--keep" => o.keep = true,
            "--cores" => o.cores = val("--cores")?.parse()?,
            "--reps" => o.reps = val("--reps")?.parse::<usize>()?.max(1),
            "-h" | "--help" => {
                println!("hex-perf [scenario ...] [--exe PATH] [--data DIR] [--out DIR] [--label NAME] [--compare results.json] [--trace] [--strict] [--keep] [--cores N] [--reps N]\n  [--soak-min N] [--idle-secs N] [--games N] [--big-games N] [--port N] [--window WxH] [--trailer-url URL] [--list]\nscenarios: {}\n(default: all but soak and idle-anim; `all` adds them)\non the main screen, taking the foreground, only by name: {}", ALL.join(" "), ON_SCREEN.join(" "));
                std::process::exit(0);
            }
            n if !n.starts_with('-') => o.names.push(n.to_string()),
            other => return Err(format!("unknown option {other}").into()),
        }
    }
    if o.names.is_empty() || o.names.iter().any(|n| n == "default") {
        o.names = DEFAULT.iter().map(ToString::to_string).collect();
    }
    if o.names.iter().any(|n| n == "all") {
        o.names = ALL.iter().filter(|n| !ON_SCREEN.contains(n)).map(ToString::to_string).collect();
    }
    for n in &o.names {
        if !ALL.contains(&n.as_str()) {
            return Err(format!("unknown scenario {n}; known: {}", ALL.join(" ")).into());
        }
    }
    Ok(o)
}

struct Env<'a> {
    o: &'a Opts,
    root: PathBuf,
    exe: PathBuf,
    work: PathBuf,
}

impl Env<'_> {
    fn launch(&self, no_throttle: bool, tray: bool) -> Res<(App, u16)> {
        self.launch_with(self.o.data.as_deref(), self.o.games, no_throttle, tray)
    }

    fn launch_with(&self, data: Option<&Path>, games: usize, no_throttle: bool, tray: bool) -> Res<(App, u16)> {
        fixture::prepare(&self.root, data, &self.work.join("data"), games, tray)?;
        let port = self.o.port.map(Ok).unwrap_or_else(app::free_port)?;
        let app = App::start(&Launch { exe: &self.exe, data: &self.work.join("data"), window: self.o.window, port, no_throttle, tray, on_screen: false })?;
        Ok((app, port))
    }

    /// A real window, without the switches that keep a covered page drawing.
    fn launch_on_screen(&self) -> Res<(App, u16)> {
        let data = self.work.join("data");
        fixture::prepare(&self.root, self.o.data.as_deref(), &data, self.o.games, false)?;
        let port = self.o.port.map(Ok).unwrap_or_else(app::free_port)?;
        let app = App::start(&Launch { exe: &self.exe, data: &data, window: self.o.window, port, no_throttle: false, tray: false, on_screen: true })?;
        Ok((app, port))
    }

    /// Cold: the WebView2 profile of the selftest identifier is deleted first (only `%LOCALAPPDATA%\<identifier>\EBWebView`).
    fn wipe_profile(&self) {
        if let Some(l) = std::env::var_os("LOCALAPPDATA") {
            let p = PathBuf::from(l).join(&self.o.identifier).join("EBWebView");
            if self.o.identifier.starts_with("local.hex.selftest") && p.ends_with("EBWebView") && p.exists() {
                let _ = std::fs::remove_dir_all(&p);
            }
        }
    }

    fn start_row(&self, name: &str, cold: bool) -> Res<Row> {
        if cold {
            self.wipe_profile();
        }
        let (mut app, port) = self.launch(true, false)?;
        let t0 = app.started;
        let mut r = Row::new(name, "start");
        let mut cdp = cdp::Cdp::connect(port, Duration::from_secs(120))?;
        r.set("window_s", t0.elapsed().as_secs_f64());
        let t_target = t0.elapsed();
        let ready = loop {
            if cdp.eval("!!window.__hexIsReady")?.as_bool() == Some(true) {
                break t0.elapsed();
            }
            if t0.elapsed() > Duration::from_secs(60) {
                let d = cdp
                    .eval("JSON.stringify({u:location.href,f:document.getElementById('fatal')?.textContent,b:document.body.innerText.slice(0,200)})")
                    .unwrap_or_default();
                return Err(format!("not ready in 60 s: {d} {:?}", cdp.take_console()).into());
            }
            cdp.pump(30)?;
        };
        // first interactive: ready, a focused tile exists and the next two frames were produced
        let inter = loop {
            let v = cdp.eval("new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(!!document.querySelector('.is-focus, :focus-visible, [data-focus], .tile.focus, .focused')))))")?;
            if v.as_bool() == Some(true) || t0.elapsed() > ready + Duration::from_secs(5) {
                break t0.elapsed();
            }
        };
        let now_page = cdp.eval("performance.now()")?.as_f64().unwrap_or(0.0);
        let fcp = cdp.eval("(performance.getEntriesByName('first-contentful-paint')[0]||{}).startTime||0")?.as_f64().unwrap_or(0.0);
        let at_eval = t0.elapsed().as_secs_f64();
        r.set("target_s", t_target.as_secs_f64());
        r.set("ready_s", ready.as_secs_f64());
        r.set("interactive_s", inter.as_secs_f64());
        if fcp > 0.0 {
            r.set("fcp_s", at_eval - (now_page - fcp) / 1000.0);
        }
        cdp.pump(3000)?;
        let s = app::sample(app.pid)?;
        r.set("rss_mb", s.rss_mb);
        r.set("procs", s.procs as f64);
        r.set("gpu_dedicated_mb", s.gpu_dedicated_mb);
        if ready.as_secs_f64() > 4.0 {
            r.warns.push(format!("ready after {:.1} s", ready.as_secs_f64()));
        }
        app.stop();
        Ok(r)
    }

    fn idle_row(&self, name: &str, hidden: bool, pad: bool) -> Res<Row> {
        let (mut app, port) = self.launch(!hidden, hidden)?;
        let mut run = Run::connect(port, app.pid, false, !hidden)?;
        run.pad = pad;
        run.go("home/0", 22000)?; // the focus ring settles after 16 s
        let mut r = Row::new(name, "idle");
        if hidden {
            // what the tray does: the close button hides the window, the app keeps running (HEX_PERF_HIDE=win32: hide the window from outside, for builds without the HEX_TRAY switch)
            if std::env::var("HEX_PERF_HIDE").as_deref() == Ok("win32") {
                app::hide_window(app.pid)?;
                run.cdp.pump(3000)?;
            } else {
                let _ = run.cdp.eval("window.__TAURI__.core.invoke('window_close')");
                std::thread::sleep(Duration::from_millis(1500));
                if !app.alive() {
                    return Err("the app exited when its window was closed: the tray is not on?".into());
                }
                run = Run::connect(port, app.pid, false, false)?;
                run.cdp.pump(2000)?;
            }
            run.cdp.pump(5000)?;
        }
        let a = app::sample(app.pid)?;
        let snap = run.cdp.eval("__perf.snapshot()")?;
        let secs = self.o.idle_secs;
        let probe = run.cdp.eval(&format!("__perf.idleProbe({})", secs * 1000))?;
        let b = app::sample(app.pid)?;
        let vis = run.cdp.eval("document.visibilityState")?;
        if hidden {
            let prio = app::priority_class(app.pid);
            r.notes.push(format!("priority class while hidden: {prio}"));
            if prio != "BelowNormal" {
                r.warns.push(format!("background mode: priority class is {prio}, expected BelowNormal"));
            }
        }
        let pct = app::cpu_pct(&a, &b);
        r.set("cpu_pct", pct);
        r.set("secs", secs as f64);
        r.set("rss_mb", b.rss_mb);
        r.set("private_mb", b.private_mb);
        r.set("renderer_mb", b.renderer_mb);
        r.set("gpu_proc_mb", b.gpu_proc_mb);
        r.set("gpu_dedicated_mb", b.gpu_dedicated_mb);
        r.set("gpu_shared_mb", b.gpu_shared_mb);
        r.set("gpu_util_pct", b.gpu_util);
        r.set("procs", b.procs as f64);
        r.set("raf_per_s", probe["rafPerSec"].as_f64().unwrap_or(0.0));
        r.set("intervals", snap["intervalCount"].as_f64().unwrap_or(0.0));
        r.set("running_anims", snap["runningAnims"].as_f64().unwrap_or(0.0));
        r.set("heap_mb", snap["heapMB"].as_f64().unwrap_or(0.0));
        r.set("nodes", snap["nodes"].as_f64().unwrap_or(0.0));
        // hidden: 0.5 %; a visible window is composited by the GPU process: 1 %; with a pad the permanent poll is a known finding (2 %)
        let cap = if hidden {
            scen::IDLE_CPU_PCT
        } else if pad {
            2.0
        } else {
            1.0
        };
        if pct >= cap {
            r.fails.push(format!("idle CPU {pct:.2} % of one core >= {cap} %"));
        }
        if hidden && vis != "hidden" {
            r.warns.push(format!("the page reports visibilityState={vis} after hiding the window, the hidden figure is not a hidden-window figure"));
        }
        if b.rss_mb > scen::RSS_CAP_MB {
            r.fails.push(format!("RSS {:.0} MB > cap {} MB", b.rss_mb, scen::RSS_CAP_MB));
        }
        if b.gpu_dedicated_mb > scen::GPU_DEDICATED_CAP_MB {
            r.fails.push(format!("GPU dedicated memory {:.0} MB > cap {} MB", b.gpu_dedicated_mb, scen::GPU_DEDICATED_CAP_MB));
        }
        r.detail = json!({ "idleProbe": probe, "snapshot": snap, "visibility": vis });
        Ok(r)
    }

    /// What Hex costs beside a game, minimised, and under a full-screen program it knows nothing of. `before_*`: the same window in front.
    fn on_screen_row(&self, name: &str) -> Res<Row> {
        let secs = self.o.idle_secs;
        let (app, port) = self.launch_on_screen()?;
        // no focus emulation: with it the page never reports `hidden`
        let mut run = Run::connect(port, app.pid, false, false)?;
        run.go("home/0", 22000)?;
        let before = app::sample(app.pid)?;
        let mut r = Row::new(name, "idle");
        r.set("before_rss_mb", before.rss_mb);
        r.set("before_private_mb", before.private_mb);
        r.set("before_gpu_dedicated_mb", before.gpu_dedicated_mb);
        let _dummy = match name {
            "idle-minimised" => {
                app::minimise_window(app.pid)?;
                None
            }
            "idle-behind-game" => {
                // the real launch screen and its watcher; the game itself is only the dummy window. It must be up within 5 s, or the watcher gives up
                run.cdp.eval("window.__TAURI__.core.invoke('get_library').then(l=>window.__TAURI__.core.invoke('stage_begin',{id:(l.games||l)[0].id,away:false})).then(()=>true)")?;
                Some(app::Dummy::open(secs + 90)?)
            }
            _ => Some(app::Dummy::open(secs + 90)?),
        };
        run.cdp.pump(8000)?;
        let vis = run.cdp.eval("document.visibilityState")?;
        let a = app::sample(app.pid)?;
        let probe = run.cdp.eval(&format!("__perf.idleProbe({})", secs * 1000))?;
        let b = app::sample(app.pid)?;
        r.set("cpu_pct", app::cpu_pct(&a, &b));
        r.set("secs", secs as f64);
        r.set("rss_mb", b.rss_mb);
        r.set("private_mb", b.private_mb);
        r.set("renderer_mb", b.renderer_mb);
        r.set("gpu_proc_mb", b.gpu_proc_mb);
        r.set("gpu_dedicated_mb", b.gpu_dedicated_mb);
        r.set("gpu_shared_mb", b.gpu_shared_mb);
        r.set("gpu_util_pct", b.gpu_util);
        r.set("procs", b.procs as f64);
        r.set("raf_per_s", probe["rafPerSec"].as_f64().unwrap_or(0.0));
        r.notes.push(format!("visibilityState={}", vis.as_str().unwrap_or("?")));
        // under a program Hex knows nothing of, the answer is what this row is for
        if name != "idle-foreign-full" && vis != "hidden" {
            r.fails.push(format!("the page is {vis}, expected hidden"));
        }
        r.detail = json!({ "idleProbe": probe, "visibility": vis });
        Ok(r)
    }
}

/// Soak: the same loop over every screen for N minutes inside one page (no reload), each cycle ends with a GC and a measurement.
fn soak(run: &mut Run, minutes: f64, pid: u32) -> Res<Row> {
    let mut r = Row::new("soak", "soak");
    let steps: &[(&str, &str)] = &[
        ("home", "set({overlay:null,screen:'home',pageId:null})"),
        ("page", "set({overlay:null,pageId:homeGames()[0].id,pageFrom:'home',screen:'page'})"),
        ("library", "set({overlay:null,screen:'library',segment:'all'})"),
        ("store", "set({overlay:null,screen:'store',storeTab:'wishlist'})"),
        ("search", "set({overlay:'search'})"),
        ("settings", "set({overlay:'settings',settingsPage:null})"),
        ("trophies", "set({overlay:'trophies'})"),
        ("stats", "openStats()"),
        ("home", "set({overlay:null,screen:'home',pageId:null})"),
    ];
    run.go("home/0", 2500)?;
    let t_end = Instant::now() + Duration::from_secs_f64(minutes * 60.0);
    let mut series: Vec<Value> = vec![];
    let mut cycle = 0;
    while Instant::now() < t_end || series.len() < 3 {
        for (name, js) in steps {
            let code = format!(
                "(async()=>{{const {{set,homeGames}}=await import('/js/state.js');const {{openStats}}=await import('/js/views/stats.js');{js};return true}})()"
            );
            if let Err(e) = run.cdp.eval(&code) {
                r.warns.push(format!("step {name}: {e}"));
            }
            run.cdp.pump(700)?;
            for k in ["ArrowDown", "ArrowRight", "ArrowDown", "ArrowLeft", "ArrowUp"] {
                run.tap(k, 120)?;
            }
            run.tap("Escape", 400)?;
        }
        run.cdp.eval("(async()=>{const {set}=await import('/js/state.js');set({overlay:null,screen:'home',pageId:null});return true})()")?;
        run.cdp.pump(800)?;
        run.gc()?;
        run.cdp.pump(300)?;
        let snap = run.cdp.eval("__perf.snapshot()")?;
        let dom = run.dom_counters()?;
        let m = run.metrics()?;
        let s = app::sample(pid)?;
        cycle += 1;
        let row = json!({ "cycle": cycle, "min": ((Instant::now() + Duration::from_secs_f64(minutes * 60.0)).saturating_duration_since(t_end).as_secs_f64() / 60.0 * 10.0).round() / 10.0,
            "heapMB": (m["JSHeapUsedSize"].as_f64().unwrap_or(0.0) / 1048576.0 * 10.0).round() / 10.0, "nodes": dom["nodes"], "listeners": dom["jsEventListeners"], "documents": dom["documents"],
            "rssMB": (s.rss_mb * 10.0).round() / 10.0, "privateMB": (s.private_mb * 10.0).round() / 10.0, "gpuMB": (s.gpu_dedicated_mb * 10.0).round() / 10.0,
            "intervals": snap["intervalCount"], "timeouts": snap["timeoutCount"], "anims": snap["runningAnims"], "imgs": snap["imgs"], "procs": s.procs });
        eprintln!(
            "  soak cycle {cycle}: heap {} MB, nodes {}, listeners {}, rss {} MB, intervals {}",
            row["heapMB"], row["nodes"], row["listeners"], row["rssMB"], row["intervals"]
        );
        series.push(row);
    }
    // growth from the warm state (cycle 4: the image / DOM caches have filled; cycle 2 on a short run) to the last cycle
    let base = &series[(if series.len() >= 10 { 3 } else { 1 }).min(series.len() - 1)];
    let last = series.last().unwrap();
    for (k, floor) in
        [("heapMB", 2.0), ("nodes", 50.0), ("listeners", 20.0), ("rssMB", 20.0), ("privateMB", 20.0), ("gpuMB", 20.0), ("intervals", 1.0), ("timeouts", 3.0)]
    {
        let (b, l) = (base[k].as_f64().unwrap_or(0.0), last[k].as_f64().unwrap_or(0.0));
        let pct = if b > 0.0 { (l - b) / b * 100.0 } else { 0.0 };
        r.set(&format!("{k}_growth_pct"), pct);
        r.set(&format!("{k}_last"), l);
        if pct > scen::SOAK_GROWTH_PCT && l - b > floor {
            r.fails.push(format!("{k} grew {pct:.1} % ({b} -> {l}) over {} cycles", series.len() - 2));
        }
    }
    r.set("cycles", series.len() as f64);
    r.detail = json!({ "series": series });
    Ok(r)
}

fn md_table(rows: &[Row]) -> String {
    let mut s = String::new();
    let fmt = |r: &Row, k: &str, d: usize| r.get(k).map(|v| format!("{v:.d$}")).unwrap_or_else(|| "-".into());
    s.push_str("| scenario | hz | frames | p50 | p95 | p99 | max | >16.7 | >33 | >50 | input p95 (n) | long tasks | layout ms | result |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|---|\n");
    for r in rows.iter().filter(|r| r.group == "transition" || r.group == "trailer") {
        s.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} ({}) | {} | {} | {} |\n",
            r.name,
            fmt(r, "hz", 0),
            fmt(r, "frames", 0),
            fmt(r, "p50", 1),
            fmt(r, "p95", 1),
            fmt(r, "p99", 1),
            fmt(r, "max", 0),
            fmt(r, "over16_7", 0),
            fmt(r, "over33", 0),
            fmt(r, "over50", 0),
            fmt(r, "lat_p95", 0),
            fmt(r, "lat_n", 0),
            fmt(r, "longtasks", 0),
            fmt(r, "layout_ms", 0),
            if r.fails.is_empty() { "ok" } else { "FAIL" }
        ));
    }
    let st: Vec<_> = rows.iter().filter(|r| r.group == "start").collect();
    if !st.is_empty() {
        s.push_str("\n| start | DevTools target s | ready s | interactive s | FCP s | RSS MB (+3 s) | GPU MB |\n|---|---|---|---|---|---|---|\n");
        for r in st {
            s.push_str(&format!(
                "| {} | {} | {} | {} | {} | {} | {} |\n",
                r.name,
                fmt(r, "target_s", 2),
                fmt(r, "ready_s", 2),
                fmt(r, "interactive_s", 2),
                fmt(r, "fcp_s", 2),
                fmt(r, "rss_mb", 0),
                fmt(r, "gpu_dedicated_mb", 0)
            ));
        }
    }
    let st: Vec<_> = rows.iter().filter(|r| r.group == "steps").collect();
    if !st.is_empty() {
        s.push_str("\n| big library, step -> next frame | ms per step | worst ms | tiles in the DOM | result |\n|---|---|---|---|---|\n");
        for r in st {
            let list = r.notes.join(", ");
            s.push_str(&format!(
                "| {} | {list} | {} | {} | {} |\n",
                r.name,
                fmt(r, "worst_ms", 0),
                fmt(r, "tiles", 0),
                if r.fails.is_empty() { "ok" } else { "FAIL" }
            ));
        }
    }
    let id: Vec<_> = rows.iter().filter(|r| r.group == "idle").collect();
    if !id.is_empty() {
        s.push_str("\n| idle | CPU % of 1 core | RSS MB | private MB | renderer MB | GPU proc MB | GPU dedicated MB | GPU shared MB | GPU util % | rAF/s | intervals | running anims |\n|---|---|---|---|---|---|---|---|---|---|---|---|\n");
        for r in id {
            s.push_str(&format!(
                "| {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |\n",
                r.name,
                fmt(r, "cpu_pct", 2),
                fmt(r, "rss_mb", 0),
                fmt(r, "private_mb", 0),
                fmt(r, "renderer_mb", 0),
                fmt(r, "gpu_proc_mb", 0),
                fmt(r, "gpu_dedicated_mb", 0),
                fmt(r, "gpu_shared_mb", 0),
                fmt(r, "gpu_util_pct", 1),
                fmt(r, "raf_per_s", 1),
                fmt(r, "intervals", 0),
                fmt(r, "running_anims", 0)
            ));
        }
    }
    for r in rows.iter().filter(|r| r.group == "soak") {
        s.push_str("\n| soak | cycles | heap % | nodes % | listeners % | RSS % | GPU % | intervals % |\n|---|---|---|---|---|---|---|---|\n");
        s.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} | {} | {} |\n",
            r.name,
            fmt(r, "cycles", 0),
            fmt(r, "heapMB_growth_pct", 1),
            fmt(r, "nodes_growth_pct", 1),
            fmt(r, "listeners_growth_pct", 1),
            fmt(r, "rssMB_growth_pct", 1),
            fmt(r, "gpuMB_growth_pct", 1),
            fmt(r, "intervals_growth_pct", 1)
        ));
    }
    s
}

fn compare(prev: &Value, rows: &[Row]) -> String {
    let mut s = String::from("\n### Before -> after\n\n| scenario | metric | before | after |\n|---|---|---|---|\n");
    for r in rows {
        let Some(p) = prev["rows"].as_array().and_then(|a| a.iter().find(|x| x["name"] == r.name.as_str())) else { continue };
        for k in [
            "p50",
            "p95",
            "p99",
            "max",
            "over33",
            "over50",
            "lat_p95",
            "longtasks",
            "layout_ms",
            "style_ms",
            "script_ms",
            "nodes",
            "ready_s",
            "interactive_s",
            "cpu_pct",
            "rss_mb",
            "gpu_dedicated_mb",
            "heap_mb",
            "raf_per_s",
            "worst_ms",
            "tiles",
        ] {
            if let (Some(a), Some(b)) = (p["m"][k].as_f64(), r.get(k)) {
                if (a - b).abs() > 1e-9 {
                    s.push_str(&format!("| {} | {k} | {a:.2} | {b:.2} |\n", r.name));
                }
            }
        }
    }
    s
}

fn to_json(label: &str, rows: &[Row], extra: &Value) -> Value {
    json!({ "label": label, "env": extra, "rows": rows.iter().map(|r| json!({ "name": r.name, "group": r.group, "m": r.m, "fails": r.fails, "warns": r.warns, "notes": r.notes, "detail": r.detail })).collect::<Vec<_>>() })
}

fn real_main() -> Res<i32> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize()?;
    let target = std::env::var_os("CARGO_TARGET_DIR").map(PathBuf::from).unwrap_or_else(|| root.join("target"));
    let o = parse_args(&target)?;
    if o.list {
        println!("{}", ALL.join("\n"));
        return Ok(0);
    }
    std::fs::create_dir_all(&o.out)?;
    let exe = o.exe.clone().unwrap_or_else(|| target.join("selftest/release/hex-launcher.exe"));
    let need_app = o.names.iter().any(|n| n != "lint");
    if need_app && !exe.exists() {
        return Err(format!("{} does not exist: build the selftest build first (docs/testing.md) or pass --exe", exe.display()).into());
    }
    let work = o.out.join("work");
    std::fs::create_dir_all(&work)?;
    let env = Env { o: &o, root: root.clone(), exe, work: work.clone() };
    let mut rows: Vec<Row> = vec![];
    let mut env_info = json!({ "label": o.label, "data": o.data.as_ref().map_or_else(|| format!("synthetic {} games", o.games), |d| d.display().to_string()) });

    let mut refresh_ms = 16.67;
    // transitions share one app instance (warm), started lazily
    let mut shared: Option<(App, Run)> = None;
    for name in &o.names {
        eprintln!("== {name}");
        if ["start-", "idle-", "big-"].iter().any(|p| name.starts_with(p)) {
            // these start their own app: the shared one (same profile folder) must be gone first
            if let Some((mut a, _)) = shared.take() {
                a.stop();
            }
        }
        let res = env.run_scenario(name, &mut shared, &mut refresh_ms, &mut env_info);
        match res {
            Ok(rs) => {
                for r in &rs {
                    eprintln!("  {}: {}", r.name, if r.fails.is_empty() { "ok".to_string() } else { r.fails.join(" | ") });
                }
                rows.extend(rs);
            }
            Err(e) => {
                let mut r = Row::new(name, "error");
                r.fails.push(e.to_string());
                eprintln!("  {name}: ERROR {e}");
                rows.push(r);
            }
        }
    }
    drop(shared);
    if !o.keep {
        // everything but the display-size cache (a later run starts warm, like an installed app)
        if let Ok(rd) = std::fs::read_dir(work.join("data")) {
            for e in rd.flatten().filter(|e| e.file_name() != "thumbs") {
                let p = e.path();
                let _ = if p.is_dir() { std::fs::remove_dir_all(&p) } else { std::fs::remove_file(&p) };
            }
        }
    }

    let results = to_json(&o.label, &rows, &env_info);
    let file = o.out.join(format!("results-{}.json", o.label));
    std::fs::write(&file, serde_json::to_string_pretty(&results)?)?;
    let mut md = format!("# hex-perf {}\n\nrefresh seen by rAF: {}\n\n{}", o.label, env_info["refresh"], md_table(&rows));
    if let Some(c) = &o.compare {
        let prev: Value = serde_json::from_str(&std::fs::read_to_string(c)?)?;
        md.push_str(&compare(&prev, &rows));
    }
    md.push_str("\n### Findings\n\n");
    let mut fails = 0;
    for r in &rows {
        for f in &r.fails {
            md.push_str(&format!("- FAIL {}: {f}\n", r.name));
            fails += 1;
        }
        for w in &r.warns {
            md.push_str(&format!("- warn {}: {w}\n", r.name));
        }
    }
    std::fs::write(o.out.join(format!("summary-{}.md", o.label)), &md)?;
    println!("{md}");
    println!("\nresults: {}", file.display());
    Ok(i32::from(fails > 0 && o.strict))
}

fn main() {
    match real_main() {
        Ok(c) => std::process::exit(c),
        Err(e) => {
            eprintln!("hex-perf: {e}");
            std::process::exit(2);
        }
    }
}

impl Env<'_> {
    /// Runs one named scenario. Transition-style scenarios share one warm app instance, started on first use.
    fn run_scenario(&self, name: &str, shared: &mut Option<(App, Run)>, refresh_ms: &mut f64, env_info: &mut Value) -> Res<Vec<Row>> {
        match name {
            "lint" => {
                let f = lint::lint(&self.root.join("crates/hex-app/ui/css"));
                let mut r = Row::new("css-lint", "lint");
                r.set("errors", f.errors.len() as f64);
                r.set("warnings", f.warns.len() as f64);
                r.set("will_change", f.will_change.len() as f64);
                r.set("backdrop_filter", f.backdrop.len() as f64);
                r.fails = f.errors.iter().take(40).cloned().collect();
                r.warns = f.warns.iter().take(40).cloned().collect();
                r.detail = lint::to_json(&f);
                Ok(vec![r])
            }
            "start-cold" => Ok(vec![self.start_row("start-cold", true)?]),
            "start-warm" => Ok(vec![self.start_row("start-warm", false)?]),
            "idle-visible" => Ok(vec![self.idle_row("idle-visible", false, true)?]),
            "idle-visible-nopad" => Ok(vec![self.idle_row("idle-visible-nopad", false, false)?]),
            "idle-hidden" => Ok(vec![self.idle_row("idle-hidden", true, true)?]),
            "idle-anim" => Ok(vec![self.idle_anim_row()?]),
            n if ON_SCREEN.contains(&n) => Ok(vec![self.on_screen_row(n)?]),
            "big-library" | "big-sort" | "big-search" => self.big_rows(name),
            _ => {
                if shared.is_none() {
                    let (app, port) = self.launch(true, false)?;
                    let mut run = Run::connect(port, app.pid, self.o.trace, true)?;
                    run.go("home/0", 1500)?;
                    if self.o.cores > 0 {
                        app::limit_cores(app.pid, self.o.cores)?; // weak PC: the same budgets on N cores
                        env_info["cores"] = self.o.cores.into();
                    }
                    run.cdp.pump(1500)?;
                    let hz = run.cdp.eval("__perf.refresh(120)")?;
                    *refresh_ms = hz["refreshMs"].as_f64().unwrap_or(16.67);
                    env_info["refresh"] = hz;
                    eprintln!("  display refresh as seen by rAF: {env_info}", env_info = env_info["refresh"]);
                    *shared = Some((app, run));
                }
                let (app, run) = shared.as_mut().unwrap();
                if !app.alive() {
                    return Err("the app exited".into());
                }
                let hz = *refresh_ms;
                match name {
                    "trailer" => scen::trailer(run, hz, &self.o.trailer_url),
                    "soak" => Ok(vec![soak(run, self.o.soak_min, app.pid)?]),
                    n => {
                        let f = scen::TRANSITIONS.iter().find(|(x, _)| *x == n).map(|x| x.1).ok_or("unknown scenario")?;
                        // --reps N: the quietest repetition counts; a spike that shows up in every repetition is the app, one that does not is the machine
                        let mut rs = f(run, hz)?;
                        for _ in 1..self.o.reps {
                            let again = f(run, hz)?;
                            rs = rs.into_iter().zip(again).map(|(a, b)| quieter(a, b)).collect();
                        }
                        let s = app::sample(app.pid)?;
                        for r in &mut rs {
                            r.set("rss_mb", s.rss_mb);
                            r.set("gpu_dedicated_mb", s.gpu_dedicated_mb);
                            r.set("gpu_shared_mb", s.gpu_shared_mb);
                        }
                        for e in run.cdp.take_console() {
                            rs[0].warns.push(format!("console: {e}"));
                        }
                        Ok(rs)
                    }
                }
            }
        }
    }

    /// A very large made-up library (`--big-games`, also when `--data` is given): the work that grows with the number of games.
    fn big_rows(&self, name: &str) -> Res<Vec<Row>> {
        let (app, port) = self.launch_with(None, self.o.big_games, true, false)?;
        let mut run = Run::connect(port, app.pid, self.o.trace, true)?;
        run.go("home/0", 3000)?;
        if self.o.cores > 0 {
            app::limit_cores(app.pid, self.o.cores)?;
        }
        let hz = run.cdp.eval("__perf.refresh(120)")?["refreshMs"].as_f64().unwrap_or(16.67);
        match name {
            "big-library" => scen::big_library(&mut run, hz),
            "big-sort" => scen::big_sort(&mut run),
            _ => scen::big_search(&mut run),
        }
    }

    /// Which infinite animations cost the idle CPU: the same page, measured with everything running, then with groups of animations paused.
    fn idle_anim_row(&self) -> Res<Row> {
        let (app, port) = self.launch(true, false)?;
        let mut run = Run::connect(port, app.pid, false, true)?;
        run.go("home/0", 22000)?; // the focus ring settles after 16 s
        let mut r = Row::new("idle-anim", "idle");
        let secs = (self.o.idle_secs / 3).clamp(10, 30);
        let variants: [(&str, &str); 4] = [
            ("all-running", "true"),
            ("focus-ring-paused", "document.getAnimations().forEach(a=>{const n=a.animationName||'';if(n==='breathe'||n==='ring-spin')a.pause()})"),
            ("bob-paused", "document.getAnimations().forEach(a=>{if((a.animationName||'')==='bob')a.pause()})"),
            ("all-paused", "document.getAnimations().forEach(a=>a.pause())"),
        ];
        let mut detail = serde_json::Map::new();
        for (name, js) in variants {
            run.cdp.eval(js)?;
            run.cdp.pump(1500)?;
            let a = app::sample(app.pid)?;
            run.cdp.eval(&format!("__perf.idleProbe({})", secs * 1000))?;
            let b = app::sample(app.pid)?;
            let pct = app::cpu_pct(&a, &b);
            r.set(&format!("cpu_{name}"), pct);
            detail.insert(name.into(), json!({ "cpuPct": pct, "gpuUtil": b.gpu_util }));
        }
        r.detail = Value::Object(detail);
        Ok(r)
    }
}

/// Of two runs of the same scenario the one with fewer long frames (then the shorter longest frame); counts how many repetitions had a frame over 50 ms.
fn quieter(a: Row, b: Row) -> Row {
    let key = |r: &Row| (r.get("over50").unwrap_or(0.0), r.get("max").unwrap_or(0.0));
    let bad = a.get("reps_over50").unwrap_or(if a.get("over50").unwrap_or(0.0) > 0.0 { 1.0 } else { 0.0 })
        + if b.get("over50").unwrap_or(0.0) > 0.0 { 1.0 } else { 0.0 };
    let n = a.get("reps").unwrap_or(1.0) + 1.0;
    let mut r = if key(&b) < key(&a) { b } else { a };
    r.set("reps", n);
    r.set("reps_over50", bad);
    r
}
