use super::{
    ContactShadows, DepthOfField, EnvironmentLight, LightBounce, Look, SmoothEdges, SunShafts,
    WaterReflections,
};
use crate::effects::tests::scene;

fn kept(look: Look) -> Look {
    let mut scene = scene();
    scene.look(look);
    scene.look
}

fn all() -> Look {
    Look {
        environment: Some(EnvironmentLight::default()),
        contact: Some(ContactShadows::default()),
        bounce: Some(LightBounce::default()),
        shafts: Some(SunShafts::default()),
        soft_occlusion: true,
        edges: Some(SmoothEdges::default()),
        focus: Some(DepthOfField::default()),
        reflections: Some(WaterReflections::default()),
    }
}

fn environment(ground: [f32; 3], diffuse: f32, specular: f32) -> EnvironmentLight {
    EnvironmentLight {
        ground,
        diffuse,
        specular,
    }
}

fn bounce(strength: f32, radius: f32) -> LightBounce {
    LightBounce { strength, radius }
}

fn shafts(density: f32, reach: f32) -> SunShafts {
    SunShafts { density, reach }
}

fn focus(distance: f32, range: f32, blur: f32) -> DepthOfField {
    DepthOfField {
        distance,
        range,
        blur,
    }
}

fn blurred(blur: f32) -> DepthOfField {
    let usual = DepthOfField::default();
    focus(usual.distance, usual.range, blur)
}

#[test]
fn each_feature_with_nothing_to_show_is_left_out() {
    let light = |diffuse, specular| {
        kept(Look {
            environment: Some(EnvironmentLight {
                diffuse,
                specular,
                ..EnvironmentLight::default()
            }),
            ..all()
        })
        .environment
        .is_some()
    };
    let lit = [
        light(0.0, 0.0),
        light(0.5, 0.0),
        light(0.0, 0.5),
        light(0.5, 0.5),
    ];
    assert_eq!(lit, [false, true, true, true]);
    let bounces = |strength, radius| {
        let bounce = Some(bounce(strength, radius));
        kept(Look { bounce, ..all() }).bounce.is_some()
    };
    assert_eq!(
        [bounces(0.0, 2.0), bounces(2.0, 0.0), bounces(0.5, 0.5)],
        [false, false, true]
    );
    let shines = |density, reach| {
        let shafts = Some(shafts(density, reach));
        kept(Look { shafts, ..all() }).shafts.is_some()
    };
    assert_eq!(
        [shines(0.0, 2.0), shines(0.5, 0.0), shines(0.5, 0.5)],
        [false, false, true]
    );
    let none = kept(Look {
        contact: Some(ContactShadows { length: 0.0 }),
        edges: Some(SmoothEdges { history: 0.0 }),
        focus: Some(blurred(0.0)),
        ..all()
    });
    assert_eq!((none.contact, none.edges, none.focus), (None, None, None));
    assert_eq!(none.bounce, all().bounce);
}

#[test]
fn water_reflects_only_with_a_strength_and_a_reach() {
    let water = |strength, reach| {
        let reflections = Some(WaterReflections { strength, reach });
        let kept = kept(Look {
            reflections,
            ..Look::default()
        });
        kept.reflections.map(|water| [water.strength, water.reach])
    };
    assert_eq!(water(0.5, 2.0), Some([0.5, 2.0]));
    assert_eq!(water(7.0, 1e9), Some([1.0, 10_000.0]));
    for bad in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        assert_eq!([water(bad, 2.0), water(0.5, bad)], [None; 2], "{bad}");
    }
}

#[test]
fn a_number_no_look_can_use_counts_as_zero() {
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1.0] {
        let alone = kept(Look {
            environment: Some(environment([bad; 3], bad, bad)),
            contact: Some(ContactShadows { length: bad }),
            bounce: Some(bounce(1.0, bad)),
            shafts: Some(shafts(0.5, bad)),
            edges: Some(SmoothEdges { history: bad }),
            focus: Some(blurred(bad)),
            ..Look::default()
        });
        assert_eq!(alone, Look::default(), "{bad}");
        let beside = kept(Look {
            environment: Some(environment([bad, 0.5, bad], bad, 0.5)),
            bounce: Some(bounce(bad, 1.0)),
            shafts: Some(shafts(bad, 9.0)),
            focus: Some(focus(bad, bad, 0.01)),
            ..Look::default()
        });
        let held = Look {
            environment: Some(environment([0.0, 0.5, 0.0], 0.0, 0.5)),
            focus: Some(focus(0.0, 0.01, 0.01)),
            ..Look::default()
        };
        assert_eq!(beside, held, "{bad}");
    }
}

#[test]
fn a_number_too_large_is_the_most_a_look_can_use() {
    let look = kept(Look {
        contact: Some(ContactShadows { length: 1e9 }),
        edges: Some(SmoothEdges { history: 1.0 }),
        focus: Some(blurred(1.0)),
        ..Look::default()
    });
    assert_eq!(look.contact.unwrap().length, 10_000.0);
    assert_eq!(look.edges.unwrap().history, 0.98);
    assert_eq!(look.focus.unwrap().blur, 0.03);
}
