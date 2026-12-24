//! Pads read through the kernel's joystick interface (`/dev/input/js*`), which the user of the seat may open without root. Its numbers
//! are turned into the kernel's own button and axis names with the two maps every device brings along.

use crate::caps::Support;
use crate::error::Result;
use crate::padread::{linux_axis, linux_button, PadFamily, PadFrame, PadReader, PadSession};
use std::io::Read;
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::time::{Duration, Instant};

const RESCAN: Duration = Duration::from_secs(2);
// _IOR('j', nr, size)
const fn read_code(nr: u32, size: u32) -> libc::c_ulong {
    (2 << 30 | size << 16 | (b'j' as u32) << 8 | nr) as libc::c_ulong
}
const GET_AXIS_MAP: libc::c_ulong = read_code(0x32, 64);
const GET_BUTTON_MAP: libc::c_ulong = read_code(0x34, 1024);

struct Joystick {
    name: String,
    file: std::fs::File,
    axes: [u8; 64],
    buttons: [u16; 512],
    last: PadFrame,
}

fn family(node: &str) -> PadFamily {
    let vendor = std::fs::read_to_string(format!("/sys/class/input/{node}/device/id/vendor")).unwrap_or_default();
    match vendor.trim() {
        "054c" => PadFamily::Sony,
        "057e" => PadFamily::Nintendo,
        _ => PadFamily::Xbox,
    }
}

impl Joystick {
    #[allow(unsafe_code, reason = "two ioctl reads into buffers of the size the request names")]
    fn open(node: &str) -> Option<Joystick> {
        let file = std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK | libc::O_CLOEXEC).open(format!("/dev/input/{node}")).ok()?;
        let (mut axes, mut buttons) = ([0u8; 64], [0u16; 512]);
        // SAFETY: the descriptor is open, and each request writes exactly the bytes of the array it gets.
        let ok = unsafe {
            libc::ioctl(file.as_raw_fd(), GET_AXIS_MAP as _, axes.as_mut_ptr()) >= 0
                && libc::ioctl(file.as_raw_fd(), GET_BUTTON_MAP as _, buttons.as_mut_ptr()) >= 0
        };
        let id = node.strip_prefix("js")?.parse().ok()?;
        ok.then(|| Joystick { name: node.to_string(), file, axes, buttons, last: PadFrame { id, family: family(node), ..Default::default() } })
    }

    /// False when the pad is gone.
    fn poll(&mut self) -> bool {
        let mut e = [0u8; 8];
        for _ in 0..256 {
            match self.file.read(&mut e) {
                Ok(8) => self.take(e),
                Ok(_) => return false,
                Err(x) if x.kind() == std::io::ErrorKind::WouldBlock => return true,
                Err(x) if x.kind() == std::io::ErrorKind::Interrupted => {}
                Err(_) => return false,
            }
        }
        true
    }

    /// `struct js_event`: time u32, value i16, type u8, number u8. Bit 0x80 of the type marks the state at the start.
    fn take(&mut self, e: [u8; 8]) {
        let (value, number) = (i16::from_ne_bytes([e[4], e[5]]), e[7] as usize);
        match e[6] & 0x7F {
            1 => {
                let bit = self.buttons.get(number).map_or(0, |c| linux_button(self.last.family, *c));
                if value != 0 {
                    self.last.buttons |= bit;
                } else {
                    self.last.buttons &= !bit;
                }
            }
            2 => {
                if let Some(code) = self.axes.get(number) {
                    linux_axis(&mut self.last, *code, value);
                }
            }
            _ => {}
        }
    }
}

#[derive(Default)]
struct Session {
    pads: Vec<Joystick>,
    scanned: Option<Instant>,
}

impl PadSession for Session {
    fn read(&mut self) -> Vec<PadFrame> {
        if self.scanned.is_none_or(|t| t.elapsed() >= RESCAN) {
            self.scanned = Some(Instant::now());
            for e in std::fs::read_dir("/dev/input").into_iter().flatten().flatten() {
                let Ok(node) = e.file_name().into_string() else { continue };
                if node.starts_with("js") && !self.pads.iter().any(|p| p.name == node) {
                    self.pads.extend(Joystick::open(&node));
                }
            }
        }
        self.pads.retain_mut(Joystick::poll);
        self.pads.iter().map(|p| p.last).collect()
    }
}

pub struct JoystickPads;

impl PadReader for JoystickPads {
    fn support(&self) -> Support {
        Support::Full
    }
    fn open(&self) -> Result<Box<dyn PadSession>> {
        Ok(Box::new(Session::default()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_numbers_of_the_kernel_header() {
        assert_eq!((GET_AXIS_MAP, GET_BUTTON_MAP), (0x8040_6A32, 0x8400_6A34));
        JoystickPads.open().unwrap().read();
    }
}
