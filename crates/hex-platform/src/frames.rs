//! When a game shows its frames, told by the system and never by the game: no handle to it, nothing inside it, no driver of ours.
//!
//! On Windows these are the events graphics programs send for diagnosis ("Event Tracing for Windows"). A [`FrameReader`] is meant for a
//! small process of its own (`hex-play`) that ends with the game. What the events look like is read by [`Decoder`], which knows no
//! system call, so it is tested with bytes. PresentMon and Stuttometer showed that games can be measured this way; no code of either is used.

use crate::caps::Support;
use crate::error::{Capability, PlatformError, Result};
use std::collections::HashMap;

/// Whether this account may read such events.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameAccess {
    Given,
    /// The account may, but only what is started after the next sign-in to the system knows that.
    AfterSignIn,
    Missing,
}

/// Which part of the system told.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FrameApi {
    Dxgi,
    DxgiPlanes,
    D3d9,
    Kernel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameEvent {
    /// `at`: microseconds of [`FrameReader::now`]. `chain` tells the pictures of one process apart.
    Shown { at: u64, pid: u32, api: FrameApi, chain: u64 },
    /// The program says that it shows frames drawn in between the real ones.
    Generated { pid: u32 },
}

/// How a reading ended.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FrameEnd {
    /// What came at the very end.
    pub events: Vec<FrameEvent>,
    /// The system had to throw events away.
    pub lost: bool,
    /// Somebody else ended the reading before.
    pub broken: bool,
}

pub trait FrameSource: Send + Sync {
    fn support(&self) -> Support;
    fn access(&self) -> FrameAccess;
    /// Starts reading; one reading at a time on a computer, an older one ends. Lowers the priority of the calling process.
    fn open(&self) -> Result<Box<dyn FrameReader>>;
    /// The account this process runs as, in the words of the system; None: it needs no right, or there is none to give.
    fn account(&self) -> Option<String>;
    /// Lets an account read such events, or no longer. Every program of that account can then do it. Needs administrator rights, and
    /// holds from the next sign-in on.
    fn allow(&self, account: &str, on: bool) -> Result<()>;
    /// Ends a reading that a crashed process left behind. Nothing there is fine.
    fn clear(&self) -> Result<()>;
}

pub trait FrameReader: Send {
    /// Microseconds of a steady clock, the one the events are stamped with.
    fn now(&self) -> u64;
    /// Which of these processes owns the window in front.
    fn front(&self, of: &[u32]) -> Option<u32>;
    /// Only frames of these processes are told from now on.
    fn watch(&mut self, pids: &[u32]) -> Result<()>;
    /// Asks the system core as well: Vulkan and OpenGL games are seen there only.
    fn widen(&mut self) -> Result<()>;
    /// What came since the last call.
    fn take(&mut self) -> Vec<FrameEvent>;
    fn finish(self: Box<Self>) -> FrameEnd;
}

impl FrameSource for crate::unsupported::Unsupported {
    fn support(&self) -> Support {
        Support::Unsupported(self.0)
    }
    fn access(&self) -> FrameAccess {
        FrameAccess::Missing
    }
    fn open(&self) -> Result<Box<dyn FrameReader>> {
        Err(PlatformError::unsupported(Capability::Frames, self.0))
    }
    fn account(&self) -> Option<String> {
        None
    }
    fn allow(&self, _account: &str, _on: bool) -> Result<()> {
        Err(PlatformError::unsupported(Capability::Frames, self.0))
    }
    fn clear(&self) -> Result<()> {
        Err(PlatformError::unsupported(Capability::Frames, self.0))
    }
}

/// Who sent an event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Provider {
    Dxgi,
    D3d9,
    DxgKrnl,
    /// `Intel-PresentMon`: programs that draw frames in between name them there.
    FrameTypes,
}

/// An event as it comes.
#[derive(Debug, Clone, Copy)]
pub struct RawEvent<'a> {
    pub provider: Provider,
    pub id: u16,
    /// A 32-bit program: its pointers are four bytes long.
    pub narrow: bool,
    pub at: u64,
    pub pid: u32,
    pub tid: u32,
    pub data: &'a [u8],
}

pub mod ids {
    pub const DXGI_START: u16 = 42;
    pub const DXGI_STOP: u16 = 43;
    pub const PLANES_START: u16 = 55;
    pub const PLANES_STOP: u16 = 56;
    pub const D3D9_START: u16 = 1;
    pub const D3D9_STOP: u16 = 2;
    pub const KERNEL_PRESENT: u16 = 184;
    pub const PRESENT_TYPE: u16 = 1;
    pub const FLIP_TYPE: u16 = 2;
}

/// Turns events into frames. A frame counts from the moment the program hands it over, and only when the system took it.
#[derive(Default)]
pub struct Decoder {
    /// Frames being handed over: thread and way -> since when, which picture.
    open: HashMap<(u32, FrameApi), (u64, u64)>,
}

impl Decoder {
    /// Threads that hand over a frame at the same moment; more are leftovers of events that got lost.
    const MOST: usize = 256;

