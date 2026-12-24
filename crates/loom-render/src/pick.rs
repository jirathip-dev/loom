use crate::Eye;
use glam::{Mat4, Vec2, Vec3};

const STEP: f32 = 0.25;
const REFINE: u32 = 20;

#[cfg(any(kani, test))]
mod direction;
#[cfg(test)]
mod tests;

/// A half-line in the world: where it starts and the unit direction it goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ray {
    pub from: Vec3,
    pub along: Vec3,
}

impl Ray {
    /// The ray from `eye` through `point`, in pixels from the top left of a screen `size` pixels large; `None` for an eye that sees nothing.
    #[must_use]
    pub fn from_screen(eye: &Eye, point: Vec2, size: Vec2) -> Option<Self> {
        let ndc = Vec2::new(point.x / size.x * 2.0 - 1.0, 1.0 - point.y / size.y * 2.0);
        let back = (eye.proj * eye.view).inverse();
        let near = back.project_point3(ndc.extend(0.0));
        let far = back.project_point3(ndc.extend(1.0));
        Self::between(near, far)
    }

    fn between(near: Vec3, far: Vec3) -> Option<Self> {
        let along = (far - near).try_normalize()?;
        near.is_finite().then_some(Self { from: near, along })
    }

    /// The point `t` metres along the ray.
    #[must_use]
    pub fn at(self, t: f32) -> Vec3 {
        self.from + self.along * t
    }
}

/// A box in a mesh's own space: its least and its greatest corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub min: Vec3,
    pub max: Vec3,
}

/// One placed thing a ray may hit: the caller's id, its place, its mesh's bounds, and whether rays stop on it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pickable {
    pub id: u64,
    pub place: Mat4,
    pub bounds: Bounds,
    pub pickable: bool,
}

/// What a ray met first, and the world point where it met it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
    Ground(Vec3),
    Instance { id: u64, at: Vec3 },
}

/// The nearest hit within `reach` metres: the ground (`height` at a point, `None` off the map) or a pickable thing.
#[must_use]
pub fn pick(
    ray: Ray,
    reach: f32,
    height: impl Fn(Vec2) -> Option<f32>,
    things: &[Pickable],
) -> Option<Hit> {
    let met = things
        .iter()
        .filter(|thing| thing.pickable)
        .filter_map(|thing| entry(ray, thing).map(|t| (t, thing.id)));
    let thing = nearest(reach, met);
    let limit = thing.map_or(reach, |(t, _)| t);
    if let Some(t) = ground(ray, limit, &height) {
        return Some(Hit::Ground(ray.at(t)));
    }
    thing.map(|(t, id)| Hit::Instance { id, at: ray.at(t) })
}

pub(crate) fn nearest(reach: f32, met: impl Iterator<Item = (f32, u64)>) -> Option<(f32, u64)> {
    met.filter(|(t, _)| *t <= reach)
        .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
}

pub(crate) fn entry(ray: Ray, thing: &Pickable) -> Option<f32> {
    let local = thing.place.inverse();
    if !local.is_finite() {
        return None;
    }
    let from = local.transform_point3(ray.from);
    let along = local.transform_vector3(ray.along).recip();
    let a = (thing.bounds.min - from) * along;
    let b = (thing.bounds.max - from) * along;
    let enter = a.min(b).max_element().max(0.0);
    let leave = a.max(b).min_element();
    (enter <= leave).then_some(enter)
}

pub(crate) fn ground(ray: Ray, limit: f32, height: &impl Fn(Vec2) -> Option<f32>) -> Option<f32> {
    let above = |t: f32| {
        let at = ray.at(t);
        height(Vec2::new(at.x, at.z)).map(|ground| at.y - ground)
    };
    if !limit.is_finite() {
        return None;
    }
    let mut last = None;
    let mut t = 0.0_f32;
    loop {
        let here = t.min(limit);
        match above(here) {
            Some(gap) if gap <= 0.0 => return last.map(|over| refine(over, here, &above)),
            Some(_) => last = Some(here),
            None => last = None,
        }
        if here >= limit || t + STEP <= t {
            return None;
        }
        t += STEP;
    }
}

fn refine(mut over: f32, mut under: f32, above: &impl Fn(f32) -> Option<f32>) -> f32 {
    for _ in 0..REFINE {
        let mid = f32::midpoint(over, under);
        if above(mid).is_some_and(|gap| gap > 0.0) {
            over = mid;
        } else {
            under = mid;
        }
    }
    under
}
