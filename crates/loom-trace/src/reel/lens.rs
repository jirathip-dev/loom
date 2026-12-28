use super::{Missing, Reel};
use crate::take::{FARTHEST, Lens};
use loom_render::{DepthOfField, Device, Eye, Vec3};

const AS_WIDE: f32 = 0.01;
const DISTANCES: [f64; 2] = [1.0, 10.0];
const CORNERS: [[f64; 2]; 4] = [[-1.0, -1.0], [1.0, -1.0], [-1.0, 1.0], [1.0, 1.0]];

struct Sight {
    lens: Lens,
    wide: f32,
    skewed: bool,
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "a lens is as fine as an f32 holds it; what is too large for one is infinite"
)]
fn near(own: f64) -> f32 {
    own as f32
}

fn sight(eye: &Eye) -> Sight {
    let view = eye.view.as_dmat4();
    let mut turned = view;
    turned.w_axis *= 0.0;
    turned.w_axis.w = 1.0;
    let seen = eye.proj.as_dmat4() * turned;
    let [across, upward, deep, away] = [0, 1, 2, 3].map(|row| seen.row(row));
    let parallel = away.truncate().length_squared() <= 0.0;
    let along = if parallel { deep } else { away };
    let ahead = along.truncate().normalize_or_zero();
    let whole = if parallel {
        away.w
    } else {
        away.truncate().length()
    };
    let [wide, tall] = [across, upward].map(|row| row.truncate().reject_from(ahead) / whole);
    let right = wide.normalize_or_zero();
    let up = right.cross(ahead);
    let [wide, tall] = [wide, tall].map(|way| way.length().recip());
    let side = |[x, y]: [f64; 2]| right * (x * wide) + up * (y * tall);
    let (slope, level) = (deep.truncate().dot(ahead), deep.w);
    let askew = |corner: [f64; 2]| {
        let straight = DISTANCES.into_iter().all(|far| {
            let spread = if parallel { 1.0 } else { far };
            let at = seen * (ahead * far + side(corner) * spread).extend(1.0);
            let off = [at.x / at.w - corner[0], at.y / at.w - corner[1]];
            off.iter().all(|off| off.abs() <= f64::from(AS_WIDE))
        });
        let tilt = deep.truncate().dot(side(corner)) / slope;
        !(straight && tilt.abs() <= f64::from(AS_WIDE))
    };
    let begins = near(-level / slope);
    let begins = if parallel && begins.is_finite() {
        begins
    } else {
        begins.max(0.0)
    };
    let ends = near((away.w - level) / (slope - away.truncate().dot(ahead)));
    Sight {
        skewed: CORNERS.into_iter().any(askew),
        wide: near(wide),
        lens: Lens {
            at: view.inverse().w_axis.truncate().as_vec3().to_array(),
            right: right.as_vec3().normalize_or(Vec3::X).to_array(),
            up: up.as_vec3().normalize_or(Vec3::Y).to_array(),
            ahead: ahead.as_vec3().normalize_or(Vec3::NEG_Z).to_array(),
            tall: near(tall),
            parallel,
            near: begins,
            far: Some(ends)
                .filter(|far| far.is_finite() && *far > begins)
                .unwrap_or(FARTHEST),
            ..Lens::default()
        },
    }
}

pub(super) fn ways(eye: &Eye) -> [Vec3; 3] {
    let lens = sight(eye).lens;
    [lens.right, lens.up, lens.ahead].map(Vec3::from_array)
}

fn small(n: u32) -> f32 {
    f32::from(u16::try_from(n).unwrap_or(u16::MAX))
}

impl Reel {
    pub(super) fn lens(&mut self, device: &Device, eye: &Eye, blur: Option<DepthOfField>) -> Lens {
        let Sight {
            mut lens,
            wide,
            skewed,
        } = sight(eye);
        if let Some(blur) = blur {
            let whole = if lens.parallel {
                1.0
            } else {
                blur.distance + 2.0 * blur.range
            };
            lens.focus = blur.distance.max(1e-3);
            lens.opening = blur.blur * lens.focus * lens.tall * whole / blur.range;
        }
        let (width, height) = device.shown();
        let as_wide = wide / lens.tall * small(height) / small(width);
        self.lacks([
            ((as_wide - 1.0).abs() > AS_WIDE, Missing::StretchedView),
            (skewed, Missing::SkewedView),
        ]);
        lens
    }
}

#[cfg(test)]
mod tests;
