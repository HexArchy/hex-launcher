//! The pads of this PC through the platform's `GamepadIo` (Windows: HID + XInput; other OSes answer "unsupported" for now).
//! A Sony pad gets the output report built by `report`, an Xbox pad gets `[strong, weak]`.

use super::report::{self, Conn, Lights};
use super::{Bus, Pad, PadKind};
use hex_platform::gamepad::{PadConn, PadKind as DevKind};
use hex_platform::{PadDevice, PadWriter};

struct PlatPad {
    id: String,
    kind: PadKind,
    conn: Conn,
    w: Box<dyn PadWriter>,
    seq: u8,
    alive: bool,
}

impl PlatPad {
    fn sony(&self) -> bool {
        self.kind != PadKind::Xbox
    }

    fn put(&mut self, buf: &[u8]) {
        if self.w.write(buf).is_err() {
            self.alive = false;
        }
    }

    fn send(&mut self, rumble: Option<(u8, u8)>, lights: Lights) {
        let buf = match self.kind {
            PadKind::DualSense => {
                self.seq = (self.seq + 1) & 0x0F;
                report::dualsense(self.conn, rumble, lights, self.seq)
            }
            _ => report::dualshock4(self.conn, rumble, lights),
        };
        self.put(&buf);
    }
}

impl Pad for PlatPad {
    fn id(&self) -> String {
        self.id.clone()
    }
    fn kind(&self) -> PadKind {
        self.kind
    }
    fn conn(&self) -> &'static str {
        if !self.sony() {
            ""
        } else if self.conn == Conn::Usb {
            "usb"
        } else {
            "bluetooth"
        }
    }
    fn alive(&self) -> bool {
        self.alive
    }
    fn rumble(&mut self, strong: u8, weak: u8) {
        if self.sony() {
            self.send(Some((strong, weak)), Lights::Keep);
        } else {
            self.put(&[strong, weak]);
        }
    }
    fn lights(&mut self, l: Lights) {
        if self.sony() {
            self.send(None, l);
        }
    }
    fn has_lights(&self) -> bool {
        self.sony()
    }
}

fn kind_of(k: DevKind) -> Option<PadKind> {
    match k {
        DevKind::DualSense | DevKind::DualSenseEdge => Some(PadKind::DualSense),
        DevKind::DualShock4 => Some(PadKind::DualShock4),
        DevKind::Xbox => Some(PadKind::Xbox),
        DevKind::Other => None,
    }
}

pub struct PlatformBus;

impl Bus for PlatformBus {
    fn scan(&mut self, have: &mut Vec<Box<dyn Pad>>) {
        let io = crate::platform::get().gamepad();
        let t = std::time::Instant::now();
        let devs: Vec<PadDevice> = io.enumerate().unwrap_or_default();
        have.retain(|p| p.alive() && devs.iter().any(|d| d.id == p.id()));
        for d in devs {
            if have.iter().any(|p| p.id() == d.id) {
                continue;
            }
            let Some(kind) = kind_of(d.kind) else { continue };
            let Ok(w) = io.open(&d) else { continue };
            let conn = if d.conn == PadConn::Bluetooth { Conn::Bluetooth } else { Conn::Usb };
            have.push(Box::new(PlatPad { id: d.id, kind, conn, w, seq: 0, alive: true }));
        }
        let ms = t.elapsed().as_millis();
        if ms > 10 {
            crate::diag::note(&format!("looking for pads took {ms} ms"));
        }
    }
}
