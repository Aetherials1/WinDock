#![allow(dead_code)]
use crate::core::config::{AnimationSpeed, MotionMode};

#[derive(Debug, Clone, Copy)]
pub struct SpringSpec {
    pub response: f32,
    pub damping_ratio: f32,
}

/// Exact spring presets extracted via REA from WinDock motion presets (`P.Pd..cctor`):
/// (0.42, 0.80), (0.45, 0.80), (0.38, 0.80), (0.30, 0.80), (0.40, 0.70), (0.55, 0.825), (0.40, 0.85)
pub const SPRING_MORPH: SpringSpec = SpringSpec { response: 0.42, damping_ratio: 0.80 };
pub const SPRING_EXPAND: SpringSpec = SpringSpec { response: 0.45, damping_ratio: 0.80 };
pub const SPRING_COLLAPSE: SpringSpec = SpringSpec { response: 0.38, damping_ratio: 0.80 };
pub const SPRING_SNAPPY: SpringSpec = SpringSpec { response: 0.30, damping_ratio: 0.80 };
pub const SPRING_BOUNCY: SpringSpec = SpringSpec { response: 0.40, damping_ratio: 0.70 };
pub const SPRING_GENTLE: SpringSpec = SpringSpec { response: 0.55, damping_ratio: 0.825 };
pub const SPRING_SETTLE: SpringSpec = SpringSpec { response: 0.40, damping_ratio: 0.85 };

/// Speed multipliers extracted from `WinDock theme specs` (`u.uR`: 0.70, 0.90, 1.40)
pub fn speed_scale(speed: AnimationSpeed) -> f32 {
    match speed {
        AnimationSpeed::Quick => 0.70,
        AnimationSpeed::Normal => 0.90,
        AnimationSpeed::Relaxed => 1.40,
    }
}

