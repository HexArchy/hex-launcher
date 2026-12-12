//! Summary of a Chrome trace (Tracing domain): where main-thread time goes and whether script forces layouts.
use serde_json::{json, Value};
use std::collections::BTreeMap;

const SCRIPT: &[&str] = &[
    "FunctionCall",
    "EvaluateScript",
    "FireAnimationFrame",
    "TimerFire",
    "EventDispatch",
    "v8.callFunction",
    "RunMicrotasks",
    "FireIdleCallback",
    "V8.Execute",
];
const LAYOUT: &[&str] = &["Layout", "UpdateLayoutTree", "RecalcStyle", "UpdateLayerTree"];

pub fn summarize(text: &str) -> Value {
    let v: Value = serde_json::from_str(text).unwrap_or(Value::Null);
    let events = v["traceEvents"].as_array().or(v.as_array()).cloned().unwrap_or_default();
    let mut total: BTreeMap<String, (u64, f64)> = BTreeMap::new();
    let mut per_thread: BTreeMap<(u64, u64), Vec<(f64, f64, String)>> = BTreeMap::new();
    let mut frames = 0u64;
    let mut style_elems = (0.0f64, 0.0f64, 0.0f64);
    let mut slowest: Vec<(f64, String)> = vec![];
    for e in &events {
        let name = e["name"].as_str().unwrap_or("");
        if matches!(name, "DrawFrame" | "Display::DrawAndSwap") && e["ph"] != "E" {
            frames += 1;
        }
        if e["ph"] != "X" {
            continue;
        }
        let (ts, dur) = (e["ts"].as_f64().unwrap_or(0.0), e["dur"].as_f64().unwrap_or(0.0));
        if name == "UpdateLayoutTree" {
            let ec = e["args"]["elementCount"].as_f64().unwrap_or(0.0);
            style_elems.0 += 1.0;
            style_elems.1 += ec;
            if ec > style_elems.2 {
                style_elems.2 = ec;
            }
        }
        let t = total.entry(name.to_string()).or_default();
        t.0 += 1;
        t.1 += dur / 1000.0;
        per_thread.entry((e["pid"].as_u64().unwrap_or(0), e["tid"].as_u64().unwrap_or(0))).or_default().push((ts, dur, name.to_string()));
        if dur > 12_000.0 && !matches!(name, "RunTask" | "ThreadControllerImpl::RunTask" | "ThreadPool_RunTask") {
            slowest.push((dur / 1000.0, name.to_string()));
        }
    }
    // forced layouts: a layout / style recalculation nested in a script event; thrash: one script event with 2 or more of them
    let (mut forced, mut forced_ms, mut thrash) = (0u64, 0.0f64, 0u64);
    for list in per_thread.values_mut() {
        list.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap().then(b.1.partial_cmp(&a.1).unwrap()));
        let mut stack: Vec<(f64, bool, u32)> = vec![]; // end, is_script, nested layout count
        for (ts, dur, name) in list.iter() {
            while stack.last().is_some_and(|s| s.0 <= *ts) {
                if let Some(s) = stack.pop() {
                    if s.1 && s.2 >= 2 {
                        thrash += 1;
                    }
                }
            }
            if LAYOUT.contains(&name.as_str()) && stack.iter().any(|s| s.1) {
                forced += 1;
                forced_ms += dur / 1000.0;
                for s in stack.iter_mut().filter(|s| s.1) {
                    s.2 += 1;
                }
            }
            stack.push((ts + dur, SCRIPT.contains(&name.as_str()), 0));
        }
        for s in stack {
            if s.1 && s.2 >= 2 {
                thrash += 1;
            }
        }
    }
    let mut top: Vec<_> = total
        .into_iter()
        .filter(|(n, _)| !matches!(n.as_str(), "RunTask" | "ThreadControllerImpl::RunTask" | "ThreadPool_RunTask" | "ThreadControllerImpl::DoWork"))
        .collect();
    top.sort_by(|a, b| b.1 .1.partial_cmp(&a.1 .1).unwrap());
    slowest.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    json!({
        "events": events.len(), "styleRecalcAvgElements": if style_elems.0 > 0.0 { style_elems.1 / style_elems.0 } else { 0.0 }, "styleRecalcMaxElements": style_elems.2, "drawnFrames": frames, "forcedLayouts": forced, "forcedLayoutMs": (forced_ms * 10.0).round() / 10.0, "thrashingScripts": thrash,
        "top": top.iter().take(14).map(|(n, (c, ms))| json!({"name": n, "count": c, "ms": (ms * 10.0).round() / 10.0})).collect::<Vec<_>>(),
        "slowEvents": slowest.iter().take(8).map(|(ms, n)| json!({"name": n, "ms": (ms * 10.0).round() / 10.0})).collect::<Vec<_>>(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_inside_script_is_a_forced_layout_and_two_of_them_are_thrash() {
        let t = r#"{"traceEvents":[
          {"ph":"X","name":"FireAnimationFrame","ts":0,"dur":1000,"pid":1,"tid":1},
          {"ph":"X","name":"Layout","ts":100,"dur":200,"pid":1,"tid":1},
          {"ph":"X","name":"UpdateLayoutTree","ts":400,"dur":100,"pid":1,"tid":1},
          {"ph":"X","name":"Layout","ts":2000,"dur":300,"pid":1,"tid":1},
          {"ph":"X","name":"DrawFrame","ts":3000,"dur":10,"pid":1,"tid":2}]}"#;
        let s = summarize(t);
        assert_eq!(s["forcedLayouts"], 2);
        assert_eq!(s["thrashingScripts"], 1);
        assert_eq!(s["drawnFrames"], 1);
    }
}
