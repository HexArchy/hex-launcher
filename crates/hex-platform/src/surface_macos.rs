//! The picture over a game on a Mac: a panel without a frame above everything, on every Space and beside a program in full screen, that
//! passes every click on and never becomes the active program. Drawn by Core Graphics into plain memory; every sheet is a layer of its own,
//! so a press hands over the one it has changed. Keys come through the hot keys of the system, which need no permission and tell nothing else.
//!
//! Here an [`Area`] has its corner in points of the desktop, as displays differ in how many pixels a point has, and its size in pixels.
//! All of it but the [`Artist`] lives on the main thread of its process, the helper beside a game.

#![allow(unsafe_code, reason = "AppKit, Core Graphics and Carbon calls: every unsafe block has a SAFETY note")]

use crate::caps::Support;
use crate::error::{Capability, PlatformError, Reason, Result};
use crate::surface::{Area, Artist, Bell, Color, Item, Key, Keys, OverlaySurface, Part, Pixels, Rect, Seen, Sheet, Side, Surface};
use objc2::rc::{autoreleasepool, Retained};
use objc2::{msg_send, AnyThread, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSColor, NSCompositingOperation, NSEvent, NSEventMask, NSEventModifierFlags, NSEventType,
    NSFont, NSFontWeightRegular, NSFontWeightSemibold, NSGraphicsContext, NSImage, NSPanel, NSWindowCollectionBehavior, NSWindowStyleMask, NSWorkspace,
};
use objc2_core_foundation::{CFAttributedString, CFBoolean, CFData, CFDictionary, CFRetained, CFString, CFType, CGAffineTransform, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGBitmapInfo, CGColorRenderingIntent, CGColorSpace, CGContext, CGDataProvider, CGDirectDisplayID, CGDisplayBounds,
    CGDisplayCopyDisplayMode, CGDisplayMode, CGGetActiveDisplayList, CGGradient, CGGradientDrawingOptions, CGImage, CGMainDisplayID, CGPath,
    CGShieldingWindowLevel,
};
use objc2_core_text::{kCTFontAttributeName, kCTForegroundColorFromContextAttributeName, CTLine, CTLineTruncationType};
use objc2_foundation::{NSData, NSDate, NSDefaultRunLoopMode, NSPoint, NSRect, NSSize};
use objc2_quartz_core::{CALayer, CATransaction};
use std::collections::HashMap;
use std::ffi::c_void;
use std::marker::PhantomData;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

fn failed(what: &str) -> PlatformError {
    PlatformError::Other(format!("overlay: {what}"))
}

pub struct MacOverlay;

impl OverlaySurface for MacOverlay {
    fn support(&self) -> Support {
        Support::Full
    }

    fn front(&self, of: &[u32]) -> Option<Seen> {
        autoreleasepool(|_| {
            let app = NSWorkspace::sharedWorkspace().frontmostApplication()?;
            let pid = u32::try_from(app.processIdentifier()).ok().filter(|p| of.contains(p))?;
            let window = crate::clientwin_macos::game_frame(pid);
            Some(Seen { pid, screen: screen_of(window), exclusive: false })
        })
    }

    fn artist(&self) -> Result<Box<dyn Artist>> {
        Ok(Box::new(Pen::new()?))
    }

    /// No focus here: a panel of a program that is not active gets none, and the keys come without it.
    fn open(&self, area: Area, _: bool) -> Result<Box<dyn Surface>> {
        Ok(Box::new(Window::new(area)?))
    }

    fn keys(&self, call: bool) -> Result<Box<dyn Keys>> {
        Ok(Box::new(HotKeys::new(call)?))
    }
}

/// Everything as for a screen of this size, only that the window is never shown.
pub(crate) struct Rehearsal(pub Area);

impl OverlaySurface for Rehearsal {
    fn support(&self) -> Support {
        Support::Full
    }
    fn front(&self, of: &[u32]) -> Option<Seen> {
        Some(Seen { pid: *of.first()?, screen: self.0, exclusive: false })
    }
    fn artist(&self) -> Result<Box<dyn Artist>> {
        MacOverlay.artist()
    }
    fn open(&self, area: Area, _: bool) -> Result<Box<dyn Surface>> {
        let mut w = Window::new(area)?;
        w.unseen = true;
        Ok(Box::new(w))
    }
    fn keys(&self, call: bool) -> Result<Box<dyn Keys>> {
        MacOverlay.keys(call)
    }
}

