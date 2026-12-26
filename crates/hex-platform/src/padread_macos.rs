//! Pads through GameController.framework. It delivers them to a program in the background only when asked to, which is done for as long
//! as a session is open.

#![allow(unsafe_code, reason = "GameController getters: every unsafe block has a SAFETY note")]

use crate::caps::Support;
use crate::error::Result;
use crate::padread::{btn, PadFamily, PadFrame, PadReader, PadSession};
use objc2::rc::Retained;
use objc2_game_controller::{GCController, GCControllerButtonInput, GCControllerDirectionPad, GCDevice};

struct Session;

fn background(on: bool) {
    // SAFETY: a class property that takes a plain BOOL.
    unsafe { GCController::setShouldMonitorBackgroundEvents(on) };
}

impl Drop for Session {
    fn drop(&mut self) {
        background(false);
    }
}

fn down(b: Option<&Retained<GCControllerButtonInput>>) -> bool {
    // SAFETY: a getter of an object we hold.
    b.is_some_and(|b| unsafe { b.isPressed() })
}

fn stick(d: &GCControllerDirectionPad) -> (f32, f32) {
    // SAFETY: getters of an object we hold; up is positive there.
    unsafe { (d.xAxis().value(), -d.yAxis().value()) }
}

fn frame(c: &GCController) -> Option<PadFrame> {
    // SAFETY: `extendedGamepad` and its parts are read-only views the framework keeps up to date; each is retained while it is read.
    unsafe {
        let g = c.extendedGamepad()?;
        let kind = c.productCategory().to_string();
        let family = if kind.contains("Dual") {
            PadFamily::Sony
        } else if kind.contains("Switch") || kind.contains("Joy-Con") {
            PadFamily::Nintendo
        } else {
            PadFamily::Xbox
        };
        let d = g.dpad();
        let list = [
            (Some(g.buttonA()), btn::BOTTOM),
            (Some(g.buttonB()), btn::RIGHT),
            (Some(g.buttonX()), btn::LEFT),
            (Some(g.buttonY()), btn::TOP),
            (Some(g.leftShoulder()), btn::L1),
            (Some(g.rightShoulder()), btn::R1),
            (g.buttonOptions(), btn::SELECT),
            (Some(g.buttonMenu()), btn::START),
            (g.leftThumbstickButton(), btn::L3),
            (g.rightThumbstickButton(), btn::R3),
            (Some(d.up()), btn::UP),
            (Some(d.down()), btn::DOWN),
            (Some(d.left()), btn::PAD_LEFT),
            (Some(d.right()), btn::PAD_RIGHT),
        ];
        let mut buttons = list.iter().filter(|(b, _)| down(b.as_ref())).fold(0, |a, (_, b)| a | b);
        for (t, bit) in [(g.leftTrigger(), btn::L2), (g.rightTrigger(), btn::R2)] {
            if t.value() > 0.43 {
                buttons |= bit;
            }
        }
        // the object stays the same while the pad is connected
        let id = std::ptr::from_ref(c) as usize as u64;
        Some(PadFrame { id, family, buttons, left: stick(&g.leftThumbstick()), right: stick(&g.rightThumbstick()) })
    }
}

impl PadSession for Session {
    fn read(&mut self) -> Vec<PadFrame> {
        objc2::rc::autoreleasepool(|_| {
            // SAFETY: the list of controllers may be asked for from any thread; the array is ours.
            let all = unsafe { GCController::controllers() };
            all.iter().filter_map(|c| frame(&c)).collect()
        })
    }
}

pub struct GcPads;

impl PadReader for GcPads {
    fn support(&self) -> Support {
        Support::Full
    }
    fn tells_middle(&self) -> bool {
        false
    }
    fn open(&self) -> Result<Box<dyn PadSession>> {
        background(true);
        Ok(Box::new(Session))
    }
}