pub fn target_frame_ms(mode: MotionMode, on_battery: bool) -> u64 {
    match mode {
        MotionMode::Fluid => 8, // ~120 Hz
        MotionMode::Balanced => if on_battery { 16 } else { 8 },
        MotionMode::Saver => 20, // ~50 Hz (<60fps)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct SpringValue {
    pub value: f32,
    pub velocity: f32,
    pub target: f32,
}

impl SpringValue {
    pub fn new(initial: f32) -> Self {
        Self {
            value: initial,
            velocity: 0.0,
            target: initial,
        }
    }

    pub fn snap(&mut self, v: f32) {
        self.value = v;
        self.target = v;
        self.velocity = 0.0;
    }

    pub fn impulse(&mut self, dv: f32) {
        self.velocity += dv;
    }

    pub fn is_settled(&self) -> bool {
        (self.value - self.target).abs() < 0.015 && self.velocity.abs() < 0.05
    }

    /// Exact closed-form analytical damped harmonic oscillator (matching P.PH / P.Pd).
    pub fn step(&mut self, dt: f32, spec: SpringSpec, speed: f32, reduce_motion: bool) -> bool {
        let clamped_dt = dt.clamp(0.0005, 0.05);
        let eff_response = if reduce_motion {
            0.16
        } else {
            (spec.response * speed).max(0.05)
        };
        let zeta = if reduce_motion { 1.0 } else { spec.damping_ratio.max(0.1) };
        let omega = std::f32::consts::TAU / eff_response;

        let x0 = self.value - self.target;
        let v0 = self.velocity;

        if x0.abs() < 0.01 && v0.abs() < 0.04 {
            self.value = self.target;
            self.velocity = 0.0;
            return false;
        }

        let (x, v) = if zeta < 0.999 {
            let omega_d = omega * (1.0 - zeta * zeta).sqrt();
            let decay = (-zeta * omega * clamped_dt).exp();
            let cos = (omega_d * clamped_dt).cos();
            let sin = (omega_d * clamped_dt).sin();
            let c2 = (v0 + zeta * omega * x0) / omega_d;
            let nx = decay * (x0 * cos + c2 * sin);
            let nv = decay * ((c2 * omega_d - zeta * omega * x0) * cos - (x0 * omega_d + zeta * omega * c2) * sin);
            (nx, nv)
        } else if zeta <= 1.001 {
            let decay = (-omega * clamped_dt).exp();
            let c2 = v0 + omega * x0;
            let nx = decay * (x0 + c2 * clamped_dt);
            let nv = decay * (c2 - omega * (x0 + c2 * clamped_dt));
            (nx, nv)
        } else {
            let sq = (zeta * zeta - 1.0).sqrt();
            let r1 = -omega * (zeta - sq);
            let r2 = -omega * (zeta + sq);
            let c2 = (v0 - r1 * x0) / (r2 - r1);
            let c1 = x0 - c2;
            let e1 = (r1 * clamped_dt).exp();
            let e2 = (r2 * clamped_dt).exp();
            (c1 * e1 + c2 * e2, c1 * r1 * e1 + c2 * r2 * e2)
        };

        self.value = self.target + x;
        self.velocity = v;
        true
    }
}

/// Complete animated geometry for the Notch / Island shell
pub struct IslandSprings {
    pub width: SpringValue,
    pub height: SpringValue,
    pub radius: SpringValue,
    pub top_offset: SpringValue,
    pub flare: SpringValue,
    pub pulse: SpringValue,
    pub content_alpha: SpringValue,
    pub hover_bulge: SpringValue,
    pub tab_dot_x: SpringValue,
    pub tab_slide_x: SpringValue,
    pub tab_alpha: SpringValue,
    pub lyric_scroll: SpringValue,
    pub scrub_hover: SpringValue,
    pub art_scale: SpringValue,
    pub pill_bars: [f32; 6],
    pub audio_bars: [f32; 24],
    pub audio_peaks: [f32; 24],
}

impl IslandSprings {
    pub fn new(w: f32, h: f32, r: f32, y: f32, flare: f32) -> Self {
        Self {
            width: SpringValue::new(w),
            height: SpringValue::new(h),
            radius: SpringValue::new(r),
            top_offset: SpringValue::new(y),
            flare: SpringValue::new(flare),
            pulse: SpringValue::new(1.0),
            content_alpha: SpringValue::new(1.0),
            hover_bulge: SpringValue::new(0.0),
            tab_dot_x: SpringValue::new(-1.0),
            tab_slide_x: SpringValue::new(0.0),
            tab_alpha: SpringValue::new(1.0),
            lyric_scroll: SpringValue::new(0.0),
            scrub_hover: SpringValue::new(0.0),
            art_scale: SpringValue::new(1.0),
            pill_bars: [0.22; 6],
            audio_bars: [0.14; 24],
            audio_peaks: [0.16; 24],
        }
    }

    pub fn step_audio_bars(&mut self, dt: f32, time_sec: f32, playing: bool, peak: f32, spectrum: &[f32; 32]) {
        let clamped_dt = dt.clamp(0.001, 0.05);
        let atk = 1.0 - (-clamped_dt * 18.0).exp();
        let rel = 1.0 - (-clamped_dt * 6.5).exp();
        let live_peak = peak.clamp(0.0, 1.0);

        for (i, bar) in self.pill_bars.iter_mut().enumerate() {
            let target = if playing {
                let s = spectrum[(i * 5) % 32];
                let w1 = 0.5 + 0.5 * (time_sec * (3.1 + i as f32 * 0.55) + i as f32 * 1.15).sin();
                let w2 = 0.5 + 0.5 * (time_sec * (5.2 - i as f32 * 0.35) + i as f32 * 2.3).sin();
                let harmonic = 0.24 + 0.44 * w1 + 0.22 * w2;
                let boost = (0.72 + live_peak * 0.55).clamp(0.65, 1.25);
                (harmonic.max(s * 0.85) * boost).clamp(0.16, 1.0)
            } else {
                0.16
            };
            let k = if target > *bar { atk } else { rel };
            *bar += (target - *bar) * k;
        }

        for i in 0..self.audio_bars.len() {
            let s = spectrum[(i * 3) % 32];
            let norm = i as f32 / 23.0;
            // Warm bass -> bright presence curve across 24 bands
            let tilt = 1.08 - norm * 0.28;
            let envelope = 1.0 - ((i as f32 - 11.5).abs() / 14.5) * 0.24;
            let target = if playing || live_peak > 0.015 {
                let w1 = 0.5 + 0.5 * (time_sec * (2.5 + (i % 7) as f32 * 0.48) + i as f32 * 0.62).sin();
                let w2 = 0.5 + 0.5 * (time_sec * (4.1 + (i % 5) as f32 * 0.36) + i as f32 * 1.35).cos();
                let base = (0.14 + 0.42 * w1 + 0.24 * w2) * envelope * tilt;
                let reactive = (live_peak * (0.62 + 0.55 * w1) + s * 0.42) * tilt;
                base.max(reactive).clamp(0.08, 1.0)
            } else {
                // Gentle breathing baseline when idle so the spectrum stays alive without jitter
                let wave = 0.5 + 0.5 * (time_sec * 1.5 - i as f32 * 0.36).sin();
                (0.09 + 0.11 * wave * envelope).clamp(0.08, 0.24)
            };
            let k = if target > self.audio_bars[i] { atk } else { rel };
            self.audio_bars[i] += (target - self.audio_bars[i]) * k;
            if self.audio_bars[i] >= self.audio_peaks[i] {
                self.audio_peaks[i] = self.audio_bars[i];
            } else {
                self.audio_peaks[i] = (self.audio_peaks[i] - clamped_dt * 0.48).max(self.audio_bars[i]);
            }
        }
    }

    pub fn set_target(&mut self, w: f32, h: f32, r: f32, y: f32, flare: f32) {
        self.width.target = w;
        self.height.target = h;
        self.radius.target = r;
        self.top_offset.target = y;
        self.flare.target = flare;
        self.pulse.target = 1.0;
    }

    pub fn trigger_tab_transition(&mut self, dir: f32) {
        let sign = if dir < 0.0 { -1.0 } else { 1.0 };
        self.tab_slide_x.value = (self.tab_slide_x.value * 0.25 + sign * 18.0).clamp(-24.0, 24.0);
        self.tab_slide_x.target = 0.0;
        self.tab_slide_x.velocity = 0.0;
        self.tab_alpha.value = 0.55;
        self.tab_alpha.target = 1.0;
        self.tab_alpha.velocity = 0.0;
    }

    pub fn step(&mut self, dt: f32, expanding: bool, speed: AnimationSpeed, reduce_motion: bool) -> bool {
        let sc = speed_scale(speed);
        let main_spec = if expanding { SPRING_EXPAND } else { SPRING_COLLAPSE };
        let mut active = false;
        active |= self.width.step(dt, main_spec, sc, reduce_motion);
        active |= self.height.step(dt, main_spec, sc, reduce_motion);
        active |= self.radius.step(dt, SPRING_MORPH, sc, reduce_motion);
        active |= self.top_offset.step(dt, SPRING_SNAPPY, sc, reduce_motion);
        active |= self.flare.step(dt, SPRING_SNAPPY, sc, reduce_motion);
        active |= self.pulse.step(dt, SPRING_BOUNCY, sc, reduce_motion);
        active |= self.content_alpha.step(dt, SPRING_SETTLE, sc, reduce_motion);
        active |= self.hover_bulge.step(dt, SPRING_BOUNCY, sc, reduce_motion);
        if self.tab_dot_x.target >= 0.0 {
            if self.tab_dot_x.value < 0.0 {
                self.tab_dot_x.snap(self.tab_dot_x.target);
            } else {
                active |= self.tab_dot_x.step(dt, SPRING_SNAPPY, sc, reduce_motion);
            }
        }
        active |= self.tab_slide_x.step(dt, SPRING_SNAPPY, sc, reduce_motion);
        active |= self.tab_alpha.step(dt, SPRING_SNAPPY, sc, reduce_motion);
        active |= self.lyric_scroll.step(dt, SPRING_GENTLE, sc, reduce_motion);
        active |= self.scrub_hover.step(dt, SPRING_SNAPPY, sc, reduce_motion);
        active |= self.art_scale.step(dt, SPRING_MORPH, sc, reduce_motion);
        active
    }

    pub fn is_animating(&self) -> bool {
        !(self.width.is_settled()
            && self.height.is_settled()
            && self.radius.is_settled()
            && self.top_offset.is_settled()
            && self.flare.is_settled()
            && self.pulse.is_settled()
            && self.content_alpha.is_settled()
            && self.hover_bulge.is_settled()
            && (self.tab_dot_x.target < 0.0 || self.tab_dot_x.is_settled())
            && self.tab_slide_x.is_settled()
            && self.tab_alpha.is_settled()
            && self.lyric_scroll.is_settled()
            && self.scrub_hover.is_settled()
            && self.art_scale.is_settled())
    }
}
