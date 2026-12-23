//! The sounds of the setup, computed when the program starts: no samples, no files, nothing borrowed. One family: struck glass over a
//! soft low body, in a large quiet room. Everything stands in D with an open ninth, so any two of them can sound together.

use crate::show::{Sound, LOCK};
use std::f32::consts::TAU;

pub const RATE: usize = 48_000;
pub type Frame = [f32; 2];

pub const ALL: [Sound; 10] = [
    Sound::Opening,
    Sound::Focus,
    Sound::Press,
    Sound::Milestone(0),
    Sound::Milestone(1),
    Sound::Milestone(2),
    Sound::Milestone(3),
    Sound::Milestone(4),
    Sound::Finish,
    Sound::Error,
];

/// Name of the file that can stand in for a sound (`--preview --sounds <folder>`).
pub fn name(s: Sound) -> &'static str {
    match s {
        Sound::Opening => "opening",
        Sound::Focus => "focus",
        Sound::Press => "press",
        Sound::Milestone(_) => "milestone",
        Sound::Finish => "finish",
        Sound::Error => "error",
    }
}

/// Frequency of a note, counted in half tones from D4.
fn note(n: f32) -> f32 {
    293.665 * (n / 12.0).exp2()
}

struct Room {
    dry: Vec<Frame>,
    send: Vec<Frame>,
}

impl Room {
    fn new(secs: f32) -> Self {
        let n = (secs * RATE as f32) as usize;
        Room { dry: vec![[0.0; 2]; n], send: vec![[0.0; 2]; n] }
    }

    /// A decaying or swelling sine; a turning pointer instead of `sin` for every sample.
    #[allow(clippy::too_many_arguments)]
    fn tone(&mut self, at: f32, hz: f32, amp: f32, attack: f32, decay: f32, pan: f32, wet: f32, phase: f32) {
        let start = (at * RATE as f32) as usize;
        let (ds, dc) = (TAU * hz / RATE as f32).sin_cos();
        let (mut s, mut c) = (phase * TAU).sin_cos();
        let fall = (-1.0 / (decay * RATE as f32)).exp();
        let rise = (attack * RATE as f32).max(1.0);
        let (l, r) = ((1.0 - pan).min(1.0), (1.0 + pan).min(1.0));
        let mut env = 1.0f32;
        for (i, (d, w)) in self.dry[start.min(self.send.len())..].iter_mut().zip(&mut self.send[start..]).enumerate() {
            let a = if (i as f32) < rise {
                0.5 - 0.5 * (i as f32 / rise * TAU / 2.0).cos()
            } else {
                env *= fall;
                env
            };
            if i as f32 > rise && env < 2e-5 {
                break;
            }
            let v = s * a * amp;
            (s, c) = (s * dc + c * ds, c * dc - s * ds);
            d[0] += v * l * (1.0 - wet * 0.5);
            d[1] += v * r * (1.0 - wet * 0.5);
            w[0] += v * l * wet;
            w[1] += v * r * wet;
        }
    }

    /// Struck glass: a pure tone, a few inharmonic partials that die quickly, each a little to its own side.
    fn glass(&mut self, at: f32, n: f32, amp: f32, long: f32, pan: f32) {
        const P: [(f32, f32, f32); 6] =
            [(1.0, 1.0, 1.0), (1.0035, 0.45, 0.9), (2.003, 0.26, 0.55), (2.76, 0.085, 0.30), (4.07, 0.040, 0.16), (5.43, 0.018, 0.10)];
        for (i, (ratio, a, d)) in P.into_iter().enumerate() {
            let hz = note(n) * ratio;
            // high notes are softer and shorter, as they are in the world
            let soft = (600.0 / hz.max(600.0)).powf(0.55);
            self.tone(
                at,
                hz,
                amp * a * soft,
                0.006 + 0.002 * i as f32,
                long * d * soft.sqrt(),
                pan + if i % 2 == 0 { -0.18 } else { 0.18 },
                0.62,
                0.13 * i as f32,
            );
        }
    }

    /// A breath of low sound that swells and goes.
    fn pad(&mut self, at: f32, n: f32, amp: f32, rise: f32, fall: f32) {
        for (i, (cents, a)) in [(-4.0f32, 1.0f32), (4.0, 1.0), (0.0, 0.6)].into_iter().enumerate() {
            let hz = note(n + cents / 100.0);
            let pan = [-0.5, 0.5, 0.0][i];
            self.tone(at, hz, amp * a, rise, fall, pan, 0.45, 0.31 * i as f32);
            self.tone(at, hz * 2.0, amp * a * 0.22, rise * 1.15, fall * 0.7, -pan, 0.6, 0.17 * i as f32);
        }
    }

