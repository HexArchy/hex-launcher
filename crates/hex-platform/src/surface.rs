//! A picture of Hex's own over a running game, and the few keys that call and steer it.
//!
//! Nothing of the game is touched: a picture is a window of ours that lies above, takes no click and, unless asked to, no focus. Above a
//! game in exclusive full screen nothing can be shown this way, and [`Seen::exclusive`] says so. What is drawn is a [`Scene`], a plain
//! list; [`Artist`] turns it into pixels on the processor and [`Surface`] hands pixels to the system. So a picture can be drawn, compared
//! and saved to a file without any window, and what has not changed is never shown twice. It is made of [`Sheet`]s: there are pixels only
//! where there is something to see, and only the sheet that has changed is drawn again.

use crate::caps::Support;
use crate::error::{Capability, PlatformError, Result};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

/// The overlay of this system without a window: everything is drawn and lies in memory as it would for a screen of this size, and the
/// first process that is asked for is in front. So what it costs can be measured where there is no desktop.
#[cfg(windows)]
pub fn rehearsal(screen: Area) -> impl OverlaySurface {
    crate::windows::surface::Rehearsal(screen)
}
#[cfg(target_os = "macos")]
pub fn rehearsal(screen: Area) -> impl OverlaySurface {
    crate::surface_macos::Rehearsal(screen)
}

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

/// Which piece of a picture a [`Sheet`] is. They lie side by side; only the shade lies under the others.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Shade,
    Clock,
    Cards,
    Buttons,
    Panel,
    Hints,
    /// A word opposite the clock.
    Note,
    Counter,
}

/// A piece of a picture that has pixels of its own. Two equal sheets are the same pixels in the same place.
#[derive(Debug, Clone, PartialEq)]
pub struct Sheet {
    pub part: Part,
    /// Whole pixels from the corner of the picture.
    pub at: Area,
    /// Every column looks the same: only so many are drawn, and stretched over the width.
    pub columns: Option<u32>,
    /// Lowest first, in the measures of the whole picture. What reaches over the edge of the sheet is cut off.
    pub items: Vec<Item>,
}

