//! A connected page: navigation, input (real DevTools input events and a fake gamepad), measuring windows.
use crate::cdp::{Cdp, Res};
use crate::trace;
use serde_json::{json, Value};
use std::time::{Duration, Instant};

pub const PERF_JS: &str = include_str!("../js/perf.js");

pub struct Run {
    /// a fake gamepad is connected (the app then polls it every frame, like on a PC with a controller)
    pub pad: bool,
    pub cdp: Cdp,
    pub base: String,
    pub trace: bool,
    pub pid: u32,
    /// Experiment: CSS from `HEX_PERF_CSS`, added to every page after it loads, to test what a rule costs.
    pub inject: Option<String>,
}

fn key_info(key: &str) -> (&'static str, i32) {
    match key {
        "ArrowLeft" => ("ArrowLeft", 37),
        "ArrowUp" => ("ArrowUp", 38),
        "ArrowRight" => ("ArrowRight", 39),
        "ArrowDown" => ("ArrowDown", 40),
        "Enter" => ("Enter", 13),
        "Escape" => ("Escape", 27),
        "Tab" => ("Tab", 9),
        "Shift" => ("ShiftLeft", 16),
        _ => ("KeyK", 75),
    }
}

pub fn js_str(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_default()
}

impl Run {
    pub fn connect(port: u16, pid: u32, trace: bool, focus: bool) -> Res<Run> {
        let mut cdp = Cdp::connect(port, Duration::from_secs(90))?;
        cdp.keep = vec!["Tracing.".into()];
        for m in ["Page.enable", "Runtime.enable", "Performance.enable"] {
            cdp.call(m, json!({}))?;
        }
        if focus {
            cdp.call("Emulation.setFocusEmulationEnabled", json!({ "enabled": true }))?;
        }
        cdp.call("Page.addScriptToEvaluateOnNewDocument", json!({ "source": PERF_JS }))?;
        let base = cdp.page_url.split('#').next().unwrap_or_default().to_string();
        Ok(Run { pad: false, cdp, base, trace, pid, inject: std::env::var("HEX_PERF_CSS").ok() })
    }

    pub fn wait_ready(&mut self, timeout: Duration) -> Res<Duration> {
        let t0 = Instant::now();
        loop {
            if self.cdp.eval("!!window.__hexIsReady && !!window.__perf")?.as_bool() == Some(true) {
                return Ok(t0.elapsed());
            }
            if t0.elapsed() > timeout {
                let d = self.cdp.eval("JSON.stringify({u:location.href,r:!!window.__hexIsReady,p:typeof window.__perf})").unwrap_or_default();
                return Err(format!("the UI did not become ready in time: {d} console: {:?}", self.cdp.take_console()).into());
            }
            self.cdp.pump(80)?;
        }
    }

    /// Fresh page at a route (about:blank first, so every scenario starts with a clean JS heap and DOM).
    pub fn go(&mut self, hash: &str, settle_ms: u64) -> Res<()> {
        self.cdp.call("Page.navigate", json!({ "url": "about:blank" }))?;
        self.cdp.pump(150)?;
        self.cdp.take_console();
        self.cdp.call("Page.navigate", json!({ "url": format!("{}#{}", self.base, hash) }))?;
        self.wait_ready(Duration::from_secs(40))?;
        if self.pad {
            self.cdp.eval("__perf.enablePad()")?;
        }
        if let Some(css) = self.inject.clone() {
            self.cdp
                .eval(&format!("(()=>{{const s=document.createElement('style');s.textContent={};document.head.append(s);return true}})()", js_str(&css)))?;
        }
        self.cdp.pump(settle_ms)?;
        Ok(())
    }

    fn key_event(&mut self, key: &str, down: bool, repeat: bool, ctrl: bool) -> Res<()> {
        let (code, vk) = key_info(key);
        let key_name = if key == "ctrl+k" { "k" } else { key };
        self.cdp.call(
            "Input.dispatchKeyEvent",
            json!({ "type": if down { "rawKeyDown" } else { "keyUp" }, "key": key_name, "code": code, "windowsVirtualKeyCode": vk, "nativeVirtualKeyCode": vk, "autoRepeat": repeat, "modifiers": if ctrl { 2 } else { 0 } }),
        )?;
        Ok(())
    }

    pub fn tap(&mut self, key: &str, after_ms: u64) -> Res<()> {
        let ctrl = key == "ctrl+k";
        self.key_event(key, true, false, ctrl)?;
        self.cdp.pump(40)?;
        self.key_event(key, false, false, ctrl)?;
        self.cdp.pump(after_ms)
    }

    /// Key held down: the OS repeat rate is about 30 per second after the first delay.
    pub fn hold(&mut self, key: &str, ms: u64) -> Res<()> {
        let t0 = Instant::now();
        self.key_event(key, true, false, false)?;
        self.cdp.pump(250)?;
        let mut n = 0u64;
        while (t0.elapsed().as_millis() as u64) < ms {
            self.key_event(key, true, true, false)?;
            n += 1;
            let due = 250 + n * 33;
            let el = t0.elapsed().as_millis() as u64;
            if due > el {
                self.cdp.pump(due - el)?;
            }
        }
        self.key_event(key, false, false, false)
    }

