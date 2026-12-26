//! Reading game pads while another program's window is in front, where the page of Hex gets nothing from the Gamepad API.
//!
//! Only used while Hex steers a store's window with the pad (hex-app/src/padmouse). A session is opened for that time and closed
//! afterwards; nothing is read otherwise. Reports are only read, other programs get their own copy of each.
//! The parsers are pure and run on every OS.

use crate::caps::Support;
use crate::error::{Capability, PlatformError, Result};
use crate::surface::Bell;
use serde::Serialize;

/// Whose buttons it has: decides the labels in a text and which button means "yes".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PadFamily {
    #[default]
    Xbox,
    Sony,
    Nintendo,
}

/// Buttons by place, numbered as in the Gamepad API's standard mapping.
pub mod btn {
    pub const BOTTOM: u32 = 1 << 0;
    pub const RIGHT: u32 = 1 << 1;
    pub const LEFT: u32 = 1 << 2;
    pub const TOP: u32 = 1 << 3;
    pub const L1: u32 = 1 << 4;
    pub const R1: u32 = 1 << 5;
    pub const L2: u32 = 1 << 6;
    pub const R2: u32 = 1 << 7;
    pub const SELECT: u32 = 1 << 8;
    pub const START: u32 = 1 << 9;
    pub const L3: u32 = 1 << 10;
    pub const R3: u32 = 1 << 11;
    pub const UP: u32 = 1 << 12;
    pub const DOWN: u32 = 1 << 13;
    pub const PAD_LEFT: u32 = 1 << 14;
    pub const PAD_RIGHT: u32 = 1 << 15;
    /// The one in the middle: PS, Home. XInput keeps that of an Xbox pad to itself, so none is told there.
    pub const MIDDLE: u32 = 1 << 16;
}

/// One pad right now. Sticks -1..=1 with right and down positive.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PadFrame {
    /// The same for the same pad as long as it stays plugged in.
    pub id: u64,
    pub family: PadFamily,
    pub buttons: u32,
    pub left: (f32, f32),
    pub right: (f32, f32),
}

pub trait PadSession: Send {
    /// Every pad that is there, plugged in or out since the last call. Never waits for a pad.
    fn read(&mut self) -> Vec<PadFrame>;
    /// Nothing is plugged in, and the bell of [`PadSession::wake_by`] will ring when that may have changed: until then nobody has to look.
    fn sleeps(&self) -> bool {
        false
    }
    /// Whom to wake when a pad may have come.
    fn wake_by(&mut self, _: Bell) {}
}

pub trait PadReader: Send + Sync {
    fn support(&self) -> Support;
    /// Whether the button in the middle can be told at all. A system may keep it for itself.
    fn tells_middle(&self) -> bool {
        true
    }
    fn open(&self) -> Result<Box<dyn PadSession>>;
}

impl PadReader for crate::unsupported::Unsupported {
    fn support(&self) -> Support {
        Support::Unsupported(self.0)
    }
    fn open(&self) -> Result<Box<dyn PadSession>> {
        Err(PlatformError::unsupported(Capability::PadReader, self.0))
    }
}

/// Buttons a report lists as single bits: `(byte value, mask, meaning)`.
fn bits(list: &[(u8, u8, u32)]) -> u32 {
    list.iter().filter(|(v, m, _)| v & m != 0).fold(0, |a, (_, _, b)| a | b)
}

/// The eight directions of a hat, clockwise from up; anything above is "not pressed".
fn hat(v: u8) -> u32 {
    use btn::*;
    [UP, UP | PAD_RIGHT, PAD_RIGHT, DOWN | PAD_RIGHT, DOWN, DOWN | PAD_LEFT, PAD_LEFT, UP | PAD_LEFT].get(v as usize).copied().unwrap_or(0)
}

/// 0..=255 with the middle at 127/128.
fn byte_axis(v: u8) -> f32 {
    ((f32::from(v) - 127.5) / 127.5).clamp(-1.0, 1.0)
}

