use crate::drops::{dropped, hover, only, pass, still};
use crate::{block, cube, fixed};
use loom_physics::{Quat, Thing, Vec3, World};

#[test]
fn a_drop_names_what_is_under_it_now_and_the_way_out_of_that() {
    let crate_ = || fixed(cube(0.05), Vec3::Y * 0.05);
    let mut world = World::default();
    let old = world.add(crate_());
    let mut drops = dropped(Vec3::Y * 0.11, 0.0008, Vec3::ZERO);
    drops.add(Vec3::new(0.02, 0.105, 0.0), 0.0008, Vec3::ZERO);
    hover(&mut drops, &world, 20);
    assert!(drops.beads().all(|bead| bead.on == Some(Thing::Piece(old))));
    world.remove(old);
    let new = world.add(crate_());
    assert_ne!(old, new);
    let landings = hover(&mut drops, &world, 1);
    assert_eq!(landings, [], "it lies on as it did");
    for bead in drops.beads() {
        assert_eq!(bead.on, Some(Thing::Piece(new)));
        assert_eq!(bead.normal, Some(Vec3::Y));
        assert!((bead.at.y - 0.1).abs() < 1e-5);
    }

    let mut drops = dropped(Vec3::Y * 0.11, 0.0008, Vec3::ZERO);
    hover(&mut drops, &world, 20);
    let lean = Quat::from_rotation_z(0.2);
    world.put(new, Vec3::Y * 0.1 - lean * Vec3::Y * 0.05, lean);
    hover(&mut drops, &world, 1);
    let normal = only(&drops).normal.unwrap();
    assert!(normal.distance(lean * Vec3::Y) < 1e-3, "{normal}");
}

#[test]
fn a_drop_on_two_flush_boards_keeps_to_the_one_it_is_on() {
    let mut world = World::default();
    let half = Vec3::new(0.05, 0.01, 0.05);
    let ids = [0.05, -0.05].map(|x| world.add(fixed(block(half), Vec3::new(x, 0.0, 0.0))));
    let mut drops = dropped(Vec3::new(0.0, 0.02, 0.0), 0.0008, Vec3::ZERO);
    hover(&mut drops, &world, 20);
    let on = only(&drops).on.unwrap();
    hover(&mut drops, &world, 20);
    assert_eq!(only(&drops).on, Some(on));
    let own = ids.into_iter().find(|id| on == Thing::Piece(*id)).unwrap();
    let other = ids.into_iter().find(|id| *id != own).unwrap();
    world.remove(own);
    hover(&mut drops, &world, 1);
    assert_eq!(only(&drops).on, Some(Thing::Piece(other)));
}

#[test]
fn a_drop_of_any_size_stays_for_ever_unless_it_dries() {
    let mut world = World::default();
    world.add(fixed(cube(0.05), Vec3::ZERO));
    for radius in [1e-5, 4e-5, 5e-5, 6e-5] {
        for rough in [false, true] {
            let mut drops = still();
            drops.rough = rough;
            for x in [0.0, 0.2] {
                drops.add(Vec3::new(x, 0.051, 0.0), radius, Vec3::NEG_Y);
            }
            let landings = pass(&mut drops, &world, 240);
            assert_eq!(landings.len(), 2, "{radius}");
            assert_eq!(drops.beads().count(), 2, "{radius}");
            assert!(
                drops
                    .beads()
                    .all(|bead| bead.radius.to_bits() == radius.to_bits())
            );
            drops.dries = 1e-4;
            pass(&mut drops, &world, 60);
            assert_eq!(drops.beads().count(), 0, "{radius}");
        }
    }
}
