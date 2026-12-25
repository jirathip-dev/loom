use crate::Instance;
use crate::scene::BLINK_REACH;
use glam::{Mat4, Vec3, Vec4};
use std::f32::consts::SQRT_2;
use std::ops::Range;

const JOINED: u32 = 8;

/// One face of the cube a point light sees: the light's place and radius, and the axis the face looks along.
#[derive(Clone, Copy, Debug)]
pub struct Face {
    pub at: Vec3,
    pub radius: f32,
    pub along: Vec3,
}

pub fn longest_stretch(place: Mat4) -> f32 {
    let axes = [place.x_axis, place.y_axis, place.z_axis].map(Vec4::truncate);
    axes.map(|axis| axes.map(|other| axis.dot(other).abs()).iter().sum::<f32>())
        .into_iter()
        .fold(0.0, f32::max)
        .sqrt()
}

/// How far sway and blink may take a vertex that is within `reach` of its mesh's origin, in the mesh's own space.
pub fn roam(reach: f32, one: &Instance) -> f32 {
    let still = reach + BLINK_REACH;
    BLINK_REACH + one.sway.abs() * still * still
}

impl Face {
    fn misses(self, centre: Vec3, reach: f32) -> bool {
        let away = centre - self.at;
        let ahead = away.dot(self.along);
        let aside = (away - self.along * ahead).abs().max_element();
        away.length() > self.radius + reach || aside > ahead + reach * SQRT_2
    }

    pub(super) fn seen(
        self,
        placed: &[Instance],
        instances: Range<u32>,
        still: f32,
    ) -> Vec<Range<u32>> {
        let bound = |n| usize::try_from(n).unwrap_or(usize::MAX);
        let own = placed.get(bound(instances.start)..bound(instances.end));
        let mut runs: Vec<Range<u32>> = Vec::new();
        for (index, one) in instances.zip(own.unwrap_or_default()) {
            let reach = longest_stretch(one.place) * (still + roam(still, one));
            if self.misses(one.place.w_axis.truncate(), reach) {
                continue;
            }
            match runs.last_mut() {
                Some(run) if index - run.end <= JOINED => run.end = index + 1,
                _ => runs.push(index..index + 1),
            }
        }
        runs
    }
}

#[cfg(test)]
mod tests;
