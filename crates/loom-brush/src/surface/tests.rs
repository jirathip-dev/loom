use super::*;
use crate::tests::plain::{bits, share, smooth};
use std::f64::consts::{PI, TAU as TURN};

const HEIGHTS: [fn(f32, f32) -> f32; 9] = [
    stone, planks, furrows, soil, weave, ribs, squares, hammered, leaf,
];

fn noise(u: f64, v: f64, cells: i32, channel: i32) -> f64 {
    let [x, y] = [u, v].map(|t| t * f64::from(cells));
    let [left, top] = [x, y].map(|t| (0..=cells).rfind(|n| f64::from(*n) <= t).unwrap_or(0));
    let [across, down] = [x - f64::from(left), y - f64::from(top)].map(|t| smooth(0., 1., t));
    let at = |i: i32, j: i32| {
        let (column, row) = ((left + i) % cells, (top + j) % cells);
        share(bits(column + 131 * channel, row - 57 * channel), 0)
    };
    let above = (1. - across) * at(0, 0) + across * at(1, 0);
    let below = (1. - across) * at(0, 1) + across * at(1, 1);
    (1. - down) * above + down * below
}

fn layers(u: f64, v: f64, cells: i32, channel: i32) -> f64 {
    let layer = |n: i32| noise(u, v, cells << n, channel + n);
    0.54 * layer(0) + 0.29 * layer(1) + 0.17 * layer(2)
}

fn thread(t: f64) -> f64 {
    (PI * (t - t.floor())).sin()
}

fn woven(u: f64, v: f64) -> f64 {
    let (x, y) = (8. * u, 8. * v);
    let crossed = (x.floor() + y.floor()) % 2. != 0.;
    let (along, across) = if crossed { (y, x) } else { (x, y) };
    let round = thread(across).sqrt() * (0.6 + 0.4 * thread(along));
    0.16 + 0.68 * round + 0.16 * noise(u, v, 24, 51)
}

fn heights(u: f64, v: f64) -> [f64; 9] {
    let pits = 1. - smooth(0.12, 0.3, noise(u, v, 19, 9));
    let strokes = noise(u, v, 9, 4) * noise(u, v, 26, 6);
    let rings = (TURN * (7. * u + 0.5 * noise(u, v, 3, 21))).sin();
    let ridge = (TURN * (8. * u + 0.55 * noise(u, v, 4, 31))).sin().abs();
    let pebble = smooth(0.74, 0.88, noise(u, v, 23, 43));
    let band = |t: f64| smooth(-0.12, 0.12, (4. * TURN * t).sin());
    [
        0.2 + 0.6 * layers(u, v, 5, 1) + 0.22 * strokes - 0.26 * pits,
        0.53 + 0.17 * rings + 0.3 * noise(u, v, 14, 22),
        ridge.sqrt() * (0.62 + 0.38 * noise(u, v, 9, 33)),
        (0.2 + 0.52 * layers(u, v, 6, 41) + 0.42 * pebble).min(1.),
        woven(u, v),
        0.1 + 0.76 * (12. * PI * u).sin().abs().sqrt() + 0.14 * noise(u, v, 24, 81),
        0.08 + 0.36 * (band(u) + band(v)) + 0.2 * woven(u, v),
        0.62 + 0.34 * layers(u, v, 6, 61),
        0.5 + 0.5 * layers(u, v, 5, 71),
    ]
}

#[test]
fn each_detail_is_as_high_as_a_second_account_says() {
    for (row, column) in (0..61_u8).flat_map(|row| (0..61_u8).map(move |column| (row, column))) {
        let [u, v] = [column, row].map(|n| (f32::from(n) + 0.31) / 61.7);
        let own = HEIGHTS.map(|height| f64::from(height(u, v)));
        let plain = heights(u.into(), v.into());
        for (n, (own, plain)) in own.into_iter().zip(plain).enumerate() {
            assert!(
                (own - plain).abs() < 2e-3,
                "{n} at {u} {v}: {own}, not {plain}"
            );
        }
    }
}

#[test]
fn baked_details_tile_without_seams_and_differ_between_surfaces() {
    for (n, height) in HEIGHTS.into_iter().enumerate() {
        for step in 0..64_u8 {
            let t = f32::from(step) / 64.;
            assert!((height(0., t) - height(1., t)).abs() < 1e-3, "{n} at {t}");
            assert!((height(t, 0.) - height(t, 1.)).abs() < 1e-3, "{n} at {t}");
        }
    }
    let maps = HEIGHTS.map(|height| height_normal_map(32, 0.06, 0.5, height).rgba);
    for (n, map) in maps.iter().enumerate() {
        assert!(!maps.iter().skip(n + 1).any(|other| other == map));
    }
}

