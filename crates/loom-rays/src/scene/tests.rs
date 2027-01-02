use super::{
    BODY, Casters, FIBRES, MOST_NUMBERS_AT_ONCE, Stand, World, at_once, placed, rows, stands, tree,
    upright,
};
use crate::bends::{Key, Source};
use crate::shadows::Cast;
use crate::shapes::floats;
use crate::stages::Stages;
use crate::tests::stage::{self, Plush, SMALL};
use crate::ticket::Ticket;
use crate::{Live, Lost};
use loom_render::{Device, Instance, Mat4, MaterialId, MeshId, Scene, Vec3, wgpu};

struct Set {
    live: Live,
    block: MeshId,
    ground: MeshId,
    grey: MaterialId,
    plush: Plush,
}

impl Set {
    fn of(mut live: Live) -> Self {
        let (ground, block) = (stage::ground(&mut live, 10.0), stage::block(&mut live));
        let grey = stage::plain(&mut live, [0.5; 3]);
        let plush = stage::plush(&mut live);
        Self {
            live,
            block,
            ground,
            grey,
            plush,
        }
    }

    fn recorded() -> Self {
        Self::of(stage::recorded(SMALL))
    }

    fn stages(&self) -> Stages {
        Stages::new(self.live.wgpu(), self.live.queue())
    }

    fn world(&self) -> World {
        World::new(self.live.wgpu())
    }

    fn blocks(&self, all: &[Instance]) -> Scene {
        let mut scene = empty();
        scene.draw(self.block, self.grey, all);
        scene
    }

    fn casters(&mut self, scene: &Scene) -> Casters {
        let frame = self.live.device.frame(scene).unwrap().unwrap();
        let casters = Casters {
            bodies: frame.casters(),
            coats: frame.caster_coats(),
        };
        frame.submit().unwrap();
        casters
    }

    fn whole(&self, world: &mut World, casters: &Casters, cast: Cast) -> bool {
        let mut encoder = encoder(&self.live);
        let ticket = Ticket::of(&encoder);
        let on = (self.live.wgpu(), &mut encoder);
        world.stand(on, casters, cast, &ticket) && world.stood().unwrap().whole
    }

    fn build(&self, world: &mut World, casters: &Casters, cast: Cast) {
        let mut encoder = encoder(&self.live);
        let ticket = Ticket::of(&encoder);
        let on = (self.live.wgpu(), &mut encoder);
        world.build(on, casters, cast, (&ticket, &mut self.stages()), &[]);
        finish(&self.live, encoder);
    }
}

fn empty() -> Scene {
    let eye = stage::eye(Vec3::new(0.0, 1.5, 4.0), Vec3::ZERO, SMALL);
    stage::sunny(eye, Vec3::ONE)
}

fn encoder(device: &Device) -> wgpu::CommandEncoder {
    let plain = wgpu::CommandEncoderDescriptor::default();
    device.wgpu().create_command_encoder(&plain)
}

fn finish(device: &Device, encoder: wgpu::CommandEncoder) {
    device.queue().submit([encoder.finish()]);
    let wait = wgpu::PollType::wait_indefinitely();
    device.wgpu().poll(wait).unwrap();
}

fn swaying(sway: f32, blink: f32) -> Instance {
    Instance {
        wobble: 1.0,
        sway,
        blink,
        ..stage::at(Vec3::Y)
    }
}

fn kinds(stands: &[Stand<'_>]) -> Vec<(&'static str, u32)> {
    let kind = |stand: &Stand<'_>| match stand {
        Stand::Solid(..) => ("solid", 0),
        Stand::Bent(bend, _) => match bend.source {
            Source::Body(..) => ("bent", bend.key.nth),
            Source::Shell(..) => ("fibres", bend.key.nth),
        },
    };
    stands.iter().map(kind).collect()
}

