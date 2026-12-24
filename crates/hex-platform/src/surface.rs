//! A picture of Hex's own over a running game, and the few keys that call and steer it.
//!
//! Nothing of the game is touched: a picture is a window of ours that lies above, takes no click and, unless asked to, no focus. Above a
//! game in exclusive full screen nothing can be shown this way, and [`Seen::exclusive`] says so. What is drawn is a [`Scene`], a plain
//! list; [`Artist`] turns it into pixels on the processor and [`Surface`] hands pixels to the system. So a picture can be drawn, compared
//! and saved to a file without any window, and what has not changed is never shown twice.

use crate::caps::Support;
use crate::error::{Capability, PlatformError, Result};

/// Whole pixels of the desktop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Area {
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
}

/// Where the window in front is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Seen {
    pub pid: u32,
    pub screen: Area,
    /// The game owns the screen: nothing can lie above it.
    pub exclusive: bool,
}

/// Red, green, blue and opacity.
pub type Color = [u8; 4];

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Left,
    Middle,
    Right,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    /// From the top of the area to its bottom; places from 0 to 1.
    Shade {
        area: Rect,
        stops: Vec<(f32, Color)>,
    },
    Plate {
        area: Rect,
        round: f32,
        color: Color,
    },
    Ring {
        area: Rect,
        round: f32,
        width: f32,
        color: Color,
    },
    /// The inside of a 24 by 24 SVG picture, drawn white.
    Icon {
        area: Rect,
        svg: &'static str,
        opacity: f32,
    },
    /// One line in the middle of the area's height, cut with "…" where it is too long.
    Words {
        area: Rect,
        text: String,
        size: f32,
        bold: bool,
        side: Side,
        color: Color,
    },
}

/// Everything on one picture, lowest first. Two equal scenes are the same picture.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Scene {
    pub width: u32,
    pub height: u32,
    pub items: Vec<Item>,
}

/// Rows of blue, green, red and opacity, colours already multiplied by the opacity.
pub struct Pixels<'a> {
    pub width: u32,
    pub height: u32,
    /// Bytes from one row to the next.
    pub row: u32,
    pub bytes: &'a [u8],
}

pub trait Artist {
    /// How wide a line of text is.
    fn width(&mut self, text: &str, size: f32, bold: bool) -> f32;
    /// Draws, and lends the pixels: a picture of a whole screen is too large to be copied for nothing.
    fn draw(&mut self, scene: &Scene, take: &mut dyn FnMut(&Pixels) -> Result<()>) -> Result<()>;
}

pub trait Surface {
    fn show(&mut self, picture: &Pixels) -> Result<()>;
    /// An empty picture. Cheaper for the game than a window that goes away.
    fn clear(&mut self) -> Result<()>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    /// Ctrl+Shift+H.
    Call,
    Left,
    Right,
    Up,
    Down,
    Yes,
    No,
}

/// Keys the system hands to Hex instead of the program in front. Lives on the thread that made it, which has to call `take` often: windows
/// of this thread are served there as well.
pub trait Keys {
    /// Also arrows, Enter and Escape, as long as the overlay is open.
    fn steer(&mut self, on: bool);
    fn take(&mut self) -> Vec<Key>;
}

pub trait OverlaySurface: Send + Sync {
    fn support(&self) -> Support;
    /// The window in front, if it belongs to one of these processes.
    fn front(&self, of: &[u32]) -> Option<Seen>;
    fn artist(&self) -> Result<Box<dyn Artist>>;
    /// A picture above everything there, empty at first. `focus`: it also asks for the keyboard and gives it back when it goes.
    fn open(&self, area: Area, focus: bool) -> Result<Box<dyn Surface>>;
    /// `call`: also the key that opens the overlay. Its thread answers like that of an ordinary program from now on.
    fn keys(&self, call: bool) -> Result<Box<dyn Keys>>;
}

impl OverlaySurface for crate::unsupported::Unsupported {
    fn support(&self) -> Support {
        Support::Unsupported(self.0)
    }
    fn front(&self, _: &[u32]) -> Option<Seen> {
        None
    }
    fn artist(&self) -> Result<Box<dyn Artist>> {
        Err(PlatformError::unsupported(Capability::Overlay, self.0))
    }
    fn open(&self, _: Area, _: bool) -> Result<Box<dyn Surface>> {
        Err(PlatformError::unsupported(Capability::Overlay, self.0))
    }
    fn keys(&self, _: bool) -> Result<Box<dyn Keys>> {
        Err(PlatformError::unsupported(Capability::Overlay, self.0))
    }
}

/// A stand-in that shows nothing and counts, for the tests of this and other crates.
#[derive(Clone, Default)]
pub struct FakeSurface(std::sync::Arc<std::sync::Mutex<FakeDesk>>);

#[derive(Default)]
pub struct FakeDesk {
    pub front: Option<Seen>,
    pub keys: Vec<Key>,
    pub steer: bool,
    /// Pictures handed over, empty ones apart.
    pub shown: usize,
    pub cleared: usize,
    /// What lives right now.
    pub artists: usize,
    pub surfaces: usize,
    pub drawn: usize,
    pub last: Option<Scene>,
    pub refuse: bool,
}

impl FakeSurface {
    pub fn desk(&self) -> std::sync::MutexGuard<'_, FakeDesk> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

struct FakeArtist(FakeSurface);
struct FakePicture(FakeSurface);
struct FakeKeys(FakeSurface);

impl OverlaySurface for FakeSurface {
    fn support(&self) -> Support {
        Support::Full
    }
    fn front(&self, of: &[u32]) -> Option<Seen> {
        self.desk().front.filter(|s| of.contains(&s.pid))
    }
    fn artist(&self) -> Result<Box<dyn Artist>> {
        self.desk().artists += 1;
        Ok(Box::new(FakeArtist(self.clone())))
    }
    fn open(&self, _: Area, _: bool) -> Result<Box<dyn Surface>> {
        if self.desk().refuse {
            return Err(PlatformError::unsupported(Capability::Overlay, crate::Reason::NotOnThisOs));
        }
        self.desk().surfaces += 1;
        Ok(Box::new(FakePicture(self.clone())))
    }
    fn keys(&self, _: bool) -> Result<Box<dyn Keys>> {
        Ok(Box::new(FakeKeys(self.clone())))
    }
}
impl Artist for FakeArtist {
    fn width(&mut self, text: &str, size: f32, _: bool) -> f32 {
        text.chars().count() as f32 * size / 2.0
    }
    fn draw(&mut self, scene: &Scene, take: &mut dyn FnMut(&Pixels) -> Result<()>) -> Result<()> {
        let mut d = self.0.desk();
        d.drawn += 1;
        d.last = Some(scene.clone());
        drop(d);
        take(&Pixels { width: scene.width, height: scene.height, row: scene.width * 4, bytes: &[] })
    }
}
impl Drop for FakeArtist {
    fn drop(&mut self) {
        self.0.desk().artists -= 1;
    }
}
impl Surface for FakePicture {
    fn show(&mut self, _: &Pixels) -> Result<()> {
        self.0.desk().shown += 1;
        Ok(())
    }
    fn clear(&mut self) -> Result<()> {
        self.0.desk().cleared += 1;
        Ok(())
    }
}
impl Drop for FakePicture {
    fn drop(&mut self) {
        self.0.desk().surfaces -= 1;
    }
}
impl Keys for FakeKeys {
    fn steer(&mut self, on: bool) {
        self.0.desk().steer = on;
    }
    fn take(&mut self) -> Vec<Key> {
        std::mem::take(&mut self.0.desk().keys)
    }
}
