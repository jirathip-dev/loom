use super::things::{ball, block, elbow, globe, hills, limb, moved, still, upright};
use super::{FAR, sound};
use crate::touch::{Level, Touchable, touch};
use crate::{Coat, Vertex};
use glam::{Mat4, Vec2, Vec3};

fn flat() -> Touchable {
    Touchable::heights(|_| Some(0.0), Vec2::splat(-1.0), Vec2::splat(1.0), 0.2)
}

#[test]
fn a_fibre_reaches_as_high_as_its_lean_and_curl_let_it() {
    let tall = |lean: f32, curl: f32| {
        Coat {
            curl,
            lean,
            ..upright(0.1)
        }
        .tall()
    };
    assert!((tall(0.0, 0.0) - 0.1).abs() < 1e-6);
    assert!((tall(1.0, 0.0) - 0.02).abs() < 1e-6);
    assert!((tall(0.5, 0.0) - 0.06).abs() < 1e-6);
    assert!((tall(0.0, 1.0) - 0.1121).abs() < 3e-4);
}

#[test]
fn a_woolly_fibre_reaches_as_high_as_its_coil_lets_it() {
    let tall = |length: f32, lean: f32, wool: f32| {
        Coat {
            lean,
            wool,
            ..upright(length)
        }
        .tall()
    };
    assert!((tall(0.1, 0.0, 0.05) - 0.08).abs() < 1e-6);
    assert!((tall(0.1, 1.0, 1e-4) - 0.016).abs() < 1e-4);
    assert!((tall(0.1, 0.6, 0.141) - 0.0522).abs() < 1e-3);
    assert!((tall(0.1, 1.0, 9.0) - 0.105).abs() < 4e-3);
    assert!(tall(0.0, 1.0, 0.1).abs() < 1e-9);
}

#[test]
fn skin_pulled_one_way_keeps_its_fibres_short_and_larger_skin_does_not() {
    let (vertices, indices) = globe(0.2, 3);
    let furred = Touchable::mesh(&vertices, &indices).with_coat(&upright(0.02), &[]);
    let height = |place: Mat4, by: Vec3| {
        let pulled = vertices.iter().map(|one| Vertex {
            at: (Vec3::from(one.at) * by).to_array(),
            ..*one
        });
        let posed = furred.bent(place, &pulled.collect::<Vec<_>>()).unwrap();
        let bead = moved(&ball(0.01), Vec3::Y * 9.0);
        let met = touch(&bead, &posed, FAR, Level::Exact).unwrap();
        met.skin.gap - met.tips.unwrap().gap
    };
    let twice = Mat4::from_scale(Vec3::splat(2.0));
    for (place, by, want) in [
        (Mat4::IDENTITY, Vec3::ONE, 1.0),
        (Mat4::IDENTITY, Vec3::new(1.2, 1.0, 1.0), 1.0954),
        (Mat4::IDENTITY, Vec3::new(9.0, 1.0, 1.0), 1.2),
        (Mat4::IDENTITY, Vec3::splat(3.0), 3.0),
        (twice, Vec3::ONE, 2.0),
        (twice, Vec3::new(1.0, 1.0, 9.0), 2.4),
        (twice, Vec3::new(0.0, 1.0, 0.0), 0.0),
    ] {
        let got = height(place, by) / 0.02;
        assert!(
            (got - want).abs() < 0.02 * want + 1e-3,
            "{by}: {got}, not {want}"
        );
    }
}

#[test]
fn a_foot_on_moss_is_told_of_the_tips_and_of_the_ground() {
    let moss = still(&flat().with_coat(&upright(0.05), &[]));
    for (high, tips, skin) in [(0.2, 0.05, 0.1), (0.13, -0.02, 0.03), (0.08, -0.07, -0.02)] {
        let foot = moved(&ball(0.1), Vec3::Y * high);
        for level in [Level::Exact, Level::Within(0.002)] {
            let met = touch(&foot, &moss, FAR, level).unwrap();
            let over = met.tips.unwrap();
            assert!((over.gap - tips).abs() < 2.1e-3, "{high}: {met:?}");
            assert!((met.skin.gap - skin).abs() < 2.1e-3, "{high}: {met:?}");
            assert!((over.at[1].y - 0.05).abs() < 1e-5, "{met:?}");
        }
    }
    let foot = moved(&ball(0.1), Vec3::Y * 0.2);
    assert!(touch(&foot, &moss, 0.06, Level::Exact).is_some());
    assert!(touch(&foot, &moss, 0.04, Level::Exact).is_none());
}

