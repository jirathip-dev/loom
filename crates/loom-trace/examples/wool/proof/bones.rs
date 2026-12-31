use std::collections::{BTreeMap, BTreeSet};

use loom_physics::{Bound, Soft, Vec3};
use loom_render::{Mat4, Skin};

use super::cast::{Sheet, Strip, Toy};
use super::form::{across, along, field};
use crate::number::{real, whole};

const MOST: usize = 256;

#[derive(Clone, Copy, Debug)]
struct Joint {
    rest: Vec3,
    middle: Bound,
    ends: [[Bound; 2]; 3],
    spans: [f32; 3],
    ways: [Vec3; 3],
    flat: bool,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Bones {
    joints: Vec<Joint>,
    grid: BTreeMap<[u32; 3], u8>,
    low: Vec3,
    gap: f32,
}

fn corners(toy: &Toy, low: Vec3, gap: f32) -> BTreeSet<[u32; 3]> {
    let line = || 0..32_u32;
    let cells = line().flat_map(move |i| line().flat_map(move |j| line().map(move |k| [i, j, k])));
    let within = cells.filter(|own| {
        let middle = low + (Vec3::from_array(own.map(real)) + 0.5) * gap;
        field(toy, middle) < gap * 0.87
    });
    let ends = |[i, j, k]: [u32; 3]| {
        let own = [0, 1].into_iter();
        own.flat_map(move |x| [[x, 0, 0], [x, 0, 1], [x, 1, 0], [x, 1, 1]])
            .map(move |[x, y, z]| [i + x, j + y, k + z])
    };
    within.flat_map(ends).collect()
}

impl Joint {
    fn new(soft: &Soft, rest: Vec3, ways: [Vec3; 3], ends: [[Vec3; 2]; 3], flat: bool) -> Self {
        Self {
            rest,
            middle: soft.bind(rest),
            ends: ends.map(|pair| pair.map(|at| soft.bind(at))),
            spans: ends.map(|[from, to]| from.distance(to)),
            ways,
            flat,
        }
    }

    fn solid(soft: &Soft, rest: Vec3, half: f32) -> Self {
        let ways = [Vec3::X, Vec3::Y, Vec3::Z];
        let ends = ways.map(|way| [rest - way * half, rest + way * half]);
        Self::new(soft, rest, ways, ends, false)
    }

    fn matrix(&self, soft: &Soft) -> Mat4 {
        let gone = |[from, to]: [Bound; 2], span: f32| (soft.at(&to) - soft.at(&from)) / span;
        let [one, two, three] = self.ends;
        let [wide, high, deep] = self.spans;
        let (across, up) = (gone(one, wide), gone(two, high));
        let out = if self.flat {
            across.cross(up).normalize_or(Vec3::Y)
        } else {
            gone(three, deep)
        };
        let turned = |[x, y, z]: [Vec3; 3]| {
            Mat4::from_cols(
                x.extend(0.0),
                y.extend(0.0),
                z.extend(0.0),
                Vec3::ZERO.extend(1.0),
            )
        };
        let now = Mat4::from_translation(soft.at(&self.middle)) * turned([across, up, out]);
        now * turned(self.ways).transpose() * Mat4::from_translation(-self.rest)
    }
}

pub(crate) fn carried(soft: &Soft, rest: Vec3, half: f32) -> Mat4 {
    let own = Joint::solid(soft, rest, half).matrix(soft) * Mat4::from_translation(rest);
    let (y, at) = (own.y_axis.truncate(), own.w_axis.truncate());
    let x = own.x_axis.truncate().normalize_or(Vec3::X);
    let y = (y - x * x.dot(y)).normalize_or(Vec3::Y);
    let z = x.cross(y);
    Mat4::from_cols(x.extend(0.0), y.extend(0.0), z.extend(0.0), at.extend(1.0))
}

impl Bones {
    pub(crate) fn count(&self) -> u32 {
        u32::try_from(self.joints.len()).unwrap_or(0)
    }

    pub(crate) fn back(&self, soft: &Soft, at: Vec3) -> Vec3 {
        let far = |own: &&Joint| soft.at(&own.middle).distance_squared(at);
        let own = self
            .joints
            .iter()
            .min_by(|one, other| far(one).total_cmp(&far(other)));
        own.map_or(at, |own| own.matrix(soft).inverse().transform_point3(at))
    }