    /// Air: noise through a filter that opens and closes.
    fn air(&mut self, at: f32, amp: f32, rise: f32, fall: f32, low: f32, high: f32) {
        let start = (at * RATE as f32) as usize;
        let n = ((rise + fall) * RATE as f32) as usize;
        let mut seed = 0x9E37_79B9u32;
        let mut f = [[0.0f32; 3]; 2];
        for i in 0..n.min(self.dry.len() - start) {
            let t = i as f32 / RATE as f32;
            let x = if t < rise { (t / rise).powi(2) } else { (1.0 - (t - rise) / fall).max(0.0).powi(2) };
            let k = 1.0 - (-TAU * (low + (high - low) * x) / RATE as f32).exp();
            for (side, f) in f.iter_mut().enumerate() {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                let w = seed as f32 / u32::MAX as f32 * 2.0 - 1.0;
                f[0] += k * (w - f[0]);
                f[1] += k * (f[0] - f[1]);
                f[2] += 0.02 * (f[1] - f[2]);
                let v = (f[1] - f[2]) * x * amp;
                self.dry[start + i][side] += v * 0.6;
                self.send[start + i][side] += v * 0.7;
            }
        }
    }

    /// The hall: eight crossed echoes that lose their brightness, then level and clean ends.
    fn close(self, wet: f32, tail: f32, level: f32) -> Vec<Frame> {
        const LEN: [usize; 8] = [1423, 1777, 2137, 2521, 2957, 3389, 3761, 4241];
        let mut lines: Vec<(Vec<f32>, usize, f32)> = LEN.iter().map(|&n| (vec![0.0; n], 0, 0.0)).collect();
        let gains: Vec<f32> = LEN.iter().map(|&n| 10f32.powf(-3.0 * n as f32 / RATE as f32 / tail)).collect();
        let mut early = ([0.0f32; 1201], [0.0f32; 1567], 0usize);
        let mut out = Vec::with_capacity(self.dry.len());
        for (d, s) in self.dry.iter().zip(&self.send) {
            // two short all-passes make the first echoes dense
            let k = early.2;
            let a = &mut early.0[k % 1201];
            let l = *a - 0.6 * s[0];
            *a = s[0] + 0.6 * l;
            let b = &mut early.1[k % 1567];
            let r = *b - 0.6 * s[1];
            *b = s[1] + 0.6 * r;
            early.2 += 1;
            let mut v = [0.0f32; 8];
            for (i, (buf, at, low)) in lines.iter_mut().enumerate() {
                *low += 0.42 * (buf[*at] - *low);
                v[i] = *low * gains[i];
            }
            let sum: f32 = v.iter().sum::<f32>() * 0.25;
            for (i, (buf, at, _)) in lines.iter_mut().enumerate() {
                buf[*at] = v[i] - sum + if i % 2 == 0 { l } else { r } * 0.35;
                *at = (*at + 1) % buf.len();
            }
            out.push([d[0] + wet * (v[0] - v[2] + v[4] - v[6]), d[1] + wet * (v[1] - v[3] + v[5] - v[7])]);
        }
        let n = out.len();
        let (head, foot) = (RATE / 400, n / 4);
        // nothing below hearing: it only moves the loudspeaker
        let mut dc = [0.0f32; 2];
        for (i, f) in out.iter_mut().enumerate() {
            let env = (i as f32 / head as f32).min(1.0) * smooth_end((n - 1 - i) as f32 / foot as f32);
            for (c, x) in f.iter_mut().enumerate() {
                dc[c] += 0.0025 * (*x - dc[c]);
                *x = (*x - dc[c]) * env;
            }
        }
        // by loudness, not by the highest sample: two sounds with the same peak can be far apart for the ear
        let peak = out.iter().flatten().fold(1e-9f32, |m, x| m.max(x.abs()));
        let g = 10f32.powf((level - loudness(&out)) / 20.0).min(10f32.powf(PEAK / 20.0) / peak);
        out.iter_mut().flatten().for_each(|x| *x *= g);
        out
    }
}

/// No sound is higher than this, in decibels of full scale.
const PEAK: f32 = -10.0;
/// How loud each kind of sound is, in LUFS: the opening and the finish lead, steps stay under them, moving about is hardly more than a hint.
const LOUD: f32 = -19.5;
const STEP: f32 = -26.0;
const PRESS: f32 = -29.0;
const FOCUS: f32 = -38.0;

