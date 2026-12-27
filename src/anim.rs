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
}

impl Tween {
    pub fn at(value: f32) -> Self {
        Self { from: value, to: value, start: Instant::now(), ms: 0.0 }
    }

    pub fn go(&mut self, to: f32, ms: f32) {
        if to != self.to {
            let ms = if ENABLED.load(Ordering::Relaxed) { ms } else { 0.0 };
            *self = Self { from: self.value(), to, start: Instant::now(), ms };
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
        self.from + (self.to - self.from) * (1.0 - (1.0 - t).powi(4))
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
