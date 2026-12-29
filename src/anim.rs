//! Moves one number smoothly to its target.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

/// Turned off together with "Animation effects" in the Windows settings.
pub static ENABLED: AtomicBool = AtomicBool::new(true);

#[derive(Clone, Copy, Debug)]
pub struct Tween {
    from: f32,
    to: f32,
    start: Instant,
    ms: f32,
    /// Gathers speed first, like something with weight.
    heavy: bool,
}

impl Tween {
    pub fn at(value: f32) -> Self {
        Self { from: value, to: value, start: Instant::now(), ms: 0.0, heavy: false }
    }

    pub fn go(&mut self, to: f32, ms: f32) {
        if to != self.to {
            let ms = if ENABLED.load(Ordering::Relaxed) { ms } else { 0.0 };
            *self = Self { from: self.value(), to, start: Instant::now(), ms, heavy: false };
        }
    }

    /// The same for large things: a page that starts at full speed looks like a jump.
    pub fn glide(&mut self, to: f32, ms: f32) {
        if to != self.to {
            self.go(to, ms);
            self.heavy = true;
        }
    }

    /// Turns around halfway without a jump.
    pub fn reversed(&self, ms: f32) -> Self {
        let mut back = Self::at(1.0 - self.value());
        back.go(1.0, ms);
        back
    }

    pub fn value(&self) -> f32 {
        let t = self.progress();
        // A fast start and a soft stop, like the flyouts of Windows 11.
        let way = if self.heavy { spring(t) } else { 1.0 - (1.0 - t).powi(4) };
        self.from + (self.to - self.from) * way
    }

    pub fn target(&self) -> f32 {
        self.to
    }

    pub fn running(&self) -> bool {
        self.progress() < 1.0
    }

    fn progress(&self) -> f32 {
        if self.ms <= 0.0 { 1.0 } else { (self.start.elapsed().as_secs_f32() * 1000.0 / self.ms).min(1.0) }
    }
}

/// A spring that comes to rest without swinging.
pub fn spring(t: f32) -> f32 {
    const STIFF: f32 = 9.0;
    let rest = |t: f32| (1.0 + STIFF * t) * (-STIFF * t).exp();
    (1.0 - rest(t)) / (1.0 - rest(1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_spring_starts_and_ends_in_place() {
        assert_eq!((spring(0.0), spring(1.0)), (0.0, 1.0));
        let steps: Vec<_> = (0..=20).map(|i| spring(i as f32 / 20.0)).collect();
        assert!(steps.windows(2).all(|s| s[0] < s[1]));
        // It gathers speed first.
        assert!(steps[1] < steps[2] - steps[1]);
    }
}
