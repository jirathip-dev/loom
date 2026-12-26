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
    let near = off + way * ahead;
    let near = near - way * near.dot(way);
    let deep = radius * radius - near.length_squared();
    if ahead < 0.0 || deep.is_nan() || deep < 0.0 {
        return None;
    }
    let half = deep.sqrt();
    let normal = (near - way * half).try_normalize()?;
    Some(((ahead - half).max(0.0), normal))
}

fn tube(from: Vec3, way: Vec3, ends: (Vec3, Vec3), radius: f32) -> Option<(f32, Vec3)> {
    let along = (ends.1 - ends.0).try_normalize()?;
    let flat = |v: Vec3| v - along * v.dot(along);
    let (off, across) = (flat(from - ends.0), flat(way));
    let speed = across.length();
    if speed < 3e-5 || off.length_squared() < radius * radius {
        return None;
    }
    let (far, normal) = entry(off, across / speed, radius)?;
    let far = far / speed;
    let up = (from - ends.0).dot(along) + way.dot(along) * far;
    let on = up >= 0.0 && up <= ends.0.distance(ends.1);
    on.then_some((far, normal))
}

pub fn cast(placed: &Placed, from: Vec3, way: Vec3) -> Option<(f32, Vec3)> {
    match placed {
        Placed::Round {
            from: a,
            to: b,
            radius,
        } if nearest_on(*a, *b, from).distance(from) < *radius => None,
        Placed::Round {
            from: a,
            to: b,
            radius,
        } => [
            entry(from - *a, way, *radius),
            entry(from - *b, way, *radius),
            tube(from, way, (*a, *b), *radius),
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
                if speed < 0.0 && at > near.0 {
                    near = (at, Some(face.normal));
                } else if speed > 0.0 {
                    far = far.min(at);
                }
            }
            near.1.filter(|_| near.0 <= far).map(|out| (near.0, out))
        }
    }
}
