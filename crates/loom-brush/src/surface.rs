use crate::{
    grain::{hash, mix, ramp, rand},
    units,
};
use loom_core::Seed;
use loom_procgen::{Pixels, fibre_map, height_normal_map};
use loom_render::{
    Gpu, Hemisphere, Material, MaterialId, PbrSurface, Rim, Stylised, TextureId, Triplanar,
    Water as River,
};
use std::f32::consts::TAU;

/// What a shape is made of: a material with its own fine detail, coloured by whoever draws with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Surface {
    Soil,
    Stone,
    Wood,
    Bark,
    Leaf,
    Cloth,
    Corduroy,
    Check,
    Fur,
    Metal,
    Glow,
    Mark,
    Water,
}

const DETAIL: u32 = 128;
const WEAVE: Seed = Seed(0x7a1e);
const SKY_AND_GROUND: Hemisphere = Hemisphere {
    warm: [0.86, 1.02, 1.24],
    cool: [0.98, 0.70, 0.45],
};
fn grain(u: f32, v: f32, cells: i32, channel: i32) -> f32 {
    let (x, y) = (u * units::scalar(cells), v * units::scalar(cells));
    let (left, top) = (units::sample(x.floor()), units::sample(y.floor()));
    let at = |i: i32, j: i32| {
        rand(hash(
            (left + i).rem_euclid(cells) + 131 * channel,
            (top + j).rem_euclid(cells) - 57 * channel,
        ))
    };
    let across = ramp(0., 1., x - x.floor());
    mix(
        mix(at(0, 0), at(1, 0), across),
        mix(at(0, 1), at(1, 1), across),
        ramp(0., 1., y - y.floor()),
    )
}

fn layered(u: f32, v: f32, cells: i32, channel: i32) -> f32 {
    0.54 * grain(u, v, cells, channel)
        + 0.29 * grain(u, v, cells * 2, channel + 1)
        + 0.17 * grain(u, v, cells * 4, channel + 2)
}
fn stone(u: f32, v: f32) -> f32 {
    let pits = ramp(0.3, 0.12, grain(u, v, 19, 9));
    let strokes = grain(u, v, 9, 4) * grain(u, v, 26, 6);
    0.5 + 0.6 * (layered(u, v, 5, 1) - 0.5) + 0.22 * strokes - 0.26 * pits
}

fn planks(u: f32, v: f32) -> f32 {
    let bend = 0.5 * grain(u, v, 3, 21);
    let rings = 0.5 + 0.5 * ((u * 7. + bend) * TAU).sin();
    0.36 + 0.34 * rings + 0.3 * grain(u, v, 14, 22)
}
fn furrows(u: f32, v: f32) -> f32 {
    let bend = 0.55 * grain(u, v, 4, 31);
    let ridge = ((u * 8. + bend) * TAU).sin().abs();
    ridge.sqrt() * (0.62 + 0.38 * grain(u, v, 9, 33))
}
fn soil(u: f32, v: f32) -> f32 {
    let pebble = ramp(0.74, 0.88, grain(u, v, 23, 43));
    (0.2 + 0.52 * layered(u, v, 6, 41) + 0.42 * pebble).min(1.)
}
fn weave(u: f32, v: f32) -> f32 {
    let (x, y) = (u * 8., v * 8.);
    let over = units::sample(x.floor() + y.floor()).rem_euclid(2) == 0;
    let (along, across) = if over { (x, y) } else { (y, x) };
    let bow = |t: f32| (t.fract() * TAU * 0.5).sin().max(0.);
    0.16 + 0.68 * bow(across).sqrt() * (0.6 + 0.4 * bow(along)) + 0.16 * grain(u, v, 24, 51)
}

fn ribs(u: f32, v: f32) -> f32 {
    let rib = (u * 12. * TAU * 0.5).sin().abs();
    0.1 + 0.76 * rib.sqrt() + 0.14 * grain(u, v, 24, 81)
}

fn squares(u: f32, v: f32) -> f32 {
    let band = |t: f32| ramp(-0.12, 0.12, (t * 4. * TAU).sin());
    0.08 + 0.36 * (band(u) + band(v)) + 0.2 * weave(u, v)
}

fn hammered(u: f32, v: f32) -> f32 {
    0.62 + 0.34 * layered(u, v, 6, 61)
}

fn leaf(u: f32, v: f32) -> f32 {
    0.5 + 0.5 * layered(u, v, 5, 71)
}

fn bake(gpu: &mut Gpu, pixels: &Pixels) -> TextureId {
    gpu.texture(&pixels.rgba, pixels.size)
}

fn ground(texture: TextureId, roughness: f32, world_tiles: f32, bump: f32) -> PbrSurface {
    PbrSurface {
        colour: [1.25; 3],
        roughness,
        metallic: 0.,
        emissive: [0.; 3],
        texture,
        world_tiles,
        bump,
        hemisphere: Some(SKY_AND_GROUND),
    }
}
fn soft(fibre: TextureId, tiles: f32) -> Material {
    Material {
        colour: [1.22; 3],
        sheen: [0.; 3],
        roughness: 0.9,
        fuzz: 0.4,
        fibre,
        stylised: Stylised {
            wrap: Some(0.16),
            hemisphere: Some(SKY_AND_GROUND),
            rim: None,
            triplanar: Some(Triplanar { tiles }),
        },
    }
}

