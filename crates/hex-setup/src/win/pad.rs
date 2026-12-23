//! Gamepad through XInput.

use crate::show::Key;
use std::time::{Duration, Instant};
use windows::Win32::UI::Input::XboxController::{
    XInputGetState, XINPUT_GAMEPAD_A, XINPUT_GAMEPAD_B, XINPUT_GAMEPAD_DPAD_DOWN, XINPUT_GAMEPAD_DPAD_LEFT, XINPUT_GAMEPAD_DPAD_RIGHT, XINPUT_GAMEPAD_DPAD_UP,
    XINPUT_GAMEPAD_START, XINPUT_STATE,
};

#[derive(Default)]
pub struct Pad {
    was: Option<Key>,
    repeat: Option<Instant>,
    /// Asking for a pad that is not there is slow, so it is asked rarely.
    look_again: [Option<Instant>; 4],
}

fn meaning(s: &XINPUT_STATE) -> Option<Key> {
    let (b, x, y) = (s.Gamepad.wButtons.0, i32::from(s.Gamepad.sThumbLX), i32::from(s.Gamepad.sThumbLY));
    let on = |f: windows::Win32::UI::Input::XboxController::XINPUT_GAMEPAD_BUTTON_FLAGS| b & f.0 != 0;
    let far = 18_000;
    Some(match () {
        () if on(XINPUT_GAMEPAD_A) || on(XINPUT_GAMEPAD_START) => Key::Accept,
        () if on(XINPUT_GAMEPAD_B) => Key::Back,
        () if on(XINPUT_GAMEPAD_DPAD_UP) || (y > far && y > x.abs()) => Key::Up,
        () if on(XINPUT_GAMEPAD_DPAD_DOWN) || (-y > far && -y > x.abs()) => Key::Down,
        () if on(XINPUT_GAMEPAD_DPAD_LEFT) || -x > far => Key::Left,
        () if on(XINPUT_GAMEPAD_DPAD_RIGHT) || x > far => Key::Right,
        () => return None,
    })
}

impl Pad {
    pub fn poll(&mut self) -> Option<Key> {
        let now = Instant::now();
        let mut key = None;
        for (i, again) in self.look_again.iter_mut().enumerate() {
            if again.is_some_and(|t| t > now) {
                continue;
            }
            let mut s = XINPUT_STATE::default();
            // SAFETY: `s` is a live local.
            if unsafe { XInputGetState(i as u32, &mut s) } != 0 {
                *again = Some(now + Duration::from_millis(1500 + 170 * i as u64));
            } else {
                *again = None;
                key = key.or(meaning(&s));
            }
        }
        self.press(key, now)
    }

    /// A held direction repeats, a held button does not.
    fn press(&mut self, key: Option<Key>, now: Instant) -> Option<Key> {
        if key != self.was {
            self.was = key;
            self.repeat = Some(now + Duration::from_millis(420));
            return key;
        }
        let arrow = matches!(key, Some(Key::Left | Key::Right | Key::Up | Key::Down));
        if arrow && self.repeat.is_some_and(|r| now >= r) {
            self.repeat = Some(now + Duration::from_millis(130));
            return key;
        }
        None
    }

    /// Keys that are held when the window comes to the front do not count.
    pub fn forget(&mut self) {
        self.was = None;
        self.repeat = None;
        let _ = self.poll();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_held_direction_repeats_and_a_button_does_not() {
        let (mut p, t) = (Pad::default(), Instant::now());
        let ms = Duration::from_millis;
        assert_eq!(p.press(Some(Key::Down), t), Some(Key::Down));
        assert_eq!(p.press(Some(Key::Down), t + ms(100)), None);
        assert_eq!(p.press(Some(Key::Down), t + ms(430)), Some(Key::Down));
        assert_eq!(p.press(None, t + ms(440)), None);
        assert_eq!(p.press(Some(Key::Accept), t + ms(450)), Some(Key::Accept));
        assert_eq!(p.press(Some(Key::Accept), t + ms(5000)), None);
    }
}
