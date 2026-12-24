//! Displays of GNOME under Wayland, through `org.gnome.Mutter.DisplayConfig` on the session bus, the interface its own settings use.
//! `GetCurrentState` lists everything, `ApplyMonitorsConfig` takes a whole arrangement. Hex uses the method "temporary": nothing is
//! written to the user's `monitors.xml`, so a new sign-in or a re-plugged display brings back what was saved there.
//!
//! The reader works on JSON of the same shape as the answer (variants without their type), so it is tested on every system.

use crate::screens::{plain_word, Layout, ModeLine, Out, Twin, MAX_MODES, MAX_SCREENS};
use serde_json::Value;

/// `HDR` in Mutter's numbering of colour modes (BT.2100).
const HDR: u64 = 1;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct State {
    pub serial: u32,
    pub layout: Layout,
    /// Said again with a change, where it may be said.
    pub layout_mode: Option<u32>,
    /// Displays given to something else (a VR headset): connector, vendor, product, serial.
    pub leased: Vec<[String; 4]>,
}

/// One display of `ApplyMonitorsConfig`: connector, mode, colour mode, range, underscanning.
#[derive(Debug, Clone, PartialEq)]
pub struct Monitor {
    pub id: String,
    pub mode: String,
    pub color: Option<u32>,
    pub range: Option<u32>,
    pub underscan: bool,
}

/// One place on the desk: x, y, scale, transform, primary.
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    pub x: i32,
    pub y: i32,
    pub scale: f64,
    pub transform: u32,
    pub primary: bool,
    pub monitors: Vec<Monitor>,
}

fn num(v: &Value, min: f64, max: f64) -> Option<f64> {
    v.as_f64().filter(|n| (min..=max).contains(n))
}

fn mode(v: &Value) -> Option<ModeLine> {
    let len = |i: usize| num(&v[i], 1.0, 32768.0).map(|n| n as u32);
    let scales = v[5].as_array()?.iter().take(64).filter_map(|s| num(s, 0.25, 10.0)).collect();
    let vrr = v[6]["refresh-rate-mode"] == "variable";
    let m = ModeLine { id: v[0].as_str()?.into(), w: len(1)?, h: len(2)?, rate: v[3].as_f64()?, vrr, scales };
    let now = v[6]["is-current"] == true;
    (m.sane() && (now || v[6]["is-interlaced"] != true)).then_some(m)
}

struct Dev {
    spec: [String; 4],
    name: String,
    modes: Vec<ModeLine>,
    now: Option<usize>,
    hdr: Option<bool>,
    color: Option<u32>,
    range: Option<u32>,
    underscan: bool,
    leased: bool,
}

fn spec(v: &Value) -> Option<[String; 4]> {
    let s = |i: usize| v[i].as_str().filter(|s| s.len() <= 200).map(String::from);
    Some([s(0).filter(|c| plain_word(c))?, s(1)?, s(2)?, s(3)?])
}

fn device(v: &Value) -> Option<Dev> {
    let p = &v[2];
    let lines: Vec<&Value> = v[1].as_array()?.iter().take(MAX_MODES).collect();
    let current = lines.iter().find(|m| m[6]["is-current"] == true).and_then(|m| m[0].as_str());
    let modes: Vec<ModeLine> = lines.iter().filter_map(|m| mode(m)).collect();
    let color = num(&p["color-mode"], 0.0, 99.0).map(|n| n as u32);
    let can = p["supported-color-modes"].as_array().is_some_and(|a| a.iter().any(|c| c.as_u64() == Some(HDR)));
    let spec = spec(&v[0])?;
    let name: String = p["display-name"].as_str().unwrap_or(&spec[2]).chars().filter(|c| !c.is_control()).take(80).collect();
    Some(Dev {
        now: current.and_then(|id| modes.iter().position(|m| m.id == id)),
        name,
        spec,
        modes,
        hdr: color.filter(|_| can).map(|c| u64::from(c) == HDR),
        color,
        range: num(&p["rgb-range"], 0.0, 99.0).map(|n| n as u32),
        underscan: p["is-underscanning"] == true,
        leased: p["is-for-lease"] == true,
    })
}

/// `None` also when only a part of it was understood: a change says the whole arrangement, and what is missing in it would go dark.
pub fn parse(v: &Value) -> Option<State> {
    let (serial, monitors, places, props) = (v[0].as_u64()?, v[1].as_array()?, v[2].as_array()?, &v[3]);
    if monitors.len() > MAX_SCREENS || places.len() > MAX_SCREENS {
        return None;
    }
    let devs: Vec<Dev> = monitors.iter().filter_map(device).collect();
    let mut outs = Vec::new();
    for (n, p) in places.iter().enumerate() {
        let shown: Vec<&Dev> = p[5].as_array()?.iter().map(|m| devs.iter().find(|d| Some(d.spec[0].as_str()) == m[0].as_str())).collect::<Option<_>>()?;
        let (d, rest) = shown.split_first()?;
        let twin = |t: &&Dev| Some(Twin { id: t.spec[0].clone(), mode: t.modes[t.now?].id.clone(), color: t.color, range: t.range });
        let transform = num(&p[3], 0.0, 7.0)? as u32;
        outs.push(Out {
            id: d.spec[0].clone(),
            name: d.name.clone(),
            x: num(&p[0], 0.0, 200_000.0)? as i32,
            y: num(&p[1], 0.0, 200_000.0)? as i32,
            scale: num(&p[2], 0.25, 10.0)?,
            transform,
            turned: transform % 2 == 1,
            rank: if p[4] == true { 1 } else { n as u32 + 2 },
            hdr: d.hdr.filter(|_| rest.is_empty()),
            wide: None,
            color: d.color,
            range: d.range,
            underscan: d.underscan,
            now: d.now?,
            modes: d.modes.clone(),
            twins: rest.iter().map(twin).collect::<Option<_>>()?,
        });
    }
    let mode = num(&props["layout-mode"], 1.0, 2.0).map(|n| n as u32);
    Some(State {
        serial: u32::try_from(serial).ok()?,
        layout: Layout { outs, physical: mode == Some(2), one_scale: props["global-scale-required"] == true },
        layout_mode: mode.filter(|_| props["supports-changing-layout-mode"] == true),
        leased: devs.into_iter().filter(|d| d.leased).map(|d| d.spec).collect(),
    })
}

