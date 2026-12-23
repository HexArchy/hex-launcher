//! Gamepad identification shared by every adapter, plus the Linux `/dev/hidraw` transport (sysfs parsing is pure and
//! tested everywhere; the device writes are Linux-only).
//!
//! Only Sony pads are listed for HID output: their rumble / light-bar reports are the same bytes on every OS
//! (hex-app/src/haptics/report.rs builds them). Xbox rumble needs XInput (Windows) or evdev force feedback (Linux,
//! not written yet); on macOS the GameController framework would be needed.

use serde::Serialize;

pub const SONY_VID: u16 = 0x054C;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PadKind {
    DualSense,
    DualSenseEdge,
    DualShock4,
    Xbox,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PadConn {
    Usb,
    Bluetooth,
    Unknown,
}

pub fn identify(vid: u16, pid: u16) -> PadKind {
    match (vid, pid) {
        (SONY_VID, 0x0CE6) => PadKind::DualSense,
        (SONY_VID, 0x0DF2) => PadKind::DualSenseEdge,
        (SONY_VID, 0x05C4 | 0x09CC | 0x0BA0) => PadKind::DualShock4,
        (0x045E, _) => PadKind::Xbox,
        _ => PadKind::Other,
    }
}

pub fn is_sony(kind: PadKind) -> bool {
    matches!(kind, PadKind::DualSense | PadKind::DualSenseEdge | PadKind::DualShock4)
}

/// What a `/sys/class/hidraw/hidrawN/device/uevent` file says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HidUevent {
    pub bus: u16,
    pub vid: u16,
    pub pid: u16,
    pub name: String,
}

impl HidUevent {
    pub fn conn(&self) -> PadConn {
        match self.bus {
            0x0003 => PadConn::Usb,
            0x0005 => PadConn::Bluetooth,
            _ => PadConn::Unknown,
        }
    }
}

/// Parses `HID_ID=0003:0000054C:00000CE6` and `HID_NAME=...`.
pub fn parse_uevent(text: &str) -> Option<HidUevent> {
    let mut id = None;
    let mut name = String::new();
    for line in text.lines() {
        if let Some(v) = line.strip_prefix("HID_ID=") {
            let mut it = v.trim().split(':').map(|p| u32::from_str_radix(p, 16).ok());
            let (bus, vid, pid) = (it.next()??, it.next()??, it.next()??);
            id = Some((bus as u16, vid as u16, pid as u16));
        } else if let Some(v) = line.strip_prefix("HID_NAME=") {
            name = v.trim().to_string();
        }
    }
    let (bus, vid, pid) = id?;
    Some(HidUevent { bus, vid, pid, name })
}