#[test]
fn only_what_keeps_its_shape_shares_one() {
    let mut set = Set::recorded();
    let lost = Mat4::from_translation(Vec3::splat(f32::NAN));
    let scene = set.blocks(&[
        stage::at(Vec3::Y),
        swaying(0.2, 0.0),
        swaying(0.0, 0.5),
        Instance::new(lost, [1.0; 4]),
        Instance::new(Mat4::from_scale(Vec3::new(1.0, 0.0, 1.0)), [1.0; 4]),
    ]);
    let casters = set.casters(&scene);
    let all = stands(&casters, true);
    let wanted = [("solid", 0), ("bent", 0), ("bent", 1), ("bent", 2)];
    assert_eq!(kinds(&all), wanted);
    let Stand::Bent(flat, place) = &all[3] else {
        panic!("a flat place is baked in");
    };
    assert_eq!((flat.place.y_axis.y, *place), (0.0, Mat4::IDENTITY));
    let Stand::Bent(sways, place) = &all[1] else {
        panic!("what sways has a shape of its own");
    };
    assert_eq!(sways.place, Mat4::IDENTITY);
    assert_eq!(*place, Mat4::from_translation(Vec3::Y));
}

#[test]
fn a_figure_and_its_coat_are_two_shapes_and_the_coat_can_be_left_out() {
    let mut set = Set::recorded();
    let mut scene = empty();
    for x in [-0.3, 0.3] {
        let place = Mat4::from_translation(Vec3::X * x);
        scene.figure(set.plush.figure(place, 0.4, true));
    }
    let casters = set.casters(&scene);
    let all = kinds(&stands(&casters, true));
    let wanted = [("bent", 0), ("bent", 1), ("fibres", 0), ("fibres", 1)];
    assert_eq!(all, wanted);
    assert_eq!(kinds(&stands(&casters, false)), wanted[..2]);
}

#[test]
fn a_coat_behind_the_eye_stops_light_as_one_before_it_and_has_its_own_body() {
    let mut set = Set::recorded();
    let mut scene = empty();
    for (z, coated) in [(-500.0, true), (0.0, false), (500.0, true)] {
        let place = Mat4::from_translation(Vec3::Z * z);
        scene.figure(set.plush.figure(place, 0.4, coated));
    }
    let casters = set.casters(&scene);
    let [near, far] = &casters.coats[..] else {
        panic!("two coats, not {}", casters.coats.len());
    };
    for (coat, z) in [(near, -500.0), (far, 500.0)] {
        assert_eq!(coat.body.mesh, set.plush.bar);
        assert_eq!(coat.body.places[0].place.w_axis.z, z);
        assert!(coat.tall > 0.03 && coat.tall < 0.08, "{}", coat.tall);
        assert!(coat.thick > 1.0 && coat.thick < 60.0, "{}", coat.thick);
    }
    assert_eq!(near.grown, far.grown, "made once");
}

#[test]
fn a_place_that_no_ray_can_be_turned_into_is_told() {
    assert!(upright(&Mat4::from_scale(Vec3::new(2.0, -1.0, 0.1))));
    assert!(!upright(&Mat4::from_scale(Vec3::new(1.0, 1.0, 0.0))));
    assert!(!upright(&Mat4::from_scale(Vec3::splat(1e15))));
}

#[test]
fn a_frame_builds_any_one_mesh_and_more_only_while_they_are_small() {
    assert!(at_once(0, u32::MAX));
    assert!(at_once(3, MOST_NUMBERS_AT_ONCE));
    assert!(!at_once(3, MOST_NUMBERS_AT_ONCE + 1));
}

#[test]
fn what_was_lost_is_told_to_the_game() {
    let mut set = Set::recorded();
    assert_eq!(set.live.rays.lost(), (&[][..], 0));
    let lost = Lost {
        mesh: set.block,
        fibres: true,
    };
    set.live.rays.world().lost = (vec![lost], 3);
    assert_eq!(set.live.rays.lost(), (&[lost][..], 3));
}