fn main_thread() -> Result<MainThreadMarker> {
    MainThreadMarker::new().ok_or_else(|| PlatformError::unsupported(Capability::Overlay, Reason::NotOnThisOs))
}

/// The program without a sign in the Dock and without a menu bar.
fn application(here: MainThreadMarker) -> Retained<NSApplication> {
    let app = NSApplication::sharedApplication(here);
    if app.activationPolicy() == NSApplicationActivationPolicy::Regular {
        app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    }
    app
}

// ---- displays

fn displays() -> Vec<CGDirectDisplayID> {
    let (mut ids, mut n) = ([0u32; 16], 0u32);
    // SAFETY: room for 16 ids, and the call is told so.
    unsafe { CGGetActiveDisplayList(16, ids.as_mut_ptr(), &mut n) };
    ids[..(n as usize).min(16)].to_vec()
}

fn scale(id: CGDirectDisplayID) -> f64 {
    let wide = CGDisplayBounds(id).size.width;
    let pixels = CGDisplayMode::pixel_width(CGDisplayCopyDisplayMode(id).as_deref()) as f64;
    if wide > 0.0 && pixels > 0.0 {
        pixels / wide
    } else {
        1.0
    }
}

/// The display that shows most of this window. Without one the main display.
fn screen_of(window: Option<[f64; 4]>) -> Area {
    let part = |r: CGRect, w: [f64; 4]| {
        let over = |a: f64, b: f64, c: f64, d: f64| ((a + b).min(c + d) - a.max(c)).max(0.0);
        over(r.origin.x, r.size.width, w[0], w[2]) * over(r.origin.y, r.size.height, w[1], w[3])
    };
    let shown = |id: &CGDirectDisplayID| window.map_or(0.0, |w| part(CGDisplayBounds(*id), w));
    let id = displays().into_iter().max_by(|a, b| shown(a).total_cmp(&shown(b))).filter(|id| shown(id) > 0.0).unwrap_or_else(|| CGMainDisplayID());
    let (r, s) = (CGDisplayBounds(id), scale(id));
    let size = |v: f64| (v * s).round() as u32;
    Area { left: r.origin.x as i32, top: r.origin.y as i32, width: size(r.size.width), height: size(r.size.height) }
}

/// How many pixels a point has on the display with this corner.
fn scale_at(area: Area) -> f64 {
    let at = |id: &CGDirectDisplayID| CGDisplayBounds(*id).origin == CGPoint { x: f64::from(area.left), y: f64::from(area.top) };
    // a display that sleeps is in no list
    scale(displays().into_iter().find(at).unwrap_or_else(|| CGMainDisplayID()))
}

// ---- drawing

/// Blue, green, red, opacity, multiplied: what [`Pixels`] promises.
const BGRA: u32 = 2 | 2 << 12;

struct Pen {
    space: CFRetained<CGColorSpace>,
    fonts: HashMap<(u32, bool), Retained<NSFont>>,
    icons: HashMap<usize, Retained<NSImage>>,
    /// The memory of the last sheet.
    paper: Vec<u8>,
}

fn rect(r: Rect) -> CGRect {
    CGRect { origin: CGPoint { x: r.x.into(), y: r.y.into() }, size: CGSize { width: r.w.into(), height: r.h.into() } }
}

fn parts(c: Color) -> [f64; 4] {
    c.map(|v| f64::from(v) / 255.0)
}

fn rounded(r: Rect, round: f32) -> CFRetained<CGPath> {
    // more than half a side is refused with a crash
    let round = f64::from(round.min(r.w / 2.0).min(r.h / 2.0).max(0.0));
    // SAFETY: no transform; the corners fit, as just made sure.
    unsafe { CGPath::with_rounded_rect(rect(r), round, round, std::ptr::null()) }
}

impl Pen {
    fn new() -> Result<Pen> {
        let space = CGColorSpace::new_device_rgb().ok_or_else(|| failed("no colours"))?;
        Ok(Pen { space, fonts: HashMap::new(), icons: HashMap::new(), paper: Vec::new() })
    }