    pub(crate) fn spots(&self, soft: &Soft, side: u32, every: u32) -> Vec<Vec3> {
        let own = (0..).zip(&self.joints);
        let own = own.filter(|(nth, _)| {
            (nth % side).is_multiple_of(every) && (nth / side).is_multiple_of(every)
        });
        own.map(|(_, own)| soft.at(&own.middle)).collect()
    }

    pub(crate) fn palette(&self, soft: &Soft) -> Vec<Mat4> {
        self.joints.iter().map(|own| own.matrix(soft)).collect()
    }

    pub(crate) fn within(toy: &Toy, soft: &Soft) -> Self {
        let far = toy
            .lumps()
            .flat_map(|own| [own.from, own.to].map(|at| (at, own.radius)));
        let low = far.fold(Vec3::MAX, |all, (at, wide)| all.min(at - Vec3::splat(wide)));
        let mut gap = toy.grain * 0.75;
        loop {
            let corners = corners(toy, low - gap * 0.5, gap);
            if corners.len() <= MOST {
                let joint = |own: &[u32; 3]| {
                    let at = low - gap * 0.5 + Vec3::from_array(own.map(real)) * gap;
                    Joint::solid(soft, at, toy.grain * 0.5)
                };
                return Self {
                    joints: corners.iter().map(joint).collect(),
                    grid: corners.into_iter().zip(0..=u8::MAX).collect(),
                    low: low - gap * 0.5,
                    gap,
                };
            }
            gap *= 1.05;
        }
    }

    pub(crate) fn pull(&self, at: Vec3) -> Skin {
        let at = ((at - self.low) / self.gap).max(Vec3::ZERO);
        let own = at.floor().to_array().map(|own| whole(own).unsigned_abs());
        let mut ways: Vec<(f32, usize)> = at.fract().to_array().into_iter().zip(0..).collect();
        ways.sort_by(|one, other| other.0.total_cmp(&one.0));
        let mut skin = Skin::default();
        let (mut corner, mut left) = (own, 1.0);
        let shares = ways.iter().map(|own| own.0).chain([0.0]);
        let goes = std::iter::once(None).chain(ways.iter().map(|own| Some(own.1)));
        let slots = skin.joints.iter_mut().zip(&mut skin.weights);
        for (((joint, weight), share), goes) in slots.zip(shares).zip(goes) {
            if let Some(along) = goes.and_then(|way| corner.get_mut(way)) {
                *along += 1;
            }
            *joint = self.grid.get(&corner).copied().unwrap_or(0);
            *weight = left - share;
            left = share;
        }
        skin
    }

    pub(crate) fn down(strip: &Strip, soft: &Soft, many: u32) -> Self {
        let step = 0.5 / real(many);
        let joint = |own: u32| {
            let share = real(own) / real(many);
            let (rest, wide, _) = along(strip, share);
            let ends = [share - step, share + step].map(|at| along(strip, at).0);
            let down = (ends[1] - ends[0]).normalize_or(Vec3::Y);
            let aside = across(down);
            let side = aside * (wide * 0.3);
            let ways = [down, aside, down.cross(aside)];
            let sides = [rest - side, rest + side];
            Joint::new(soft, rest, ways, [ends, sides, sides], true)
        };
        Self {
            joints: (0..=many).map(joint).collect(),
            ..Self::default()
        }
    }

    pub(crate) fn between(share: f32, last: u32) -> Skin {
        let far = share * real(last);
        let first = (0..last).rev().find(|own| real(*own) <= far).unwrap_or(0);
        let part = (far - real(first)).clamp(0.0, 1.0);
        let own = |at: u32| u8::try_from(at).unwrap_or(u8::MAX);
        Skin {
            joints: [own(first), own(first + 1), 0, 0],
            weights: [1.0 - part, part, 0.0, 0.0],
        }
    }

