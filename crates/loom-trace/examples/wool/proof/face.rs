use loom_physics::{Quat, Soft, Vec3};
use loom_render::Mat4;

use super::bones::carried;
use super::cast::Toy;
use super::form::on_face;
use super::script::Mien;

const STITCHES: u8 = 21;
const GULPS: u8 = 21;
const WIDE: f32 = 0.5;
const LID: f32 = 1.16;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Bit {
    White,
    Iris,
    Lid,
    Nose,
    Thread,
    Throat,
}

fn way(out: f32, up: f32) -> Vec3 {
    Quat::from_rotation_y(out) * Quat::from_rotation_x(-up) * Vec3::Z
}

fn sized(at: Vec3, turn: Quat, size: Vec3) -> Mat4 {
    Mat4::from_scale_rotation_translation(size, turn, at)
}

fn eye(toy: &Toy, side: f32, mien: &Mien) -> [(Bit, Mat4); 3] {
    let own = toy.eye;
    let out = way(own.out * side, own.up);
    let middle = on_face(toy, out) - out * (own.radius * 0.35);
    let facing = Quat::from_rotation_y(own.out * side * 0.55) * Quat::from_rotation_x(-own.up);
    let [across, high] = mien.gaze;
    let look = facing * Quat::from_rotation_y(across * 0.6) * Quat::from_rotation_x(-high * 0.5);
    let ball = Vec3::splat(own.radius);
    let iris = middle + look * Vec3::Z * (own.radius * 0.38);
    let lid = facing * Quat::from_rotation_x(-0.55 + 2.05 * mien.shut);
    [
        (Bit::White, sized(middle, facing, ball)),
        (Bit::Iris, sized(iris, look, ball * 0.74)),
        (Bit::Lid, sized(middle, lid, ball * LID)),
    ]
}

fn gape(mien: &Mien, x: f32) -> f32 {
    (1.0 - x * x).max(0.0).sqrt() * (0.02 + mien.open * 0.17)
}

fn lip(toy: &Toy, mien: &Mien, x: f32, up: f32) -> Vec3 {
    let curl = (x * x - 0.4) * (0.05 + mien.smile * 0.2);
    let narrow = 1.0 - mien.open * 0.35;
    let high = toy.eye.mouth + curl + gape(mien, x) * up;
    on_face(toy, way(x * WIDE * 0.7 * narrow, high))
}

fn thread(toy: &Toy) -> f32 {
    toy.eye.radius * 0.14
}

fn mouth(toy: &Toy, mien: &Mien) -> impl Iterator<Item = (Bit, Mat4)> {
    let thick = thread(toy);
    let long = toy.head.radius * WIDE * 0.7 * 2.2 / f32::from(STITCHES - 1);
    let stitch = |up: f32, own: u8| {
        let x = f32::from(own) / f32::from(STITCHES - 1) * 2.0 - 1.0;
        let [before, after] = [-0.06, 0.06].map(|by| lip(toy, mien, (x + by).clamp(-1.0, 1.0), up));
        let turn = Quat::from_rotation_arc(Vec3::X, (after - before).normalize_or(Vec3::X));
        let at = lip(toy, mien, x, up);
        (Bit::Thread, sized(at, turn, Vec3::new(long, thick, thick)))
    };
    let lips = [1.0, -1.0].into_iter();
    let all: Vec<_> = lips
        .flat_map(|up| (0..STITCHES).map(move |own| (up, own)))
        .map(|(up, own)| stitch(up, own))
        .collect();
    all.into_iter()
}

