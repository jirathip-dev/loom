use glam::Vec2;

const HALVES: [f64; 13] = [
    1.0,
    0.5,
    0.25,
    0.125,
    0.0625,
    0.031_25,
    0.015_625,
    0.007_812_5,
    0.003_906_25,
    0.001_953_125,
    0.000_976_562_5,
    0.000_488_281_25,
    0.000_244_140_625,
];

fn mixed(z: u64) -> u64 {
    let z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let z = (z ^ (z / (1 << 30))).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    let z = (z ^ (z / (1 << 27))).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z / (1 << 31))
}

/// The value at a whole point of a noise layer, 0 to 1.
pub fn lattice(seed: u64, layer: u64, x: f32, z: f32) -> f64 {
    let bits = |v: f32| u64::from(if v == 0.0 { 0 } else { v.to_bits() });
    let first = mixed(seed ^ mixed(layer));
    let second = mixed(first ^ bits(x));
    let turned = (bits(z) % (1 << 32)) * (1 << 32);
    let high = mixed(second ^ turned) / (1 << 48);
    f64::from(u32::try_from(high).unwrap()) / 65_536.0
}

pub fn eased(t: f64) -> f64 {
    3.0 * t.powi(2) - 2.0 * t.powi(3)
}

/// Octaves of smoothed lattice values, stretched about one half and not yet clamped.
pub fn stretched(seed: u64, layer: u64, p: Vec2, octaves: u8, period: Option<f32>) -> f64 {
    let (mut sum, mut total) = (0.0, 0.0);
    let mut scale = 1.0_f32;
    for octave in 0..octaves {
        let at = p * scale;
        let low = at.floor();
        let around = |v: f32| period.map_or(v, |cells| v.rem_euclid(cells * scale));
        let part = [at.x - low.x, at.y - low.y].map(|t| eased(t.into()));
        let mut value = 0.0;
        for (dx, dz) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
            let share = |on: f32, t: f64| if on > 0.0 { t } else { 1.0 - t };
            let (x, z) = (around(low.x + dx), around(low.y + dz));
            let own = layer ^ (u64::from(octave) * (1 << 40));
            value += share(dx, part[0]) * share(dz, part[1]) * lattice(seed, own, x, z);
        }
        let weight = HALVES[usize::from(octave)];
        sum += weight * value;
        total += weight;
        scale *= 2.0;
    }
    0.5 + 2.2 * (sum / total - 0.5)
}

pub fn fbm(seed: u64, layer: u64, p: Vec2, octaves: u8, period: Option<f32>) -> f64 {
    stretched(seed, layer, p, octaves, period).clamp(0.0, 1.0)
}