#[test]
fn a_shape_is_in_the_scene_only_once_the_gpu_has_finished_it() {
    let mut set = Set::recorded();
    let scene = set.blocks(&[stage::at(Vec3::Y), swaying(0.2, 0.0)]);
    let (casters, cast) = (set.casters(&scene), Cast::default());
    let mut world = set.world();
    assert!(!set.whole(&mut world, &casters, cast));
    let mut waits = encoder(&set.live);
    let ticket = Ticket::of(&waits);
    let on = (set.live.wgpu(), &mut waits);
    world.build(on, &casters, cast, (&ticket, &mut set.stages()), &[]);
    assert!(!set.whole(&mut world, &casters, cast), "not submitted yet");
    finish(&set.live, waits);
    assert!(set.whole(&mut world, &casters, cast));
}

#[test]
fn what_a_dropped_frame_was_to_build_is_built_by_the_next() {
    let mut set = Set::recorded();
    let scene = set.blocks(&[stage::at(Vec3::Y), swaying(0.2, 0.0)]);
    let (casters, cast) = (set.casters(&scene), Cast::default());
    let mut world = set.world();
    for _ in 0..3 {
        let mut dropped = encoder(&set.live);
        let ticket = Ticket::of(&dropped);
        let on = (set.live.wgpu(), &mut dropped);
        world.build(on, &casters, cast, (&ticket, &mut set.stages()), &[]);
    }
    assert!(!set.whole(&mut world, &casters, cast));
    set.build(&mut world, &casters, cast);
    assert!(set.whole(&mut world, &casters, cast));
    assert_eq!(world.probes.take(), 2, "no slot was kept by a lost frame");
}

#[test]
fn a_mesh_that_is_new_to_the_scene_brings_the_map_back_until_it_is_built() {
    let mut set = Set::recorded();
    let cast = Cast::default();
    let mut world = set.world();
    let scene = set.blocks(&[stage::at(Vec3::Y)]);
    let casters = set.casters(&scene);
    set.build(&mut world, &casters, cast);
    let mut more = scene;
    more.draw(set.ground, set.grey, &[stage::at(Vec3::ZERO)]);
    let more = set.casters(&more);
    assert!(set.whole(&mut world, &casters, cast));
    assert!(!set.whole(&mut world, &more, cast));
    set.build(&mut world, &more, cast);
    assert!(set.whole(&mut world, &more, cast));
}

#[test]
fn a_freed_mesh_gives_its_shape_and_its_slot_back() {
    let mut set = Set::recorded();
    let cast = Cast::default();
    let scene = set.blocks(&[stage::at(Vec3::Y)]);
    let casters = set.casters(&scene);
    let mut world = set.world();
    set.build(&mut world, &casters, cast);
    assert_eq!(world.meshes().collect::<Vec<_>>(), [set.block]);
    let nothing = Casters {
        bodies: Vec::new(),
        coats: Vec::new(),
    };
    let mut last = encoder(&set.live);
    let ticket = Ticket::of(&last);
    let on = (set.live.wgpu(), &mut last);
    world.build(
        on,
        &nothing,
        cast,
        (&ticket, &mut set.stages()),
        &[set.block],
    );
    assert_eq!(world.meshes().count(), 0);
    assert_eq!(world.probes.take(), 0);
}

#[test]
fn a_body_past_what_a_frame_may_build_keeps_the_map_and_a_coat_does_not() {
    let mut set = Set::recorded();
    let mut scene = empty();
    scene.figure(set.plush.figure(Mat4::IDENTITY, 0.4, true));
    let casters = set.casters(&scene);
    let body = casters.bodies[0].count / 3;
    for (most, whole) in [(body - 1, false), (body, true), (body + 99, true)] {
        let cast = Cast {
            most,
            ..Cast::default()
        };
        let mut world = set.world();
        set.build(&mut world, &casters, cast);
        assert_eq!(set.whole(&mut world, &casters, cast), whole, "{most}");
    }
}