    pub fn read(&mut self, e: &RawEvent) -> Option<FrameEvent> {
        use ids::*;
        use FrameApi::*;
        match (e.provider, e.id) {
            (Provider::Dxgi, DXGI_START) => self.start(e, Dxgi),
            (Provider::Dxgi, PLANES_START) => self.start(e, DxgiPlanes),
            (Provider::D3d9, D3D9_START) => self.start(e, D3d9),
            (Provider::Dxgi, DXGI_STOP) => return self.stop(e, Dxgi),
            (Provider::Dxgi, PLANES_STOP) => return self.stop(e, DxgiPlanes),
            (Provider::D3d9, D3D9_STOP) => return self.stop(e, D3d9),
            (Provider::DxgKrnl, KERNEL_PRESENT) => {
                // hContext u32, hWindow (always a long pointer), VidPnSourceId, FlipInterval, Flags, ReturnStatus
                let (window, status) = (long(e.data, 4)?, word(e.data, 24)?);
                return ((status as i32) >= 0).then_some(FrameEvent::Shown { at: e.at, pid: e.pid, api: Kernel, chain: window });
            }
            (Provider::FrameTypes, PRESENT_TYPE | FLIP_TYPE) => {
                let kind = *e.data.get(if e.id == PRESENT_TYPE { 4 } else { 16 })?;
                // XeSS, AMD Fluid Motion Frames, FSR; 0 to 2 are ordinary and repeated frames
                return matches!(kind, 50 | 100 | 101).then_some(FrameEvent::Generated { pid: e.pid });
            }
            _ => {}
        }
        None
    }

    fn start(&mut self, e: &RawEvent, api: FrameApi) {
        /// `DXGI_PRESENT_TEST`: asks whether it would work and shows nothing.
        const TEST: u32 = 1;
        self.open.remove(&(e.tid, api));
        let size = if e.narrow { 4 } else { 8 };
        let chain = if e.narrow { word(e.data, 0).map(u64::from) } else { long(e.data, 0) };
        let (Some(chain), Some(flags)) = (chain, word(e.data, size)) else { return };
        if api != FrameApi::D3d9 && flags & TEST != 0 {
            return;
        }
        if self.open.len() >= Self::MOST {
            self.open.clear();
        }
        self.open.insert((e.tid, api), (e.at, chain));
    }

    fn stop(&mut self, e: &RawEvent, api: FrameApi) -> Option<FrameEvent> {
        /// The window is covered or minimised: no error, but nothing was shown.
        const OCCLUDED: [u32; 2] = [0x087A_0001, 0x0876_0878];
        let (at, chain) = self.open.remove(&(e.tid, api))?;
        let result = word(e.data, 0)?;
        ((result as i32) >= 0 && !OCCLUDED.contains(&result)).then_some(FrameEvent::Shown { at, pid: e.pid, api, chain })
    }
}

fn word(d: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(d.get(at..at + 4)?.try_into().ok()?))
}
fn long(d: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(d.get(at..at + 8)?.try_into().ok()?))
}

/// A system for tests: what is put into it comes out of its reader.
#[derive(Clone, Default)]
pub struct FakeFrames(std::sync::Arc<std::sync::Mutex<FakeState>>);

#[derive(Default)]
pub struct FakeState {
    pub now: u64,
    pub front: Option<u32>,
    pub events: Vec<FrameEvent>,
    pub end: FrameEnd,
    pub watched: Vec<Vec<u32>>,
    pub wide: bool,
    /// Readings that run.
    pub open: usize,
    pub refuse: bool,
    /// Called at every look at the clock, so that time passes.
    pub tick: Option<fn(&mut FakeState)>,
}

impl FakeFrames {
    pub fn state(&self) -> std::sync::MutexGuard<'_, FakeState> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl FrameSource for FakeFrames {
    fn support(&self) -> Support {
        Support::Full
    }
    fn access(&self) -> FrameAccess {
        if self.state().refuse {
            FrameAccess::Missing
        } else {
            FrameAccess::Given
        }
    }
    fn open(&self) -> Result<Box<dyn FrameReader>> {
        if self.state().refuse {
            return Err(PlatformError::Other("refused".into()));
        }
        self.state().open += 1;
        Ok(Box::new(self.clone()))
    }
    fn account(&self) -> Option<String> {
        Some("me".into())
    }
    fn allow(&self, _account: &str, on: bool) -> Result<()> {
        self.state().refuse = !on;
        Ok(())
    }
    fn clear(&self) -> Result<()> {
        self.state().open = 0;
        Ok(())
    }
}