    pub(crate) fn over(own: &Sheet, soft: &Soft, side: u32) -> Self {
        let step = 1.0 / real(side - 1);
        let place = |[x, z]: [f32; 2]| {
            let off = [x, z].map(|at| at.clamp(0.0, 1.0) * 2.0 - 1.0);
            Vec3::new(off[0] * own.half.x, 0.0, off[1] * own.half.y)
        };
        let joint = |at: u32| {
            let [x, z] = [at / side, at % side].map(|own| real(own) * step);
            let ends = [
                [place([x - step, z]), place([x + step, z])],
                [place([x, z - step]), place([x, z + step])],
            ];
            let ways = [Vec3::X, Vec3::Z, Vec3::NEG_Y];
            let rest = place([x, z]);
            Joint::new(soft, rest, ways, [ends[0], ends[1], ends[0]], true)
        };
        Self {
            joints: (0..side * side).map(joint).collect(),
            ..Self::default()
        }
    }

    pub(crate) fn among([x, z]: [f32; 2], side: u32) -> Skin {
        let ends = [x, z].map(|own| Self::between(own, side - 1));
        let [one, two] = ends.map(|own| {
            let [near, far, ..] = own.joints;
            let [less, more, ..] = own.weights;
            [(near, less), (far, more)]
        });
        let row = u8::try_from(side).unwrap_or(u8::MAX);
        let mut all = one.iter().flat_map(|a| two.iter().map(move |b| (a, b)));
        let mut skin = Skin::default();
        for (joint, weight) in skin.joints.iter_mut().zip(&mut skin.weights) {
            if let Some(((i, wide), (j, high))) = all.next() {
                (*joint, *weight) = (i.saturating_mul(row).saturating_add(*j), wide * high);
            }
        }
        skin
    }
}

#[cfg(test)]
mod tests {
    use super::Bones;
    use crate::proof::cast::{Cast, long_limbed, round};
    use crate::proof::form::{Form, sheet, strip, stuffed};
    use crate::proof::made::{bendy, body, mirrored};
    use crate::proof::tests::skinned;
    use loom_physics::{Quat, Soft, Vec3};

    fn made(cast: &Cast, live: bool) -> Vec<(String, Soft, Form)> {
        let mut all = Vec::new();
        let ears = cast.toys.iter().filter_map(|toy| toy.ear.as_ref());
        let ears = ears.flat_map(|ear| [ear.clone(), mirrored(ear)]);
        for (nth, own) in ears.chain([cast.leaf.clone()]).enumerate() {
            for many in [1, 12, 24] {
                let soft = bendy(&own, live);
                let form = strip(&own, Bones::down(&own, &soft, many), [28, 8]);
                all.push((format!("strip {nth} of {many}"), soft, form));
            }
        }
        for (who, toy) in cast.toys.iter().enumerate() {
            let soft = body(toy);
            let form = stuffed(toy, 0.013, Bones::within(toy, &soft)).unwrap();
            all.push((format!("toy {who}"), soft, form));
        }
        let own = cast.sheet;
        let half = own.half;
        let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
        let corners = corners.map(|(x, z)| Vec3::new(x * half.x, 0.0, z * half.y));
        let soft = Soft::cloth([corners], own.of);
        let form = sheet(&own, Bones::over(&own, &soft, 9), 9, 18);
        all.push(("cloth".to_owned(), soft, form));
        all
    }

    #[test]
    fn what_is_at_rest_is_drawn_as_it_was_made_wherever_it_is_put() {
        let turn = Quat::from_rotation_y(0.7) * Quat::from_rotation_x(-0.4);
        let puts = [
            (Vec3::ZERO, Quat::IDENTITY),
            (Vec3::new(0.3, 0.2, -0.1), turn),
        ];
        for cast in [round(), long_limbed()] {
            for live in [false, true] {
                for (name, soft, form) in made(&cast, live) {
                    let still = soft.at(&soft.bind(Vec3::ZERO));
                    for (at, turn) in puts {
                        let soft = soft.clone().placed(at, turn);
                        let from = soft.at(&soft.bind(Vec3::ZERO)) - turn * still;
                        let drawn = skinned(&form, &form.bones.palette(&soft));
                        let far = drawn.iter().zip(&form.vertices);
                        let far = far.map(|(own, made)| {
                            own.distance(from + turn * Vec3::from_array(made.at))
                        });
                        let far = far.fold(0.0, f32::max);
                        assert!(far < 2e-5, "{name}, live {live}: {far} m off at rest");
                    }
                }
            }
        }
    }
}
