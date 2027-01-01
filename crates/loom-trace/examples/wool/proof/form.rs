use loom_physics::Vec3;
use loom_procgen::{Bake, sdf_capsule, sdf_smooth_min};
use loom_render::{Fibres, Skin, Vertex};

use super::bones::Bones;
use super::cast::{Cut, Strip, Toy};
use crate::number::{byte, real, whole};

#[derive(Clone, Debug)]
pub(crate) struct Form {
    pub vertices: Vec<Vertex>,
    pub skins: Vec<Skin>,
    pub indices: Vec<u32>,
    pub bones: Bones,
    pub fibres: Option<Fibres>,
}

pub(crate) fn linear(paint: [f32; 3]) -> [u8; 4] {
    let [red, green, blue] = paint.map(byte);
    [red, green, blue, 255]
}

pub(crate) fn vertex(at: Vec3, normal: Vec3, paint: [u8; 3]) -> Vertex {
    let shown = |own: u8| (f32::from(own) / 255.0).powf(2.2);
    Vertex {
        at: at.to_array(),
        normal: normal.to_array(),
        uv: [0.0; 2],
        colour: linear(paint.map(shown)),
    }
}

pub(crate) fn mixed(one: [u8; 3], other: [u8; 3], share: f32) -> [u8; 3] {
    let [one, other] = [one, other].map(|own| Vec3::from_array(own.map(f32::from)) / 255.0);
    one.lerp(other, share).to_array().map(byte)
}

pub(crate) fn eased(from: f32, to: f32, at: f32) -> f32 {
    let share = ((at - from) / (to - from)).clamp(0.0, 1.0);
    share * share * (3.0 - 2.0 * share)
}

pub(crate) fn field(toy: &Toy, at: Vec3) -> f32 {
    let near = |own: super::cast::Lump| sdf_capsule(at, own.from, own.to, own.radius);
    let all = toy.lumps().map(near);
    all.reduce(|one, other| sdf_smooth_min(one, other, toy.blend))
        .unwrap_or(f32::MAX)
}

pub(crate) fn on_face(toy: &Toy, way: Vec3) -> Vec3 {
    let from = toy.head.middle();
    let mut span = [0.0, toy.head.radius * 3.0];
    for _ in 0..24 {
        let middle = f32::midpoint(span[0], span[1]);
        if field(toy, from + way * middle) < 0.0 {
            span[0] = middle;
        } else {
            span[1] = middle;
        }
    }
    from + way * span[0]
}

fn paint(toy: &Toy, at: Vec3) -> [u8; 3] {
    let front = |middle: Vec3, wide: f32| {
        let ahead = eased(0.0, 0.03, at.z - middle.z);
        ahead * (1.0 - eased(wide * 0.75, wide, at.truncate().distance(middle.truncate())))
    };
    let snout = toy.on_head.last().map_or(0.0, |own| {
        let far = at.distance(own.to) / own.radius;
        1.0 - eased(1.05, 1.5, far)
    });
    let belly = toy.trunk.first().map_or(0.0, |own| {
        let middle = own.middle();
        front(middle, own.radius * 0.72)
    });
    mixed(toy.paint, toy.pale, snout.max(belly))
}

pub(crate) fn stuffed(toy: &Toy, cell: f32, bones: Bones) -> Option<Form> {
    let lumps = || {
        toy.lumps().flat_map(|own| {
            let out = Vec3::splat(own.radius);
            [own.from - out, own.from + out, own.to - out, own.to + out]
        })
    };
    let bake = Bake {
        low: lumps().fold(Vec3::MAX, Vec3::min),
        high: lumps().fold(Vec3::MIN, Vec3::max),
        cell,
        crevice: 0.0,
    };
    let mesh = bake.mesh(&|at| field(toy, at)).ok()?;
    let corners = mesh.at.iter().zip(&mesh.normal);
    let vertices: Vec<Vertex> = corners
        .map(|(at, normal)| vertex(*at, *normal, paint(toy, *at)))
        .collect();
    let skins = mesh.at.iter().map(|at| bones.pull(*at)).collect();
    Some(Form {
        vertices,
        skins,
        indices: mesh.index,
        bones,
        fibres: Some(toy.fibres),
    })
}

const NEAR: f32 = 0.02;

type Bent<'a> = &'a dyn Fn([f32; 2]) -> (Vec3, Vec3, f32, [u8; 3]);