fn throat(toy: &Toy, mien: &Mien) -> impl Iterator<Item = (Bit, Mat4)> {
    let apart = 2.0 / f32::from(GULPS);
    let out = thread(toy) * 0.9;
    let own = (0..GULPS).map(|own| {
        let x = (f32::from(own) + 0.5) * apart - 1.0;
        let [upper, lower, middle] = [1.0, -1.0, 0.0].map(|up| lip(toy, mien, x, up));
        let aside = lip(toy, mien, x + apart * 0.5, 0.0) - lip(toy, mien, x - apart * 0.5, 0.0);
        let up = (upper - lower).normalize_or(Vec3::Y);
        let ahead = aside.cross(up).normalize_or(Vec3::Z);
        let bulge = (middle - (upper + lower) * 0.5).dot(ahead).max(0.0) + out;
        let deep = bulge * 2.0;
        let high = upper.distance(lower) * 0.5 / 0.75_f32.sqrt();
        let at = Mat4::from_cols(
            (aside * 1.5).extend(0.0),
            (up * high).extend(0.0),
            (ahead * deep).extend(0.0),
            (middle + ahead * (out - deep)).extend(1.0),
        );
        (Bit::Throat, at)
    });
    own.collect::<Vec<_>>().into_iter()
}

fn nose(toy: &Toy) -> (Bit, Mat4) {
    let at = on_face(toy, way(0.0, toy.eye.mouth * 0.32));
    let wide = toy.eye.radius;
    (
        Bit::Nose,
        sized(
            at,
            Quat::IDENTITY,
            Vec3::new(wide * 0.95, wide * 0.66, wide * 0.6),
        ),
    )
}

pub(crate) fn face(toy: &Toy, mien: &Mien) -> Vec<(Bit, Mat4)> {
    let eyes = [-1.0, 1.0]
        .into_iter()
        .flat_map(|side| eye(toy, side, mien));
    let mut all: Vec<_> = eyes.collect();
    all.push(nose(toy));
    all.extend(throat(toy, mien));
    all.extend(mouth(toy, mien));
    all
}

pub(crate) fn worn(toy: &Toy, mien: &Mien, soft: &Soft) -> Vec<Mat4> {
    let parts = face(toy, mien);
    let mut eye = Vec3::ZERO;
    let own = parts.into_iter().map(|(bit, part)| {
        let own = part.w_axis.truncate();
        if bit == Bit::White {
            eye = own;
        }
        let of_an_eye = matches!(bit, Bit::White | Bit::Iris | Bit::Lid);
        let rest = if of_an_eye { eye } else { own };
        carried(soft, rest, toy.grain * 0.4) * Mat4::from_translation(-rest) * part
    });
    own.collect()
}

#[cfg(test)]
mod tests {
    use super::{Bit, face, lip, thread};
    use crate::proof::cast::{long_limbed, round};
    use crate::proof::script::Mien;

    #[test]
    fn an_open_mouth_is_dark_from_lip_to_lip_and_nowhere_else() {
        let miens = [0.1, 0.5, 1.0].into_iter();
        let miens = miens.flat_map(|open| [0.0, 0.5, 1.0].map(|smile| (open, smile)));
        for (open, smile) in miens {
            let mien = Mien {
                gaze: [0.0; 2],
                shut: 0.0,
                open,
                smile,
            };
            for toy in round().toys.iter().chain(&long_limbed().toys) {
                let throat = face(toy, &mien).into_iter();
                let throat = throat.filter(|own| own.0 == Bit::Throat);
                let throat: Vec<_> = throat.map(|own| own.1.inverse()).collect();
                let dark = |x: f32, up: f32| {
                    let at = lip(toy, &mien, x, up);
                    let deep = throat.iter().map(|own| own.transform_point3(at).length());
                    deep.fold(f32::MAX, f32::min)
                };
                let sewn = |x: f32, up: f32| {
                    let at = lip(toy, &mien, x, up);
                    let far = [1.0, -1.0].map(|up| lip(toy, &mien, x, up).distance(at));
                    far[0].min(far[1]) < thread(toy)
                };
                for x in (-9..=9_i8).map(|own| f32::from(own) * 0.1) {
                    for up in (-8..=8_i8).map(|own| f32::from(own) * 0.1) {
                        assert!(
                            dark(x, up) < 1.05 || sewn(x, up),
                            "skin at {x}, {up} of {mien:?}"
                        );
                    }
                    let high = lip(toy, &mien, x, 1.0).distance(lip(toy, &mien, x, -1.0));
                    let past = 1.0 + 4.0 * thread(toy) / high;
                    let out = [past, -past].map(|up| dark(x, up) < 0.95);
                    assert_eq!(out, [false; 2], "past the lips at {x} of {mien:?}");
                }
            }
        }
    }
}