    /// The font of the system, with figures of one width: a number that changes does not make its neighbours jump.
    fn font(&mut self, size: f32, bold: bool) -> Retained<NSFont> {
        // SAFETY: constants of AppKit, there from the start.
        let weight = unsafe {
            if bold {
                NSFontWeightSemibold
            } else {
                NSFontWeightRegular
            }
        };
        self.fonts.entry((size.to_bits(), bold)).or_insert_with(|| NSFont::monospacedDigitSystemFontOfSize_weight(size.into(), weight)).clone()
    }

    fn line(&mut self, text: &str, size: f32, bold: bool) -> Option<CFRetained<CTLine>> {
        let font = self.font(size, bold);
        // SAFETY: a font of AppKit is the same object as one of Core Text ("toll-free bridged"), and `font` outlives the dictionary's making.
        let font: &CFType = unsafe { &*Retained::as_ptr(&font).cast() };
        // SAFETY: constants of Core Text; the dictionary holds what they ask for.
        unsafe {
            let how = CFDictionary::<CFString, CFType>::from_slices(
                &[kCTFontAttributeName, kCTForegroundColorFromContextAttributeName],
                &[font, CFBoolean::new(true).as_ref()],
            );
            let text = CFAttributedString::new(None, Some(&CFString::from_str(text)), Some(how.as_opaque()))?;
            Some(CTLine::with_attributed_string(&text))
        }
    }

    fn icon(&mut self, svg: &'static str) -> Option<Retained<NSImage>> {
        let key = svg.as_ptr() as usize;
        if let Some(i) = self.icons.get(&key) {
            return Some(i.clone());
        }
        let text =
            format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 24 24\" width=\"24\" height=\"24\">{}</svg>", svg.replace("currentColor", "#fff"));
        let i = NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(text.as_bytes()))?;
        self.icons.insert(key, i.clone());
        Some(i)
    }

    /// `c` counts from the top left of the whole picture.
    fn item(&mut self, c: &CGContext, item: &Item) -> Option<()> {
        let c = Some(c);
        let fill = |color: Color| {
            let [r, g, b, a] = parts(color);
            CGContext::set_rgb_fill_color(c, r, g, b, a);
        };
        match item {
            Item::Shade { area, stops } => {
                let colors: Vec<f64> = stops.iter().flat_map(|(_, c)| parts(*c)).collect();
                let places: Vec<f64> = stops.iter().map(|(at, _)| (*at).into()).collect();
                // SAFETY: four numbers a stop and one place, as many as told.
                let shade = unsafe { CGGradient::with_color_components(Some(&self.space), colors.as_ptr(), places.as_ptr(), places.len()) }?;
                let at = |y: f32| CGPoint { x: 0.0, y: y.into() };
                CGContext::save_g_state(c);
                CGContext::clip_to_rect(c, rect(*area));
                CGContext::draw_linear_gradient(c, Some(&shade), at(area.y), at(area.y + area.h), CGGradientDrawingOptions::empty());
                CGContext::restore_g_state(c);
            }
            Item::Plate { area, round, color } => {
                fill(*color);
                CGContext::add_path(c, Some(&rounded(*area, *round)));
                CGContext::fill_path(c);
            }
            Item::Ring { area, round, width, color } => {
                // the line lies inside the area
                let i = width / 2.0;
                let [r, g, b, a] = parts(*color);
                CGContext::set_rgb_stroke_color(c, r, g, b, a);
                CGContext::set_line_width(c, (*width).into());
                let inner = Rect { x: area.x + i, y: area.y + i, w: area.w - width, h: area.h - width };
                CGContext::add_path(c, Some(&rounded(inner, round - i)));
                CGContext::stroke_path(c);
            }
            Item::Icon { area, svg, opacity } => {
                let picture = self.icon(svg)?;
                let r = rect(*area);
                let to = NSRect { origin: NSPoint { x: r.origin.x, y: r.origin.y }, size: NSSize { width: r.size.width, height: r.size.height } };
                NSGraphicsContext::saveGraphicsState_class();
                NSGraphicsContext::setCurrentContext(Some(&NSGraphicsContext::graphicsContextWithCGContext_flipped(c?, true)));
                // SAFETY: no hints; an empty source is the whole picture.
                unsafe {
                    let whole = NSRect::ZERO;
                    let (over, by) = (NSCompositingOperation::SourceOver, f64::from(*opacity));
                    picture.drawInRect_fromRect_operation_fraction_respectFlipped_hints(to, whole, over, by, true, None);
                }
                NSGraphicsContext::restoreGraphicsState_class();
            }
            Item::Words { area, text, size, bold, side, color } => {
                let mut line = self.line(text, *size, *bold)?;
                let (room, mut up, mut down) = (f64::from(area.w), 0.0, 0.0);
                // SAFETY: numbers to write to; the sign for "there is more" is a line as well.
                unsafe {
                    if line.typographic_bounds(std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut()) > room {
                        let more = self.line("…", *size, *bold)?;
                        line = line.truncated_line(room, CTLineTruncationType::End, Some(&more))?;
                    }
                    let wide = line.typographic_bounds(&mut up, &mut down, std::ptr::null_mut());
                    let free = match side {
                        Side::Left => 0.0,
                        Side::Middle => (room - wide) / 2.0,
                        Side::Right => room - wide,
                    };
                    fill(*color);
                    // letters stand upright in a picture that counts downwards
                    CGContext::set_text_matrix(c, CGAffineTransform { a: 1.0, b: 0.0, c: 0.0, d: -1.0, tx: 0.0, ty: 0.0 });
                    let base = f64::from(area.y) + (f64::from(area.h) + up - down) / 2.0;
                    CGContext::set_text_position(c, f64::from(area.x) + free, base.round());
                    line.draw(c?);
                }
            }
        }
        Some(())
    }
}

