//! Plays the sounds on a thread of its own through WASAPI. Nothing here can delay or stop the setup: no device, a device that goes
//! away, a sound that is not computed yet: then it is simply quiet.

use crate::show::Sound;
use crate::synth::{self, Frame, RATE};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};
use windows::core::{Interface, Result, GUID, HSTRING, PCWSTR};
use windows::Win32::Media::Audio::{
    eConsole, eRender, IAudioClient, IAudioRenderClient, IMMDeviceEnumerator, MMDeviceEnumerator, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
    AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, WAVEFORMATEX,
};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED};

enum Order {
    Play(Sound, Instant),
    Mute(bool),
    Fade,
    Set(usize),
}

type Bank = Arc<HashMap<Sound, OnceLock<Arc<Vec<Frame>>>>>;

pub struct Player {
    to: Sender<Order>,
    /// How many foreign sets of sounds were found (preview).
    pub sets: usize,
}

impl Player {
    pub fn new(folder: Option<PathBuf>) -> Self {
        let bank: Bank = Arc::new(synth::ALL.into_iter().map(|s| (s, OnceLock::new())).collect());
        let fill = bank.clone();
        // the opening is first in the list: it is needed at once
        std::thread::spawn(move || {
            for s in synth::ALL {
                let _ = fill[&s].set(Arc::new(synth::render(s)));
            }
        });
        let others: Vec<HashMap<&'static str, Arc<Vec<Frame>>>> = folder.map(|f| foreign(&f)).unwrap_or_default();
        let sets = others.len();
        let (to, from) = channel();
        std::thread::spawn(move || run(&bank, &others, &from));
        Player { to, sets }
    }

    pub fn play(&self, s: Sound) {
        let _ = self.to.send(Order::Play(s, Instant::now()));
    }
    pub fn mute(&self, m: bool) {
        let _ = self.to.send(Order::Mute(m));
    }
    pub fn fade(&self) {
        let _ = self.to.send(Order::Fade);
    }
    /// 0: our own sounds, then the sets from the folder.
    pub fn set(&self, n: usize) {
        let _ = self.to.send(Order::Set(n));
    }
}

struct Out {
    client: IAudioClient,
    render: IAudioRenderClient,
    size: u32,
}

fn open() -> Result<Out> {
    // SAFETY: COM is initialised on this thread; the format is a live local.
    unsafe {
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let client: IAudioClient = all.GetDefaultAudioEndpoint(eRender, eConsole)?.Activate(CLSCTX_ALL, None)?;
        let f = WAVEFORMATEX {
            wFormatTag: 3,
            nChannels: 2,
            nSamplesPerSec: RATE as u32,
            nAvgBytesPerSec: RATE as u32 * 8,
            nBlockAlign: 8,
            wBitsPerSample: 32,
            cbSize: 0,
        };
        client.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, 800_000, 0, &f, None)?;
        let (render, size) = (client.GetService()?, client.GetBufferSize()?);
        client.Start()?;
        Ok(Out { client, render, size })
    }
}

/// What is sounding now. Apart from the device, so it can be tested.
#[derive(Default)]
pub struct Mixer {
    voices: Vec<(Arc<Vec<Frame>>, usize)>,
    gain: f32,
    goal: f32,
}

impl Mixer {
    pub fn new() -> Self {
        Mixer { voices: vec![], gain: 1.0, goal: 1.0 }
    }

    pub fn add(&mut self, v: Arc<Vec<Frame>>, late: Duration) {
        // a sound that comes late joins where it should be by now, so picture and sound stay together
        let at = (late.as_secs_f32() * RATE as f32) as usize;
        if at < v.len() && self.voices.len() < 24 {
            self.voices.push((v, at));
        }
    }

    pub fn busy(&self) -> bool {
        !self.voices.is_empty()
    }