const RIM: Rim = Rim {
    colour: [1., 0.86, 0.62],
    strength: 0.6,
};
pub(crate) fn palette(gpu: &mut Gpu) -> Vec<(Surface, MaterialId)> {
    let mut all = fibres(gpu);
    all.extend(minerals(gpu));
    all.extend(lights(gpu));
    all
}

fn detail(gpu: &mut Gpu, relief: f32, floor: f32, height: fn(f32, f32) -> f32) -> TextureId {
    bake(gpu, &height_normal_map(DETAIL, relief, floor, height))
}

fn fibres(gpu: &mut Gpu) -> Vec<(Surface, MaterialId)> {
    let boards = soft(detail(gpu, 0.05, 0.62, planks), 1.);
    let plates = soft(detail(gpu, 0.09, 0.42, furrows), 1.);
    let mut leaves = soft(detail(gpu, 0.02, 0.8, leaf), 1.);
    leaves.roughness = 0.82;
    leaves.stylised.wrap = Some(0.42);
    leaves.stylised.triplanar = None;
    let mut cloth = soft(detail(gpu, 0.07, 0.68, weave), 1.5);
    cloth.colour = [1.05; 3];
    cloth.sheen = [0.012; 3];
    cloth.stylised.wrap = Some(0.2);
    cloth.stylised.rim = Some(RIM);
    let corduroy = Material {
        fibre: detail(gpu, 0.09, 0.5, ribs),
        ..cloth
    };
    let check = Material {
        fibre: detail(gpu, 0.012, 0.3, squares),
        colour: [1.35; 3],
        ..cloth
    };
    let mut fur = soft(bake(gpu, &fibre_map(WEAVE, DETAIL)), 0.85);
    fur.colour = [1.08; 3];
    fur.sheen = [0.034, 0.029, 0.022];
    fur.roughness = 1.;
    fur.fuzz = 0.55;
    fur.stylised.wrap = Some(0.34);
    fur.stylised.rim = Some(Rim {
        strength: 1.05,
        ..RIM
    });
    [
        (Surface::Wood, boards),
        (Surface::Bark, plates),
        (Surface::Leaf, leaves),
        (Surface::Cloth, cloth),
        (Surface::Corduroy, corduroy),
        (Surface::Check, check),
        (Surface::Fur, fur),
    ]
    .map(|(surface, material)| (surface, gpu.material(&material)))
    .to_vec()
}

fn minerals(gpu: &mut Gpu) -> Vec<(Surface, MaterialId)> {
    let soil = ground(detail(gpu, 0.024, 0.62, soil), 0.97, 0.62, 0.6);
    let stone = PbrSurface {
        colour: [1.6; 3],
        ..ground(detail(gpu, 0.045, 0.6, stone), 0.84, 0.72, 0.85)
    };
    let metal = PbrSurface {
        metallic: 0.82,
        ..ground(detail(gpu, 0.05, 0.86, hammered), 0.36, 0., 0.7)
    };
    [
        (Surface::Soil, soil),
        (Surface::Stone, stone),
        (Surface::Metal, metal),
    ]
    .map(|(surface, material)| (surface, gpu.surface(&material)))
    .to_vec()
}

fn lights(gpu: &mut Gpu) -> [(Surface, MaterialId); 3] {
    let plain = ground(gpu.texture(&[128, 128, 255, 255], (1, 1)), 1., 0., 0.);
    let glow = PbrSurface {
        colour: [0.2; 3],
        emissive: [3.4; 3],
        ..plain
    };
    let mark = PbrSurface {
        colour: [0.55; 3],
        emissive: [0.42; 3],
        ..plain
    };
    let river = River {
        deep: [0.022, 0.105, 0.120],
        shallow: [0.105, 0.310, 0.285],
        foam: [0.42, 0.47, 0.42],
        wave_scale: 0.9,
        wave_speed: 0.95,
        clarity: 0.6,
    };
    [
        (Surface::Glow, gpu.surface(&glow)),
        (Surface::Mark, gpu.surface(&mark)),
        (Surface::Water, gpu.water(&river)),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn baked_details_tile_without_seams_and_differ_between_surfaces() {
        let all = [
            stone, planks, furrows, soil, weave, ribs, squares, hammered, leaf,
        ];
        for (n, height) in all.into_iter().enumerate() {
            for step in 0..64_u8 {
                let t = f32::from(step) / 64.;
                assert!((height(0., t) - height(1., t)).abs() < 1e-3, "{n} at {t}");
                assert!((height(t, 0.) - height(t, 1.)).abs() < 1e-3, "{n} at {t}");
            }
        }
        let maps = all.map(|height| height_normal_map(32, 0.06, 0.5, height).rgba);
        for (n, map) in maps.iter().enumerate() {
            assert!(!maps.iter().skip(n + 1).any(|other| other == map));
        }
    }
}
