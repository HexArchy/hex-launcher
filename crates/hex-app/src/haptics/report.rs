//! HID output reports for Sony pads, built as plain bytes (no hardware needed, unit tested).
//! Layouts follow the public Linux hid-playstation driver. Bluetooth reports carry a CRC32 (seed byte 0xA2 over the report).

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Conn {
    Usb,
    Bluetooth,
}

/// What to do with the light bar / player LED in one report.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Lights {
    /// leave them as they are
    #[default]
    Keep,
    /// give them back to the pad (its own colour and player number)
    Release,
    /// light bar colour; `player` = player LED bit mask (DualSense, 5 bits)
    Set { rgb: [u8; 3], player: u8 },
}

pub const SONY_VID: u16 = 0x054C;
pub const DS4_PIDS: [u16; 3] = [0x05C4, 0x09CC, 0x0BA0];
pub const DUALSENSE_PIDS: [u16; 2] = [0x0CE6, 0x0DF2];

pub const DS_USB_LEN: usize = 64;
pub const DS_BT_LEN: usize = 78;
pub const DS4_USB_LEN: usize = 32;
pub const DS4_BT_LEN: usize = 78;

/// CRC32 (IEEE, reflected) of `seed` followed by `data`: the checksum Sony pads expect on Bluetooth output reports.
pub fn crc32_seeded(seed: u8, data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in std::iter::once(&seed).chain(data.iter()) {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

fn seal_bt(buf: &mut [u8]) {
    let n = buf.len() - 4;
    let crc = crc32_seeded(0xA2, &buf[..n]);
    buf[n..].copy_from_slice(&crc.to_le_bytes());
}

/// DualSense / DualSense Edge. `rumble` = (strong = low-frequency motor, weak = high-frequency motor); `seq` is the Bluetooth sequence (0..15).
pub fn dualsense(conn: Conn, rumble: Option<(u8, u8)>, lights: Lights, seq: u8) -> Vec<u8> {
    let (len, base) = match conn {
        Conn::Usb => (DS_USB_LEN, 1),
        Conn::Bluetooth => (DS_BT_LEN, 3),
    };
    let mut b = vec![0u8; len];
    match conn {
        Conn::Usb => b[0] = 0x02,
        Conn::Bluetooth => {
            b[0] = 0x31;
            b[1] = (seq & 0x0F) << 4;
            b[2] = 0x10;
        }
    }
    let c = |i: usize| base + i; // index inside the common block
    if let Some((strong, weak)) = rumble {
        b[c(0)] |= 0x01 | 0x02; // compatible vibration + haptics select
        b[c(38)] |= 0x04; // compatible vibration v2 (newer firmware; ignored by older)
        b[c(2)] = weak;
        b[c(3)] = strong;
    }
    match lights {
        Lights::Keep => {}
        Lights::Release => b[c(1)] |= 0x08 | 0x04 | 0x10, // release the LEDs, then control flags so the pad takes the change
        Lights::Set { rgb, player } => {
            b[c(1)] |= 0x04 | 0x10; // light bar + player indicator control
            b[c(43)] = player & 0x1F;
            b[c(44)..c(47)].copy_from_slice(&rgb);
        }
    }
    if conn == Conn::Bluetooth {
        seal_bt(&mut b);
    }
    b
}

/// DualShock 4 (v1, v2, dongle).
pub fn dualshock4(conn: Conn, rumble: Option<(u8, u8)>, lights: Lights) -> Vec<u8> {
    let (len, base) = match conn {
        Conn::Usb => (DS4_USB_LEN, 1),
        Conn::Bluetooth => (DS4_BT_LEN, 3),
    };
    let mut b = vec![0u8; len];
    match conn {
        Conn::Usb => b[0] = 0x05,
        Conn::Bluetooth => {
            b[0] = 0x11;
            b[1] = 0xC0; // HID + CRC flags, default poll rate
        }
    }
    let c = |i: usize| base + i;
    if let Some((strong, weak)) = rumble {
        b[c(0)] |= 0x01;
        b[c(3)] = weak; // right (small) motor
        b[c(4)] = strong; // left (big) motor
    }
    match lights {
        Lights::Keep => {}
        // the DS4 has no "release": an all-zero colour is not the default blue, so give the default colour (dim blue) back
        Lights::Release => {
            b[c(0)] |= 0x02;
            b[c(5)..c(8)].copy_from_slice(&[0, 0, 0x40]);
        }
        Lights::Set { rgb, .. } => {
            b[c(0)] |= 0x02;
            b[c(5)..c(8)].copy_from_slice(&rgb);
        }
    }
    if conn == Conn::Bluetooth {
        seal_bt(&mut b);
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc32_matches_the_standard_check_value() {
        // standard CRC-32 of "123456789" = 0xCBF43926 (seed byte participates as the first byte of the message)
        assert_eq!(crc32_seeded(b'1', b"23456789"), 0xCBF4_3926);
    }

    #[test]
    fn dualsense_usb_rumble() {
        let r = dualsense(Conn::Usb, Some((200, 50)), Lights::Keep, 0);
        assert_eq!(r.len(), 64);
        assert_eq!(r[0], 0x02);
        assert_eq!(r[1], 0x03); // vibration flags
        assert_eq!(r[2], 0); // no led flags
        assert_eq!(r[3], 50); // right = weak
        assert_eq!(r[4], 200); // left = strong
        assert_eq!(r[39], 0x04);
        assert!(r[5..].iter().enumerate().all(|(i, &v)| v == 0 || i + 5 == 39));
    }

    #[test]
    fn dualsense_usb_lights() {
        let r = dualsense(Conn::Usb, None, Lights::Set { rgb: [30, 31, 32], player: 0x04 }, 0);
        assert_eq!(r[1], 0, "rumble not touched");
        assert_eq!(r[2], 0x14);
        assert_eq!(r[44], 0x04);
        assert_eq!(&r[45..48], &[30, 31, 32]);
        let off = dualsense(Conn::Usb, None, Lights::Set { rgb: [0; 3], player: 0 }, 0);
        assert_eq!(&off[44..48], &[0, 0, 0, 0]);
        let rel = dualsense(Conn::Usb, None, Lights::Release, 0);
        assert_eq!(rel[2] & 0x08, 0x08);
    }

    #[test]
    fn dualsense_bt_layout_and_crc() {
        let r = dualsense(Conn::Bluetooth, Some((255, 7)), Lights::Set { rgb: [1, 2, 3], player: 4 }, 5);
        assert_eq!(r.len(), 78);
        assert_eq!(&r[..3], &[0x31, 0x50, 0x10]);
        assert_eq!((r[3], r[4], r[5], r[6]), (0x03, 0x14, 7, 255));
        assert_eq!(&r[47..50], &[1, 2, 3]);
        let want = crc32_seeded(0xA2, &r[..74]).to_le_bytes();
        assert_eq!(&r[74..], &want);
        // any change in the payload changes the checksum
        let r2 = dualsense(Conn::Bluetooth, Some((254, 7)), Lights::Set { rgb: [1, 2, 3], player: 4 }, 5);
        assert_ne!(&r[74..], &r2[74..]);
    }

    #[test]
    fn dualsense_bt_sequence_wraps() {
        assert_eq!(dualsense(Conn::Bluetooth, None, Lights::Keep, 17)[1], 0x10);
    }

    #[test]
    fn dualshock4_usb() {
        let r = dualshock4(Conn::Usb, Some((100, 20)), Lights::Set { rgb: [9, 8, 7], player: 0 });
        assert_eq!(r.len(), 32);
        assert_eq!(&r[..5], &[0x05, 0x03, 0, 0, 20]);
        assert_eq!(r[5], 100);
        assert_eq!(&r[6..9], &[9, 8, 7]);
    }

    #[test]
    fn dualshock4_bt_has_crc() {
        let r = dualshock4(Conn::Bluetooth, Some((100, 20)), Lights::Keep);
        assert_eq!(r.len(), 78);
        assert_eq!(&r[..4], &[0x11, 0xC0, 0, 0x01]);
        assert_eq!((r[6], r[7]), (20, 100));
        assert_eq!(&r[74..], &crc32_seeded(0xA2, &r[..74]).to_le_bytes());
    }
}
