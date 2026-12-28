use glam::Vec3;

use super::{Coat, MAX_ROOTS, Root, thinned};
use crate::Vertex;
use crate::cases::Cases;

const GOLDEN: u32 = 0x9E37_79B9;

fn scrambled(seed: u32, index: u32) -> u32 {
    let turned = seed % (1 << 16) * (1 << 16) + seed / (1 << 16);
    let x = turned ^ index.wrapping_mul(0x9E37_79B1);
    let x = (x ^ (x / (1 << 16))).wrapping_mul(0x85EB_CA6B);
    let x = (x ^ (x / (1 << 13))).wrapping_mul(0xC2B2_AE35);
    x ^ (x / (1 << 16))
}

fn share_of(bits: u32) -> f64 {
    f64::from(bits / 256) / 16_777_216.0
}

fn any_vertex(cases: &mut Cases) -> Vertex {
    let mut byte = || u8::try_from(cases.below(256)).unwrap();
    let colour = [byte(), byte(), byte(), byte()];
    let mut metres = || f32::from(cases.below(401)) / 100.0 - 2.0;
    Vertex {
        at: [metres(), metres(), metres()],
        normal: [0.0, 1.0, 0.0],
        uv: [0.0; 2],
        colour,
    }
}

fn slot(index: u32) -> usize {
    usize::try_from(index).unwrap()
}

struct Skin {
    vertices: Vec<Vertex>,
    mask: Vec<f32>,
}

impl Skin {
    fn grows(&self, index: u32) -> f64 {
        self.mask
            .get(slot(index))
            .map_or(1.0, |&grows| f64::from(grows))
    }

    fn area(&self, corners: [u32; 3]) -> f64 {
        let [a, b, c] = corners.map(|i| Vec3::from(self.vertices[slot(i)].at).as_dvec3());
        let sides = [a.distance(b), b.distance(c), c.distance(a)];
        let half = sides.iter().sum::<f64>() / 2.0;
        let product: f64 = sides.iter().map(|side| half - side).product();
        (half * product).max(0.0).sqrt()
    }
}

fn plain(coat: &Coat, skin: &Skin, triangles: &[[u32; 3]]) -> Vec<Option<(Root, f64)>> {
    let mut end = 0.0;
    let mut grown = Vec::new();
    for &corners in triangles {
        let area = skin.area(corners);
        if area > 1e-6 && corners.iter().any(|&i| skin.grows(i) >= 0.05) {
            end += area;
            grown.push((end, corners));
        }
    }
    let count = (0_u32..).take_while(|n| f64::from(n + 1) <= end * f64::from(coat.density));
    let mut roots = Vec::new();
    for i in count {
        let place = scrambled(coat.seed, 0).wrapping_add(i.wrapping_mul(GOLDEN));
        let place = share_of(place) * end;
        let near = grown.iter().any(|(end, _)| (end - place).abs() < 1e-4);
        let (_, corners) = grown.iter().find(|(end, _)| place < *end).unwrap();
        let across = share_of(scrambled(coat.seed ^ 0xA5A5, i)).sqrt();
        let along = share_of(scrambled(coat.seed ^ 0x5A5A, i)) * across;
        let own = [1.0 - across, across - along, along];
        let over = |of: &dyn Fn(u32) -> f64| -> f64 {
            corners
                .iter()
                .zip(own)
                .map(|(&i, share)| of(i) * share)
                .sum()
        };
        let length = over(&|i| skin.grows(i));
        if (length - 0.05).abs() < 1e-5 || near {
            roots.push(None);
        } else if length > 0.05 {
            let paint = |channel: usize| {
                let level = over(&|i| skin.vertices[slot(i)].colour[channel].into());
                (0..=255).find(|n| f64::from(*n) > level - 0.5).unwrap()
            };
            let root = Root {
                corners: *corners,
                share: [0.0; 2],
                colour: [0, 1, 2, 3].map(paint),
                length: 0.0,
                widest: 0.0,
                number: 0,
            };
            roots.push(Some((root, length)));
        }
    }
    roots
}

