//! Displays of KDE Plasma under Wayland, through `kscreen-doctor`, the command line of its display settings: `-j` lists everything as
//! JSON, `output.DP-1.mode.71` and the like change it, several at once in one step. KWin keeps what is set, also over a restart, so
//! whoever changes something has to put it back. The tool ends with 0 even when a change was refused; what is really set is read again.
//!
//! Wanted: Plasma versions that report a priority per display (the one with 1 is the main one). Older ones offer nothing here.

use crate::screens::{plain_word, same, Layout, ModeLine, Out, MAX_MODES, MAX_SCREENS};
use serde_json::Value;

/// A display with a hundred modes takes about 20 KB.
const MAX_TEXT: usize = 2 << 20;

fn small(v: &Value, min: f64, max: f64) -> Option<f64> {
    v.as_f64().filter(|n| (min..=max).contains(n))
}

/// Ids are text, or numbers in older versions.
fn id_of(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn mode(v: &Value) -> Option<ModeLine> {
    let len = |k: &str| small(&v["size"][k], 1.0, 32768.0).map(|n| n as u32);
    let m = ModeLine { id: id_of(&v["id"])?, w: len("width")?, h: len("height")?, rate: v["refreshRate"].as_f64()?, vrr: false, scales: Vec::new() };
    // a dot would be read as the next word of the command
    (m.sane() && !m.id.contains('.')).then_some(m)
}

fn output(v: &Value) -> Option<Out> {
    let id = v["name"].as_str().filter(|n| plain_word(n) && !n.contains('.') && *n != "activeOutput")?.to_string();
    // a mirror of another display has no picture of its own
    let mirror = small(&v["replicationSource"], 1.0, f64::MAX).is_some();
    if v["connected"] != true || v["enabled"] == false || mirror {
        return None;
    }
    let modes: Vec<ModeLine> = v["modes"].as_array()?.iter().take(MAX_MODES).filter_map(mode).collect();
    let now = id_of(&v["currentModeId"])?;
    let place = |k: &str| small(&v["pos"][k], -200_000.0, 200_000.0).map(|n| n as i32);
    // 1 none, 2 left, 4 inverted, 8 right, then the same four mirrored
    let transform = small(&v["rotation"], 0.0, 255.0).unwrap_or(1.0) as u32;
    Some(Out {
        now: modes.iter().position(|m| m.id == now)?,
        name: id.clone(),
        id,
        x: place("x")?,
        y: place("y")?,
        scale: small(&v["scale"], 0.25, 10.0)?,
        transform,
        turned: matches!(transform, 2 | 8 | 32 | 128),
        rank: small(&v["priority"], 1.0, 1000.0)? as u32,
        hdr: v["hdr"].as_bool(),
        wide: v["wcg"].as_bool(),
        color: None,
        range: None,
        underscan: false,
        modes,
        twins: Vec::new(),
    })
}

pub fn parse(text: &str) -> Option<Layout> {
    if text.len() > MAX_TEXT {
        return None;
    }
    let v: Value = serde_json::from_str(text).ok()?;
    let outs: Vec<Out> = v["outputs"].as_array()?.iter().take(MAX_SCREENS).filter_map(output).collect();
    Some(Layout { outs, ..Default::default() })
}

/// The words for `kscreen-doctor` that turn `now` into `want`; empty: they are the same.
pub fn commands(now: &Layout, want: &Layout) -> Vec<String> {
    let mut out = Vec::new();
    let onoff = |b: bool| if b { "enable" } else { "disable" };
    for w in &want.outs {
        let Some(n) = now.out(&w.id) else { continue };
        let mut say = |what: String| out.push(format!("output.{}.{what}", w.id));
        if w.now != n.now {
            say(format!("mode.{}", w.modes[w.now].id));
        }
        if !same(w.scale, n.scale) {
            say(format!("scale.{}", w.scale));
        }
        if (w.x, w.y) != (n.x, n.y) {
            say(format!("position.{},{}", w.x, w.y));
        }
        if let Some(on) = w.hdr.filter(|_| w.hdr != n.hdr) {
            say(format!("hdr.{}", onoff(on)));
        }
        if let Some(on) = w.wide.filter(|_| w.wide != n.wide) {
            say(format!("wcg.{}", onoff(on)));
        }
    }
    // the tool moves the others along with every one of these, so all are said, the main one first
    if want.outs.iter().any(|w| now.out(&w.id).is_some_and(|n| n.rank != w.rank)) {
        let mut order: Vec<&Out> = want.outs.iter().collect();
        order.sort_by_key(|o| o.rank);
        out.extend(order.iter().map(|o| format!("output.{}.priority.{}", o.id, o.rank)));
    }
    out
}

/// Everything that was asked for is so now. Where the others stand is the desktop's own business.
pub fn done(want: &Layout, is: &Layout) -> bool {
    let main = |l: &Layout| l.outs.iter().min_by_key(|o| o.rank).map(|o| o.id.clone());
    main(want) == main(is) && want.outs.iter().all(|w| is.out(&w.id).is_some_and(|o| o.modes[o.now].id == w.modes[w.now].id && o.hdr == w.hdr))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::caps::{DisplayMode, DisplayPart};

    /// Written after the serializer of libkscreen (Plasma 6): the same keys, a made-up desk.
    const TWO: &str = include_str!("../tests/fixtures/kscreen-two.json");

    #[test]
    fn a_plasma_desk() {
        let l = parse(TWO).unwrap();
        let s = l.screens();
        assert_eq!(s.iter().map(|s| (s.id.as_str(), s.main, s.hdr)).collect::<Vec<_>>(), [("HDMI-A-1", false, Some(false)), ("DP-1", true, None)]);
        assert_eq!(s[0].mode, DisplayMode { width: 3840, height: 2160, refresh_hz: 60 });
        assert_eq!(l.modes("HDMI-A-1").len(), 3, "59.94 and 60 are one choice");
        assert!(commands(&l, &l).is_empty());
    }

    #[test]
    fn the_words_for_a_game_and_for_the_way_back() {
        let was = parse(TWO).unwrap();
        let snap = was.snapshot().unwrap();
        let game = was.with_main("HDMI-A-1").unwrap();
        assert_eq!(commands(&was, &game), ["output.HDMI-A-1.priority.1", "output.DP-1.priority.2"]);
        let game = was.with_mode("HDMI-A-1", DisplayMode { width: 1920, height: 1080, refresh_hz: 120 }).unwrap();
        assert_eq!(commands(&was, &game), ["output.HDMI-A-1.mode.4", "output.DP-1.position.1280,0"]);
        assert_eq!(commands(&game, &game.put_back(DisplayPart::Mode, "HDMI-A-1", &snap).unwrap()), ["output.HDMI-A-1.mode.1", "output.DP-1.position.2560,0"]);
        let hdr = was.with_hdr("HDMI-A-1", true).unwrap();
        assert_eq!(commands(&was, &hdr), ["output.HDMI-A-1.hdr.enable", "output.HDMI-A-1.wcg.enable"]);
        assert!(done(&hdr, &hdr) && !done(&hdr, &was));
    }

    #[test]
    fn what_is_not_a_display_to_choose_is_left_out() {
        assert_eq!(parse(&TWO.replace("\"name\": \"DP-1\"", "\"name\": \"DP.1 ; x\"")).unwrap().outs.len(), 1);
        assert_eq!(parse(&TWO.replace("\"name\": \"DP-1\"", "\"name\": \"activeOutput\"")).unwrap().outs.len(), 1);
        assert_eq!(parse(&TWO.replace("\"replicationSource\": 0", "\"replicationSource\": 7")).unwrap().outs.len(), 0);
        assert_eq!(parse(&TWO.replace("\"priority\"", "\"primary\"")).unwrap().outs.len(), 0, "an older Plasma");
        assert_eq!(parse(&TWO.replace("\"scale\": 1.5", "\"scale\": 1e9")).unwrap().outs.len(), 1);
        for bad in ["", "[]", "null", "{\"outputs\":3}", "Output: 1 eDP-1", &"[".repeat(3000)] {
            assert!(parse(bad).is_none(), "{bad:.20}");
        }
        assert!(parse("{\"outputs\":[1,null,{}]}").unwrap().outs.is_empty());
    }

    /// A display somebody plugged in to make trouble: many modes, cut off instead of worked through.
    #[test]
    fn too_much_is_cut_off() {
        let m = r#"{"id":"1","refreshRate":60,"size":{"width":800,"height":600}}"#;
        let o = format!(
            r#"{{"name":"A","connected":true,"scale":1,"priority":1,"pos":{{"x":0,"y":0}},"currentModeId":"1","modes":[{}]}}"#,
            vec![m; 3000].join(",")
        );
        assert_eq!(parse(&format!("{{\"outputs\":[{o}]}}")).unwrap().outs[0].modes.len(), MAX_MODES);
        assert!(parse(&" ".repeat(MAX_TEXT + 1)).is_none());
    }
}
