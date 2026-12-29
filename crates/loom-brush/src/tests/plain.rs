use crate::shape::Mesh;
use glam::{DVec2, DVec3, Vec2, Vec3};
use std::f64::consts::TAU;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Spot {
    pub(crate) at: DVec3,
    pub(crate) normal: DVec3,
    pub(crate) uv: DVec2,
    pub(crate) colour: DVec3,
}

pub(crate) type Faces = Vec<[Spot; 3]>;

pub(crate) fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

pub(crate) fn up(y: f64) -> DVec3 {
    v(0., y, 0.)
}

pub(crate) fn round(turn: f64) -> DVec3 {
    v(turn.cos(), 0., turn.sin())
}

pub(crate) fn part(n: i32, of: i32) -> f64 {
    f64::from(n) / f64::from(of)
}

pub(crate) fn turned(n: i32, of: i32) -> DVec3 {
    round(TAU * part(n, of))
}

pub(crate) fn bits(x: i32, z: i32) -> u64 {
    const WORD: i64 = 1 << 32;
    let word = |n: i32, by: i64| u64::try_from((i64::from(n) * by).rem_euclid(WORD)).unwrap_or(0);
    let most = u64::from(u32::MAX);
    let first = word(x, 0x931e_8875) ^ word(z, 0x9e37_79b9);
    let second = ((first ^ (first >> 16)) * 0x85eb_ca6b) & most;
    let third = ((second ^ (second >> 13)) * 0xc2b2_ae35) & most;
    third ^ (third >> 16)
}

pub(crate) fn share(bits: u64, skip: u32) -> f64 {
    let low = u16::try_from((bits >> skip) % 65_536).unwrap_or(0);
    f64::from(low) / 65_535.
}

pub(crate) fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a * (1. - t) + b * t
}

pub(crate) fn smooth(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    3. * t.powi(2) - 2. * t.powi(3)
}

pub(crate) fn grid(columns: i32, rows: i32, spot: impl Fn(i32, i32) -> Spot) -> Faces {
    let cells = (0..rows).flat_map(|row| (0..columns).map(move |column| (column, row)));
    let halves = cells.flat_map(|(i, j)| {
        let [a, b, c, d] = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)];
        [[a, b, c], [a, c, d]]
    });
    halves
        .map(|corners| corners.map(|(i, j)| spot(i, j)))
        .collect()
}

pub(crate) fn turned_over(faces: Faces) -> Faces {
    let over = faces.into_iter().map(|[a, b, c]| [a, c, b]);
    over.collect()
}

fn corners((vertices, index): &Mesh) -> Vec<[Spot; 3]> {
    let spot = |n: &u32| {
        let one = usize::try_from(*n).ok().and_then(|n| vertices.get(n));
        let Some(one) = one else {
            unreachable!("corner {n} is no vertex")
        };
        let [red, green, blue, alpha] = one.colour.map(f64::from);
        assert!(alpha > 254., "a clear corner");
        Spot {
            at: Vec3::from(one.at).as_dvec3(),
            normal: Vec3::from(one.normal).as_dvec3(),
            uv: Vec2::from(one.uv).as_dvec2(),
            colour: v(red, green, blue),
        }
    };
    let whole = index.as_chunks::<3>().0.iter();
    whole.map(|three| three.each_ref().map(spot)).collect()
}

pub(crate) fn same(name: &str, mesh: &Mesh, plain: &Faces) {
    assert_eq!(mesh.1.len(), plain.len() * 3, "{name}: corners");
    let built = corners(mesh);
    for (n, (one, other)) in built.iter().zip(plain).enumerate() {
        for (one, other) in one.iter().zip(other) {
            let colour = (other.colour * 255.).clamp(DVec3::ZERO, DVec3::splat(255.));
            let under = colour - one.colour;
            let near = one.at.distance(other.at) < 2e-5
                && one.normal.distance(other.normal) < 2e-3
                && one.uv.distance(other.uv) < 2e-5
                && under.min_element() > -0.01
                && under.max_element() < 1.01;
            assert!(near, "{name}, triangle {n}: {one:?}, not {other:?}");
        }
    }
    let used: std::collections::BTreeSet<_> = mesh.1.iter().collect();
    assert_eq!(used.len(), mesh.0.len(), "{name}: vertices no triangle has");
}
