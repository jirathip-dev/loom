use super::things::{THICK, elbow, hill, hills, leaf, limb, moved, placed, some, still, vertex};
use super::{ball, block};
use crate::cases::Cases;
use crate::touch::{Spot, Touchable};
use crate::{Eye, Instance, Light, Scene, Wind};
use glam::{Mat4, Quat, Vec2, Vec3};

fn spot(triangle: u32, share: [f64; 2]) -> Spot {
    Spot {
        triangle,
        share,
        out: Vec3::ZERO,
    }
}

fn scene() -> Scene {
    let eye = Eye {
        view: Mat4::IDENTITY,
        proj: Mat4::IDENTITY,
    };
    let light = Light {
        towards: Vec3::Y,
        colour: [1.0; 3],
    };
    Scene::new(eye, light, [0.0; 3], [0.0; 3])
}

#[test]
fn a_place_stays_on_a_limb_that_bends() {
    let (limb, _) = limb();
    let rest = still(&limb);
    let high = Vec3::new(0.4, THICK, 0.0);
    let elbows = [0.0, 0.6, 1.4];
    let named = limb.with_names([("the back of the far half", rest.nearest(high).unwrap())]);
    let place = named.named("the back of the far half").unwrap();
    assert_eq!(named.named("the front"), None);
    assert_eq!(named.names().count(), 1);
    let start = named.pose(Mat4::IDENTITY, &[]).unwrap().at(place).unwrap();
    for angle in elbows {
        let turn = Quat::from_rotation_z(angle);
        let now = named.pose(Mat4::IDENTITY, &elbow(angle)).unwrap();
        let now = now.at(place).unwrap();
        assert!(now.at.distance(turn * start.at) < 1e-5, "{angle}: {now:?}");
        assert!(now.faces.distance(turn * start.faces) < 1e-5, "{angle}");
        assert!((now.faces.length() - 1.0).abs() < 1e-5);
        assert_eq!(now.moves, Vec3::ZERO);
    }
}

#[test]
fn a_place_moves_as_far_as_its_thing_does_in_the_time() {
    let (limb, _) = limb();
    let place = still(&limb).nearest(Vec3::X).unwrap();
    let pose = |angle: f32| limb.pose(Mat4::IDENTITY, &elbow(angle)).unwrap();
    let (was, now) = (pose(0.3), pose(0.301));
    let tip = now.clone().after(&was, 0.01).at(place).unwrap();
    let want = Vec3::Z.cross(tip.at) * 0.1;
    assert!(tip.moves.distance(want) < 1e-3, "{tip:?}, not {want}");
    for seconds in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        let still = now.clone().after(&was, seconds).at(place).unwrap();
        assert_eq!(still.moves, Vec3::ZERO);
    }
    let other = still(&ball(1.0));
    assert_eq!(now.after(&other, 0.01).at(place).unwrap().moves, Vec3::ZERO);
}

#[test]
fn a_place_on_a_ball_goes_round_with_it() {
    let wheel = ball(0.5);
    let start = moved(&wheel, Vec3::X);
    let top = start.nearest(Vec3::new(1.0, 9.0, 0.0)).unwrap();
    let quarter = Quat::from_rotation_z(-std::f32::consts::FRAC_PI_2);
    let after = placed(&wheel, quarter, Vec3::X * 2.0).after(&start, 0.5);
    let now = after.at(top).unwrap();
    assert!(now.at.distance(Vec3::X * 2.5) < 1e-5, "{now:?}");
    assert!(now.faces.distance(Vec3::X) < 1e-5, "{now:?}");
    assert!(
        now.moves.distance(Vec3::new(3.0, -1.0, 0.0)) < 1e-4,
        "{now:?}"
    );
    let swollen = wheel.pose(Mat4::from_scale(Vec3::splat(3.0)), &[]).unwrap();
    assert!(swollen.at(top).unwrap().at.distance(Vec3::Y * 1.5) < 1e-5);
}

#[test]
fn a_place_keeps_the_callers_count_of_triangles() {
    let up = |x: f32, z: f32| vertex(Vec3::new(x, 0.0, z), Vec3::Y);
    let vertices = [up(0.0, 0.0), up(0.0, 1.0), up(1.0, 0.0), up(5.0, 5.0)];
    let thing = Touchable::mesh(&vertices, &[0, 1, 99, 0, 1, 2, 3, 3]);
    let posed = still(&thing);
    let found = posed.nearest(Vec3::new(0.25, 1.0, 0.25)).unwrap();
    assert_eq!(found.triangle, 1);
    assert!(
        posed
            .at(found)
            .unwrap()
            .at
            .distance(Vec3::new(0.25, 0.0, 0.25))
            < 1e-6
    );
    for gone in [0, 2, u32::MAX] {
        assert_eq!(posed.at(spot(gone, [0.0; 2])), None);
    }
    let held = posed.at(spot(1, [4.0, f64::NAN])).unwrap();
    assert!(held.at.distance(Vec3::Z) < 1e-6, "{held:?}");
    assert_eq!(posed.nearest(Vec3::NAN), None);
}