fn slab(
    [rows, columns]: [u32; 2],
    at: Bent<'_>,
    skin: &dyn Fn([f32; 2]) -> Skin,
) -> (Vec<Vertex>, Vec<Skin>, Vec<u32>) {
    let (mut vertices, mut skins, mut indices) = (Vec::new(), Vec::new(), Vec::new());
    let wide = columns + 1;
    for side in [1.0, -1.0] {
        let faces = |[down, across]: [f32; 2]| {
            let place = |own: [f32; 2]| {
                let (middle, out, thick, _) = at(own);
                middle + out * (thick * 0.5 * side)
            };
            let along = place([down + NEAR, across]) - place([down - NEAR, across]);
            let aside = place([down, across + NEAR]) - place([down, across - NEAR]);
            let out = at([down, across]).1 * side;
            let own = along.cross(aside).normalize_or(out);
            own * own.dot(out).signum()
        };
        let first = u32::try_from(vertices.len()).unwrap_or(u32::MAX);
        for row in 0..=rows {
            for column in 0..=columns {
                let share = [real(row) / real(rows), real(column) / real(columns)];
                let edge = row == 0 || row == rows || column == 0 || column == columns;
                let (middle, out, thick, paint) = at(share);
                let half = if edge { 0.0 } else { thick * 0.5 * side };
                vertices.push(vertex(middle + out * half, faces(share), paint));
                skins.push(skin(share));
                if row < rows && column < columns {
                    let a = first + row * wide + column;
                    let own = [a, a + wide, a + 1, a + 1, a + wide, a + wide + 1];
                    let turned = [a, a + 1, a + wide, a + 1, a + wide + 1, a + wide];
                    indices.extend(if side > 0.0 { own } else { turned });
                }
            }
        }
    }
    (vertices, skins, indices)
}

fn curved([before, from, to, after]: [f32; 4], share: f32) -> f32 {
    let leaves = |one: f32, next: f32| {
        let both = one * next;
        if both > 0.0 {
            2.0 * both / (one + next)
        } else {
            0.0
        }
    };
    let gone = to - from;
    let [first, last] = [leaves(from - before, gone), leaves(gone, after - to)];
    let left = 1.0 - share;
    let ends = from * (1.0 + 2.0 * share) * left * left + to * (3.0 - 2.0 * share) * share * share;
    ends + (first * left - last * share) * share * left
}

pub(crate) fn along(strip: &Strip, share: f32) -> (Vec3, f32, f32) {
    let last = u32::try_from(strip.cuts.len().saturating_sub(1)).unwrap_or(0);
    let far = share.clamp(0.0, 1.0) * real(last);
    let first = whole(far.floor())
        .unsigned_abs()
        .min(last.saturating_sub(1));
    let cut = |own: u32| {
        let own = usize::try_from(own.min(last)).unwrap_or(0);
        strip.cuts.get(own).copied()
    };
    let near = [first.saturating_sub(1), first, first + 1, first + 2].map(cut);
    let [Some(before), Some(from), Some(to), Some(after)] = near else {
        return (Vec3::ZERO, 0.0, 0.0);
    };
    let part = far - real(first);
    let own = |of: fn(&Cut) -> f32| curved([before, from, to, after].map(|own| of(&own)), part);
    let at = Vec3::new(
        own(|own| own.at.x),
        own(|own| own.at.y),
        own(|own| own.at.z),
    );
    (at, own(|own| own.wide), own(|own| own.thick))
}

pub(crate) fn across(down: Vec3) -> Vec3 {
    let out = down.cross(Vec3::X).normalize_or(Vec3::Z);
    out.cross(down).normalize_or(Vec3::X)
}

pub(crate) fn strip(strip: &Strip, bones: Bones, cells: [u32; 2]) -> Form {
    let joints = bones.count();
    let at = |[down, side]: [f32; 2]| {
        let (middle, wide, thick) = along(strip, down);
        let [before, after] = [-0.02, 0.02].map(|by| along(strip, down + by).0);
        let out = (after - before).cross(Vec3::X).normalize_or(Vec3::Z);
        let across = across(after - before);
        let side = side * 2.0 - 1.0;
        let rib = 1.0 - side.abs() * 0.55;
        let vein = 1.0 - eased(0.0, 0.12, side.abs());
        let paint = mixed(strip.paint, [255; 3], vein * 0.25);
        let rise = out * (side * side * wide * strip.cup);
        (
            middle + across * (side * wide * 0.5) + rise,
            out,
            thick * rib,
            paint,
        )
    };
    let last = joints.saturating_sub(1);
    let skin = |[down, _]: [f32; 2]| Bones::between(down, last);
    let (vertices, skins, indices) = slab(cells, &at, &skin);
    Form {
        vertices,
        skins,
        indices,
        bones,
        fibres: strip.fibres,
    }
}

