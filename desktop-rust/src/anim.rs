use crate::gfx::Rgba;

#[derive(Clone, Copy, Debug)]
pub struct SpringSpec {
    pub stiffness: f32,
    pub damping: f32,
}

/// Crisp subtle ~1.5% elastic settle for Island expand morphs.
pub const ISLAND_EXPAND: SpringSpec = SpringSpec {
    stiffness: 340.0,
    damping: 29.5,
};

/// Critically damped zero-bounce glide home for Island collapse morphs.
pub const ISLAND_COLLAPSE: SpringSpec = SpringSpec {
    stiffness: 390.0,
    damping: 39.5,
};

/// Snappy critically damped spring for tab pills, toggles, crosshair, and HUD bars.
pub const UI_SNAPPY: SpringSpec = SpringSpec {
    stiffness: 360.0,
    damping: 37.5,
};

/// Silky damped spring for smooth wheel scrolling.
pub const SCROLL_SMOOTH: SpringSpec = SpringSpec {
    stiffness: 260.0,
    damping: 32.0,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spring {
    pub value: f32,
    pub velocity: f32,
}

impl Default for Spring {
    fn default() -> Self {
        Self::new(0.0)
    }
}

impl Spring {
    pub const fn new(initial: f32) -> Self {
        Self {
            value: initial,
            velocity: 0.0,
        }
    }

    pub fn snap(&mut self, value: f32) {
        self.value = value;
        self.velocity = 0.0;
    }

    /// Semi-implicit Euler spring integration substepped at <= 1/240s
    /// so 60Hz, 120Hz, 144Hz, and 240Hz displays feel identical.
    pub fn step(&mut self, target: f32, stiffness: f32, damping: f32, dt: f32) {
        let dt = dt.clamp(0.0, 0.05);
        if dt <= 0.0 {
            return;
        }
        const MAX_SUBSTEP: f32 = 1.0 / 240.0;
        let steps = ((dt / MAX_SUBSTEP).ceil() as u32).clamp(1, 16);
        let h = dt / steps as f32;
        for _ in 0..steps {
            let accel = stiffness * (target - self.value) - damping * self.velocity;
            self.velocity += accel * h;
            self.value += self.velocity * h;
        }
        if !self.value.is_finite() || !self.velocity.is_finite() {
            self.snap(target);
        }
    }

    pub fn step_spec(&mut self, target: f32, spec: SpringSpec, dt: f32) {
        self.step(target, spec.stiffness, spec.damping, dt);
    }

    pub fn is_settled(&self, target: f32, pos_eps: f32, vel_eps: f32) -> bool {
        (self.value - target).abs() <= pos_eps && self.velocity.abs() <= vel_eps
    }

    pub fn settle_if_close(&mut self, target: f32, pos_eps: f32, vel_eps: f32) -> bool {
        if self.is_settled(target, pos_eps, vel_eps) {
            self.snap(target);
            true
        } else {
            false
        }
    }
}

pub fn exp_smooth(cur: f32, target: f32, rate: f32, dt: f32) -> f32 {
    let dt = dt.clamp(0.0, 0.05);
    cur + (target - cur) * (1.0 - (-rate * dt).exp())
}

pub fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let diff = edge1 - edge0;
    if diff.abs() < 1e-6 {
        return if x >= edge1 { 1.0 } else { 0.0 };
    }
    let t = ((x - edge0) / diff).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub fn lerp_rgba(a: Rgba, b: Rgba, t: f32) -> Rgba {
    let t = t.clamp(0.0, 1.0);
    let lerp = |x: u8, y: u8| -> u8 {
        ((x as f32) + ((y as f32) - (x as f32)) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Rgba::new(
        lerp(a.r, b.r),
        lerp(a.g, b.g),
        lerp(a.b, b.b),
        lerp(a.a, b.a),
    )
}