#[test]
fn fibres_of_both_count() {
    let coat = upright(0.03);
    let (vertices, indices) = globe(0.2, 4);
    let cheek = |mask: &[f32]| Touchable::mesh(&vertices, &indices).with_coat(&coat, mask);
    let bald = vec![0.0; vertices.len()];
    let half = vec![0.5; vertices.len()];
    let away = Vec3::X * 0.5;
    for (own, other, want) in [
        (&[][..], &[][..], 0.04),
        (&[], &bald, 0.07),
        (&half, &[], 0.055),
        (&half, &bald, 0.085),
    ] {
        let pair = [still(&cheek(own)), moved(&cheek(other), away)];
        let met = touch(&pair[0], &pair[1], FAR, Level::Exact).unwrap();
        assert!(
            (met.tips.unwrap().gap - want).abs() < 1e-3,
            "{met:?}, {want}"
        );
        assert!((met.skin.gap - 0.1).abs() < 1e-3, "{met:?}");
        sound(&met.skin, [&pair[0], &pair[1]], "the skins of two cheeks");
    }
}

#[test]
fn fibres_stand_on_the_edges_of_a_block_and_on_a_ball() {
    let coat = upright(0.05);
    let rug = still(&block(Vec3::splat(0.5)).with_coat(&coat, &[]));
    let bead = |at: Vec3| moved(&ball(0.01), at);
    let tips = |at: Vec3| {
        touch(&bead(at), &rug, FAR, Level::Exact)
            .unwrap()
            .tips
            .unwrap()
            .gap
    };
    for side in [Vec3::X, Vec3::NEG_Y, Vec3::Z] {
        assert!((tips(side * 0.7) - 0.14).abs() < 1e-4, "{side}");
    }
    let burr = ball(0.1).with_coat(&coat, &[]);
    let met = touch(&still(&burr), &bead(Vec3::X * 0.3), FAR, Level::Exact).unwrap();
    assert!((met.tips.unwrap().gap - 0.14).abs() < 1e-6, "{met:?}");
    assert!((met.skin.gap - 0.19).abs() < 1e-6, "{met:?}");
}

#[test]
fn fibres_grow_with_the_thing_and_go_where_it_bends() {
    let coat = upright(0.02);
    let (limb, count) = limb();
    let furred = limb.with_coat(&coat, &vec![1.0; count]);
    for (scale, angle) in [(1.0, 0.0), (1.0, 1.2), (2.0, 0.5)] {
        let place = Mat4::from_scale(Vec3::splat(scale));
        let posed = furred.pose(place, &elbow(angle)).unwrap();
        let tip = Mat4::from_rotation_z(angle).transform_point3(Vec3::X) * scale * 2.0;
        let met = touch(&posed, &moved(&ball(0.01), tip), FAR, Level::Exact).unwrap();
        let grown = met.skin.gap - met.tips.unwrap().gap;
        assert!(
            (grown - 0.02 * scale).abs() < 2e-3 * scale,
            "{scale}: {grown}"
        );
    }
}

#[test]
fn a_mask_too_short_to_grow_is_bare() {
    let ground = hills();
    let count = 61 * 61;
    let moss = |grows: f32| ground.clone().with_coat(&upright(0.1), &vec![grows; count]);
    let gap = |grows: f32| {
        let met = touch(
            &moved(&ball(0.1), Vec3::Y),
            &still(&moss(grows)),
            FAR,
            Level::Exact,
        );
        let met = met.unwrap();
        met.skin.gap - met.tips.unwrap().gap
    };
    assert!(gap(0.04).abs() < 1e-6 && gap(f32::NAN).abs() < 1e-6);
    assert!(gap(0.5) > 0.04 && gap(9.0) > 0.09);
}
