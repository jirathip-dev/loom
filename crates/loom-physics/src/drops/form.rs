use super::path::Path;
use crate::Shape;
use glam::Vec3;

const TRIES: u8 = 48;
const TOUCH: f32 = 1e-6;
const ROUNDING: f32 = 2e-7;

fn way(of: Vec3) -> Vec3 {
    of.try_normalize().unwrap_or(Vec3::Y)
}

fn sharp(over: Vec3, signs: Vec3) -> (f32, Vec3) {
    let out = over.max(Vec3::ZERO);
    let far = out.length();
    if far > 0.0 {
        return (far, (out / far).copysign(signs));
    }
    let deep = over.max_element();
    let axis = if over.x >= deep {
        Vec3::X
    } else if over.y >= deep {
        Vec3::Y
    } else {
        Vec3::Z
    };
    (deep, axis.copysign(signs))
}

/// How far `at` is from the outside of a shape about the origin, less than nothing within it, and the way straight out.
pub fn off(shape: Shape, at: Vec3) -> (f32, Vec3) {
    match shape {
        Shape::Ball { radius } => (at.length() - radius, way(at)),
        Shape::Capsule { half, radius } => {
            let aside = at - Vec3::Y * at.y.clamp(-half, half);
            let out = aside.try_normalize().unwrap_or(Vec3::X);
            (aside.length() - radius, out)
        }
        Shape::Block { half } => {
            let signs = Vec3::ONE.copysign(at);
            sharp(at.abs() - half, signs)
        }
        Shape::Drum { half, radius } => {
            let flat = Vec3::new(at.x, 0.0, at.z);
            let round = flat.try_normalize().unwrap_or(Vec3::X);
            let over = Vec3::new(flat.length() - radius, at.y.abs() - half, f32::MIN);
            let (far, out) = sharp(over, Vec3::ONE);
            (far, round * out.x + Vec3::Y * out.y.copysign(at.y))
        }
    }
}

/// How far it goes each way from its middle, turned so that its own axes are `axes`.
pub fn extent(shape: Shape, axes: [Vec3; 3]) -> Vec3 {
    let [x, y, z] = axes.map(Vec3::abs);
    match shape {
        Shape::Ball { radius } => Vec3::splat(radius),
        Shape::Capsule { half, radius } => y * half + Vec3::splat(radius),
        Shape::Block { half } => x * half.x + y * half.y + z * half.z,
        Shape::Drum { half, radius } => {
            let across = (Vec3::ONE - y * y).max(Vec3::ZERO);
            y * half + across.map(f32::sqrt) * radius
        }
    }
}

/// After which share of its path a ball first touches a shape about the origin, how far its middle is from the outside then, and the way out. One whose middle is within the shape touches it at once.
pub fn first(of: Shape, path: &Path, radius: f32) -> Option<(f32, f32, Vec3)> {
    let from = path.from.as_vec3();
    let near = TOUCH + ROUNDING * from.abs().max_element();
    let mut share = 0.0;
    for _ in 0..TRIES {
        let (far, out) = off(of, from + path.by(share));
        let gap = far - radius;
        let within = radius > 0.0 && far < 0.0;
        if within || (gap <= near && path.comes(share, out)) {
            return Some((share, far, out));
        }
        let gap = if gap <= near { 0.0 } else { gap };
        share += path.reaches(share, out, gap)?;
        if share > 1.0 {
            return None;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{Path, Shape, Vec3, extent, first};
    use glam::DVec3;

    #[test]
    fn a_leaning_shape_goes_as_far_as_its_sides_do() {
        let axes = [Vec3::new(0.8, -0.6, 0.0), Vec3::new(0.6, 0.8, 0.0), Vec3::Z];
        let (half, radius) = (2.0, 3.0);
        for (shape, far) in [
            (Shape::Ball { radius }, [3.0, 3.0, 3.0]),
            (Shape::Capsule { half, radius }, [4.2, 4.6, 3.0]),
            (Shape::Drum { half, radius }, [3.6, 3.4, 3.0]),
            (
                Shape::Block {
                    half: Vec3::new(1.0, 2.0, 3.0),
                },
                [2.0, 2.2, 3.0],
            ),
        ] {
            let off = extent(shape, axes).distance(Vec3::from(far));
            assert!(off < 1e-5, "{shape:?}: {off}");
        }
    }

    #[test]
    fn a_way_that_ends_just_there_touches_and_one_that_leaves_does_not() {
        for (from, by, radius, right) in [
            (2.0, -1.0, 0.0, Some(1.0)),
            (100.0, -100.0, 0.0, Some(0.99)),
            (1.0, 1.0, 0.5, None),
            (2.0, -0.999, 0.0, None),
        ] {
            let path = Path::straight(DVec3::X * from, Vec3::X * by);
            let share = first(Shape::Ball { radius: 1.0 }, &path, radius).map(|own| own.0);
            assert_eq!(share, right, "{from} {by}");
        }
    }
}