    pub fn mix(&mut self, out: &mut [Frame]) {
        for f in out.iter_mut() {
            self.gain += (self.goal - self.gain).clamp(-1.0 / (0.35 * RATE as f32), 1.0 / (0.02 * RATE as f32));
            let mut s = [0.0f32; 2];
            for (v, at) in &mut self.voices {
                if let Some(x) = v.get(*at) {
                    s[0] += x[0];
                    s[1] += x[1];
                }
                *at += 1;
            }
            // several sounds at once stay far from the ceiling, and if not, they bend instead of breaking
            *f = s.map(|x| (x * self.gain * 1.25).tanh() * 0.8);
        }
        self.voices.retain(|(v, at)| *at < v.len());
        if self.goal == 0.0 && self.gain <= 0.0 {
            self.voices.clear();
        }
    }
}

fn run(bank: &Bank, others: &[HashMap<&'static str, Arc<Vec<Frame>>>], from: &Receiver<Order>) {
    // SAFETY: no pointers.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let mut mix = Mixer::new();
    let mut out: Option<Out> = None;
    let mut waiting: Vec<(Sound, Instant)> = vec![];
    let mut set = 0usize;
    let mut quiet_since = Instant::now();
    loop {
        let idle = !mix.busy() && waiting.is_empty();
        if idle && out.is_some() && quiet_since.elapsed() > Duration::from_millis(700) {
            // SAFETY: a live client. The device may sleep again.
            unsafe {
                let _ = out.take().unwrap().client.Stop();
            }
        }
        let next = from.recv_timeout(if idle && out.is_none() { Duration::from_secs(3600) } else { Duration::from_millis(8) });
        match next {
            Ok(Order::Play(s, at)) => {
                mix.goal = 1.0;
                waiting.push((s, at));
            }
            Ok(Order::Mute(m)) => mix.goal = if m { 0.0 } else { 1.0 },
            Ok(Order::Fade) => mix.goal = 0.0,
            Ok(Order::Set(n)) => set = n,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return,
            Err(_) => {}
        }
        waiting.retain(|(s, at)| {
            let v = match set.checked_sub(1).and_then(|i| others.get(i)) {
                Some(o) => o.get(synth::name(*s)).cloned(),
                None => match bank[s].get() {
                    Some(v) => Some(v.clone()),
                    None => return at.elapsed() < Duration::from_secs(2),
                },
            };
            if let Some(v) = v {
                if out.is_none() {
                    out = open().ok();
                }
                if out.is_some() {
                    mix.add(v, at.elapsed());
                }
            }
            false
        });
        if mix.busy() {
            quiet_since = Instant::now();
        }
        if let Some(o) = &out {
            if feed(o, &mut mix).is_err() {
                // unplugged or changed: the next sound looks for the new device
                out = None;
                mix.voices.clear();
            }
        }
    }
}

fn feed(o: &Out, mix: &mut Mixer) -> Result<()> {
    // SAFETY: WASAPI gives a buffer of exactly `n` frames of the format asked for: two 32-bit floats each.
    unsafe {
        let n = o.size - o.client.GetCurrentPadding()?;
        if n > 0 {
            let p = o.render.GetBuffer(n)?;
            mix.mix(std::slice::from_raw_parts_mut(p.cast::<Frame>(), n as usize));
            o.render.ReleaseBuffer(n, 0)?;
        }
        Ok(())
    }
}

/// Sets of sounds in a folder: `opening.wav`, or `opening-1.mp3`, `opening-2.mp3` and so on for several sets.
fn foreign(dir: &Path) -> Vec<HashMap<&'static str, Arc<Vec<Frame>>>> {
    let names = ["opening", "focus", "press", "milestone", "finish", "error"];
    let load = |stem: String| ["wav", "ogg", "mp3", "flac"].iter().map(|e| dir.join(format!("{stem}.{e}"))).find(|p| p.is_file()).and_then(|p| decode(&p));
    let mut sets = vec![];
    for n in 0..9 {
        let set: HashMap<_, _> = names.iter().filter_map(|&s| Some((s, Arc::new(load(if n == 0 { s.to_string() } else { format!("{s}-{n}") })?)))).collect();
        if !set.is_empty() {
            sets.push(set);
        }
    }
    sets
}

