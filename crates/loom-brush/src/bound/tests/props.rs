use crate::bound::Bound;
use crate::tests::props::place;
use glam::{Mat4, Vec3};
use loom_render::{Instance, Vertex, Wind};
use proptest::collection::vec;
use proptest::prelude::*;

proptest! {
    #[test]
    fn prop_no_vertex_leaves_the_reach_that_is_told_for_its_shape(
        places in vec([-1.0..1.0_f32, -1.0..1.5_f32, -1.0..1.0_f32], 1..8),
        (at, stretch) in (place(), [0.1..4.0_f32, 0.1..4.0_f32, 0.1..4.0_f32]),
        (sway, swing) in (-0.5..0.5_f32, -1.0..1.0_f32),
        (speed, gusts, push) in (0.0..20.0_f32, 0.0..1.0_f32, 0.0..6.3_f32),
    ) {
        let vertex = |&at: &[f32; 3]| Vertex { at, normal: [0., 1., 0.], uv: [0.; 2], colour: [255; 4] };
        let bound = Bound::of(&places.iter().map(vertex).collect::<Vec<_>>());
        let place = at * Mat4::from_scale(stretch.into());
        let one = Instance { sway, ..Instance::new(place, [1.; 4]) };
        let wind = Wind { speed, gusts, ..Wind::default() };
        let reach = bound.reach(&one, wind);
        let blown = Vec3::new(push.cos(), 0., push.sin()) * wind.pushes(&one);
        for at in places {
            let up = at[1].max(0.);
            let bent = place.x_axis.truncate() * (sway * swing) + blown;
            let from = place.transform_vector3(at.into()) + bent * up * up;
            prop_assert!(from.length() <= reach * 1.0001 + 1e-5, "{} past {}", from.length(), reach);
        }
    }
}