impl FrameReader for FakeFrames {
    fn now(&self) -> u64 {
        let mut s = self.state();
        if let Some(tick) = s.tick {
            tick(&mut s);
        }
        s.now
    }
    fn front(&self, of: &[u32]) -> Option<u32> {
        self.state().front.filter(|p| of.contains(p))
    }
    fn watch(&mut self, pids: &[u32]) -> Result<()> {
        self.state().watched.push(pids.to_vec());
        Ok(())
    }
    fn widen(&mut self) -> Result<()> {
        self.state().wide = true;
        Ok(())
    }
    fn take(&mut self) -> Vec<FrameEvent> {
        std::mem::take(&mut self.state().events)
    }
    fn finish(self: Box<Self>) -> FrameEnd {
        let mut s = self.state();
        s.open -= 1;
        std::mem::take(&mut s.end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(provider: Provider, id: u16, at: u64, tid: u32, data: &[u8]) -> RawEvent<'_> {
        RawEvent { provider, id, narrow: false, at, pid: 7, tid, data }
    }
    fn start(chain: u64, flags: u32) -> Vec<u8> {
        // pIDXGISwapChain, Flags, SyncInterval, DirtyRects, ScrollRects
        [&chain.to_le_bytes()[..], &flags.to_le_bytes(), &1u32.to_le_bytes(), &[0; 8]].concat()
    }
    const OK: [u8; 4] = [0; 4];

    #[test]
    fn a_frame_is_a_start_and_a_stop_of_one_thread() {
        let mut d = Decoder::default();
        let (a, b) = (start(0x1000, 0), start(0x2000, 0));
        assert_eq!(d.read(&raw(Provider::Dxgi, 42, 100, 1, &a)), None);
        assert_eq!(d.read(&raw(Provider::Dxgi, 42, 105, 2, &b)), None);
        // the same thread goes through the other way inside of the first one
        assert_eq!(d.read(&raw(Provider::Dxgi, 55, 106, 1, &a)), None);
        let shown = |at, api, chain| Some(FrameEvent::Shown { at, pid: 7, api, chain });
        assert_eq!(d.read(&raw(Provider::Dxgi, 56, 107, 1, &OK)), shown(106, FrameApi::DxgiPlanes, 0x1000));
        assert_eq!(d.read(&raw(Provider::Dxgi, 43, 110, 1, &OK)), shown(100, FrameApi::Dxgi, 0x1000));
        assert_eq!(d.read(&raw(Provider::Dxgi, 43, 111, 2, &OK)), shown(105, FrameApi::Dxgi, 0x2000));
        assert_eq!(d.read(&raw(Provider::Dxgi, 43, 112, 2, &OK)), None, "its start was lost");
        assert_eq!(d.read(&raw(Provider::D3d9, 1, 120, 1, &a)), None);
        assert_eq!(d.read(&raw(Provider::D3d9, 2, 121, 1, &OK)), shown(120, FrameApi::D3d9, 0x1000));
    }

    #[test]
    fn what_was_not_shown_is_no_frame() {
        let mut d = Decoder::default();
        for (flags, result) in [(1, 0), (0, 0x887A_000A_u32), (0, 0x887A_0005), (0, 0x087A_0001)] {
            d.read(&raw(Provider::Dxgi, 42, 1, 1, &start(5, flags)));
            assert_eq!(d.read(&raw(Provider::Dxgi, 43, 2, 1, &result.to_le_bytes())), None, "{flags} {result:x}");
        }
    }

    #[test]
    fn a_32_bit_game_has_short_pointers() {
        let data = [&0x1234_5678u32.to_le_bytes()[..], &0u32.to_le_bytes(), &1u32.to_le_bytes()].concat();
        let mut d = Decoder::default();
        d.read(&RawEvent { narrow: true, ..raw(Provider::Dxgi, 42, 9, 1, &data) });
        let e = d.read(&RawEvent { narrow: true, ..raw(Provider::Dxgi, 43, 10, 1, &OK) });
        assert_eq!(e, Some(FrameEvent::Shown { at: 9, pid: 7, api: FrameApi::Dxgi, chain: 0x1234_5678 }));
    }

    #[test]
    fn the_core_and_the_named_frames() {
        let mut data = vec![0u8; 44];
        data[4..12].copy_from_slice(&0xABCDu64.to_le_bytes());
        let mut d = Decoder::default();
        assert_eq!(d.read(&raw(Provider::DxgKrnl, 184, 3, 1, &data)), Some(FrameEvent::Shown { at: 3, pid: 7, api: FrameApi::Kernel, chain: 0xABCD }));
        data[24..28].copy_from_slice(&0xC01E_0001u32.to_le_bytes());
        assert_eq!(d.read(&raw(Provider::DxgKrnl, 184, 3, 1, &data)), None, "refused");
        for (kind, made) in [(0u8, false), (1, false), (2, false), (50, true), (100, true), (101, true)] {
            let e = d.read(&raw(Provider::FrameTypes, 1, 3, 1, &[1, 0, 0, 0, kind]));
            assert_eq!(e, made.then_some(FrameEvent::Generated { pid: 7 }));
        }
    }

    #[test]
    fn short_and_strange_data_is_no_frame_and_no_crash() {
        let mut d = Decoder::default();
        for p in [Provider::Dxgi, Provider::D3d9, Provider::DxgKrnl, Provider::FrameTypes] {
            for id in [0, 1, 2, 42, 43, 55, 56, 184, u16::MAX] {
                for n in 0..28 {
                    d.read(&raw(p, id, 1, 1, &vec![0xFF; n]));
                }
            }
        }
        for tid in 0..5000 {
            d.read(&raw(Provider::Dxgi, 42, 1, tid, &start(1, 0)));
        }
        assert!(d.open.len() <= Decoder::MOST);
    }
}