/// Reads a file with Media Foundation. It is loaded by hand: some editions of Windows come without it, and only the preview needs it.
fn decode(path: &Path) -> Option<Vec<Frame>> {
    use windows::Win32::Media::MediaFoundation::{
        IMFAttributes, IMFMediaType, IMFSourceReader, MFAudioFormat_Float, MFMediaType_Audio, MF_MT_AUDIO_NUM_CHANNELS, MF_MT_AUDIO_SAMPLES_PER_SECOND,
        MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE, MF_SOURCE_READER_FIRST_AUDIO_STREAM,
    };
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
    type Startup = unsafe extern "system" fn(u32, u32) -> windows::core::HRESULT;
    type NewType = unsafe extern "system" fn(*mut Option<IMFMediaType>) -> windows::core::HRESULT;
    type Open = unsafe extern "system" fn(PCWSTR, Option<std::mem::ManuallyDrop<IMFAttributes>>, *mut Option<IMFSourceReader>) -> windows::core::HRESULT;
    const VERSION: u32 = 0x0002_0070;
    // SAFETY: the three functions have exactly these signatures (mfapi.h, mfreadwrite.h); buffers are read inside the length they report.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let plat = LoadLibraryExW(windows::core::w!("mfplat.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        let rw = LoadLibraryExW(windows::core::w!("mfreadwrite.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        let startup: Startup = std::mem::transmute(GetProcAddress(plat, windows::core::s!("MFStartup"))?);
        let new_type: NewType = std::mem::transmute(GetProcAddress(plat, windows::core::s!("MFCreateMediaType"))?);
        let open: Open = std::mem::transmute(GetProcAddress(rw, windows::core::s!("MFCreateSourceReaderFromURL"))?);
        startup(VERSION, 1).ok().ok()?;
        let mut r = None;
        open(PCWSTR(HSTRING::from(path).as_ptr()), None, &mut r).ok().ok()?;
        let (r, mut t) = (r?, None);
        new_type(&mut t).ok().ok()?;
        let t = t?;
        let guid = |k: &GUID, v: &GUID| t.SetGUID(k, v);
        guid(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio).ok()?;
        guid(&MF_MT_SUBTYPE, &MFAudioFormat_Float).ok()?;
        t.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2).ok()?;
        t.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, RATE as u32).ok()?;
        let stream = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;
        r.SetCurrentMediaType(stream, None, &t.cast::<IMFMediaType>().ok()?).ok()?;
        let mut out = vec![];
        loop {
            let (mut flags, mut s) = (0, None);
            r.ReadSample(stream, 0, None, Some(&mut flags), None, Some(&mut s)).ok()?;
            if let Some(s) = s {
                let b = s.ConvertToContiguousBuffer().ok()?;
                let (mut p, mut n) = (std::ptr::null_mut(), 0);
                b.Lock(&mut p, None, Some(&mut n)).ok()?;
                out.extend_from_slice(std::slice::from_raw_parts(p.cast::<Frame>(), n as usize / 8));
                b.Unlock().ok()?;
            }
            // end of stream, or a file nobody wants to hear for so long
            if flags & 2 != 0 || out.len() > RATE * 60 {
                return Some(out);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_at_once_does_not_clip() {
        let mut m = Mixer::new();
        for s in synth::ALL {
            m.add(Arc::new(synth::render(s)), Duration::ZERO);
        }
        let mut buf = vec![[0.0; 2]; RATE * 8];
        m.mix(&mut buf);
        assert!(buf.iter().flatten().all(|x| x.abs() < 0.8));
        assert!(!m.busy());
    }

    #[test]
    fn mute_fades_and_forgets() {
        let mut m = Mixer::new();
        m.add(Arc::new(vec![[0.1; 2]; RATE]), Duration::ZERO);
        m.goal = 0.0;
        let mut buf = vec![[0.0; 2]; RATE / 2];
        m.mix(&mut buf);
        assert!(buf.windows(2).all(|w| (w[1][0] - w[0][0]).abs() < 0.001));
        assert_eq!(buf.last().unwrap()[0], 0.0);
        assert!(!m.busy());
    }

    #[test]
    fn a_late_sound_joins_where_it_should_be() {
        let mut m = Mixer::new();
        m.add(Arc::new(vec![[0.1; 2]; RATE]), Duration::from_millis(900));
        let mut buf = vec![[0.0; 2]; RATE / 5];
        m.mix(&mut buf);
        assert_eq!(buf.iter().filter(|f| f[0] != 0.0).count(), RATE - (0.9 * RATE as f32) as usize);
    }
}
