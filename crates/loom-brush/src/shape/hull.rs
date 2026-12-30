use crate::{
    shape::{
        Mesh,
        basic::{flip, seam, sheet, tinted},
    },
    units,
};
use loom_render::Vec3;

const LONG: i32 = 28;
const ROUND: i32 = 12;
const THICK: f32 = 0.05;
const DEEP: f32 = 0.42;
const FLOOR: f32 = 0.203;

fn wide(t: f32) -> f32 {
    let along = t * 2.0 - 1.0;
    let fine = if along.is_sign_positive() { 2.3 } else { 3.6 };
    0.5 * (1.0 - along.abs().powf(fine)).max(0.0).powf(0.62)
}

fn side(t: f32, u: f32, inside: bool) -> Vec3 {
    let sheer = 0.16 * (t * 2.0 - 1.0).powi(2);
    let round = u.signum() * u.abs().powf(0.72);
    let shell = if inside { THICK } else { 0.0 };
    let half = (wide(t) - shell).max(0.0);
    let keel = 0.94 * (t * 2.0 - 1.0).powi(4);
    let depth = (DEEP + sheer - keel * DEEP - shell).max(0.02);
    let long = (t - 0.5) * (1.0 - if inside { THICK } else { 0.0 });
    let up = sheer - depth * (1.0 - u * u).max(0.0).powf(0.55);
    let up = if inside {
        up.max(sheer * 0.4 - FLOOR)
    } else {
        up
    };
    Vec3::new(half * round, up, long)
}

pub(crate) fn hull() -> Mesh {
    let mut mesh = Mesh::default();
    let point = |i: i32, j: i32, inside: bool| {
        let t = units::scalar(i.clamp(0, LONG)) / units::scalar(LONG);
        let u = units::scalar(j.clamp(0, ROUND)) / units::scalar(ROUND) * 2.0 - 1.0;
        side(t, u, inside)
    };
    for inside in [false, true] {
        let first = mesh.1.len();
        sheet(&mut mesh, LONG, ROUND, |i, j| {
            let across = point(i, j + 1, inside) - point(i, j - 1, inside);
            let along = point(i + 1, j, inside) - point(i - 1, j, inside);
            let out = across.cross(along).normalize_or(Vec3::NEG_Y);
            let at = point(i, j, inside);
            let out = if inside { -out } else { out };
            let strake = if j % 3 == 0 { 0.86 } else { 1.0 };
            let shade = if inside { 0.80 } else { 1.0 };
            let uv = [units::scalar(j) / 4.0, units::scalar(i) / 8.0];
            tinted(at, out, uv, Vec3::ONE * (strake * shade))
        });
        if !inside {
            flip(mesh.1.get_mut(first..).unwrap_or_default());
        }
    }
    let wood = Vec3::splat(0.86);
    seam(&mut mesh, LONG, wood, |i, inner| point(i, 0, inner));
    seam(&mut mesh, LONG, wood, |i, outer| point(i, ROUND, !outer));
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hull_fits_a_metre_and_has_a_rim_to_hold_on_to() {
        let (vertices, _) = hull();
        let most = |axis: fn(&[f32; 3]) -> f32| {
            vertices.iter().map(|one| axis(&one.at)).fold(0.0, f32::max)
        };
        assert!((0.45..0.51).contains(&most(|at| at[0])));
        assert!((0.45..0.51).contains(&most(|at| at[2])));
        assert!((0.1..0.2).contains(&most(|at| at[1])));
    }

    proptest::proptest! {
        #[test]
        fn prop_the_inside_of_the_hull_lies_within_its_outside(
            t in 0.0..=1.0_f32,
            u in -1.0..=1.0_f32,
        ) {
            let [outer, inner] = [false, true].map(|inside| side(t, u, inside));
            proptest::prop_assert!(outer.is_finite() && inner.is_finite());
            proptest::prop_assert!(inner.x.abs() <= outer.x.abs());
            proptest::prop_assert!(inner.y >= outer.y, "{} under {}", inner, outer);
            proptest::prop_assert!(inner.z.abs() <= outer.z.abs());
        }
    }
}
