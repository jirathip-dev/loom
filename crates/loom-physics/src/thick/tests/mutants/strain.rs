use crate::thick::Matter;
use crate::thick::strain::{Bearing, Strain};
use glam::{DMat3, DVec3, Mat3, Vec3};

const SIZES: [f32; 2] = [0.016, 4e-4];

struct Model {
    form: DMat3,
    room: f64,
    packed: f64,
    apart: f64,
    lags: DMat3,
}

fn size(of: DMat3) -> f64 {
    let each = of.to_cols_array().map(|own| own * own);
    each.iter().sum::<f64>().sqrt()
}

fn askew(of: DMat3) -> DMat3 {
    let whole = of.x_axis.x + of.y_axis.y + of.z_axis.z;
    of - DMat3::from_diagonal(DVec3::splat(whole / 3.0))
}

impl Model {
    fn new() -> Self {
        Self {
            form: DMat3::IDENTITY,
            room: 1.0,
            packed: 1.0,
            apart: 1.0,
            lags: DMat3::ZERO,
        }
    }

    fn press(&self, bulk: f64) -> f64 {
        0.5 * bulk * (1.0 - self.room * self.room)
    }

    fn go(&mut self, goes: DMat3, h: f64, of: &Bearing) {
        let [bulk, shear] = [of.bulk, of.shear].map(f64::from);
        let matter = of.of;
        let [bears, rubs, holds] = [matter.bears, matter.rubs, matter.holds].map(f64::from);
        let [packs, crushes] = [matter.packs, matter.crushes].map(f64::from);
        let by = DMat3::IDENTITY + goes * h;
        let grew = by.determinant();
        let whole = self.room * grew;
        let shut = whole.clamp(1.0 / self.apart, 1.0);
        self.apart *= shut;
        self.room = whole / shut;
        let room = |press: f64| (1.0 - 2.0 * press / bulk).sqrt();
        if self.press(bulk) < -holds {
            self.apart = (self.apart * self.room / room(-holds)).min(4.0);
            self.room = room(-holds);
        }
        let left = 1.0 - (1.0 - self.packed) / packs;
        let firm = if packs > 0.0 && left > 0.0 {
            (crushes / (left * left)).min(bulk * 0.25)
        } else {
            bulk * 0.25
        };
        if self.press(bulk) > firm {
            self.packed = (self.packed * self.room / room(firm)).max(1.0 - packs);
            self.room = room(firm);
        }
        let most = std::f64::consts::SQRT_2 * (bears + rubs * self.press(bulk)).max(0.0);
        let own = askew(by * self.form * by.transpose()) * grew.powf(-2.0 / 3.0);
        let has = size(own) * shear;
        let own = own * (most / has).min(1.0);
        let mut even = 1.0;
        for _ in 0..60 {
            let whole = |even: f64| (own + DMat3::from_diagonal(DVec3::splat(even))).determinant();
            let steep = (whole(even + 1e-6) - whole(even - 1e-6)) / 2e-6;
            even -= (whole(even) - 1.0) / steep;
        }
        self.form = own + DMat3::from_diagonal(DVec3::splat(even));
        let twice = goes + goes.transpose();
        self.lags = (self.lags + twice * (0.5 * shear * h)) * (1.0 / (1.0 + 60.0 * h));
        let left = (most - has).max(0.0);
        self.lags *= (left / size(self.lags).max(1e-9)).min(1.0);
    }

    fn stress(&self, of: &Bearing) -> DMat3 {
        let press = self.press(f64::from(of.bulk));
        askew(self.form) * f64::from(of.shear) + self.lags
            - DMat3::from_diagonal(DVec3::splat(press))
    }
}

fn kinds() -> [Matter; 4] {
    let plain = Matter {
        bears: 4e4,
        holds: 3e4,
        ..Matter::default()
    };
    let packs = Matter {
        rubs: 0.4,
        packs: 0.5,
        crushes: 6000.0,
        bears: 1500.0,
        ..plain
    };
    let loose = Matter {
        rubs: 0.7,
        bears: 200.0,
        holds: 0.0,
        ..plain
    };
    [plain, packs, loose, Matter::default()]
}

fn ways() -> [[f32; 9]; 6] {
    [
        [-0.4, 0.0, 0.0, 0.0, -0.4, 0.0, 0.0, 0.0, -0.4],
        [0.5, 0.0, 0.0, 0.0, 0.3, 0.0, 0.0, 0.0, 0.4],
        [0.0, 0.8, 0.0, -0.2, 0.0, 0.0, 0.0, 0.5, 0.0],
        [0.3, 0.2, -0.6, 0.1, -0.5, 0.4, 0.7, -0.3, 0.1],
        [-0.7, 0.3, 0.2, -0.5, 0.4, 0.6, 0.1, 0.2, -0.3],
        [0.0, 0.0, 0.9, 0.0, 0.0, -0.4, -0.9, 0.4, 0.0],
    ]
}

#[test]
fn it_is_strained_and_gives_way_as_its_law_says() {
    for matter in kinds() {
        let of = Bearing::new(matter, SIZES);
        for (first, way) in ways().into_iter().enumerate() {
            for hard in [8.0, 150.0] {
                let (mut own, mut model) = (Strain::default(), Model::new());
                assert_eq!(own.stress(&of), Mat3::ZERO);
                for step in 0..60 {
                    let way = if step % 20 < 12 {
                        way
                    } else {
                        ways()[(first + step / 20 + 1) % 6]
                    };
                    let goes = Mat3::from_cols_array(&way) * hard;
                    own.go(goes, SIZES[1], &of);
                    model.go(goes.as_dmat3(), SIZES[1].into(), &of);
                    let [one, other] = [own.stress(&of).as_dmat3(), model.stress(&of)];
                    let off = size(one - other);
                    let near = 3.0 + 2e-3 * size(other);
                    assert!(
                        off < near,
                        "{matter:?} {way:?} {hard} {step}: {one} {other}"
                    );
                }
            }
        }
    }
}

#[test]
fn it_takes_no_more_than_half_of_its_room_or_twice_that_in_a_step() {
    let matter = Matter {
        packs: 0.9,
        ..kinds()[1]
    };
    let of = Bearing::new(matter, SIZES);
    let press = |[first, then]: [f32; 2]| {
        let mut own = Strain::default();
        for grew in [first, then] {
            let by = (grew.cbrt() - 1.0) / SIZES[1];
            own.go(Mat3::from_diagonal(Vec3::splat(by)), SIZES[1], &of);
        }
        own.calm();
        own.stress(&of).x_axis.x
    };
    let off = |one: [f32; 2], other: [f32; 2]| (press(one) - press(other)).abs();
    let same = [off([0.5, 0.8], [0.3, 0.8]), off([2.0, 0.52], [3.0, 0.52])];
    assert!(same.iter().all(|off| *off < 1.0), "{same:?}");
    let other = [off([0.5, 0.8], [0.52, 0.8]), off([2.0, 0.52], [1.9, 0.52])];
    assert!(other.iter().all(|off| *off > 100.0), "{other:?}");
}

#[test]
fn what_lies_still_resists_by_its_form_alone() {
    let of = Bearing::new(Matter::default(), SIZES);
    let mut own = Strain::default();
    let goes = Mat3::from_cols_array(&ways()[2]);
    own.go(goes, SIZES[1], &of);
    let before = own.stress(&of);
    own.calm();
    let after = own.stress(&of);
    let share = after.x_axis.y / before.x_axis.y;
    assert!((share - 1.0 / (1.0 + 0.5 / 1.024)).abs() < 1e-3, "{share}");
}