#[test]
fn a_mesh_whose_numbers_name_no_corner_gets_no_shape_and_keeps_the_map() {
    let mut set = Set::recorded();
    let corner = loom_render::Vertex {
        at: [0.0; 3],
        normal: [0.0, 1.0, 0.0],
        uv: [0.0; 2],
        colour: [255; 4],
    };
    let broken = set.live.mesh(&[corner; 3], &[0, 1, 3]);
    let mut scene = empty();
    let all = [stage::at(Vec3::ZERO), swaying(0.1, 0.0)];
    scene.draw(broken, set.grey, &all);
    let casters = set.casters(&scene);
    let mut world = set.world();
    set.build(&mut world, &casters, Cast::default());
    assert_eq!(world.meshes().count(), 0);
    assert!(!set.whole(&mut world, &casters, Cast::default()));
}

fn mixed(set: &Set, turn: f32) -> Scene {
    let round = Mat4::from_rotation_y(turn);
    let flat = Mat4::from_translation(Vec3::new(2.0, 1.0, -1.0));
    let flat = flat * Mat4::from_scale(Vec3::new(1.0, 1.0, 0.0));
    let mut scene = set.blocks(&[
        Instance::new(round, [1.0; 4]),
        stage::at(Vec3::new(-2.0, 0.0, turn)),
        swaying(0.2 + 0.1 * turn.sin(), 0.0),
        Instance::new(flat, [1.0; 4]),
    ]);
    scene.draw(set.ground, set.grey, &[stage::at(Vec3::NEG_Y)]);
    let place = Mat4::from_translation(Vec3::new(0.0, 0.0, -1.5));
    scene.figure(set.plush.figure(place * round, turn.sin(), true));
    scene
}

fn traced() -> Option<Set> {
    stage::traced(SMALL).map(Set::of)
}

#[test]
fn each_shape_that_is_missing_from_a_scene_is_named() {
    let Some(mut set) = traced() else {
        return;
    };
    let scene = mixed(&set, 0.3);
    let (casters, cast) = (set.casters(&scene), Cast::default());
    let mut world = set.world();
    set.build(&mut world, &casters, cast);
    let whole = stands(&casters, true).len();
    assert_eq!(whole, 7);
    for gone in 0..=whole {
        let mut encoder = encoder(&set.live);
        let ticket = Ticket::of(&encoder);
        let stands = stands(&casters, true);
        let (shapes, all) = placed(&world.solids, world.bends.use_by(&ticket), &stands);
        assert!(all && shapes.len() == whole);
        assert!(shapes.iter().all(|one| [BODY, FIBRES].contains(&one.mask)));
        let sought: Vec<_> = shapes.iter().map(|one| one.sought).collect();
        let gpu = set.live.wgpu();
        tree(&mut world.tree, gpu, &shapes).unwrap();
        let (tree, _) = world.tree.as_mut().unwrap();
        if gone < whole {
            tree.get_mut_slice(gone..gone + 1).unwrap()[0] = None;
        }
        encoder.build_acceleration_structures([], [&*tree]);
        let probes = &world.probes.buffer;
        world.search.ask(
            (gpu, &mut encoder),
            tree,
            probes,
            &sought,
            &mut set.stages(),
        );
        finish(&set.live, encoder);
        let named = sought.get(gone).map(|one| one.key);
        assert_eq!(world.search.answers(), Some(named.into_iter().collect()));
    }
}

