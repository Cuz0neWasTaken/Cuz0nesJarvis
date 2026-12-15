//! Uncapped-FPS frame-rate-independent spring physics, smooth exponential trackers,
//! cubic slide/fade drawer animators, and rolling live FPS counter.

use std::collections::VecDeque;
use std::time::Instant;

#[derive(Debug, Clone)]
pub struct SpringFloat {
    pub value: f32,
    pub target: f32,
    pub velocity: f32,
    pub stiffness: f32,
    pub damping: f32,
}

impl SpringFloat {
    pub fn new(value: f32, stiffness: f32, damping: f32) -> Self {
        Self {
            value,
            target: value,
            velocity: 0.0,
            stiffness,
            damping,
        }
    }

    pub fn step(&mut self, dt: f32) -> f32 {
        if !dt.is_finite() || dt <= 0.0 {
            return self.value;
        }
        let mut rem = dt.min(0.05);
        while rem > 0.0 {
            let h = rem.min(0.008);
            let accel = (self.target - self.value) * self.stiffness - self.velocity * self.damping;
            self.velocity += accel * h;
            self.value += self.velocity * h;
            if !self.value.is_finite() || !self.velocity.is_finite() {
                self.value = self.target;
                self.velocity = 0.0;
                break;
            }
            rem -= h;
        }
        self.value
    }

    pub fn impulse(&mut self, dv: f32) {
        if dv.is_finite() {
            self.velocity += dv;
        }
    }
}

#[derive(Debug, Clone)]
pub struct SmoothValue {
    pub value: f32,
    pub target: f32,
    pub speed: f32,
}

impl SmoothValue {
    pub fn new(value: f32, speed: f32) -> Self {
        Self {
            value,
            target: value,
            speed,
        }
    }

    pub fn step(&mut self, dt: f32) -> f32 {
        if !dt.is_finite() || dt <= 0.0 {
            return self.value;
        }
        let alpha = 1.0 - (-self.speed * dt.min(0.05)).exp();
        self.value += (self.target - self.value) * alpha;
        if !self.value.is_finite() {
            self.value = self.target;
        }
        self.value
    }
}

/// Cubic-eased 0.0..1.0 slide/fade progress tracker (safe under rapid toggles at any FPS).
#[derive(Debug, Clone)]
pub struct SlideAnim {
    pub open: bool,
    pub progress: f32,
    pub duration_s: f32,
}

impl SlideAnim {
    pub fn new(duration_s: f32) -> Self {
        Self {
            open: false,
            progress: 0.0,
            duration_s: duration_s.max(0.05),
        }
    }

    pub fn set_open(&mut self, open: bool) {
        self.open = open;
    }

    pub fn step(&mut self, dt: f32) -> f32 {
        let delta = dt.clamp(0.0, 0.05) / self.duration_s;
        if self.open {
            self.progress = (self.progress + delta).min(1.0);
        } else {
            self.progress = (self.progress - delta).max(0.0);
        }
        self.eased()
    }

    /// OutCubic when opening, InCubic when closing.
    pub fn eased(&self) -> f32 {
        let t = self.progress.clamp(0.0, 1.0);
        if self.open {
            1.0 - (1.0 - t).powi(3)
        } else {
            t * t * t
        }
    }

    pub fn is_visible(&self) -> bool {
        self.progress > 0.002
    }
}

/// High-precision uncapped-FPS tracker over a 0.5-second rolling window.
pub struct FpsTracker {
    stamps: VecDeque<Instant>,
    pub fps: f32,
    pub frame_ms: f32,
    last: Instant,
}

impl FpsTracker {
    pub fn new() -> Self {
        Self {
            stamps: VecDeque::with_capacity(512),
            fps: 0.0,
            frame_ms: 0.0,
            last: Instant::now(),
        }
    }

    /// Tick once per frame and return clamped delta-time `dt` in seconds (`<= 0.05`).
    pub fn tick(&mut self) -> f32 {
        let now = Instant::now();
        let raw_dt = now.duration_since(self.last).as_secs_f32();
        self.last = now;
        self.frame_ms = raw_dt * 1000.0;

        self.stamps.push_back(now);
        while let Some(&front) = self.stamps.front() {
            if now.duration_since(front).as_secs_f32() > 0.5 {
                self.stamps.pop_front();
            } else {
                break;
            }
        }
        if self.stamps.len() >= 2 {
            let span = now
                .duration_since(*self.stamps.front().unwrap())
                .as_secs_f32()
                .max(0.001);
            self.fps = (self.stamps.len() - 1) as f32 / span;
        }
        raw_dt.clamp(0.0001, 0.05)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::christmas_orb::ChristmasOrbState;
    use crate::ui::snow_engine::SnowSimulation;

    #[test]
    fn test_spring_and_smooth_converge_uncapped_fps() {
        let mut sp = SpringFloat::new(0.0, 180.0, 22.0);
        sp.target = 1.0;
        let mut sm = SmoothValue::new(0.0, 10.0);
        sm.target = 100.0;
        // Simulate 600 frames at 240 FPS (dt = 1/240s)
        let dt = 1.0 / 240.0;
        for _ in 0..600 {
            let v = sp.step(dt);
            let s = sm.step(dt);
            assert!(v.is_finite() && s.is_finite());
        }
        assert!((sp.value - 1.0).abs() < 0.01);
        assert!((sm.value - 100.0).abs() < 0.1);
    }

    #[test]
    fn test_slide_anim_rapid_toggle_safe() {
        let mut anim = SlideAnim::new(0.24);
        for i in 0..40 {
            anim.set_open(i % 2 == 0);
            let e = anim.step(0.016);
            assert!(e >= 0.0 && e <= 1.0 && e.is_finite());
        }
        anim.set_open(true);
        for _ in 0..60 {
            anim.step(0.016);
        }
        assert!((anim.eased() - 1.0).abs() < 1e-4);
        anim.set_open(false);
        for _ in 0..60 {
            anim.step(0.016);
        }
        assert!(!anim.is_visible());
    }

    #[test]
    fn test_snow_and_christmas_orb_240fps_stress() {
        let mut snow = SnowSimulation::new(92, 1080.0, 740.0);
        let mut orb = ChristmasOrbState::new();
        snow.trigger_vortex(540.0, 370.0, 1.4);
        orb.trigger_burst(260.0, 240.0, 110.0);
        for f in 0..240 {
            let speaking = f % 80 < 40;
            snow.step(1.0 / 240.0, 1080.0, 740.0, speaking);
            orb.step(1.0 / 240.0, 520.0, 520.0, speaking, false, if speaking { 0.4 } else { 0.0 });
        }
        assert!(orb.scale.value.is_finite() && orb.scale.value > 0.5);
        assert!(orb.halo.value.is_finite() && orb.halo.value > 0.0);
        assert!(orb.waveform.iter().all(|b| b.value.is_finite() && b.value >= 0.0));
    }
}