#[test]
fn what_cannot_be_posed_is_refused() {
    let thing = block(Vec3::ONE);
    for bad in [
        Mat4::NAN,
        Mat4::from_translation(Vec3::X * 2e6),
        Mat4::from_scale(Vec3::splat(f32::MAX)),
    ] {
        assert!(thing.pose(bad, &[]).is_none(), "{bad}");
    }
    assert!(
        Touchable::mesh(&[], &[])
            .pose(Mat4::IDENTITY, &[])
            .is_none()
    );
    let (vertices, indices) = leaf();
    let leaf = Touchable::mesh(&vertices, &indices);
    assert!(leaf.bent(Mat4::IDENTITY, &vertices[1..]).is_none());
    let broken = Touchable::hull(
        &[Vec3::ZERO, Vec3::NAN],
        &[[0, 0, 1], [0, 0, 7], [0, 0, 0]],
        1.0,
    );
    let whole = still(&broken).nearest(Vec3::X).unwrap();
    assert_eq!(whole.triangle, 2);
}

#[test]
fn a_leaf_the_caller_bends_is_met_where_it_bent_to() {
    let (mut vertices, indices) = leaf();
    let leaf = Touchable::mesh(&vertices, &indices);
    for one in &mut vertices {
        one.at[2] += one.at[1] * 2.0;
        one.normal = Vec3::X.to_array();
    }
    let bent = leaf
        .bent(Mat4::from_translation(Vec3::Y), &vertices)
        .unwrap();
    let tip = bent.at(leaf_tip()).unwrap();
    assert!(tip.at.distance(Vec3::new(0.0, 1.8, 1.7)) < 1e-5, "{tip:?}");
    assert!(tip.faces.distance(Vec3::X) < 1e-6);
}

fn leaf_tip() -> Spot {
    spot(15 * 16 + 7, [1.0, 0.0])
}

#[test]
fn a_leaf_in_the_wind_is_where_the_scene_draws_it() {
    let (vertices, indices) = leaf();
    let leaf = Touchable::mesh(&vertices, &indices);
    let one = Instance {
        wobble: 1.2,
        sway: 0.3,
        ..Instance::new(Mat4::IDENTITY, [1.0; 4])
    };
    let mut scene = scene();
    let tip = |scene: &Scene| {
        leaf.drawn(scene, one, &[])
            .unwrap()
            .at(leaf_tip())
            .unwrap()
            .at
    };
    let rest = still(&leaf).at(leaf_tip()).unwrap().at;
    let swung = rest + Vec3::X * (1.2_f32.sin() * 0.3 * 0.64);
    assert!(tip(&scene).distance(swung) < 1e-5, "{}", tip(&scene));
    scene.wind(Wind {
        along: Vec2::Y,
        speed: 8.0,
        gusts: 0.0,
    });
    let blown = tip(&scene) - swung;
    let push = 0.3 * 8.0 / (1.5 * (1.0 + 8.0 / 25.0)) * 0.64;
    assert!(blown.distance(Vec3::Z * push) < 1e-4, "{blown}, not {push}");
}

#[test]
fn an_eye_that_shuts_is_met_further_in() {
    let mut vertices = [Vec3::ZERO, Vec3::Z, Vec3::X].map(|at| vertex(at, Vec3::Y));
    for one in &mut vertices {
        one.colour[3] = 0;
    }
    let lid = Touchable::mesh(&vertices, &[0, 1, 2]);
    let shut = Instance {
        blink: 0.5,
        ..Instance::new(Mat4::IDENTITY, [1.0; 4])
    };
    let at = lid.drawn(&scene(), shut, &[]).unwrap();
    assert!((at.at(spot(0, [0.3; 2])).unwrap().at.y + 0.125).abs() < 1e-6);
}

#[test]
fn the_ground_is_as_high_as_it_is_asked_to_be() {
    let ground = still(&hills());
    let mut cases = Cases::new(9);
    for _ in 0..200 {
        let at = some(&mut cases, 2.5);
        let on = Vec3::new(at.x, hill(Vec2::new(at.x, at.z)), at.z);
        let found = ground.at(ground.nearest(on).unwrap()).unwrap();
        assert!(found.at.distance(on) < 2e-3, "{found:?}, not {on}");
        let by = 1e-2;
        let rise = |x: f32, z: f32| hill(Vec2::new(on.x + x, on.z + z)) - on.y;
        let up = Vec3::new(-rise(by, 0.0) / by, 1.0, -rise(0.0, by) / by).normalize();
        assert!(found.faces.dot(up) > 0.999, "{found:?}, not {up}");
    }
    let half = |at: Vec2| (at.x < 0.05).then_some(0.0);
    let shore = Touchable::heights(half, Vec2::splat(-1.0), Vec2::splat(1.0), 0.25);
    let edge = still(&shore);
    let last = edge.at(edge.nearest(Vec3::X * 9.0).unwrap()).unwrap();
    assert!(last.at.x.abs() < 1e-6, "{last:?}");
}