/// An input report of a DualSense (`dualsense`) or a DualShock 4, over USB or Bluetooth, short or full. `None`: another report.
pub fn sony_frame(dualsense: bool, r: &[u8]) -> Option<PadFrame> {
    // offsets of: left stick, first button byte
    let (stick, keys) = match (r.first()?, dualsense) {
        // USB reports are 64 bytes long; over Bluetooth the same number is the short report, padded to the longest size
        (0x01, true) if r.len() == 64 => (1, 8),
        (0x01, _) => (1, 5),
        (0x31, true) => (2, 9),
        (0x11, false) => (3, 7),
        _ => return None,
    };
    let at = |i: usize| r.get(i).copied();
    let (a, b) = (at(keys)?, at(keys + 1)?);
    use btn::*;
    let buttons = hat(a & 0x0F)
        | bits(&[
            (a, 0x10, LEFT),
            (a, 0x20, BOTTOM),
            (a, 0x40, RIGHT),
            (a, 0x80, TOP),
            (b, 0x01, L1),
            (b, 0x02, R1),
            (b, 0x04, L2),
            (b, 0x08, R2),
            (b, 0x10, SELECT),
            (b, 0x20, START),
            (b, 0x40, L3),
            (b, 0x80, R3),
            // above it in the same byte: the touchpad, the microphone, a counter
            (at(keys + 2).unwrap_or(0), 0x01, MIDDLE),
        ]);
    let axis = |i: usize| at(stick + i).map(byte_axis);
    Some(PadFrame { id: 0, family: PadFamily::Sony, buttons, left: (axis(0)?, axis(1)?), right: (axis(2)?, axis(3)?) })
}

/// An input report of a Switch Pro controller: the full one, or the short one it sends over Bluetooth until a program asks for more.
pub fn switch_frame(r: &[u8]) -> Option<PadFrame> {
    use btn::*;
    let at = |i: usize| r.get(i).copied();
    match r.first()? {
        0x30 => {
            let (right, both, left) = (at(3)?, at(4)?, at(5)?);
            let buttons = bits(&[
                (right, 0x01, LEFT),
                (right, 0x02, TOP),
                (right, 0x04, BOTTOM),
                (right, 0x08, RIGHT),
                (right, 0x40, R1),
                (right, 0x80, R2),
                (both, 0x01, SELECT),
                (both, 0x02, START),
                (both, 0x04, R3),
                (both, 0x08, L3),
                (both, 0x10, MIDDLE),
                (left, 0x01, DOWN),
                (left, 0x02, UP),
                (left, 0x04, PAD_RIGHT),
                (left, 0x08, PAD_LEFT),
                (left, 0x40, L1),
                (left, 0x80, L2),
            ]);
            // two 12-bit numbers in three bytes, up positive. The sticks reach about 1500 steps to each side; the exact calibration
            // lies in the controller's memory, and asking for it would mean writing to it.
            let stick = |i: usize| {
                let (a, b, c) = (u16::from(at(i)?), u16::from(at(i + 1)?), u16::from(at(i + 2)?));
                let part = |v: u16| ((f32::from(v) - 2048.0) / 1450.0).clamp(-1.0, 1.0);
                Some((part(a | (b & 0x0F) << 8), -part(b >> 4 | c << 4)))
            };
            Some(PadFrame { id: 0, family: PadFamily::Nintendo, buttons, left: stick(6)?, right: stick(9)? })
        }
        0x3F => {
            let (a, b) = (at(1)?, at(2)?);
            let buttons = hat(at(3)?)
                | bits(&[
                    (a, 0x01, BOTTOM),
                    (a, 0x02, RIGHT),
                    (a, 0x04, LEFT),
                    (a, 0x08, TOP),
                    (a, 0x10, L1),
                    (a, 0x20, R1),
                    (a, 0x40, L2),
                    (a, 0x80, R2),
                    (b, 0x01, SELECT),
                    (b, 0x02, START),
                    (b, 0x04, L3),
                    (b, 0x08, R3),
                    (b, 0x10, MIDDLE),
                ]);
            let axis = |i: usize| Some(((f32::from(u16::from_le_bytes([at(i)?, at(i + 1)?])) - 32768.0) / 32768.0).clamp(-1.0, 1.0));
            Some(PadFrame { id: 0, family: PadFamily::Nintendo, buttons, left: (axis(4)?, axis(6)?), right: (axis(8)?, axis(10)?) })
        }
        _ => None,
    }
}

/// An XInput state: its button word, the triggers 0..=255, the sticks with up positive.
pub fn xinput_frame(word: u16, triggers: (u8, u8), left: (i16, i16), right: (i16, i16)) -> PadFrame {
    use btn::*;
    const MAP: [u32; 16] = [UP, DOWN, PAD_LEFT, PAD_RIGHT, START, SELECT, L3, R3, L1, R1, 0, 0, BOTTOM, RIGHT, LEFT, TOP];
    let mut buttons = MAP.iter().enumerate().filter(|(i, _)| word >> i & 1 != 0).fold(0, |a, (_, b)| a | b);
    if triggers.0 > TRIGGER {
        buttons |= L2;
    }
    if triggers.1 > TRIGGER {
        buttons |= R2;
    }
    let axis = |v: i16| (f32::from(v) / 32767.0).clamp(-1.0, 1.0);
    PadFrame { id: 0, family: PadFamily::Xbox, buttons, left: (axis(left.0), -axis(left.1)), right: (axis(right.0), -axis(right.1)) }
}