/// The loudest 0.4 s, weighted like the ear hears (ITU-R BS.1770, at 48 kHz).
fn loudness(v: &[Frame]) -> f32 {
    const SHELF: [f32; 5] = [1.535_124_9, -2.691_696_2, 1.198_392_8, -1.690_659_3, 0.732_480_8];
    const HIGH: [f32; 5] = [1.0, -2.0, 1.0, -1.990_047_5, 0.990_072_25];
    let mut power = vec![0.0f32; v.len()];
    for side in 0..2 {
        let mut mem = [[0.0f32; 2]; 2];
        for (p, f) in power.iter_mut().zip(v) {
            let mut x = f[side];
            for (m, c) in mem.iter_mut().zip([SHELF, HIGH]) {
                let y = c[0] * x + m[0];
                m[0] = c[1] * x - c[3] * y + m[1];
                m[1] = c[2] * x - c[4] * y;
                x = y;
            }
            *p += x * x;
        }
    }
    let block = RATE * 2 / 5;
    let best = (0..v.len()).step_by(block / 4).map(|i| power[i..(i + block).min(v.len())].iter().sum::<f32>()).fold(1e-12, f32::max);
    -0.691 + 10.0 * (best / block as f32).log10()
}

fn smooth_end(t: f32) -> f32 {
    let t = t.min(1.0);
    t * t * (3.0 - 2.0 * t)
}