const WARM: Hemisphere = Hemisphere {
    warm: [0.86, 1.02, 1.24],
    cool: [0.98, 0.70, 0.45],
};

fn cloth(
    colour: f32,
    sheen: [f32; 3],
    [roughness, fuzz, wrap]: [f32; 3],
) -> impl Fn(TextureId, Option<f32>, Option<f32>) -> Material {
    move |fibre, rim, tiles| Material {
        colour: [colour; 3],
        sheen,
        roughness,
        fuzz,
        fibre,
        stylised: Stylised {
            wrap: Some(wrap),
            hemisphere: Some(WARM),
            rim: rim.map(|strength| Rim {
                colour: [1., 0.86, 0.62],
                strength,
            }),
            triplanar: tiles.map(|tiles| Triplanar { tiles }),
        },
    }
}

#[test]
fn each_surface_is_the_material_its_table_says_with_a_detail_of_its_own() -> Result<(), String> {
    let mut gpu = Gpu::recording((8, 8)).map_err(|why| why.to_string())?;
    let own = fibres(&mut gpu);
    let details = own.map(|(_, material)| material.fibre);
    let [wood, bark, leaf, woven, ribbed, checked, hairy] = details;
    let hard = cloth(1.22, [0.; 3], [0.9, 0.4, 0.16]);
    let soft = |colour| cloth(colour, [0.012; 3], [0.9, 0.4, 0.2]);
    let fur = cloth(1.08, [0.034, 0.029, 0.022], [1., 0.55, 0.34]);
    let table = [
        (Surface::Wood, hard(wood, None, Some(1.))),
        (Surface::Bark, hard(bark, None, Some(1.))),
        (
            Surface::Leaf,
            cloth(1.22, [0.; 3], [0.82, 0.4, 0.42])(leaf, None, None),
        ),
        (Surface::Cloth, soft(1.05)(woven, Some(0.6), Some(1.5))),
        (Surface::Corduroy, soft(1.05)(ribbed, Some(0.6), Some(1.5))),
        (Surface::Check, soft(1.35)(checked, Some(0.6), Some(1.5))),
        (Surface::Fur, fur(hairy, Some(1.05), Some(0.85))),
    ];
    assert_eq!(own, table);
    let stone = minerals(&mut gpu);
    let plain = lights(&mut gpu);
    let details = details.into_iter().chain(stone.map(|(_, one)| one.texture));
    let details: Vec<_> = details.chain([plain[0].1.texture]).collect();
    let of = |colour: f32, [roughness, metallic, emissive, world_tiles, bump]: [f32; 5]| {
        move |texture| PbrSurface {
            colour: [colour; 3],
            roughness,
            metallic,
            emissive: [emissive; 3],
            texture,
            world_tiles,
            bump,
            hemisphere: Some(WARM),
        }
    };
    let own: Vec<_> = stone.into_iter().chain(plain).collect();
    let table = [
        (Surface::Soil, of(1.25, [0.97, 0., 0., 0.62, 0.6])),
        (Surface::Stone, of(1.6, [0.84, 0., 0., 0.72, 0.85])),
        (Surface::Metal, of(1.25, [0.36, 0.82, 0., 0., 0.7])),
        (Surface::Glow, of(0.2, [1., 0., 3.4, 0., 0.])),
        (Surface::Mark, of(0.55, [1., 0., 0.42, 0., 0.])),
    ];
    for ((surface, own), (named, plain)) in own.iter().zip(table) {
        assert_eq!((*surface, *own), (named, plain(own.texture)));
    }
    assert_eq!((details.len(), own.len()), (10 + 1, 5));
    for (n, one) in details.iter().enumerate() {
        assert!(!details.iter().skip(n + 1).any(|other| other == one), "{n}");
    }
    Ok(())
}

#[test]
fn every_surface_has_a_material_of_its_own() -> Result<(), String> {
    let mut gpu = Gpu::recording((8, 8)).map_err(|why| why.to_string())?;
    let brushes = crate::Brushes::new(&mut gpu);
    let all = [
        Surface::Soil,
        Surface::Stone,
        Surface::Wood,
        Surface::Bark,
        Surface::Leaf,
        Surface::Cloth,
        Surface::Corduroy,
        Surface::Check,
        Surface::Fur,
        Surface::Metal,
        Surface::Glow,
        Surface::Mark,
        Surface::Water,
    ];
    let materials: Vec<_> = all.iter().filter_map(|of| brushes.material(*of)).collect();
    assert_eq!(materials.len(), all.len());
    for (n, one) in materials.iter().enumerate() {
        assert!(
            !materials.iter().skip(n + 1).any(|other| other == one),
            "{n}"
        );
    }
    assert_eq!(crate::Brushes::dry().material(Surface::Soil), None);
    Ok(())
}
