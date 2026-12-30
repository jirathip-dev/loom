use crate::soft::{Bound, POINTS, Slice, Soft};
use crate::{Cloth, Panel, Shape};
use glam::Vec3;

type IsHeld<'a> = &'a dyn Fn(&Soft, usize) -> bool;

fn on(nodes: [u32; 2], shares: [f32; 2]) -> Bound {
    let mut on = Bound::default();
    on.nodes[..2].copy_from_slice(&nodes);
    on.shares[..2].copy_from_slice(&shares);
    on
}

fn stem() -> Soft {
    let slice = |x: f32| Slice {
        at: Vec3::X * x,
        wide: 0.02,
        thick: 0.01,
    };
    Soft::bendy([slice(0.0), slice(0.5)], Vec3::Z, 500.0, 3).held(Vec3::ZERO)
}

fn cloth() -> Soft {
    let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
    let corners = corners.map(|(x, z)| Vec3::new(x, 0.0, z));
    let of = Cloth {
        grain: 1.0,
        ..Cloth::default()
    };
    Soft::cloth([Panel::Four(corners)], of).held(corners[0])
}

fn alone(node: usize) -> Bound {
    on([u32::try_from(node).unwrap(), 0], [1.0, 0.0])
}

#[test]
fn what_is_held_does_not_stir_and_all_else_sets_off_by_its_weight() {
    let pinned = |soft: &Soft, node: usize| {
        let node = u32::try_from(node).unwrap();
        soft.web().unwrap().holds(node)
    };
    let stuffed = Soft::stuffed([Shape::Ball { radius: 0.1 }], 0.1);
    let kinds: [(Soft, IsHeld); 3] = [
        (stem(), &|_, node| node < POINTS),
        (cloth(), &pinned),
        (stuffed, &|_, _| false),
    ];
    for (soft, is_held) in kinds {
        let mut held = 0;
        for (node, mass) in soft.masses().iter().enumerate() {
            let told = soft.sets_off(&alone(node));
            let right = if is_held(&soft, node) {
                0.0
            } else {
                1.0 / mass
            };
            held += usize::from(right == 0.0);
            assert_eq!(told, right, "{node}");
        }
        assert!(held < soft.masses().len());
    }
}

#[test]
fn a_push_is_shared_out_and_none_gets_faster_than_anything_may() {
    let mut soft = stem();
    let far = u32::try_from(soft.masses().len()).unwrap();
    let place = on([far - 1, 0], [0.25, 0.75]);
    let mass = soft.masses()[soft.masses().len() - 1];
    assert_eq!(soft.sets_off(&place), 0.0625 / mass);
    let last = soft.speeds.len() - 1;
    soft.speeds[last] = Vec3::X;
    let push = Vec3::Y * mass * 2.0;
    soft.tap(&place, push);
    assert!(soft.speeds[last].distance(Vec3::new(1.0, 0.5, 0.0)) < 1e-6);
    assert!(soft.speeds[..last].iter().all(|own| *own == Vec3::ZERO));
    soft.tap(&place, Vec3::Y * 1e9);
    assert!(soft.speeds[last].length() <= crate::solve::FASTEST * 1.001);
}