pub fn render(s: Sound) -> Vec<Frame> {
    match s {
        Sound::Opening => {
            let mut r = Room::new(6.4);
            // the dark: a low fifth that grows, air that is drawn in
            r.pad(0.0, -24.0, 0.105, LOCK, 0.9);
            r.pad(0.15, -17.0, 0.070, LOCK - 0.15, 0.8);
            r.pad(0.5, -12.0, 0.050, LOCK - 0.5, 0.8);
            r.air(0.05, 0.42, LOCK - 0.08, 0.5, 200.0, 2600.0);
            // dust that turns into glass, closer and closer
            for (i, n) in [24.0, 19.0, 26.0, 16.0, 21.0, 28.0, 19.0, 24.0, 31.0].into_iter().enumerate() {
                let k = i as f32 / 8.0;
                r.glass(0.30 + 1.12 * k.powf(0.72), n, 0.030 + 0.040 * k, 0.5, (n * 0.37).sin() * 0.7);
            }
            // the mark closes
            r.tone(LOCK - 0.004, 73.4, 0.34, 0.012, 0.22, 0.0, 0.25, 0.0);
            for (i, (n, a)) in [(-12.0, 0.15), (0.0, 0.21), (7.0, 0.20), (14.0, 0.21), (16.0, 0.15), (19.0, 0.15)].into_iter().enumerate() {
                r.glass(LOCK + 0.012 * i as f32, n, a, 1.9, [-0.1, 0.1, -0.4, 0.4, -0.6, 0.6][i]);
            }
            r.close(0.55, 3.4, LOUD)
        }
        Sound::Focus => {
            let mut r = Room::new(0.55);
            r.glass(0.0, 19.0, 0.2, 0.055, 0.0);
            r.glass(0.0, 7.0, 0.12, 0.04, 0.0);
            r.close(0.35, 0.7, FOCUS)
        }
        Sound::Press => {
            let mut r = Room::new(1.5);
            r.tone(0.0, 110.0, 0.35, 0.004, 0.05, 0.0, 0.2, 0.0);
            r.glass(0.0, 7.0, 0.30, 0.22, -0.15);
            r.glass(0.055, 14.0, 0.26, 0.40, 0.15);
            // the finger on the glass
            r.air(0.0, 0.16, 0.006, 0.07, 1500.0, 6500.0);
            r.close(0.45, 1.5, PRESS)
        }
        Sound::Milestone(i) => {
            let n = [0.0, 2.0, 4.0, 7.0, 9.0][(i as usize).min(4)];
            let mut r = Room::new(2.6);
            r.pad(0.0, n - 12.0, 0.10, 0.05, 0.5);
            r.glass(0.0, n, 0.26, 0.9, -0.2);
            r.glass(0.03, n + 12.0, 0.16, 0.7, 0.25);
            r.glass(0.06, n + 19.0, 0.05, 0.5, -0.4);
            // each piece shines a little brighter than the one before
            r.glass(0.09, n + 31.0, 0.022, 0.35, 0.5);
            r.air(0.0, 0.10, 0.02, 0.22, 1200.0, 6000.0);
            r.close(0.55, 2.4, STEP)
        }
        Sound::Finish => {
            let mut r = Room::new(7.0);
            // the pieces part and light comes out
            r.air(0.0, 0.34, 0.55, 1.1, 300.0, 3400.0);
            r.pad(0.0, -24.0, 0.075, 0.6, 1.0);
            r.pad(0.0, -12.0, 0.065, 0.6, 1.0);
            for (i, n) in [2.0, 7.0, 12.0, 16.0, 19.0].into_iter().enumerate() {
                r.glass(0.16 + 0.105 * i as f32, n, 0.12, 1.0, [-0.5, 0.4, -0.2, 0.5, 0.0][i]);
            }
            // and they close: the chord of the opening, one step wider
            let at = 1.42;
            r.tone(at - 0.004, 73.4, 0.32, 0.012, 0.26, 0.0, 0.25, 0.0);
            r.pad(at, -17.0, 0.06, 0.08, 1.6);
            for (i, (n, a)) in
                [(-12.0, 0.18), (-5.0, 0.12), (4.0, 0.19), (7.0, 0.15), (12.0, 0.18), (14.0, 0.14), (16.0, 0.15), (24.0, 0.09)].into_iter().enumerate()
            {
                r.glass(at + 0.016 * i as f32, n, a, 2.3, [-0.1, 0.2, -0.4, 0.4, -0.6, 0.6, 0.0, -0.3][i]);
            }
            r.close(0.6, 3.8, LOUD)
        }
        Sound::Error => {
            let mut r = Room::new(2.4);
            r.pad(0.0, -15.0, 0.16, 0.05, 0.55);
            r.glass(0.0, -3.0, 0.26, 0.45, -0.15);
            r.glass(0.19, -7.0, 0.30, 0.75, 0.15);
            // an octave higher too: small loudspeakers have no bass
            r.glass(0.0, 9.0, 0.10, 0.35, 0.2);
            r.glass(0.19, 5.0, 0.13, 0.5, -0.2);
            r.air(0.0, 0.08, 0.02, 0.18, 900.0, 3500.0);
            r.close(0.5, 2.0, STEP)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db(x: f32) -> f32 {
        20.0 * x.max(1e-9).log10()
    }

    #[test]
    fn sounds_are_quiet_whole_and_end_in_silence() {
        for s in ALL {
            let v = render(s);
            let peak = v.iter().flatten().fold(0.0f32, |m, x| m.max(x.abs()));
            assert!(v.iter().flatten().all(|x| x.is_finite()));
            assert!((-32.0..=-10.0).contains(&db(peak)), "{s:?}: {} dB", db(peak));
            // no click: the ends are silent and no sample jumps
            for f in v[..2].iter().chain(&v[v.len() - 8..]) {
                assert!(f.iter().all(|x| x.abs() < 1e-4), "{s:?}: ends with {f:?}");
            }
            let jump = v.windows(2).map(|w| (w[1][0] - w[0][0]).abs().max((w[1][1] - w[0][1]).abs())).fold(0.0, f32::max);
            assert!(jump < peak * 0.45, "{s:?}: jump {jump} of {peak}");
            let mean: f32 = v.iter().map(|f| f[0]).sum::<f32>() / v.len() as f32;
            assert!(mean.abs() < 1e-3, "{s:?}: offset {mean}");
        }
    }

    #[test]
    fn the_family_keeps_its_order_of_loudness() {
        let l = |s| loudness(&render(s));
        let opening = l(Sound::Opening);
        assert!((l(Sound::Finish) - opening).abs() < 1.0);
        for i in 0..5 {
            let d = opening - l(Sound::Milestone(i));
            assert!((5.5..7.5).contains(&d), "{i}: {d}");
        }
        assert!((5.5..7.5).contains(&(opening - l(Sound::Error))));
        assert!((8.5..10.5).contains(&(opening - l(Sound::Press))));
        assert!((17.0..20.0).contains(&(opening - l(Sound::Focus))));
    }

    #[test]
    fn the_chord_of_the_opening_comes_with_the_picture() {
        let v = render(Sound::Opening);
        let loud = |from: f32, to: f32| {
            v[(from * RATE as f32) as usize..(to * RATE as f32) as usize].iter().map(|f| f[0] * f[0] + f[1] * f[1]).sum::<f32>() / (to - from)
        };
        assert!(loud(LOCK, LOCK + 0.12) > 1.5 * loud(LOCK - 0.14, LOCK - 0.02));
    }
}