#[test]
fn roots_fall_on_each_triangle_by_its_area_with_its_own_paint_and_length() {
    let mut cases = Cases::new(198);
    for case in 0..60 {
        let count = cases.below(9) + 3;
        let vertices: Vec<_> = (0..count).map(|_| any_vertex(&mut cases)).collect();
        let mask = (0..cases.below(count + 1))
            .map(|_| cases.pick(&[0.0, 0.04, 0.05, 0.5, 1.0]))
            .collect();
        let triangles: Vec<[u32; 3]> = (0..=cases.below(6))
            .map(|_| [(); 3].map(|()| cases.below(count).into()))
            .collect();
        let coat = Coat {
            density: cases.pick(&[3.0, 40.0]),
            seed: cases.pick(&[0, 1, 0xDEAD_BEEF]),
            ..Coat::default()
        };
        let skin = Skin { vertices, mask };
        let mut indices = triangles.concat();
        indices.push(0);
        let got = coat.roots(&skin.vertices, &indices, &skin.mask);
        let want = plain(&coat, &skin, &triangles);
        if want.iter().any(Option::is_none) {
            continue;
        }
        assert!(
            got.len().abs_diff(want.len()) <= 1,
            "case {case}: {}",
            got.len()
        );
        for (n, (got, want)) in got.iter().zip(want.iter().flatten()).enumerate() {
            let name = format!("case {case}, root {n}: {got:?}, not {want:?}");
            assert_eq!(got.corners, want.0.corners, "{name}");
            assert_eq!(slot(got.number), n, "{name}");
            assert!((f64::from(got.length) - want.1).abs() < 1e-5, "{name}");
            let near = |(a, b): (&u8, u8)| a.abs_diff(b) <= 1;
            assert!(got.colour.iter().zip(want.0.colour).all(near), "{name}");
            let [u, v] = got.share;
            assert!(u >= 0.0 && v >= 0.0 && u + v <= 1.0 + 1e-6, "{name}");
        }
    }
}

#[test]
fn a_mesh_with_no_skin_to_grow_on_has_no_roots() {
    let mut cases = Cases::new(200);
    let mut vertices: Vec<_> = (0..3).map(|_| any_vertex(&mut cases)).collect();
    let coat = Coat::default();
    assert_ne!(coat.roots(&vertices, &[0, 1, 2], &[]).len(), 0);
    assert!(coat.roots(&vertices, &[0, 1, 1], &[]).is_empty(), "no area");
    assert!(
        coat.roots(&vertices, &[0, 1, 3], &[]).is_empty(),
        "no vertex"
    );
    assert!(
        coat.roots(&vertices, &[0, 1, 2], &[0.04; 3]).is_empty(),
        "bare"
    );
    let short = coat.roots(&vertices, &[0, 1, 2], &[0.05; 3]);
    assert!(!short.is_empty() && short.iter().all(|root| root.length >= 0.05));
    vertices[1].at[2] = f32::INFINITY;
    assert!(coat.roots(&vertices, &[0, 1, 2], &[]).is_empty(), "endless");
    vertices[1].at[2] = 50.0;
    let dense = Coat {
        density: 1e9,
        ..coat
    };
    let most = dense.roots(&vertices, &[0, 1, 2], &[]).len();
    assert_eq!(most, slot(MAX_ROOTS));
}

#[test]
fn a_root_from_outside_is_put_back_on_its_triangle() {
    let root = |share, length| Root {
        corners: [4, 5, 6],
        share,
        colour: [1, 2, 3, 4],
        length,
        widest: 0.25,
        number: 7,
    };
    let fair = root([0.25, 0.5], 0.75);
    assert_eq!(fair.sanitized(), Some(fair));
    assert_eq!(
        root([0.75, 0.5], 9.0).sanitized(),
        Some(root([0.75, 0.25], 1.0))
    );
    let lost = root([f32::NAN, -1.0], 0.5).sanitized();
    assert_eq!(lost, Some(root([0.0, 0.0], 0.5)));
    for none in [0.0, -1.0, f32::NAN] {
        assert_eq!(root([0.25, 0.5], none).sanitized(), None);
        let free = Root {
            widest: none,
            ..fair
        };
        assert_eq!(free.sanitized().map(|root| root.widest), Some(0.0));
    }
}

#[test]
fn a_far_coat_thins_by_its_area_and_goes_out_softly() {
    for total in [0, 1, 999, 65_535, 65_536, 1 << 24] {
        for tenths in 0..200_u16 {
            let pixels = f64::from(tenths) / 10.0;
            let near = (pixels / 14.0).min(1.0).powi(2);
            let fade = (pixels / 1.5 - 1.0).clamp(0.0, 1.0);
            let want = f64::from(total) * near * fade;
            let got = thinned(total, f32::from(tenths) / 10.0);
            let off = f64::from(got) - want;
            let slack = 1e-6 * f64::from(total);
            assert!(
                off <= slack && off > -1.0 - slack,
                "{got} of {total} at {pixels} pixels, not {want}"
            );
        }
        assert_eq!(thinned(total, 1e9), total);
        assert_eq!(thinned(total, -5.0), 0);
        assert_eq!(thinned(total, f32::NAN), 0);
    }
    assert_eq!(
        thinned(u32::MAX, 14.0),
        u32::MAX,
        "all of them, past what a float counts"
    );
}