    pub fn pad_btn(key: &str) -> i32 {
        match key {
            "ArrowLeft" => 14,
            "ArrowRight" => 15,
            "ArrowUp" => 12,
            "ArrowDown" => 13,
            "Enter" => 0,
            _ => 1,
        }
    }

    pub fn pad_tap(&mut self, key: &str, after_ms: u64) -> Res<()> {
        let b = Self::pad_btn(key);
        self.cdp.eval(&format!("__perf.padSet({b}, true)"))?;
        self.cdp.pump(90)?;
        self.cdp.eval(&format!("__perf.padSet({b}, false)"))?;
        self.cdp.pump(after_ms)
    }

    pub fn pad_hold(&mut self, key: &str, ms: u64) -> Res<()> {
        let b = Self::pad_btn(key);
        self.cdp.eval(&format!("__perf.padSet({b}, true)"))?;
        self.cdp.pump(ms)?;
        self.cdp.eval(&format!("__perf.padSet({b}, false)"))?;
        Ok(())
    }

    /// Mouse wheel at the middle of the window: `n` notches of `dy` px every `gap_ms`.
    pub fn wheel(&mut self, dy: f64, n: u32, gap_ms: u64) -> Res<()> {
        for _ in 0..n {
            self.cdp.call("Input.dispatchMouseEvent", json!({ "type": "mouseWheel", "x": 900, "y": 600, "deltaX": 0, "deltaY": dy }))?;
            self.cdp.pump(gap_ms)?;
        }
        Ok(())
    }

    pub fn metrics(&mut self) -> Res<Value> {
        let r = self.cdp.call("Performance.getMetrics", json!({}))?;
        let mut o = serde_json::Map::new();
        for m in r["metrics"].as_array().cloned().unwrap_or_default() {
            o.insert(m["name"].as_str().unwrap_or("").to_string(), m["value"].clone());
        }
        Ok(Value::Object(o))
    }

    pub fn dom_counters(&mut self) -> Res<Value> {
        self.cdp.call("Memory.getDOMCounters", json!({}))
    }

    pub fn gc(&mut self) -> Res<()> {
        self.cdp.call("HeapProfiler.collectGarbage", json!({}))?;
        Ok(())
    }

    /// begin -> `f` -> end; merges the page's recorder with the Performance domain deltas (layout / style / script time) and, with --trace, a trace summary.
    pub fn measure(&mut self, label: &str, f: impl FnOnce(&mut Run) -> Res<()>) -> Res<Value> {
        let tracing = self.trace;
        if tracing {
            self.cdp.call("Tracing.start", json!({ "transferMode": "ReturnAsStream", "traceConfig": { "recordMode": "recordAsMuchAsPossible", "includedCategories": ["devtools.timeline", "disabled-by-default-devtools.timeline", "disabled-by-default-devtools.timeline.frame", "cc", "viz", "blink.user_timing"] } }))?;
        }
        let m0 = self.metrics()?;
        self.cdp.eval(&format!("__perf.begin({})", js_str(label)))?;
        let res = f(self);
        let mut out = self.cdp.eval("__perf.end()")?;
        let m1 = self.metrics()?;
        res?;
        let d = |k: &str| m1[k].as_f64().unwrap_or(0.0) - m0[k].as_f64().unwrap_or(0.0);
        out["cdp"] = json!({
            "layouts": d("LayoutCount"), "layoutMs": (d("LayoutDuration") * 1000.0 * 10.0).round() / 10.0,
            "styleRecalcs": d("RecalcStyleCount"), "styleMs": (d("RecalcStyleDuration") * 1000.0 * 10.0).round() / 10.0,
            "scriptMs": (d("ScriptDuration") * 1000.0 * 10.0).round() / 10.0, "taskMs": (d("TaskDuration") * 1000.0 * 10.0).round() / 10.0,
            "nodes": m1["Nodes"], "listeners": m1["JSEventListeners"], "heapMB": (m1["JSHeapUsedSize"].as_f64().unwrap_or(0.0) / 1048576.0 * 10.0).round() / 10.0,
        });
        if tracing {
            self.cdp.call("Tracing.end", json!({}))?;
            if let Some(ev) = self.cdp.wait_event("Tracing.tracingComplete", Duration::from_secs(60))? {
                if let Some(h) = ev["params"]["stream"].as_str() {
                    let text = self.cdp.read_stream(h)?;
                    if let Ok(dir) = std::env::var("HEX_PERF_TRACE_DIR") {
                        let _ = std::fs::write(std::path::Path::new(&dir).join(format!("trace-{label}.json")), &text);
                    }
                    out["trace"] = trace::summarize(&text);
                }
            }
        }
        Ok(out)
    }
}
