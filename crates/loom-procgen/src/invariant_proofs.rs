use std::collections::BTreeMap;

use glam::Vec2;
use loom_core::Seed;

use crate::fibre::shade;
use crate::mesh::byte;
use crate::noise::{Field, Noise, canonical_bits, fade, lerp, smoothstep};
use crate::recipe::{Biome, BiomeId, Hem, Map, RecipeError, Relief, River};
use crate::sky::{Sky, SkyKey, towards};

fn any_quantized(step: f32) -> f32 {
    let q: i8 = kani::any();
    f32::from(q) * step
}

fn any_hour() -> f32 {
    let eighths: u8 = kani::any();
    kani::assume(eighths < 192);
    f32::from(eighths) * 0.125
}

#[kani::proof]
fn noise_lattice_in_half_open_unit_interval() {
    let noise = Noise::new(Seed(kani::any()), kani::any());
    let value = noise.lattice(kani::any(), kani::any());
    assert!(value.is_finite());
    assert!((0.0..1.0).contains(&value));
}

#[kani::proof]
fn noise_lattice_coordinate_bits_canonicalize_signed_zero() {
    assert_eq!(canonical_bits(-0.0), canonical_bits(0.0));
    assert_eq!(canonical_bits(0.0), 0);
    let v: f32 = kani::any();
    kani::assume(!v.is_nan() && v != 0.0);
    assert_eq!(canonical_bits(v), v.to_bits());
}

#[kani::proof]
fn fade_bounded_with_exact_ends() {
    let t = any_quantized(0.015_625);
    kani::assume((0.0..=1.0).contains(&t));
    let v = fade(t);
    assert!((0.0..=1.0).contains(&v));
    assert_eq!(fade(0.0), 0.0);
    assert_eq!(fade(1.0), 1.0);
}

#[kani::proof]
#[kani::unwind(4)]
fn lerp_of_unit_values_stays_in_unit_interval() {
    let [a, b, t] = [0.0625, 0.0625, 0.015_625].map(any_quantized);
    kani::assume([a, b, t].iter().all(|v| (0.0..=1.0).contains(v)));
    let v = lerp(a, b, t);
    assert!((0.0..=1.0).contains(&v));
    assert_eq!(lerp(a, b, 0.0), a);
}

#[kani::proof]
fn smoothstep_clamps_outside_its_edges() {
    let from = any_quantized(0.125);
    let to = any_quantized(0.125);
    let x = any_quantized(0.125);
    kani::assume(from < to);
    let v = smoothstep(from, to, x);
    assert!((0.0..=1.0).contains(&v));
    if x <= from {
        assert_eq!(v, 0.0);
    }
    if x >= to {
        assert_eq!(v, 1.0);
    }
}

#[kani::proof]
#[kani::unwind(6)]
fn field_sample_invalid_wavelength_returns_neutral_grey() {
    let field = Field::new(Seed(kani::any()), kani::any());
    let at = Vec2::new(kani::any(), kani::any());
    kani::assume(at.x.is_normal() && at.y.is_normal());
    for wavelength in [0.0, -0.0, -f32::MIN_POSITIVE, -7.0, f32::MIN] {
        assert_eq!(field.sample(at, wavelength).to_bits(), 0.5_f32.to_bits());
    }
}

#[kani::proof]
#[kani::unwind(4)]
fn field_sample_non_finite_point_returns_neutral_grey() {
    let field = Field::new(Seed(kani::any()), kani::any());
    let other: f32 = kani::any();
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        for wavelength in [1.0, 7.0, 64.0] {
            let neutral = 0.5_f32.to_bits();
            assert_eq!(
                field.sample(Vec2::new(bad, other), wavelength).to_bits(),
                neutral
            );
            assert_eq!(
                field.sample(Vec2::new(other, bad), wavelength).to_bits(),
                neutral
            );
        }
    }
}

