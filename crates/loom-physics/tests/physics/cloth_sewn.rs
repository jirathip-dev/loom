use crate::cloth::{coarse, sheet};
use crate::cloth_rests::all_over;
use crate::{block, fixed, run};
use loom_physics::{Press, Quat, Soft, SoftId, Thing, Vec3, World};

const NOWHERE: f32 = f32::NEG_INFINITY;
const TOP: f32 = 0.5;

fn table(at: Vec3) -> (World, Thing) {
    let mut world = World::default();
    let half = Vec3::new(0.5, 0.05, 0.5);
    let table = world.add(fixed(block(half), at + Vec3::Y * (TOP - 0.05)));
    (world, table.into())
}

fn on_it(world: &World, id: SoftId, other: Thing) -> Option<Press> {
    let told = |press: &&Press| press.soft == id && press.other == Some(other);
    world.presses().iter().find(told).copied()
}

fn lies(seams: &[Vec3], rough: bool) -> (World, SoftId, Thing) {
    let (mut world, table) = table(Vec3::ZERO);
    let mut soft = sheet(0.4, 0.4, coarse());
    soft.rough = rough;
    let at = Vec3::Y * (TOP + 0.003);
    let id = world.add_soft(soft.placed(at, Quat::IDENTITY));
    for seam in seams {
        world.sew(table, id, at + *seam).unwrap();
    }
    (world, id, table)
}

#[test]
fn a_cloth_lies_on_what_it_is_sewn_to_all_over_but_next_to_the_seam() {
    let corner = Vec3::ZERO;
    let side = [0.0, 0.1, 0.2, 0.3, 0.4].map(|x| Vec3::X * x);
    for seams in [&[corner][..], &[Vec3::new(0.2, 0.0, 0.2)], &side] {
        for rough in [false, true] {
            let (mut world, id, table) = lies(seams, rough);
            let mut borne = 0.0;
            for tick in 0..60 {
                run(&mut world, 1, &|_| NOWHERE);
                borne += on_it(&world, id, table).map_or(0.0, |press| press.force);
                let least = all_over(world.soft(id).unwrap()).into_iter();
                let least = least.map(|at| at.y).fold(f32::MAX, f32::min);
                assert!(least > TOP - 0.002, "{seams:?}: at {least} at {tick}");
            }
            assert!(borne > 0.0, "{seams:?}, rough {rough}: nothing bears it");
        }
    }
}

#[test]
fn where_each_triangle_has_a_corner_in_a_seam_nothing_pushes_it_away() {
    let places = sheet(0.4, 0.4, coarse()).places().to_vec();
    let (mut world, id, table) = lies(&places, false);
    for tick in 0..60 {
        run(&mut world, 1, &|_| NOWHERE);
        let press = on_it(&world, id, table);
        assert!(press.is_none(), "at {tick}: {press:?}");
    }
}

#[test]
fn a_soft_thing_that_is_no_cloth_is_not_pushed_by_what_it_is_sewn_to() {
    let (mut world, table) = table(Vec3::ZERO);
    let ball = loom_physics::Shape::Ball { radius: 0.1 };
    let at = Vec3::Y * (TOP + 0.05);
    let id = world.add_soft(Soft::stuffed([ball], 0.1).placed(at, Quat::IDENTITY));
    world.sew(table, id, at).unwrap();
    for _ in 0..30 {
        run(&mut world, 1, &|_| NOWHERE);
        assert!(on_it(&world, id, table).is_none());
    }
}