pub(crate) fn sheet(own: &super::cast::Sheet, bones: Bones, side: u32, cells: u32) -> Form {
    let half = own.half;
    let at = |[x, z]: [f32; 2]| {
        let off = Vec3::new(x * 2.0 - 1.0, 0.0, z * 2.0 - 1.0);
        let least = half.x.min(half.y);
        let rim = (half.x * (1.0 - off.x.abs())).min(half.y * (1.0 - off.z.abs()));
        let band = eased(0.1, 0.13, rim / least) * (1.0 - eased(0.27, 0.3, rim / least));
        let [plain, trim] = own.paint;
        let place = off * Vec3::new(half.x, 0.0, half.y);
        (place, Vec3::NEG_Y, own.of.thick, mixed(plain, trim, band))
    };
    let skin = |share: [f32; 2]| Bones::among(share, side);
    let (vertices, skins, indices) = slab([cells; 2], &at, &skin);
    Form {
        vertices,
        skins,
        indices,
        bones,
        fibres: Some(super::cast::nap()),
    }
}

#[cfg(test)]
mod tests {
    use super::{Form, along, curved, strip};
    use crate::number::real;
    use crate::proof::bones::Bones;
    use crate::proof::cast::{Strip, long_limbed, round};
    use crate::proof::made::bendy;
    use loom_physics::Vec3;

    fn furthest_turned(strip: &Strip, form: &Form, [rows, columns]: [u32; 2]) -> f32 {
        let corner = |own: u32| form.vertices[usize::try_from(own).unwrap()];
        let of_the_blade = |own: &u32| {
            let own = own % ((rows + 1) * (columns + 1));
            let (row, column) = (own / (columns + 1), own % (columns + 1));
            let broad = along(strip, real(row) / real(rows)).1 > 0.012;
            broad && row > 0 && row < rows && column > 0 && column < columns
        };
        let faces = form
            .indices
            .chunks(3)
            .filter(|own| own.iter().all(of_the_blade));
        let faces = faces.map(|own| {
            let own = [own[0], own[1], own[2]].map(corner);
            let [a, b, c] = own.map(|own| Vec3::from_array(own.at));
            let flat = (b - a).cross(c - a).normalize();
            let turned = own.map(|own| flat.angle_between(Vec3::from_array(own.normal)));
            turned.into_iter().fold(0.0, f32::max)
        });
        faces.fold(0.0, f32::max).to_degrees()
    }

    #[test]
    fn light_fades_over_a_curled_strip_and_does_not_stop_face_by_face() {
        for cast in [round(), long_limbed()] {
            let ears = cast.toys.iter().filter_map(|toy| toy.ear.as_ref());
            for own in ears.chain([&cast.leaf]) {
                for (live, cells) in [(false, [60, 14]), (true, [20, 6])] {
                    let bones = Bones::down(own, &bendy(own, live), 24);
                    let far = furthest_turned(own, &strip(own, bones, cells), cells);
                    assert!(
                        far < 16.0,
                        "live {live}: a face is {far} degrees off its light"
                    );
                }
            }
        }
    }

    #[test]
    fn a_curve_goes_through_every_cut_and_never_past_one() {
        for own in [
            [5.0, 5.0, 6.0, 40.0],
            [6.0, 40.0, 74.0, 80.0],
            [74.0, 80.0, 56.0, 8.0],
            [2.0, 2.0, -3.0, -3.0],
        ] {
            let [_, from, to, _] = own;
            assert!((curved(own, 0.0) - from).abs() < 1e-5 && (curved(own, 1.0) - to).abs() < 1e-5);
            for step in 0..=20_u8 {
                let at = curved(own, f32::from(step) / 20.0);
                let past = (at - from.max(to)).max(from.min(to) - at);
                assert!(past < 1e-4, "{own:?} is {at} at {step}");
            }
        }
        for own in [round().leaf, long_limbed().leaf] {
            let last = real(u32::try_from(own.cuts.len()).unwrap() - 1);
            for (nth, cut) in (0..).zip(&own.cuts) {
                let (at, wide, thick) = along(&own, real(nth) / last);
                assert!(at.distance(cut.at) < 1e-6);
                assert!((wide - cut.wide).abs() < 1e-6 && (thick - cut.thick).abs() < 1e-6);
            }
        }
    }
}