impl Artist for Pen {
    fn width(&mut self, text: &str, size: f32, bold: bool) -> f32 {
        autoreleasepool(|_| {
            let null = std::ptr::null_mut;
            // SAFETY: nothing is written.
            self.line(text, size, bold).map_or(0.0, |l| unsafe { l.typographic_bounds(null(), null(), null()) }.ceil() as f32)
        })
    }

    fn draw(&mut self, sheet: &Sheet, take: &mut dyn FnMut(&Pixels) -> Result<()>) -> Result<()> {
        let (width, height) = sheet.size();
        let row = width * 4;
        let mut paper = std::mem::take(&mut self.paper);
        paper.clear();
        paper.resize(row as usize * height as usize, 0);
        let drawn = autoreleasepool(|_| {
            // SAFETY: `paper` has a row for every line, outlives the context and is not touched until that is gone.
            let c = unsafe { CGBitmapContextCreate(paper.as_mut_ptr().cast(), width as usize, height as usize, 8, row as usize, Some(&self.space), BGRA) };
            let c = c.ok_or_else(|| failed("no memory to draw in"))?;
            CGContext::translate_ctm(Some(&c), 0.0, height.into());
            CGContext::scale_ctm(Some(&c), 1.0, -1.0);
            CGContext::translate_ctm(Some(&c), -f64::from(sheet.at.left), -f64::from(sheet.at.top));
            sheet.items.iter().try_for_each(|i| self.item(&c, i)).ok_or_else(|| failed("a piece could not be drawn"))
        });
        let done = drawn.and_then(|()| take(&Pixels { width, height, row, bytes: &paper }));
        self.paper = paper;
        done
    }
}

// ---- the window

/// The sheets, one above the other. No window yet.
struct Stack {
    /// Counts from the top left, as a picture does.
    root: Retained<CALayer>,
    layers: Vec<(Part, Retained<CALayer>)>,
    space: CFRetained<CGColorSpace>,
    scale: f64,
}

struct Window {
    panel: Retained<NSPanel>,
    stack: Stack,
    unseen: bool,
}

impl Window {
    /// In a pool: nobody else empties one in the helper, and what AppKit puts aside would stay for good.
    fn new(area: Area) -> Result<Window> {
        autoreleasepool(|_| Window::make(area))
    }