#[test]
fn a_lost_shape_brings_the_map_back_until_it_is_built_anew_and_found() {
    let mut set = Set::recorded();
    let scene = set.blocks(&[stage::at(Vec3::Y), swaying(0.2, 0.0)]);
    let (casters, cast) = (set.casters(&scene), Cast::default());
    let mut world = set.world();
    set.build(&mut world, &casters, cast);
    let key = |fibres| Key {
        mesh: set.block,
        nth: 0,
        fibres,
    };
    let lost = |fibres| Lost {
        mesh: set.block,
        fibres,
    };
    let told = |world: &mut World, fibres, met| {
        let one = [(key(fibres), met), (key(fibres), true)];
        world
            .search
            .hears((set.live.wgpu(), set.live.queue()), &one);
        set.whole(world, &casters, cast)
    };
    assert!(told(&mut world, false, true), "each was met");
    assert!(!told(&mut world, false, false), "one was not");
    assert_eq!(world.lost, (vec![lost(false)], 1));
    assert_eq!(world.meshes().count(), 0);
    set.build(&mut world, &casters, cast);
    assert!(!set.whole(&mut world, &casters, cast), "nobody has looked");
    assert!(told(&mut world, false, true), "it was found");
    assert!(!told(&mut world, true, false), "a coat was not");
    assert_eq!(world.lost, (vec![lost(true)], 2));
    assert_eq!(world.meshes().count(), 1, "a lost coat costs no mesh");
    assert_eq!(world.searched(), 4);
}

#[test]
fn a_still_scene_builds_its_mesh_and_its_tree_once_and_what_bends_every_time() {
    let mut set = Set::recorded();
    let scene = set.blocks(&[stage::at(Vec3::Y), swaying(0.2, 0.0), stage::at(Vec3::X)]);
    let (casters, cast) = (set.casters(&scene), Cast::default());
    let mut world = set.world();
    set.build(&mut world, &casters, cast);
    assert!(set.whole(&mut world, &casters, cast));
    let (tree, solid) = (world.tree.clone(), world.solids[&set.block].blas.clone());
    let (tree, room) = tree.unwrap();
    assert_eq!(room, 4);
    let marks: Vec<_> = tree.get().iter().flatten().collect();
    let marks: Vec<_> = marks.iter().map(|own| own.custom_data).collect();
    assert_eq!(marks, [0, 1 + super::BENDS, 2]);
    let bent = world.bends.newest_number();
    set.build(&mut world, &casters, cast);
    assert!(set.whole(&mut world, &casters, cast));
    assert_eq!(world.solids[&set.block].blas, solid);
    assert_eq!(world.tree.as_ref().unwrap().0, tree);
    assert_eq!((bent, world.bends.newest_number()), (1, 2));
    let bare = Casters {
        bodies: Vec::new(),
        coats: Vec::new(),
    };
    set.build(&mut world, &bare, cast);
    assert_eq!(
        [world.probes.take(), world.probes.take()].map(|own| own > 0),
        [true; 2]
    );
}

#[test]
fn a_place_is_handed_on_row_by_row() {
    let place = Mat4::from_cols_array(&std::array::from_fn(|n| {
        f32::from(u8::try_from(n).unwrap())
    }));
    let across = [0u8, 4, 8, 12, 1, 5, 9, 13, 2, 6, 10, 14].map(f32::from);
    assert_eq!(rows(&place), across);
    let words = floats(place).map(f32::from_bits);
    assert_eq!(words, place.to_cols_array());
}

#[test]
fn a_thousand_scenes_lose_no_shape() {
    let Some(mut set) = traced() else {
        return;
    };
    let cast = Cast {
        most: 20_000,
        ..Cast::default()
    };
    for world_of in 0..20_u16 {
        let mut world = set.world();
        for n in 0..50 {
            let scene = mixed(&set, f32::from(world_of * 50 + n) * 0.37);
            let casters = set.casters(&scene);
            let mut encoder = encoder(&set.live);
            let ticket = Ticket::of(&encoder);
            let gpu = set.live.wgpu();
            assert!(world.stand((gpu, &mut encoder), &casters, cast, &ticket));
            let whole = world.stood().unwrap().whole;
            assert_eq!(whole, n > 0, "scene {n} of {world_of}");
            world.search((gpu, &mut encoder), &mut set.stages());
            world.build(
                (gpu, &mut encoder),
                &casters,
                cast,
                (&ticket, &mut set.stages()),
                &[],
            );
            finish(&set.live, encoder);
        }
        world.listen();
        let (lost, all) = &world.lost;
        assert_eq!((*all, lost.len()), (0, 0), "{lost:?}");
        assert_eq!(world.searched(), 49, "the first scene is empty");
    }
}
