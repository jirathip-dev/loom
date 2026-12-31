use crate::thick::Matter;
use crate::thick::strain::{Bearing, Even};
use glam::Vec3;

#[test]
fn what_is_askew_takes_as_much_room_as_before() {
    for (on, off) in [
        (Vec3::new(0.4, -0.1, -0.3), Vec3::ZERO),
        (Vec3::ZERO, Vec3::new(0.3, -0.2, 0.25)),
        (Vec3::new(-0.35, 0.15, 0.2), Vec3::new(-0.2, 0.1, 0.3)),
    ] {
        let whole = Even { on, off }.filled().whole().determinant();
        assert!((whole - 1.0).abs() < 1e-5, "{on} {off}: {whole}");
    }
}

#[test]
fn what_was_packed_and_packs_no_more_is_as_firm_as_can_be() {
    let bearing = |packs: f32| {
        let of = Matter {
            packs,
            crushes: 1000.0,
            ..Matter::default()
        };
        Bearing::new(of, [0.02, 1e-4])
    };
    let most = bearing(0.0).bulk * 0.25;
    for (packs, packed, due) in [
        (0.5, 1.0, 1000.0),
        (0.5, 0.75, 4000.0),
        (0.5, 0.5, most),
        (0.5, 0.4, most),
        (0.0, 1.0, most),
        (0.0, 0.7, most),
    ] {
        let own = bearing(packs).crushes(packed);
        assert!((own - due).abs() < 1.0, "{packs} {packed}: {own}");
    }
}