    fn make(area: Area) -> Result<Window> {
        let here = main_thread()?;
        application(here);
        let scale = scale_at(area);
        let size = NSSize { width: f64::from(area.width) / scale, height: f64::from(area.height) / scale };
        // AppKit counts from the lower left of the main display
        let base = CGDisplayBounds(CGMainDisplayID()).size.height;
        let origin = NSPoint { x: area.left.into(), y: base - f64::from(area.top) - size.height };
        let style = NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel;
        let panel =
            NSPanel::initWithContentRect_styleMask_backing_defer(NSPanel::alloc(here), NSRect { origin, size }, style, NSBackingStoreType::Buffered, false);
        // SAFETY: the window belongs to this value; AppKit is not to let go of it a second time.
        unsafe { panel.setReleasedWhenClosed(false) };
        panel.setOpaque(false);
        panel.setBackgroundColor(Some(&NSColor::clearColor()));
        panel.setHasShadow(false);
        panel.setIgnoresMouseEvents(true);
        panel.setHidesOnDeactivate(false);
        panel.setLevel(CGShieldingWindowLevel() as isize);
        panel.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::Stationary
                | NSWindowCollectionBehavior::IgnoresCycle,
        );
        let view = panel.contentView().ok_or_else(|| failed("a window without a view"))?;
        // one of the view's own above ours: AppKit may turn that as it likes
        let base = CALayer::layer();
        let stack = Stack::new(size, scale)?;
        base.addSublayer(&stack.root);
        view.setLayer(Some(&base));
        view.setWantsLayer(true);
        Ok(Window { panel, stack, unseen: false })
    }
}

/// Changes without the fading Core Animation adds by itself.
fn at_once(f: impl FnOnce()) {
    CATransaction::begin();
    CATransaction::setDisableActions(true);
    f();
    CATransaction::commit();
}

impl Stack {
    fn new(size: NSSize, scale: f64) -> Result<Stack> {
        let root = CALayer::layer();
        root.setGeometryFlipped(true);
        root.setFrame(CGRect { origin: CGPoint { x: 0.0, y: 0.0 }, size });
        let space = CGColorSpace::new_device_rgb().ok_or_else(|| failed("no colours"))?;
        Ok(Stack { root, layers: Vec::new(), space, scale })
    }

    fn image(&self, p: &Pixels) -> Option<CFRetained<CGImage>> {
        let (w, h, row) = (p.width as usize, p.height as usize, p.row as usize);
        let bytes = p.bytes.get(..row * h).filter(|_| row >= w * 4)?;
        let data = CGDataProvider::with_cf_data(Some(&CFData::from_bytes(bytes)))?;
        // SAFETY: the data has all rows, as just made sure; no other range of values.
        unsafe {
            CGImage::new(
                w,
                h,
                8,
                32,
                row,
                Some(&self.space),
                CGBitmapInfo(BGRA),
                Some(&data),
                std::ptr::null(),
                true,
                CGColorRenderingIntent::RenderingIntentDefault,
            )
        }
    }

    fn put(&mut self, sheet: &Sheet, picture: &Pixels) -> Result<()> {
        autoreleasepool(|_| {
            let image = self.image(picture).filter(|_| (picture.width, picture.height) == sheet.size()).ok_or_else(|| failed("a picture of another size"))?;
            let layer = match self.layers.iter().find(|(p, _)| *p == sheet.part) {
                Some((_, l)) => l.clone(),
                None => {
                    let l = CALayer::layer();
                    at_once(|| if sheet.part == Part::Shade { self.root.insertSublayer_atIndex(&l, 0) } else { self.root.addSublayer(&l) });
                    self.layers.push((sheet.part, l.clone()));
                    l
                }
            };
            let (a, s) = (sheet.at, self.scale);
            let points = |v: f64| v / s;
            let frame = CGRect {
                origin: CGPoint { x: points(a.left.into()), y: points(a.top.into()) },
                size: CGSize { width: points(a.width.into()), height: points(a.height.into()) },
            };
            at_once(|| {
                layer.setFrame(frame);
                // SAFETY: a picture of Core Graphics is what a layer takes.
                unsafe { layer.setContents(Some(&*CFRetained::as_ptr(&image).as_ptr().cast())) };
            });
            Ok(())
        })
    }

    fn remove(&mut self, part: Part) {
        self.layers.retain(|(p, l)| {
            if *p == part {
                at_once(|| l.removeFromSuperlayer());
            }
            *p != part
        });
    }
}

impl Surface for Window {
    fn put(&mut self, sheet: &Sheet, picture: &Pixels) -> Result<()> {
        self.stack.put(sheet, picture)
    }

    fn remove(&mut self, part: Part) {
        self.stack.remove(part);
    }

    fn commit(&mut self) -> Result<()> {
        autoreleasepool(|_| {
            if !self.unseen && !self.panel.isVisible() {
                self.panel.orderFrontRegardless();
            }
            CATransaction::flush();
        });
        Ok(())
    }