fn valid_map(biomes: Vec<BiomeId>) -> Map {
    Map {
        size: (64, 48),
        relief: Relief {
            height: 6.0,
            span: 20.0,
            octaves: 4,
        },
        river: River {
            width: 3.0,
            depth: 1.0,
            bend: 5.0,
        },
        hem: Hem {
            width: 4.0,
            rise: 2.0,
        },
        moisture_span: 30.0,
        biomes,
    }
}

#[kani::proof]
#[kani::unwind(12)]
fn map_check_ok_only_for_valid_ranges() {
    let known = BiomeId(7);
    let mut biomes = BTreeMap::new();
    biomes.insert(known, Biome::default());
    let map = Map {
        size: (kani::any(), kani::any()),
        relief: Relief {
            height: kani::any(),
            span: kani::any(),
            octaves: kani::any(),
        },
        river: River {
            width: kani::any(),
            depth: kani::any(),
            bend: kani::any(),
        },
        hem: Hem {
            width: kani::any(),
            rise: kani::any(),
        },
        moisture_span: kani::any(),
        biomes: vec![known],
    };
    if map.check(&biomes).is_ok() {
        let (x, z) = map.size;
        assert!((1..=u32::from(u16::MAX)).contains(&x));
        assert!((1..=u32::from(u16::MAX)).contains(&z));
        for v in [
            map.relief.height,
            map.relief.span,
            map.river.width,
            map.river.depth,
            map.river.bend,
            map.hem.width,
            map.hem.rise,
            map.moisture_span,
        ] {
            assert!(v.is_finite());
        }
        assert!(map.relief.height >= 0.0 && map.relief.span > 0.0);
        assert!((1..=12).contains(&map.relief.octaves));
        assert!(map.river.width >= 0.0 && map.river.depth >= 0.0);
        assert!(map.hem.width >= 0.0 && map.hem.rise >= 0.0 && map.moisture_span > 0.0);
    }
}

#[kani::proof]
#[kani::unwind(12)]
fn map_check_refuses_empty_or_unknown_biomes() {
    let known = BiomeId(7);
    let mut biomes = BTreeMap::new();
    biomes.insert(known, Biome::default());
    assert!(matches!(
        valid_map(Vec::new()).check(&biomes),
        Err(RecipeError::NoBiomes)
    ));
    let first = BiomeId(kani::any());
    let second = BiomeId(kani::any());
    let result = valid_map(vec![first, second]).check(&biomes);
    if first != known {
        assert!(matches!(result, Err(RecipeError::UnknownBiome(id)) if id == first));
    } else if second != known {
        assert!(matches!(result, Err(RecipeError::UnknownBiome(id)) if id == second));
    } else {
        assert!(result.is_ok());
    }
}

#[kani::proof]
#[kani::unwind(4)]
fn sky_colours_without_keys_are_dark() {
    let sky = Sky { keys: Vec::new() };
    let hour: f32 = kani::any();
    assert_eq!(sky.colours(hour), [[0.0; 3]; 3]);
}

#[kani::proof]
#[kani::unwind(4)]
fn sky_colours_blend_stays_between_its_keys() {
    let key = |at: f32, c: f32| SkyKey {
        at,
        light: [c; 3],
        sky: [c; 3],
        ambient: [c; 3],
    };
    let sky = Sky {
        keys: vec![key(6.0, 0.25), key(18.0, 0.75)],
    };
    let [light, _, _] = sky.colours(any_hour());
    assert!(light[0].is_finite());
    assert!((0.25..=0.75).contains(&light[0]));
}

#[kani::proof]
#[kani::unwind(25)]
fn sky_light_is_a_unit_direction_above_the_horizon() {
    for hour in 0..24_u8 {
        let towards = towards(f32::from(hour));
        assert!((towards.length_squared() - 1.0).abs() < 1.0e-5);
        assert!(towards.y > 0.0);
    }
}

#[kani::proof]
fn height_normal_map_shade_never_drops_below_its_floor() {
    let floor = any_quantized(0.0625);
    let height = any_quantized(0.0625);
    kani::assume((0.0..=1.0).contains(&height));
    assert!(shade(floor, height) >= byte(floor));
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert_eq!(shade(bad, height), byte(height));
    }
}
