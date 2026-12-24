//! How big is the built-in screen? The EDID of a screen says it in millimetres. Only the reading of files is here, so it is tested on
//! any machine; which file it is, the adapters know.

use std::path::Path;

/// Diagonal in mm out of an EDID. `None` when the screen does not know its size or gives an aspect ratio in its place (projectors, TVs).
pub fn edid_diagonal_mm(edid: &[u8]) -> Option<u32> {
    const MAGIC: [u8; 8] = [0, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0];
    let e = edid.get(..128).filter(|e| e.starts_with(&MAGIC))?;
    // the first detailed timing has millimetres; a zero pixel clock means that it is a text block. Else whole centimetres.
    let fine = (e[54] != 0 || e[55] != 0)
        .then(|| (u32::from(e[66]) | (u32::from(e[68] >> 4) << 8), u32::from(e[67]) | (u32::from(e[68] & 15) << 8)))
        .filter(|(w, h)| *w > 0 && *h > 0);
    let (w, h) = fine.unwrap_or((u32::from(e[21]) * 10, u32::from(e[22]) * 10));
    let ratio = |a, b| matches!((a, b), (160, 90 | 100) | (16, 9 | 10));
    if w == 0 || h == 0 || ratio(w, h) || ratio(h, w) {
        return None;
    }
    let d = f64::from(w * w + h * h).sqrt().round() as u32;
    // smaller or bigger is no screen of a computer one carries
    (100..=600).contains(&d).then_some(d)
}

/// Linux, `/sys/class/drm`: the diagonal when the built-in screen is the only one that is on.
pub fn drm_diagonal_mm(root: &Path) -> Option<u32> {
    let mut on = Vec::new();
    for dir in std::fs::read_dir(root).ok()?.flatten().map(|e| e.path()) {
        let read = |f: &str| std::fs::read_to_string(dir.join(f)).unwrap_or_default();
        if read("status").trim() == "connected" && read("enabled").trim() == "enabled" {
            on.push(dir);
        }
    }
    let [one] = on.as_slice() else { return None };
    // card0-eDP-1
    let name = one.file_name()?.to_string_lossy().into_owned();
    let port = name.split_once('-')?.1;
    if !["eDP", "LVDS", "DSI"].iter().any(|p| port.starts_with(p)) {
        return None;
    }
    edid_diagonal_mm(&std::fs::read(one.join("edid")).ok()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edid(cm: (u8, u8), mm: (u16, u16)) -> Vec<u8> {
        let mut e = vec![0u8; 128];
        e[..8].copy_from_slice(&[0, 255, 255, 255, 255, 255, 255, 0]);
        (e[21], e[22]) = cm;
        if mm.0 > 0 {
            e[54] = 1;
            e[66] = mm.0 as u8;
            e[67] = mm.1 as u8;
            e[68] = ((mm.0 >> 8) << 4) as u8 | (mm.1 >> 8) as u8;
        }
        e
    }

    #[test]
    fn size_out_of_an_edid() {
        assert_eq!(edid_diagonal_mm(&edid((10, 15), (94, 151))), Some(178), "an upright 7 inch panel, turned by the system");
        assert_eq!(edid_diagonal_mm(&edid((34, 19), (344, 194))), Some(395), "a laptop: more than 255 mm");
        assert_eq!(edid_diagonal_mm(&edid((15, 9), (0, 0))), Some(175), "centimetres only");
        assert_eq!(edid_diagonal_mm(&edid((16, 9), (160, 90))), None, "an aspect ratio");
        assert_eq!(edid_diagonal_mm(&edid((0, 0), (0, 0))), None);
        assert_eq!(edid_diagonal_mm(&edid((121, 68), (1210, 680))), None, "a television");
        assert_eq!(edid_diagonal_mm(&[0; 128]), None);
        assert_eq!(edid_diagonal_mm(&[]), None);
    }

    #[test]
    fn only_a_built_in_screen_that_is_alone() {
        let d = std::env::temp_dir().join(format!("hexplat-panel-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let put = |name: &str, status: &str, enabled: &str| {
            let p = d.join(name);
            std::fs::create_dir_all(&p).unwrap();
            std::fs::write(p.join("status"), status).unwrap();
            std::fs::write(p.join("enabled"), enabled).unwrap();
            std::fs::write(p.join("edid"), edid((10, 15), (94, 151))).unwrap();
        };
        std::fs::create_dir_all(d.join("card0")).unwrap();
        assert_eq!(drm_diagonal_mm(&d), None);
        put("card0-eDP-1", "connected\n", "enabled\n");
        put("card0-DP-1", "disconnected\n", "disabled\n");
        assert_eq!(drm_diagonal_mm(&d), Some(178));
        put("card0-DP-1", "connected\n", "enabled\n");
        assert_eq!(drm_diagonal_mm(&d), None, "docked");
        put("card0-eDP-1", "connected\n", "disabled\n");
        assert_eq!(drm_diagonal_mm(&d), None, "the television alone");
        let _ = std::fs::remove_dir_all(&d);
    }
}