    /// Here the window goes: one that lies over a game keeps macOS from showing the game's picture directly, even when it is empty.
    fn clear(&mut self) -> Result<()> {
        autoreleasepool(|_| {
            self.panel.orderOut(None);
            at_once(|| self.stack.layers.iter().for_each(|(_, l)| l.removeFromSuperlayer()));
            self.stack.layers.clear();
            CATransaction::flush();
        });
        Ok(())
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        let _ = self.clear();
        autoreleasepool(|_| self.panel.close());
    }
}

// ---- keys

type Ref = *mut c_void;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct KeyId {
    signature: u32,
    id: u32,
}

#[repr(C)]
struct EventKind {
    class: u32,
    kind: u32,
}

#[link(name = "Carbon", kind = "framework")]
extern "C" {
    fn GetApplicationEventTarget() -> Ref;
    fn InstallEventHandler(target: Ref, call: extern "C" fn(Ref, Ref, Ref) -> i32, n: usize, kinds: *const EventKind, with: Ref, out: *mut Ref) -> i32;
    fn RemoveEventHandler(handler: Ref) -> i32;
    fn RegisterEventHotKey(code: u32, held: u32, id: KeyId, target: Ref, options: u32, out: *mut Ref) -> i32;
    fn UnregisterEventHotKey(key: Ref) -> i32;
    fn GetEventParameter(event: Ref, name: u32, kind: u32, real: *mut u32, size: usize, wrote: *mut usize, out: *mut c_void) -> i32;
}

const fn four(s: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*s)
}

const OURS: u32 = four(b"HexO");
const SHIFT: u32 = 0x200;
const CONTROL: u32 = 0x1000;
/// The number of the key on the keyboard, what is held with it, and what it means.
const CALL: (u32, u32, Key) = (0x04, CONTROL | SHIFT, Key::Call);
const STEER: [(u32, u32, Key); 7] =
    [(0x7B, 0, Key::Left), (0x7C, 0, Key::Right), (0x7E, 0, Key::Up), (0x7D, 0, Key::Down), (0x24, 0, Key::Yes), (0x35, 0, Key::No), (0x30, SHIFT, Key::Aside)];

/// Pressed since the last look.
static PRESSED: Mutex<Vec<Key>> = Mutex::new(Vec::new());

extern "C" fn pressed(_: Ref, event: Ref, _: Ref) -> i32 {
    let mut id = KeyId::default();
    // SAFETY: Carbon calls this with an event that lives until it returns; there is room for what is asked.
    let e = unsafe {
        let (name, kind) = (four(b"----"), four(b"hkid"));
        GetEventParameter(event, name, kind, std::ptr::null_mut(), size_of::<KeyId>(), std::ptr::null_mut(), (&raw mut id).cast())
    };
    if e == 0 && id.signature == OURS {
        let key = if id.id == 0 { Some(CALL.2) } else { STEER.get(id.id as usize - 1).map(|k| k.2) };
        PRESSED.lock().unwrap_or_else(PoisonError::into_inner).extend(key);
    }
    0
}

/// A key that another program has already is refused, then it stays that program's.
fn register(id: u32, (code, held, _): (u32, u32, Key)) -> Option<Ref> {
    let mut key = std::ptr::null_mut();
    // SAFETY: a plain call with room for the answer.
    let e = unsafe { RegisterEventHotKey(code, held, KeyId { signature: OURS, id }, GetApplicationEventTarget(), 0, &mut key) };
    (e == 0 && !key.is_null()).then_some(key)
}

/// Lets go of keys that [`register`] gave.
fn release(keys: &mut Vec<Ref>) {
    for k in keys.drain(..) {
        // SAFETY: registered once and given back once.
        unsafe { UnregisterEventHotKey(k) };
    }
}

struct HotKeys {
    app: Retained<NSApplication>,
    handler: Ref,
    call: Vec<Ref>,
    steer: Vec<Ref>,
    _here: PhantomData<*const ()>,
}

impl HotKeys {
    fn new(call: bool) -> Result<HotKeys> {
        autoreleasepool(|_| HotKeys::make(call))
    }

