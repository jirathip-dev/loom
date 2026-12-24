#[cfg(kani)]
mod proofs;

pub(crate) const LONGEST_SECS: f32 = 600.0;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Ramp {
    from: f32,
    to: f32,
    total: u32,
    left: u32,
}

impl Ramp {
    pub(crate) const fn fixed(value: f32) -> Self {
        Self {
            from: value,
            to: value,
            total: 0,
            left: 0,
        }
    }

    pub(crate) const fn aim(&mut self, to: f32, frames: u32) {
        *self = Self {
            from: self.now(),
            to,
            total: frames,
            left: frames,
        };
    }

    pub(crate) const fn take_over(&mut self, value: f32, frames: u32) {
        *self = Self::fixed(self.now() + value);
        self.aim(0.0, frames);
    }

    pub(crate) const fn next(&mut self) -> f32 {
        let value = self.now();
        self.left = self.left.saturating_sub(1);
        value
    }

    const fn now(&self) -> f32 {
        if self.left == 0 {
            return self.to;
        }
        let gone = float(self.total - self.left) / float(self.total);
        self.from + (self.to - self.from) * gone
    }

    pub(crate) const fn left(&self) -> u32 {
        self.left
    }

    pub(crate) const fn settled(&self) -> bool {
        self.left == 0
    }
}

pub(crate) const fn clean(value: f32, low: f32, high: f32) -> f32 {
    if value.is_finite() {
        value.clamp(low, high)
    } else {
        low
    }
}

pub(crate) const fn volume(value: f32) -> f32 {
    clean(value, 0.0, 8.0)
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a clean length times a clean rate lies far inside u32"
)]
pub(crate) fn frames(secs: f32, rate: u32) -> u32 {
    (clean(secs, 0.0, LONGEST_SECS) * float(rate)).round() as u32
}

#[expect(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    reason = "a frame count is a ratio's term; a part in 2^24 is inaudible"
)]
pub(crate) const fn float(n: u32) -> f32 {
    n as f32
}

pub(crate) fn limit(sample: f32) -> f32 {
    const KNEE: f32 = 0.8;
    let over = sample.abs() - KNEE;
    if sample.is_nan() {
        0.0
    } else if over <= 0.0 {
        sample
    } else if over.is_infinite() {
        1.0_f32.copysign(sample)
    } else {
        let room = 1.0 - KNEE;
        (KNEE + room * (over / (room + over))).copysign(sample)
    }
}
