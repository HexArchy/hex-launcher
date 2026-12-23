//! Curves. Everything that moves goes through one of these, so the whole program has one feel: quick to answer, long to settle.

pub fn clamp01(x: f32) -> f32 {
    x.clamp(0.0, 1.0)
}

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Where `t` is between `a` and `b`, 0..1.
pub fn span(t: f32, a: f32, b: f32) -> f32 {
    clamp01((t - a) / (b - a))
}

pub fn smooth(t: f32) -> f32 {
    let t = clamp01(t);
    t * t * (3.0 - 2.0 * t)
}

pub fn out_quint(t: f32) -> f32 {
    1.0 - (1.0 - clamp01(t)).powi(5)
}

pub fn out_cubic(t: f32) -> f32 {
    1.0 - (1.0 - clamp01(t)).powi(3)
}

/// Slow start, long end: for things with weight.
pub fn heavy(t: f32) -> f32 {
    let t = clamp01(t);
    if t < 0.5 {
        16.0 * t.powi(5)
    } else {
        1.0 - (-2.0 * t + 2.0).powi(5) / 2.0
    }
}

/// A value that follows its goal without overshoot (critically damped), the same at every frame rate.
#[derive(Clone, Copy, Debug, Default)]
pub struct Glide {
    pub at: f32,
    speed: f32,
}

impl Glide {
    pub fn new(at: f32) -> Self {
        Glide { at, speed: 0.0 }
    }

    /// `time`: about how long the move takes, seconds.
    pub fn step(&mut self, goal: f32, time: f32, dt: f32) {
        let w = 5.8 / time.max(1e-3);
        let (x, e) = (self.at - goal, (-w * dt).exp());
        let k = self.speed + w * x;
        self.at = goal + (x + k * dt) * e;
        self.speed = (self.speed - w * k * dt) * e;
    }

    pub fn jump(&mut self, to: f32) {
        *self = Glide::new(to);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glide_arrives_without_overshoot_at_any_frame_rate() {
        for hz in [30.0f32, 60.0, 240.0] {
            let mut g = Glide::new(0.0);
            let mut last = 0.0;
            for _ in 0..(hz as usize) {
                g.step(1.0, 0.6, 1.0 / hz);
                assert!(g.at >= last - 1e-5 && g.at <= 1.0001, "{hz} Hz: {}", g.at);
                last = g.at;
            }
            assert!(last > 0.99, "{hz} Hz: {last}");
        }
    }

    #[test]
    fn curves_start_at_zero_and_end_at_one() {
        for f in [smooth, out_quint, out_cubic, heavy] {
            assert!(f(-1.0).abs() < 1e-6 && f(0.0).abs() < 1e-6 && (f(1.0) - 1.0).abs() < 1e-6 && (f(2.0) - 1.0).abs() < 1e-6);
        }
    }
}