/// The arrangement as `ApplyMonitorsConfig` wants it.
pub fn places(l: &Layout) -> Vec<Place> {
    let main = l.outs.iter().map(|o| o.rank).min();
    l.outs
        .iter()
        .map(|o| {
            let mut monitors = vec![Monitor { id: o.id.clone(), mode: o.modes[o.now].id.clone(), color: o.color, range: o.range, underscan: o.underscan }];
            monitors.extend(o.twins.iter().map(|t| Monitor { id: t.id.clone(), mode: t.mode.clone(), color: t.color, range: t.range, underscan: false }));
            Place { x: o.x, y: o.y, scale: o.scale, transform: o.transform, primary: Some(o.rank) == main, monitors }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::caps::{DisplayMode, DisplayPart};
    use serde_json::json;

    /// Written after the interface description of Mutter and an answer posted in GNOME's bug tracker (789540), with a made-up desk.
    fn two() -> Value {
        serde_json::from_str(include_str!("../tests/fixtures/mutter-two.json")).unwrap()
    }

    #[test]
    fn a_gnome_desk() {
        let s = parse(&two()).unwrap();
        let l = s.layout.screens();
        assert_eq!(
            l.iter().map(|s| (s.id.as_str(), s.name.as_str(), s.main, s.hdr)).collect::<Vec<_>>(),
            [("HDMI-1", "LG Electronics 64\"", false, Some(false)), ("DP-1", "Dell Inc. 27\"", true, None)]
        );
        assert_eq!((s.serial, s.layout_mode, s.layout.physical), (7, Some(1), false));
        assert_eq!(s.layout.modes("HDMI-1").len(), 3, "no interlaced one, and 59.94 beside 60 is one choice");
        assert_eq!(places(&s.layout)[1].monitors[0].mode, "2560x1440@164.958+vrr");
    }

    #[test]
    fn a_game_and_the_way_back() {
        let was = parse(&two()).unwrap().layout;
        let snap = was.snapshot().unwrap();
        let game = was.with_mode("HDMI-1", DisplayMode { width: 1920, height: 1080, refresh_hz: 120 }).unwrap();
        let game = game.with_hdr("HDMI-1", true).unwrap().with_main("HDMI-1").unwrap();
        let p = places(&game);
        assert_eq!((p[0].monitors[0].mode.as_str(), p[0].monitors[0].color, p[0].scale, p[0].primary), ("1920x1080@120.000", Some(1), 1.25, true));
        assert_eq!((p[1].x, p[1].primary, p[1].monitors[0].range), (1536, false, None));
        let mut back = game;
        for (part, id) in [(DisplayPart::Hdr, "HDMI-1"), (DisplayPart::Mode, "HDMI-1"), (DisplayPart::Main, "DP-1")] {
            back = back.put_back(part, id, &snap).unwrap();
        }
        assert_eq!(places(&back), places(&was), "scale 2 and 59.94 again");
    }

    #[test]
    fn a_variable_rate_stays_variable() {
        let l = parse(&two()).unwrap().layout;
        let slow = l.with_mode("DP-1", DisplayMode { width: 1920, height: 1080, refresh_hz: 60 }).unwrap();
        let back = slow.put_back(DisplayPart::Mode, "DP-1", &l.snapshot().unwrap()).unwrap();
        assert_eq!(back, l);
    }

    #[test]
    fn a_part_that_is_not_understood_stops_it_all() {
        for (path, bad) in
            [("/2/0/2", json!(1e9)), ("/2/0/5/0/0", json!("gone")), ("/2/0/5", json!([])), ("/2/1/3", json!(77)), ("/1/0/0/0", json!("-x y")), ("/1", json!(3))]
        {
            let mut v = two();
            *v.pointer_mut(path).unwrap() = bad;
            assert!(parse(&v).is_none(), "{path}");
        }
        let mut v = two();
        v[1] = json!(vec![v[1][0].clone(); 40]);
        assert!(parse(&v).is_none());
        assert!(parse(&Value::Null).is_none() && parse(&json!([])).is_none());
    }

    #[test]
    fn mirrored_and_leased() {
        let mut v = two();
        v[1][1][2]["is-for-lease"] = json!(true);
        let twin = v[2][1][5][0].clone();
        v[2][0][5].as_array_mut().unwrap().push(twin);
        v[2].as_array_mut().unwrap().pop();
        let s = parse(&v).unwrap();
        assert_eq!(s.layout.screens()[0].hdr, None, "one picture for both");
        assert_eq!(places(&s.layout)[0].monitors.len(), 2);
        assert_eq!(s.leased[0][0], "DP-1");
    }
}
