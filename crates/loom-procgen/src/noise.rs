use glam::Vec2;
use loom_core::Seed;

#[derive(Clone, Copy, Debug)]
pub struct Noise {
    seed: u64,
    layer: u64,
}

impl Noise {
    pub const fn new(seed: Seed, layer: u64) -> Self {
        Self {
            seed: seed.0,
            layer,
        }
    }

    pub fn unit(self) -> f32 {
        self.lattice(0.0, 0.0)
    }

    pub(crate) fn lattice(self, x: f32, z: f32) -> f32 {
        let mut h = mix(self.seed ^ mix(self.layer));
        h = mix(h ^ u64::from(canonical_bits(x)));
        h = mix(h ^ u64::from(canonical_bits(z)).rotate_left(32));
        f32::from(u16::try_from(h >> 48).unwrap_or(0)) / 65_536.0
    }

    fn value(self, p: Vec2, period: Option<f32>) -> f32 {
        let wrap = |v: f32| period.map_or(v, |cells| v.rem_euclid(cells));
        let x = libm::floorf(p.x);
        let z = libm::floorf(p.y);
        let (fx, fz) = (fade(p.x - x), fade(p.y - z));
        let (x0, x1, z0, z1) = (wrap(x), wrap(x + 1.0), wrap(z), wrap(z + 1.0));
        let top = lerp(self.lattice(x0, z0), self.lattice(x1, z0), fx);
        let bottom = lerp(self.lattice(x0, z1), self.lattice(x1, z1), fx);
        lerp(top, bottom, fz)
    }

    pub fn fbm(self, p: Vec2, octaves: u32) -> f32 {
        self.layered(p, octaves, None)
    }

    pub fn tiled_fbm(self, p: Vec2, octaves: u32, period: f32) -> f32 {
        self.layered(p, octaves, Some(period))
    }

    fn layered(self, p: Vec2, octaves: u32, period: Option<f32>) -> f32 {
        let (mut sum, mut total, mut amp, mut at, mut cells) = (0.0, 0.0, 1.0, p, period);
        for octave in 0..octaves {
            let layer = Self {
                layer: self.layer ^ (u64::from(octave) << 40),
                ..self
            };
            sum += amp * layer.value(at, cells);
            total += amp;
            amp *= 0.5;
            at *= 2.0;
            cells = cells.map(|c| c * 2.0);
        }
        ((sum / total - 0.5) * 2.2 + 0.5).clamp(0.0, 1.0)
    }
}

pub(crate) fn canonical_bits(v: f32) -> u32 {
    (v + 0.0).to_bits()
}

const fn mix(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

pub(crate) fn fade(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

pub fn smoothstep(from: f32, to: f32, x: f32) -> f32 {
    fade(((x - from) / (to - from)).clamp(0.0, 1.0))
}

/// A seeded channel for continuous local variation, sampled in world metres.
#[derive(Clone, Copy, Debug)]
pub struct Field(Noise);

impl Field {
    /// Choose a stable channel independent of sampling order.
    #[must_use]
    pub const fn new(seed: Seed, channel: u64) -> Self {
        Self(Noise::new(seed, channel))
    }

    /// Four octaves in 0..=1, or neutral grey for invalid coordinates or wavelength.
    #[must_use]
    pub fn sample(self, at: Vec2, wavelength: f32) -> f32 {
        let cells = at / wavelength;
        if wavelength <= 0.0 || !wavelength.is_finite() || !(cells * 8.0).is_finite() {
            return 0.5;
        }
        self.0.fbm(cells, 4)
    }
}

#[cfg(test)]
mod field_tests {
    use super::*;

    #[test]
    fn sampling_is_stable_bounded_and_continuous() {
        let field = Field::new(Seed(27), 1);
        let duplicate = Field::new(Seed(27), 1);
        for wavelength in [0.25_f32, 7.0, 64.0] {
            let mut forward = Vec::new();
            let mut low = f32::INFINITY;
            let mut high = f32::NEG_INFINITY;
            for i in -80_i16..80 {
                let at = Vec2::new(f32::from(i) * 1.37, 2.4 - f32::from(i) * 0.53);
                let value = field.sample(at, wavelength);
                assert!(value.is_finite());
                assert!((0.0..=1.0).contains(&value));
                let delta =
                    (field.sample(at + Vec2::X * (wavelength * 0.001), wavelength) - value).abs();
                assert!(delta < 0.05);
                assert_eq!(value.to_bits(), duplicate.sample(at, wavelength).to_bits());
                low = low.min(value);
                high = high.max(value);
                forward.push((at, value.to_bits()));
            }
            assert!(high - low > 0.2);
            for (at, bits) in forward.into_iter().rev() {
                assert_eq!(field.sample(at, wavelength).to_bits(), bits);
            }
        }
        assert_eq!(
            field.sample(Vec2::new(-0.0, -0.0), 7.0).to_bits(),
            field.sample(Vec2::ZERO, 7.0).to_bits()
        );
        for coord in [-10_000.0_f32, -512.5, 0.0, 512.5, 10_000.0] {
            let value = field.sample(Vec2::new(coord, -coord), 13.0);
            assert!(value.is_finite() && (0.0..=1.0).contains(&value));
        }
    }

    #[test]
    fn distinct_seeds_and_channels_vary() {
        let base = Field::new(Seed(27), 1);
        let other_seed = Field::new(Seed(28), 1);
        let other_channel = Field::new(Seed(27), 2);
        let mut seed_diff = 0_u32;
        let mut channel_diff = 0_u32;
        for i in -20_i16..20 {
            let at = Vec2::new(f32::from(i) * 3.1, f32::from(i) * -1.7);
            let a = base.sample(at, 7.0);
            if a.to_bits() != other_seed.sample(at, 7.0).to_bits() {
                seed_diff += 1;
            }
            if a.to_bits() != other_channel.sample(at, 7.0).to_bits() {
                channel_diff += 1;
            }
        }
        assert!(seed_diff > 30);
        assert!(channel_diff > 30);
    }

    #[test]
    fn invalid_inputs_return_neutral_grey() {
        let field = Field::new(Seed(27), 1);
        let neutral = 0.5_f32.to_bits();
        for wavelength in [0.0, -0.0, -7.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(field.sample(Vec2::ONE, wavelength).to_bits(), neutral);
        }
        for bad in [
            Vec2::new(f32::NAN, 0.0),
            Vec2::new(0.0, f32::NAN),
            Vec2::new(f32::INFINITY, 1.0),
            Vec2::new(1.0, f32::NEG_INFINITY),
            Vec2::splat(f32::MAX),
        ] {
            assert_eq!(field.sample(bad, 1.0).to_bits(), neutral);
        }
        assert_eq!(
            field.sample(Vec2::ONE, f32::MIN_POSITIVE).to_bits(),
            neutral
        );
    }
}
