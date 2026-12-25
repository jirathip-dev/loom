use glam::{Mat4, Vec3};

use super::{Cutaway, Decal, LampShadows, MAX_CUTAWAY_POINTS, MAX_DECALS, MAX_EMITTERS};
use crate::{Emitter, Eye, Light, Scene, TextureId};

pub(crate) fn scene() -> Scene {
    let eye = Eye {
        view: Mat4::IDENTITY,
        proj: Mat4::IDENTITY,
    };
    let sun = Light {
        towards: Vec3::Y,
        colour: [1.0; 3],
    };
    Scene::new(eye, sun, [0.0; 3], [0.0; 3])
}

fn decal() -> Decal {
    Decal {
        place: Mat4::from_scale(Vec3::new(2.0, 3.0, 4.0)),
        colour: [0.25, 0.5, 0.75, 0.5],
        soft: 0.5,
        texture: Some(TextureId(3)),
    }
}

#[test]
fn a_decal_is_kept_when_its_box_can_be_undone_and_it_shows() {
    assert_eq!(decal().sanitized(), Some(decal()));
    let with = |place| Decal { place, ..decal() }.sanitized();
    let mirrored = with(Mat4::from_scale(Vec3::new(-2.0, 3.0, 4.0))).unwrap();
    assert_eq!(mirrored.place, Mat4::from_scale(Vec3::new(-2.0, -3.0, 4.0)));
    assert!(mirrored.place.determinant() > 0.0);
    let thin = |x: f32| with(Mat4::from_scale(Vec3::new(x, 1.0, 1.0)));
    assert_eq!((thin(0.0), thin(1e-9), thin(-1e-9)), (None, None, None));
    assert!(thin(1.1e-9).is_some() && thin(-1.1e-9).is_some());
    for wrong in [f32::NAN, f32::INFINITY] {
        assert_eq!(with(Mat4::from_translation(Vec3::X * wrong)), None);
    }
    let huge = Mat4::from_scale(Vec3::splat(1e20));
    assert_eq!(with(huge), None, "a volume past what a float holds");
    let far = Mat4::from_translation(Vec3::X * 1e38) * Mat4::from_scale(Vec3::splat(0.01));
    assert_eq!(with(far), None, "no way back into the box");
    let shown = |a| {
        let colour = [2.0, -1.0, f32::NAN, a];
        let soft = 7.0;
        Decal {
            colour,
            soft,
            ..decal()
        }
        .sanitized()
    };
    assert_eq!(
        (shown(0.0), shown(-1.0), shown(f32::NAN)),
        (None, None, None)
    );
    let kept = shown(9.0).unwrap();
    assert_eq!((kept.colour, kept.soft), ([1.0, 0.0, 0.0, 1.0], 1.0));
}

#[test]
fn a_cutaway_keeps_its_first_whole_points_and_its_reach() {
    let point = |n: u8| Vec3::splat(n.into());
    let fair = Cutaway {
        points: vec![point(1), point(2)],
        radius: 2.0,
        soft: 0.25,
        clearance: 0.5,
        strength: 0.75,
    };
    assert_eq!(fair.clone().sanitized(), Some(fair.clone()));
    let mut points = vec![Vec3::NAN, Vec3::INFINITY];
    points.extend((0..20).map(point));
    let many = Cutaway {
        points,
        soft: 0.0,
        clearance: -1.0,
        strength: 3.0,
        ..fair.clone()
    };
    let kept = many.sanitized().unwrap();
    assert_eq!(kept.points, (0..16).map(point).collect::<Vec<_>>());
    assert_eq!(kept.points.len(), MAX_CUTAWAY_POINTS);
    assert_eq!((kept.soft, kept.clearance, kept.strength), (0.01, 0.0, 1.0));
    let none = [
        Cutaway {
            points: vec![Vec3::NAN],
            ..fair.clone()
        },
        Cutaway {
            radius: 0.0,
            ..fair.clone()
        },
        Cutaway {
            strength: 0.0,
            ..fair
        },
    ];
    let mut scene = scene();
    for cutaway in none {
        scene.cutaway(Cutaway {
            points: vec![Vec3::ZERO],
            ..Cutaway::default()
        });
        assert!(scene.effects.cutaway.is_some());
        scene.cutaway(cutaway);
        assert_eq!(scene.effects.cutaway, None);
    }
}

#[test]
fn lamp_shadows_cast_from_one_lamp_on_and_keep_a_near_plane() {
    let mut scene = scene();
    let cast = |scene: &mut Scene, count, near| {
        scene.lamp_shadows(LampShadows { count, near });
        scene
            .effects
            .lamp_shadows
            .map(|cast| (cast.count, cast.near))
    };
    assert_eq!(cast(&mut scene, 1, 0.5), Some((1, 0.5)));
    assert_eq!(cast(&mut scene, 9, f32::NAN), Some((9, 0.01)));
    assert_eq!(cast(&mut scene, 0, 0.5), None);
}

#[test]
fn a_scene_holds_its_effects_in_order_up_to_the_most_a_frame_draws() {
    let mut scene = scene();
    let unseen = Decal {
        colour: [1.0, 1.0, 1.0, 0.0],
        ..decal()
    };
    scene.decal(unseen);
    assert_eq!(scene.effects.decals.len(), 0);
    for n in 0..=MAX_DECALS {
        let texture = Some(TextureId(n));
        scene.decal(Decal { texture, ..decal() });
    }
    let kept: Vec<_> = scene.effects.decals.iter().map(|one| one.texture).collect();
    let first: Vec<_> = (0..MAX_DECALS).map(|n| Some(TextureId(n))).collect();
    assert_eq!(kept, first);
    for seed in 0..=u64::try_from(MAX_EMITTERS).unwrap() {
        scene.emitter(Emitter {
            seed,
            ..Emitter::default()
        });
    }
    assert_eq!(scene.effects.emitters.len(), MAX_EMITTERS);
    assert_eq!(scene.effects.emitters[7].seed, 7);
}