    fn make(call: bool) -> Result<HotKeys> {
        let app = application(main_thread()?);
        app.finishLaunching();
        let (mut handler, kinds) = (std::ptr::null_mut(), [EventKind { class: four(b"keyb"), kind: 5 }]);
        // SAFETY: a function that stays for good, one kind of event, room for the answer.
        let e = unsafe { InstallEventHandler(GetApplicationEventTarget(), pressed, kinds.len(), kinds.as_ptr(), std::ptr::null_mut(), &mut handler) };
        if e != 0 {
            return Err(failed("no hot keys"));
        }
        let call = if call { register(0, CALL).into_iter().collect() } else { Vec::new() };
        Ok(HotKeys { app, handler, call, steer: Vec::new(), _here: PhantomData })
    }

    fn next(&self, until: &NSDate, take: bool) -> Option<Retained<NSEvent>> {
        // SAFETY: a constant of Foundation.
        let mode = unsafe { NSDefaultRunLoopMode };
        self.app.nextEventMatchingMask_untilDate_inMode_dequeue(NSEventMask::Any, Some(until), mode, take)
    }
}

impl Keys for HotKeys {
    fn steer(&mut self, on: bool) {
        if on && self.steer.is_empty() {
            self.steer = STEER.iter().enumerate().filter_map(|(i, k)| register(i as u32 + 1, *k)).collect();
        } else if !on {
            release(&mut self.steer);
        }
    }

    fn take(&mut self) -> Vec<Key> {
        autoreleasepool(|_| {
            let now = NSDate::distantPast();
            while let Some(e) = self.next(&now, true) {
                self.app.sendEvent(&e);
            }
        });
        std::mem::take(&mut PRESSED.lock().unwrap_or_else(PoisonError::into_inner))
    }

    fn wait(&mut self, at_most: Option<Duration>) {
        autoreleasepool(|_| {
            let until = at_most.map_or_else(NSDate::distantFuture, |t| NSDate::dateWithTimeIntervalSinceNow(t.as_secs_f64()));
            // only looked at: `take` serves it
            self.next(&until, false);
        });
    }

    fn bell(&self) -> Bell {
        let app = Retained::as_ptr(&self.app) as usize;
        Bell::new(move || {
            autoreleasepool(|_| {
                let (kind, held) = (NSEventType::ApplicationDefined, NSEventModifierFlags::empty());
                let e = NSEvent::otherEventWithType_location_modifierFlags_timestamp_windowNumber_context_subtype_data1_data2(
                    kind,
                    NSPoint::ZERO,
                    held,
                    0.0,
                    0,
                    None,
                    0,
                    0,
                    0,
                );
                if let Some(e) = e {
                    // SAFETY: the one application object of a process is never let go; Apple allows this call from any thread.
                    unsafe {
                        let app = app as *const NSApplication;
                        let _: () = msg_send![app, postEvent: &*e, atStart: false];
                    }
                }
            });
        })
    }
}