/// A trigger counts as pressed about halfway.
const TRIGGER: u8 = 110;

/// Linux: what a button code of the kernel means. The kernel names them by place (`BTN_SOUTH`...), whatever the pad prints on them, but
/// the drivers of Xbox pads go by the letter: their X, on the left, is `BTN_X`, which is the same number as `BTN_NORTH`.
pub fn linux_button(family: PadFamily, code: u16) -> u32 {
    use btn::*;
    match code {
        0x130 => BOTTOM,
        0x131 => RIGHT,
        0x133 if family == PadFamily::Xbox => LEFT,
        0x134 if family == PadFamily::Xbox => TOP,
        0x133 => TOP,
        0x134 => LEFT,
        0x136 => L1,
        0x137 => R1,
        0x138 => L2,
        0x139 => R2,
        0x13A => SELECT,
        0x13B => START,
        0x13C => MIDDLE,
        0x13D => L3,
        0x13E => R3,
        0x220 => UP,
        0x221 => DOWN,
        0x222 => PAD_LEFT,
        0x223 => PAD_RIGHT,
        _ => 0,
    }
}

/// Linux: takes one axis event of the joystick interface into the frame. `code` is the kernel's axis code.
pub fn linux_axis(f: &mut PadFrame, code: u8, value: i16) {
    use btn::*;
    let v = (f32::from(value) / 32767.0).clamp(-1.0, 1.0);
    let mut press = |bit: u32, on: bool| {
        if on {
            f.buttons |= bit;
        } else {
            f.buttons &= !bit;
        }
    };
    match code {
        0x00 => f.left.0 = v,
        0x01 => f.left.1 = v,
        0x03 => f.right.0 = v,
        0x04 => f.right.1 = v,
        // a trigger rests at -1
        0x02 => press(L2, v > 0.0),
        0x05 => press(R2, v > 0.0),
        0x10 => {
            press(PAD_LEFT, v < -0.5);
            press(PAD_RIGHT, v > 0.5);
        }
        0x11 => {
            press(UP, v < -0.5);
            press(DOWN, v > 0.5);
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rests(f: PadFrame) -> bool {
        f.buttons == 0 && [f.left.0, f.left.1, f.right.0, f.right.1].iter().all(|v| v.abs() < 0.01)
    }

    #[test]
    fn dualsense_and_dualshock4_reports() {
        // DualSense over USB: 64 bytes, buttons from byte 8
        let mut r = vec![0u8; 64];
        r[..5].copy_from_slice(&[0x01, 128, 128, 128, 128]);
        r[8] = 0x08;
        assert!(rests(sony_frame(true, &r).unwrap()));
        (r[3], r[4], r[8], r[9]) = (255, 0, 0x20 | 0x02, 0x28);
        let f = sony_frame(true, &r).unwrap();
        assert_eq!(f.buttons, btn::BOTTOM | btn::PAD_RIGHT | btn::R2 | btn::START);
        assert_eq!((f.right.0, f.right.1), (1.0, -1.0));
        // the same over Bluetooth, full report
        let mut b = vec![0u8; 78];
        b[..6].copy_from_slice(&[0x31, 0, 128, 128, 255, 0]);
        (b[9], b[10]) = (0x22, 0x28);
        assert_eq!(sony_frame(true, &b).unwrap(), PadFrame { left: (byte_axis(128), byte_axis(128)), ..f });
        // short report: the buttons follow the sticks
        let mut s = vec![0u8; 78];
        s[..7].copy_from_slice(&[0x01, 128, 128, 128, 128, 0x48, 0x40]);
        assert_eq!(sony_frame(true, &s).unwrap().buttons, btn::RIGHT | btn::L3);
        let mut d = vec![0u8; 64];
        d[..7].copy_from_slice(&[0x01, 128, 128, 128, 128, 0x88, 0x01]);
        assert_eq!(sony_frame(false, &d).unwrap().buttons, btn::TOP | btn::L1);
        let mut e = vec![0u8; 78];
        e[0] = 0x11;
        e[3..7].fill(128);
        (e[7], e[8]) = (0x18, 0x10);
        assert_eq!(sony_frame(false, &e).unwrap().buttons, btn::LEFT | btn::SELECT);
        assert_eq!(sony_frame(true, &[0x31, 0, 1]), None, "cut off");
        assert_eq!(sony_frame(true, &[]), None);
        assert_eq!(sony_frame(false, &b), None, "another report");
    }

    /// The third byte of the buttons also counts reports on some of them: only its lowest bit is the button.
    #[test]
    fn the_button_in_the_middle() {
        let sony = |dualsense, first: u8, len: usize, at: usize, v: u8| {
            let mut r = vec![0u8; len];
            r[0] = first;
            (r[at - 2], r[at]) = (0x08, v);
            sony_frame(dualsense, &r).unwrap().buttons
        };
        for (dualsense, first, len, at) in [(true, 0x01, 64, 10), (true, 0x31, 78, 11), (true, 0x01, 78, 7), (false, 0x01, 64, 7), (false, 0x11, 78, 9)] {
            assert_eq!(sony(dualsense, first, len, at, 0x01), btn::MIDDLE, "{first:#x} {len}");
            assert_eq!(sony(dualsense, first, len, at, 0xFE), 0, "{first:#x} {len}");
        }
        let mut short = [0u8; 7];
        (short[0], short[5]) = (0x01, 0x08);
        assert_eq!(sony_frame(false, &short).unwrap().buttons, 0, "a report that ends before it");
        let mut r = vec![0u8; 49];
        (r[0], r[4]) = (0x30, 0x10);
        assert_eq!(switch_frame(&r).unwrap().buttons, btn::MIDDLE);
        r[4] = 0x20;
        assert_eq!(switch_frame(&r).unwrap().buttons, 0, "the button for pictures");
        let mut s = vec![0u8; 12];
        (s[0], s[2], s[3]) = (0x3F, 0x10, 8);
        assert_eq!(switch_frame(&s).unwrap().buttons, btn::MIDDLE);
        assert_eq!(linux_button(PadFamily::Xbox, 0x13C), btn::MIDDLE);
    }

    #[test]
    fn switch_pro_reports() {
        let mid = [0x00, 0x08, 0x80]; // 2048, 2048
        let mut r = vec![0u8; 49];
        r[0] = 0x30;
        r[6..9].copy_from_slice(&mid);
        r[9..12].copy_from_slice(&mid);
        assert!(rests(switch_frame(&r).unwrap()));
        (r[3], r[4], r[5]) = (0x08, 0x02, 0x02);
        r[9..12].copy_from_slice(&[0xFF, 0xFF, 0xFF]); // right and up as far as it goes
        let f = switch_frame(&r).unwrap();
        assert_eq!((f.buttons, f.right), (btn::RIGHT | btn::START | btn::UP, (1.0, -1.0)));
        let mut s = vec![0u8; 12];
        s[..4].copy_from_slice(&[0x3F, 0x01, 0x00, 8]);
        for i in [4, 6, 8, 10] {
            s[i + 1] = 0x80;
        }
        assert_eq!(switch_frame(&s).unwrap(), PadFrame { family: PadFamily::Nintendo, buttons: btn::BOTTOM, ..Default::default() });
        assert_eq!(switch_frame(&[0x21; 49]), None);
        assert_eq!(switch_frame(&s[..9]), None);
    }

    #[test]
    fn xinput_state() {
        assert!(rests(xinput_frame(0, (0, 109), (0, 0), (0, 0))));
        let f = xinput_frame(0x1000 | 0x0010, (0, 255), (0, -32768), (32767, 32767));
        assert_eq!(f.buttons, btn::BOTTOM | btn::START | btn::R2);
        assert_eq!((f.left, f.right), ((0.0, 1.0), (1.0, -1.0)));
    }

    #[test]
    fn linux_codes() {
        let mut f = PadFrame::default();
        linux_axis(&mut f, 0x04, -32767);
        linux_axis(&mut f, 0x05, 32767);
        linux_axis(&mut f, 0x02, -32767);
        linux_axis(&mut f, 0x11, 32767);
        assert_eq!((f.right.1, f.buttons), (-1.0, btn::R2 | btn::DOWN));
        linux_axis(&mut f, 0x05, -32767);
        linux_axis(&mut f, 0x11, 0);
        assert_eq!(f.buttons, 0);
        let [xbox, sony] = [PadFamily::Xbox, PadFamily::Sony].map(|f| move |code| linux_button(f, code));
        assert_eq!((xbox(0x130), xbox(0x13B), xbox(0x2C0)), (btn::BOTTOM, btn::START, 0));
        assert_eq!((xbox(0x133), xbox(0x134)), (btn::LEFT, btn::TOP), "X is on the left of an Xbox pad");
        assert_eq!((sony(0x133), sony(0x134)), (btn::TOP, btn::LEFT));
    }
}
