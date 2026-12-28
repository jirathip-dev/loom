use super::pose::Layer;
use super::triangle::{Triangle, across, edges, thin};
use glam::{DMat3, DQuat, DVec3};

const FLATTEST: f64 = 1e-2;

fn frame(axes: DMat3) -> DMat3 {
    let [x, y, z] = [axes.x_axis, axes.y_axis, axes.z_axis];
    let own = |way: DVec3| (way.length_squared() > 0.0).then(|| way.normalize());
    let x = own(x).or_else(|| own(y.cross(z))).unwrap_or(DVec3::X);
    let beside = |way: DVec3| {
        let way = way.normalize_or_zero();
        let off = way - x * x.dot(way);
        (off.length_squared() > 1e-8).then(|| off.normalize())
    };
    let y = beside(y).or_else(|| beside(z).map(|z| z.cross(x)));
    let y = y.unwrap_or_else(|| x.any_orthonormal_vector());
    let up = x.cross(y);
    DMat3::from_cols(x, y, if up.dot(z) < 0.0 { -up } else { up })
}

fn arc(from: DVec3, to: DVec3) -> DQuat {
    let ends = from.try_normalize().zip(to.try_normalize());
    ends.map_or(DQuat::IDENTITY, |(from, to)| {
        DQuat::from_rotation_arc(from, to)
    })
}

fn spans(still: &Triangle, now: &Triangle, axes: DMat3) -> [DMat3; 2] {
    let up = across(still);
    let sides = |of: &Triangle| {
        let [a, b, c] = *of;
        [b - a, c - a]
    };
    if !thin(still, up) {
        let [[a, b], [c, d]] = [still, now].map(sides);
        let up = up.normalize();
        let square = (axes * a).cross(axes * b);
        let turn = arc(square, across(now));
        return [
            DMat3::from_cols(a, b, up),
            DMat3::from_cols(c, d, turn * (axes * up)),
        ];
    }
    let long = edges(still).into_iter().zip(edges(now));
    let long = long.map(|((a, b), (c, d))| (b - a, d - c));
    let long =
        long.max_by(|(one, _), (other, _)| one.length_squared().total_cmp(&other.length_squared()));
    let line = long.and_then(|(still, now)| Some((still, still.try_normalize()?, now)));
    let Some((still, way, now)) = line else {
        return [DMat3::IDENTITY, axes];
    };
    let (one, other) = way.any_orthonormal_pair();
    let turn = arc(axes * way, now);
    let beside = [one, other].map(|way| turn * (axes * way));
    [
        DMat3::from_cols(way, one, other),
        DMat3::from_cols(now / still.length(), beside[0], beside[1]),
    ]
}

/// What takes a way out of the core of a hull at `still`, one of its triangles at rest, to the way out there in a pose that `axes` made, where the triangle is `now`. What is square to the core stays so, however the pose leans, unless that is nearly flat; then the way only turns.
pub fn carried(still: &Triangle, now: &Triangle, axes: DMat3) -> DMat3 {
    let [own, there] = spans(still, now, axes);
    let bent = there * own.inverse();
    let sides = [bent.x_axis, bent.y_axis, bent.z_axis].map(DVec3::length);
    let most = sides.into_iter().fold(0.0, f64::max);
    if bent.determinant().abs() > FLATTEST * most * most * most {
        return bent.inverse().transpose() * most;
    }
    frame(there) * frame(own).transpose()
}

impl Layer {
    /// The place on the outside that is `out` from `at`, a place of the core; the nearest one, where that is inside.
    pub fn out_at(&self, at: DVec3, out: DVec3) -> (DVec3, DVec3) {
        let end = at + out * f64::from(self.round);
        if self.clear(end) {
            return (end, out);
        }
        let place = self.outside(end, out);
        (place.at, place.out)
    }
}