/// `/sys/class/hidraw` scan under any root (tests pass a temp folder). Returns `(device node, uevent)` of Sony pads.
pub fn scan_hidraw(sys_class_hidraw: &std::path::Path, dev: &std::path::Path) -> Vec<(std::path::PathBuf, HidUevent)> {
    let Ok(rd) = std::fs::read_dir(sys_class_hidraw) else { return Vec::new() };
    let mut out: Vec<_> = rd
        .flatten()
        .filter_map(|e| {
            let node = e.file_name().to_string_lossy().into_owned();
            let text = std::fs::read_to_string(e.path().join("device").join("uevent")).ok()?;
            let u = parse_uevent(&text)?;
            is_sony(identify(u.vid, u.pid)).then(|| (dev.join(node), u))
        })
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

#[cfg(target_os = "linux")]
pub(crate) mod hidraw {
    use crate::caps::{GamepadIo, PadDevice, PadWriter, Support};
    use crate::error::{PlatformError, Result};
    use std::io::Write;
    use std::path::Path;

    /// Writes output reports straight to `/dev/hidrawN`. Needs read/write access to the node: Steam's udev rules
    /// (`60-steam-input.rules`, also on Steam Deck) or the distro's `game-devices-udev` give it to the seat user.
    pub struct Hidraw;

    struct Node(std::fs::File);

    impl PadWriter for Node {
        fn write(&mut self, report: &[u8]) -> Result<()> {
            self.0.write_all(report).map_err(PlatformError::from)
        }
    }

    impl GamepadIo for Hidraw {
        /// `/dev/input/js*`. Steam adds virtual pads of its own for every game: those are no news (a real Bluetooth pad is "virtual"
        /// too, but under `misc/uhid`). Game Mode shows one window anyway.
        fn plugged(&self) -> Option<u32> {
            if crate::host::game_mode() {
                return None;
            }
            let real = |n: &str| std::fs::canonicalize(format!("/sys/class/input/{n}")).is_ok_and(|p| !p.starts_with("/sys/devices/virtual/input"));
            let names = std::fs::read_dir("/dev/input").into_iter().flatten().flatten().filter_map(|e| e.file_name().into_string().ok());
            Some(names.filter_map(|n| n.strip_prefix("js")?.parse::<u32>().ok().filter(|i| *i < 32 && real(&n))).fold(0, |mask, i| mask | 1 << i))
        }
        fn support(&self) -> Support {
            Support::Partial("Sony pads over hidraw (needs udev access); Xbox rumble not yet")
        }

        fn enumerate(&self) -> Result<Vec<PadDevice>> {
            Ok(super::scan_hidraw(Path::new("/sys/class/hidraw"), Path::new("/dev"))
                .into_iter()
                .map(|(node, u)| PadDevice { id: node.to_string_lossy().into_owned(), kind: super::identify(u.vid, u.pid), conn: u.conn(), name: u.name })
                .collect())
        }

        fn open(&self, pad: &PadDevice) -> Result<Box<dyn PadWriter>> {
            if !pad.id.starts_with("/dev/hidraw") {
                return Err(PlatformError::Invalid("not a hidraw node".into()));
            }
            let f = std::fs::OpenOptions::new().write(true).open(&pad.id)?;
            Ok(Box::new(Node(f)))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifies_sony_and_xbox() {
        assert_eq!(identify(0x054C, 0x0CE6), PadKind::DualSense);
        assert_eq!(identify(0x054C, 0x0DF2), PadKind::DualSenseEdge);
        assert_eq!(identify(0x054C, 0x09CC), PadKind::DualShock4);
        assert_eq!(identify(0x045E, 0x0B13), PadKind::Xbox);
        assert_eq!(identify(0x1234, 0x0001), PadKind::Other);
    }

    #[test]
    fn uevent_parsing() {
        let u = parse_uevent("DRIVER=playstation\nHID_ID=0005:0000054C:00000CE6\nHID_NAME=DualSense Wireless Controller\n").unwrap();
        assert_eq!((u.bus, u.vid, u.pid), (5, 0x054C, 0x0CE6));
        assert_eq!(u.conn(), PadConn::Bluetooth);
        assert_eq!(u.name, "DualSense Wireless Controller");
        assert!(parse_uevent("HID_NAME=x\n").is_none());
        assert!(parse_uevent("HID_ID=zz:1:2\n").is_none());
    }

    #[test]
    fn hidraw_scan_lists_only_sony_pads() {
        let root = std::env::temp_dir().join(format!("hexplat-hidraw-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for (node, id) in [("hidraw0", "0003:0000046D:0000C52B"), ("hidraw3", "0003:0000054C:00000CE6"), ("hidraw5", "0005:0000054C:000009CC")] {
            let d = root.join(node).join("device");
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join("uevent"), format!("HID_ID={id}\nHID_NAME=pad\n")).unwrap();
        }
        let found = scan_hidraw(&root, std::path::Path::new("/dev"));
        let nodes: Vec<_> = found.iter().map(|(p, u)| (p.file_name().unwrap().to_string_lossy().into_owned(), u.conn())).collect();
        assert_eq!(nodes, vec![("hidraw3".to_string(), PadConn::Usb), ("hidraw5".to_string(), PadConn::Bluetooth)]);
        let _ = std::fs::remove_dir_all(&root);
    }
}