impl Sheet {
    /// How many pixels it has.
    pub fn size(&self) -> (u32, u32) {
        (self.columns.map_or(self.at.width, |c| c.min(self.at.width)), self.at.height)
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Scene {
    pub width: u32,
    pub height: u32,
    pub sheets: Vec<Sheet>,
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
    /// Draws, and lends the pixels, as many as [`Sheet::size`] says.
    fn draw(&mut self, sheet: &Sheet, take: &mut dyn FnMut(&Pixels) -> Result<()>) -> Result<()>;
}

pub trait Surface {
    /// The pixels of this sheet, in place of what its part has shown.
    fn put(&mut self, sheet: &Sheet, picture: &Pixels) -> Result<()>;
    fn remove(&mut self, part: Part);
    /// Shows what was put and removed since the last time. Before the first time there is nothing to see, no window either.
    fn commit(&mut self) -> Result<()>;
    /// Empties every sheet. Cheaper for the game than a window that goes away.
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
    /// Shift+Tab, the key of Steam's overlay: Hex gives way. Steam sees the press all the same and opens or closes its own (tried).
    Aside,
}

/// Keys the system hands to Hex instead of the program in front. Lives on the thread that made it, which has to call `take` often: windows
/// of this thread are served there as well.
pub trait Keys {
    /// Also arrows, Enter, Escape and Shift+Tab, as long as the overlay is open.
    fn steer(&mut self, on: bool);
    fn take(&mut self) -> Vec<Key>;
    /// Sleeps until there may be something to take, the bell rings or the time is over. `None`: as long as it takes.
    fn wait(&mut self, at_most: Option<Duration>);
    /// Ends a [`Keys::wait`] from another thread, also the next one when nobody waits yet.
    fn bell(&self) -> Bell;
}

/// Wakes a thread that waits for something else.
#[derive(Clone)]
pub struct Bell(Arc<dyn Fn() + Send + Sync>);

impl Bell {
    pub fn new(ring: impl Fn() + Send + Sync + 'static) -> Bell {
        Bell(Arc::new(ring))
    }
    pub fn ring(&self) {
        (self.0)();
    }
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
    /// Whether [`OverlaySurface::shoot`] works here without a question of the system.
    fn can_shoot(&self) -> bool {
        false
    }
    /// What this part of the screens shows right now: rows of red, green and blue.
    fn shoot(&self, _area: Area) -> Result<Vec<u8>> {
        Err(PlatformError::Other("no picture of the screen here".into()))
    }
    /// Whether [`OverlaySurface::press_shift_tab`] works here without a question of the system.
    fn can_press(&self) -> bool {
        false
    }
    /// The key of Steam's overlay, for whatever window has the keyboard: the caller looks first which one that is.
    fn press_shift_tab(&self) {}
    /// Ctrl+V, for whatever window has the keyboard: the caller looks first which one that is.
    fn press_paste(&self) {}
    /// The switches of the system's own overlay for games (Game Bar), `None`: not there, which means on. Empty: there is no such overlay.
    fn bar(&self) -> Vec<(&'static str, Option<u32>)> {
        Vec::new()
    }
    /// One of them; `None` takes it away.
    fn set_bar(&self, _name: &str, _value: Option<u32>) -> Result<()> {
        Ok(())
    }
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
pub struct FakeSurface(Arc<Mutex<FakeDesk>>);

#[derive(Default)]
pub struct FakeDesk {
    pub front: Option<Seen>,
    pub keys: Vec<Key>,
    pub steer: bool,
    /// How often something new was shown, empty pictures apart.
    pub shown: usize,
    /// Sheets handed over.
    pub put: Vec<Part>,
    /// Sheets that are there.
    pub there: Vec<Part>,
    pub cleared: usize,
    /// What lives right now.
    pub artists: usize,
    pub surfaces: usize,

    pub refuse: bool,
}

impl FakeSurface {
    pub fn desk(&self) -> MutexGuard<'_, FakeDesk> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

struct FakeArtist(FakeSurface);
struct FakePicture(FakeSurface);
struct FakeKeys(FakeSurface, Arc<(Mutex<bool>, Condvar)>);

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
        Ok(Box::new(FakeKeys(self.clone(), Arc::default())))
    }
}
impl Artist for FakeArtist {
    fn width(&mut self, text: &str, size: f32, _: bool) -> f32 {
        text.chars().count() as f32 * size / 2.0
    }
    fn draw(&mut self, sheet: &Sheet, take: &mut dyn FnMut(&Pixels) -> Result<()>) -> Result<()> {
        let (width, height) = sheet.size();
        take(&Pixels { width, height, row: width * 4, bytes: &[] })
    }
}
impl Drop for FakeArtist {
    fn drop(&mut self) {
        self.0.desk().artists -= 1;
    }
}
impl Surface for FakePicture {
    fn put(&mut self, sheet: &Sheet, _: &Pixels) -> Result<()> {
        let mut d = self.0.desk();
        d.put.push(sheet.part);
        if !d.there.contains(&sheet.part) {
            d.there.push(sheet.part);
        }
        Ok(())
    }
    fn remove(&mut self, part: Part) {
        self.0.desk().there.retain(|p| *p != part);
    }
    fn commit(&mut self) -> Result<()> {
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
    fn wait(&mut self, at_most: Option<Duration>) {
        let (rung, there) = (&self.1 .0, &self.1 .1);
        let mut r = rung.lock().unwrap_or_else(PoisonError::into_inner);
        if !*r {
            r = match at_most {
                Some(t) => there.wait_timeout(r, t).unwrap_or_else(PoisonError::into_inner).0,
                None => there.wait(r).unwrap_or_else(PoisonError::into_inner),
            };
        }
        *r = false;
    }
    fn bell(&self) -> Bell {
        let b = self.1.clone();
        Bell::new(move || {
            *b.0.lock().unwrap_or_else(PoisonError::into_inner) = true;
            b.1.notify_one();
        })
    }
}
