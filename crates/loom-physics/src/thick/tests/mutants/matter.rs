use crate::thick::Matter;

fn filled(value: f32) -> Matter {
    Matter {
        density: value,
        stiffness: value,
        bears: value,
        rubs: value,
        packs: value,
        crushes: value,
        holds: value,
        clings: value,
    }
}

#[test]
fn numbers_that_make_no_sense_are_taken_for_some_that_do() {
    let own = Matter::default();
    assert_eq!(own.sound(), own);
    assert_eq!(filled(f32::NAN).sound(), own);
    let least = Matter {
        density: 1.0,
        stiffness: 100.0,
        ..filled(0.0)
    };
    assert_eq!(filled(-5.0).sound(), least);
    let most = Matter {
        density: 1e5,
        rubs: 10.0,
        packs: 0.95,
        ..filled(1e9)
    };
    assert_eq!(filled(1e20).sound(), most);
}

#[test]
fn a_push_goes_a_grain_in_a_step_and_what_is_firmer_than_that_is_softened() {
    let matter = Matter {
        density: 200.0,
        stiffness: 1.56e5,
        ..Matter::default()
    };
    let whole = 1.0 / 1.2 + 4.0 / (3.0 * 2.6);
    let fast = (1.56e5_f32 * whole / 200.0).sqrt();
    let paces = matter.paces(0.02);
    assert!((paces - fast / 0.02).abs() < 1e-2, "{paces}");
    let near = |[bulk, shear]: [f32; 2], stiff: f32| {
        let off = [bulk * 1.2 / stiff - 1.0, shear * 2.6 / stiff - 1.0];
        assert!(off.iter().all(|off| off.abs() < 1e-4), "{bulk} {shear}");
    };
    near(matter.firm([0.02, 0.5 / paces]), 1.56e5);
    near(matter.firm([0.02, 0.99 / paces]), 1.56e5);
    near(matter.firm([0.02, 2.0 / paces]), 1.56e5 / 4.0);
}