impl Drop for HotKeys {
    fn drop(&mut self) {
        release(&mut self.steer);
        release(&mut self.call);
        // SAFETY: installed by this value and removed once.
        unsafe { RemoveEventHandler(self.handler) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sheet((width, height): (u32, u32), items: Vec<Item>) -> Sheet {
        Sheet { part: Part::Panel, at: Area { left: 0, top: 0, width, height }, columns: None, items }
    }
    fn pixels(s: &Sheet) -> Vec<[u8; 4]> {
        let mut out = Vec::new();
        let mut take = |p: &Pixels| {
            assert_eq!((p.width, p.height), s.size());
            out = p.bytes.as_chunks::<4>().0.to_vec();
            Ok(())
        };
        MacOverlay.artist().unwrap().draw(s, &mut take).unwrap();
        out
    }

    #[test]
    fn draws_into_memory_without_a_window() {
        let area = Rect { x: 0.0, y: 0.0, w: 8.0, h: 4.0 };
        let seen = pixels(&sheet((16, 8), vec![Item::Plate { area, round: 0.0, color: [255, 128, 0, 128] }]));
        // blue, green, red, opacity, multiplied; the upper left and nothing else
        assert!(seen[0].iter().zip([0u8, 64, 128, 128]).all(|(a, b)| a.abs_diff(b) <= 1), "{:?}", seen[0]);
        assert_eq!((seen[12], seen[7 * 16]), ([0; 4], [0; 4]));
        let mut a = MacOverlay.artist().unwrap();
        let (short, long) = (a.width("Hex", 30.0, false), a.width("Hex Hex", 30.0, false));
        assert!(short > 20.0 && long > 2.0 * short, "{short} {long}");
        assert!(a.width("Друзья", 30.0, true) > a.width("Друзья", 30.0, false));
        assert_eq!(a.width("111", 30.0, false), a.width("888", 30.0, false), "figures of one width");
    }

    fn everything() -> Vec<Item> {
        let area = Rect { x: 10.0, y: 10.0, w: 40.0, h: 40.0 };
        vec![
            Item::Shade { area: Rect { x: 0.0, y: 0.0, w: 64.0, h: 64.0 }, stops: vec![(0.0, [0; 4]), (1.0, [0, 0, 0, 255])] },
            // only its upper half: a picture on its head is told
            Item::Icon { area, svg: "<path d=\"M2 2h20v9H2z\" fill=\"currentColor\"/>", opacity: 1.0 },
            Item::Ring { area, round: 4.0, width: 2.0, color: [255; 4] },
            Item::Words { area, text: "友達 é ☺ much too long".into(), size: 12.0, bold: false, side: Side::Right, color: [255; 4] },
        ]
    }

    #[test]
    fn a_sheet_is_a_piece_of_the_same_picture() {
        let whole = pixels(&sheet((64, 64), everything()));
        assert_eq!(whole[20 * 64 + 20], [255; 4], "the icon is drawn, and white");
        assert!(whole[44 * 64 + 20][0] < 40, "and stands on its feet");
        let part = Sheet { at: Area { left: 8, top: 5, width: 40, height: 50 }, ..sheet((0, 0), everything()) };
        for (i, p) in pixels(&part).into_iter().enumerate() {
            let (x, y) = (i % 40 + 8, i / 40 + 5);
            assert!(p.iter().zip(whole[y * 64 + x]).all(|(a, b)| a.abs_diff(b) <= 2), "{x} {y}");
        }
    }

    #[test]
    fn a_sheet_hangs_where_it_belongs() {
        // a screen of 40 by 20 points, two pixels each
        let mut s = Stack::new(NSSize { width: 40.0, height: 20.0 }, 2.0).unwrap();
        let mut hang = |part, at: Area, color| {
            let (w, h) = (at.width as f32, at.height as f32 / 2.0);
            // its upper half only
            let area = Rect { x: at.left as f32, y: at.top as f32, w, h };
            let sheet = Sheet { part, at, columns: None, items: vec![Item::Plate { area, round: 0.0, color }] };
            Pen::new().unwrap().draw(&sheet, &mut |p| s.put(&sheet, p)).unwrap();
        };
        hang(Part::Clock, Area { left: 60, top: 4, width: 16, height: 8 }, [255, 0, 0, 255]);
        hang(Part::Shade, Area { left: 0, top: 0, width: 80, height: 40 }, [0, 0, 255, 255]);
        let mut seen = vec![0u8; 40 * 20 * 4];
        // SAFETY: a row for every line; the memory outlives the context.
        let c = unsafe { CGBitmapContextCreate(seen.as_mut_ptr().cast(), 40, 20, 8, 160, Some(&s.space), BGRA) }.unwrap();
        // as a window does: its layers count upwards
        let base = CALayer::layer();
        base.setFrame(s.root.frame());
        base.addSublayer(&s.root);
        base.renderInContext(&c);
        drop(c);
        let at = |x: usize, y: usize| seen.as_chunks::<4>().0[y * 40 + x];
        assert_eq!((at(5, 5), at(5, 15)), ([255, 0, 0, 255], [0; 4]), "the shade fills the upper half");
        assert_eq!((at(34, 2), at(34, 5)), ([0, 0, 255, 255], [255, 0, 0, 255]), "the clock lies above it, on its feet");
        s.remove(Part::Clock);
        assert_eq!(s.layers.len(), 1);
    }

    #[test]
    fn a_window_and_keys_want_the_main_thread() {
        // tests run on threads of their own
        assert!(MacOverlay.keys(true).is_err() && MacOverlay.open(Area::default(), false).is_err());
    }

    #[test]
    fn a_window_belongs_to_the_display_that_shows_most_of_it() {
        let main = screen_of(None);
        assert_eq!(screen_of(Some([-9e6, -9e6, 10.0, 10.0])), main);
        assert_eq!((main.left, main.top), (0, 0));
    }
}
