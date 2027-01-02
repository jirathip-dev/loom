use loom_solid::{Axis, Report, Solid};
use proptest::collection::vec;
use proptest::prelude::*;

use crate::{near, print::is_sound};

fn axis() -> impl Strategy<Value = Axis> {
    prop_oneof![Just(Axis::X), Just(Axis::Y), Just(Axis::Z)]
}

fn places<const N: usize>() -> impl Strategy<Value = [f64; N]> {
    proptest::array::uniform(prop_oneof![(-8..8_i8).prop_map(f64::from), -8.0..8.0_f64])
}

fn dented() -> impl Strategy<Value = Vec<[f64; 2]>> {
    vec(1.0..9.0_f64, 5..24).prop_map(|far| {
        let parts = f64::from(u32::try_from(far.len()).unwrap());
        let way = |at: usize| std::f64::consts::TAU * f64::from(u32::try_from(at).unwrap()) / parts;
        far.iter()
            .enumerate()
            .map(|(at, far)| [far * way(at).cos(), far * way(at).sin()])
            .collect()
    })
}

fn area(outline: &[[f64; 2]]) -> f64 {
    let next = outline.iter().cycle().skip(1);
    outline
        .iter()
        .zip(next)
        .map(|(a, b)| a[0] * b[1] - a[1] * b[0])
        .sum::<f64>()
        .abs()
        / 2.0
}

fn solid() -> impl Strategy<Value = Solid> {
    let block = (places(), places()).prop_map(|(a, b)| Solid::block(a, b));
    let pulled = (dented(), axis(), places())
        .prop_map(|(ring, axis, [from, to])| Solid::pulled(&ring, axis, from, to));
    let spun = (dented(), axis(), places(), 3..40_u32).prop_map(|(ring, axis, centre, parts)| {
        let ring: Vec<[f64; 2]> = ring
            .iter()
            .map(|[along, far]| [*along, far + 9.0])
            .collect();
        Solid::spun(&ring, axis, centre, parts)
    });
    let radius = || prop_oneof![Just(0.0), 0.1..5.0_f64];
    let bar = (places(), places(), [radius(), radius()], 3..40_u32)
        .prop_map(|(a, b, radii, parts)| Solid::bar(a, b, radii, parts));
    prop_oneof![block, pulled, spun, bar].prop_filter_map("no solid", Result::ok)
}

proptest! {
    #[test]
    fn prop_any_solid_has_a_closed_skin_that_holds_its_volume(
        solid in solid(), turn in axis(), mirror in axis(), by in prop_oneof![places(), proptest::array::uniform(-980.0..980.0_f64)],
    ) {
        let turned = solid.turned(turn).mirrored(mirror).moved(by).unwrap();
        prop_assert!(solid.volume() > 0.0);
        prop_assert!(near(turned.volume(), solid.volume()));
        for solid in [solid, turned] {
            let mesh = solid.mesh().unwrap();
            prop_assert_eq!(mesh.report(), Report::default());
            let [low, high] = solid.bounds().unwrap();
            let [wide, deep, tall] = [0, 1, 2].map(|axis| high[axis] - low[axis]);
            let skin = 2.0 * (wide * deep + deep * tall + tall * wide);
            let off = (mesh.volume() - solid.volume()).abs();
            prop_assert!(off <= 1e-4 * (1.0 + skin), "{} and {}", mesh.volume(), solid.volume());
            is_sound(&mesh.stl(), mesh.volume());
        }
    }

    #[test]
    fn prop_an_outline_is_filled_exactly_or_refused(ring in vec(proptest::array::uniform2(0..6_u8), 3..9), long in 1..5_u8) {
        let ring: Vec<[f64; 2]> = ring.iter().map(|place| place.map(f64::from)).collect();
        if let Ok(solid) = Solid::pulled(&ring, Axis::Z, 0.0, f64::from(long)) {
            prop_assert!(near(solid.volume(), area(&ring) * f64::from(long)));
            let mesh = solid.mesh().unwrap();
            prop_assert_eq!(mesh.report(), Report::default());
            prop_assert!(near(mesh.volume(), solid.volume()));
        }
    }
}
