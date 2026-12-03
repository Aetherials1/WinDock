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
            && self.hover_bulge.is_settled())
    }
}
