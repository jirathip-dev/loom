use crate::shape::Face;
use glam::Vec3;

pub fn along(from: Vec3, to: Vec3, at: Vec3) -> f32 {
    let way = to - from;
    let long = way.length_squared();
    if long <= 1e-12 {
        return 0.0;
    }
    ((at - from).dot(way) / long).clamp(0.0, 1.0)
}

pub fn nearest_on(from: Vec3, to: Vec3, at: Vec3) -> Vec3 {
    from + (to - from) * along(from, to, at)
}

pub fn nearest_two(one: (Vec3, Vec3), other: (Vec3, Vec3)) -> (Vec3, Vec3) {
    let (way, back, off) = (one.1 - one.0, other.1 - other.0, one.0 - other.0);
    let (long, wide, both) = (way.length_squared(), back.length_squared(), way.dot(back));
    let across = long * wide - both * both;
    let share = if across > 1e-6 * long * wide && across > 0.0 {
        ((both * back.dot(off) - wide * way.dot(off)) / across).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let there = nearest_on(other.0, other.1, one.0 + way * share);
    let here = nearest_on(one.0, one.1, there);
    (here, nearest_on(other.0, other.1, here))
}

pub fn nearest_in(face: &Face, at: Vec3) -> Vec3 {
    let Some(&corner) = face.corners.first() else {
        return at;
    };
    let flat = at - face.normal * (at - corner).dot(face.normal);
    let mut best: Option<(f32, Vec3)> = None;
    for (from, to) in face.sides() {
        if (flat - from).dot((to - from).cross(face.normal)) > 0.0 {
            let near = nearest_on(from, to, flat);
            let far = near.distance_squared(flat);
            if best.is_none_or(|(least, _)| far < least) {
                best = Some((far, near));
            }
        }
    }
    best.map_or(flat, |(_, near)| near)
}

pub fn cut(from: Vec3, to: Vec3, planes: impl Iterator<Item = (Vec3, Vec3)>) -> Option<(f32, f32)> {
    let (mut start, mut end) = (0.0_f32, 1.0_f32);
    for (on, normal) in planes {
        let (a, b) = ((from - on).dot(normal), (to - on).dot(normal));
        if a > 0.0 && b > 0.0 {
            return None;
        }
        if a > 0.0 {
            start = start.max(a / (a - b));
        } else if b > 0.0 {
            end = end.min(a / (a - b));
        }
    }
    (start <= end).then_some((start, end))
}

pub fn within(face: &Face) -> impl Iterator<Item = (Vec3, Vec3)> + '_ {
    face.sides()
        .map(|(from, to)| (from, (to - from).cross(face.normal)))
}
