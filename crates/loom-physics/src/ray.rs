use crate::PieceId;
use crate::meet::nearest_on;
use crate::shape::Placed;
use glam::Vec3;

/// Where a ray met a piece: how far along, and the way straight out of the piece there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Strike {
    pub piece: PieceId,
    pub at: Vec3,
    pub normal: Vec3,
    pub far: f32,
}

fn entry(off: Vec3, way: Vec3, radius: f32) -> Option<(f32, Vec3)> {
    let ahead = -off.dot(way);
    let near = off.reject_from_normalized(way);
    let near = near.reject_from_normalized(way);
    let half = (radius * radius - near.length_squared()).sqrt();
    if ahead < 0.0 || half.is_nan() {
        return None;
    }
    let normal = (near - way * half).try_normalize()?;
    Some(((ahead - half).max(0.0), normal))
}

fn tube(from: Vec3, way: Vec3, ends: (Vec3, Vec3), radius: f32) -> Option<(f32, Vec3)> {
    let along = (ends.1 - ends.0).try_normalize()?;
    let flat = |v: Vec3| v.reject_from_normalized(along);
    let (off, across) = (flat(from - ends.0), flat(way));
    let speed = across.length();
    if speed < 3e-5 || off.length_squared() < radius * radius {
        return None;
    }
    let (far, normal) = entry(off, across / speed, radius)?;
    let far = far / speed;
    let up = (from - ends.0).dot(along) + way.dot(along) * far;
    let on = (0.0..=ends.0.distance(ends.1)).contains(&up);
    on.then_some((far, normal))
}

/// Where a ray meets a shape from outside; one that is round has to be as thick all along, as those of a piece are.
pub fn cast(placed: &Placed, from: Vec3, way: Vec3) -> Option<(f32, Vec3)> {
    match placed {
        Placed::Round(rod) if nearest_on(rod.from, rod.to, from).distance(from) < rod.radius => {
            None
        }
        Placed::Round(rod) => [
            entry(from - rod.from, way, rod.radius),
            entry(from - rod.to, way, rod.radius),
            tube(from, way, (rod.from, rod.to), rod.radius),
        ]
        .into_iter()
        .flatten()
        .min_by(|x, y| x.0.total_cmp(&y.0)),
        Placed::Hull(hull) => {
            let (mut near, mut far) = ((0.0, None), f32::INFINITY);
            for face in &hull.faces {
                let over = (from - *face.corners.first()?).dot(face.normal);
                let speed = way.dot(face.normal);
                if speed.abs() < 1e-9 {
                    if over > 0.0 {
                        return None;
                    }
                    continue;
                }
                let at = -over / speed;
                if speed.is_sign_positive() {
                    far = far.min(at);
                } else if at > near.0 {
                    near = (at, Some(face.normal));
                }
            }
            near.1.filter(|_| near.0 <= far).map(|out| (near.0, out))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Placed, Vec3, cast, entry, tube};
    use crate::Shape;
    use glam::Quat;

    #[test]
    fn a_ray_beside_a_thing_or_from_its_side_meets_it_to_the_last_digit() {
        let of = |shape| Placed::new(shape, Vec3::ZERO, Quat::IDENTITY);
        let block = of(Shape::Block { half: Vec3::ONE });
        let rod = of(Shape::Capsule {
            half: 1.0,
            radius: 1.0,
        });
        let ahead = Vec3::X;
        let up = |across: f32| Vec3::new(across, 1.0, 0.0);
        let into = |far: f32| Some((far, Vec3::NEG_X));
        for (thing, [x, y], way, wanted) in [
            (&rod, [-3.0, 0.0], ahead, into(2.0)),
            (&rod, [-3.0, -1.0], ahead, into(2.0)),
            (&rod, [-1.0, 0.0], ahead, into(0.0)),
            (&rod, [-0.5, 0.0], ahead, None),
            (&rod, [0.0, -3.0], Vec3::Y, Some((1.0, Vec3::NEG_Y))),
            (&block, [-3.0, 1.0], ahead, into(2.0)),
            (&block, [-3.0, 1.1], ahead, None),
            (&block, [-1.0, 0.0], ahead, None),
            (&block, [3.0, 0.0], ahead, None),
            (&block, [-2.0, 0.0], up(1.0), into(1.0)),
            (&block, [-3.0, 0.0], up(1.0), None),
            (
                &block,
                [-200.0, 1.0_f32.next_down()],
                ahead + Vec3::Y * 1e-9,
                None,
            ),
        ] {
            let told = cast(thing, Vec3::new(x, y, 0.0), way);
            assert_eq!(told, wanted, "{x} {y} {way}");
        }
        let side = |across: f32| tube(-ahead, up(across), (Vec3::NEG_Y, Vec3::Y), 1.0);
        assert_eq!([side(3e-5), side(2e-5)], [into(0.0), None]);
        let beside = (Vec3::new(2.0, -1.0, 0.0), Vec3::new(2.0, 1.0, 0.0));
        assert_eq!(tube(-ahead, ahead, beside, 1.0), into(2.0));
        let ball = |x: f32, y: f32| entry(Vec3::new(x, y, 0.0), ahead, 1.0);
        assert_eq!(ball(-3.0, 1.0), Some((3.0, Vec3::Y)));
        assert_eq!(ball(-3.0, 1.0_f32.next_up()), None);
        assert_eq!(
            [ball(0.0, 1.0), ball(0.5, 0.0)],
            [Some((0.0, Vec3::Y)), None]
        );
    }
}
