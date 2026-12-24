use glam::{Mat4, Vec2, Vec3};

use super::{Cutaway, LampShadows, MAX_VISIBILITY_SIDE, Visibility};
use crate::{Eye, Light, Scene};

#[kani::proof]
#[kani::unwind(7)]
fn a_visibility_mask_holds_a_texel_for_every_place() {
    let size: (u32, u32) = (kani::any(), kani::any());
    let origin = Vec2::new(kani::any(), kani::any());
    let extent = Vec2::new(kani::any(), kani::any());
    let mask = Visibility::new(vec![Visibility::SEEN; 6], size, origin, extent);
    let Some(mask) = mask else { return };
    let (texels, (wide, high)) = mask.texels();
    assert!((1..=MAX_VISIBILITY_SIDE).contains(&wide));
    assert!((1..=MAX_VISIBILITY_SIDE).contains(&high));
    let (x, z): (u32, u32) = (kani::any(), kani::any());
    kani::assume(x < wide && z < high);
    assert!(((z * wide + x) as usize) < texels.len());
    assert!(origin.is_finite() && extent.x > 0.0 && extent.y > 0.0);
}

#[kani::proof]
#[kani::unwind(4)]
fn a_cutaway_keeps_only_points_and_sizes_that_can_be_drawn() {
    let cutaway = Cutaway {
        points: vec![Vec3::new(kani::any(), kani::any(), kani::any()); 2],
        radius: kani::any(),
        soft: kani::any(),
        clearance: kani::any(),
        strength: kani::any(),
    };
    let Some(clean) = cutaway.sanitized() else {
        return;
    };
    assert!(!clean.points.is_empty());
    assert!(clean.points.iter().all(|point| point.is_finite()));
    assert!(clean.radius.is_finite() && clean.radius > 0.0);
    assert!(clean.soft.is_finite() && clean.soft >= 0.01);
    assert!(clean.clearance.is_finite() && clean.clearance >= 0.0);
    assert!(clean.strength > 0.0 && clean.strength <= 1.0);
}

#[kani::proof]
fn a_lamp_shadow_always_has_a_near_plane_in_front_of_the_lamp() {
    let eye = Eye {
        view: Mat4::IDENTITY,
        proj: Mat4::IDENTITY,
    };
    let sun = Light {
        towards: Vec3::Y,
        colour: [1.0; 3],
    };
    let mut scene = Scene::new(eye, sun, [0.0; 3], [0.0; 3]);
    let count: u32 = kani::any();
    let near: f32 = kani::any();
    scene.lamp_shadows(LampShadows { count, near });
    let cast = scene.effects.lamp_shadows;
    assert!(cast.is_some() == (count > 0));
    if let Some(cast) = cast {
        assert!(cast.count == count);
        assert!(cast.near.is_finite() && cast.near >= 0.01);
    }
}
