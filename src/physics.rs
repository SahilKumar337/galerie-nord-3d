/// Apple WWDC18-inspired critically damped & velocity-preserving springs.
/// Every animation reads and integrates from live on-screen state so all transitions
/// are 100% interruptible mid-flight with zero jumps.

#[derive(Clone, Copy, Debug)]
pub struct Spring {
    pub value: f32,
    pub target: f32,
    pub velocity: f32,
    pub damping_ratio: f32,
    pub response: f32,
}

impl Spring {
    pub fn new(initial: f32, damping_ratio: f32, response: f32) -> Self {
        Self {
            value: initial,
            target: initial,
            velocity: 0.0,
            damping_ratio,
            response,
        }
    }

    pub fn snap(&mut self, value: f32) {
        self.value = value;
        self.target = value;
        self.velocity = 0.0;
    }

    pub fn step(&mut self, dt: f32, reduced_motion: bool) -> bool {
        if reduced_motion {
            let moved = (self.target - self.value).abs() > 1e-4;
            self.value = self.target;
            self.velocity = 0.0;
            return moved;
        }

        let omega = 2.0 * std::f32::consts::PI / self.response.max(0.06);
        let stiffness = omega * omega;
        let damping = 2.0 * self.damping_ratio * omega;

        // Sub-step integration keeps high stiffness springs unconditionally stable across 60Hz/120Hz & variable frame rates
        let sub_steps = 4;
        let clamped_dt = dt.min(0.040);
        let sub_dt = clamped_dt / (sub_steps as f32);
        for _ in 0..sub_steps {
            let accel = (self.target - self.value) * stiffness - self.velocity * damping;
            self.velocity += accel * sub_dt;
            self.value += self.velocity * sub_dt;
        }

        let active = (self.target - self.value).abs() > 0.00025 || self.velocity.abs() > 0.0006;
        if !active {
            self.value = self.target;
            self.velocity = 0.0;
        }
        active
    }
}
