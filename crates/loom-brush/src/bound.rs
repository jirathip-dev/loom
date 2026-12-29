use glam::Vec4;
use loom_render::{Instance, Vec3, Vertex, Wind};

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Bound {
    half: Vec3,
    top: f32,
}

impl Bound {
    pub(crate) fn of(vertices: &[Vertex]) -> Self {
        let places = || vertices.iter().map(|one| Vec3::from_array(one.at));
        Self {
            half: places().map(Vec3::abs).fold(Vec3::ZERO, Vec3::max),
            top: places().map(|at| at.y).fold(0., f32::max),
        }
    }

    pub(crate) fn reach(self, one: &Instance, wind: Wind) -> f32 {
        let axes = [one.place.x_axis, one.place.y_axis, one.place.z_axis];
        let [x, y, z] = axes.map(Vec4::truncate);
        let [wide, tall, deep] = [x * self.half.x, y * self.half.y, z * self.half.z];
        let corners =
            [tall + deep, tall - deep].map(|to| (wide + to).length().max((wide - to).length()));
        let still = corners.into_iter().fold(0., f32::max);
        still + (one.sway.abs() * x.length() + wind.pushes(one)) * self.top * self.top
    }
}

#[cfg(test)]
mod tests;
