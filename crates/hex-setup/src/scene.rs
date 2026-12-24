//! What is on the screen at one moment, as plain data: the renderer draws it, the tests read it. Lengths are in units of a window
//! 1280 x 720, whatever its real size is.

pub const W: f32 = 1280.0;
pub const H: f32 = 720.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Rect { x, y, w, h }
    }
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
    pub fn grow(&self, d: f32) -> Self {
        Rect::new(self.x - d, self.y - d, self.w + 2.0 * d, self.h + 2.0 * d)
    }
    pub fn centre(&self) -> (f32, f32) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
}

/// Colours are roles, so that high contrast can put the colours of the system in their place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ink {
    /// Text and lines on the room.
    Light,
    /// Text on a light plate.
    Dark,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Centre,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Prim {
    /// Rounded plate; `line` > 0 draws only its outline.
    Plate {
        at: Rect,
        radius: f32,
        ink: Ink,
        alpha: f32,
        line: f32,
    },
    Text {
        at: Rect,
        size: f32,
        weight: u16,
        ink: Ink,
        alpha: f32,
        align: Align,
        text: String,
    },
    /// A sign of the system's icon font.
    Sign {
        at: Rect,
        size: f32,
        ink: Ink,
        alpha: f32,
        code: char,
    },
}

/// The mark: place, attitude and the state of its five pieces.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    pub x: f32,
    pub y: f32,
    pub r: f32,
    pub yaw: f32,
    pub pitch: f32,
    pub roll: f32,
    /// How far the pieces have moved apart.
    pub open: f32,
    /// 0 = scattered in the dark, 1 = in its place.
    pub home: [f32; 5],
    pub lit: [f32; 5],
    pub flash: [f32; 5],
    pub alpha: f32,
}

/// The room behind.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    pub energy: f32,
    pub pulse: f32,
    pub pulse_r: f32,
    pub flood: f32,
    /// The first light in the dark.
    pub spark: f32,
    pub travel: f32,
    pub gather: f32,
    pub dust: f32,
    pub sweep: f32,
    pub fade: f32,
    pub time: f32,
    /// Where words stand, 0..1: on the left, below the mark. The room draws no lines there.
    pub words: [f32; 2],
}

#[derive(Clone, Debug, PartialEq)]
pub struct Scene {
    pub mark: Mark,
    pub room: Room,
    pub prims: Vec<Prim>,
    /// Draw nothing that shines: plain colours of the system.
    pub contrast: bool,
    /// The language of the texts: it decides how a Chinese character is drawn.
    pub locale: &'static str,
}
