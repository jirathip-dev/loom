use glam::{IVec3, Vec2, Vec3};
use loom_procgen::{
    Blocks, ChunkKey, Felt, Hem, Lod, Map, MeshData, Model, Moves, Relief, River, Shape, SoftPart,
    Steps, Terrain,
};
use loom_streams::Seed;
use proptest::collection::{btree_map, vec};
use proptest::prelude::*;

use crate::blocks::{closed, sound, white};

const WIDE: i32 = 4;

fn blocks() -> impl Strategy<Value = Blocks> {
    let size = prop_oneof![Just(1.0_f32), 0.2..4.0_f32];
    (size, 0.02..0.49_f32, 1..=4_u8).prop_map(|(size, soft, strips)| Blocks { size, soft, strips })
}

fn heap(low: IVec3, bits: u64) -> impl Fn(IVec3) -> bool {
    move |at| {
        let at = at - low;
        let inside = at.cmpge(IVec3::ZERO).all() && at.cmplt(IVec3::splat(WIDE)).all();
        inside && bits >> (at.x + WIDE * (at.y + WIDE * at.z)) & 1 == 1
    }
}

fn corners() -> impl Strategy<Value = IVec3> {
    [-200..200_i32, -200..200_i32, -200..200_i32].prop_map(IVec3::from)
}

fn is_joined(mesh: &MeshData) -> bool {
    let mut sides = std::collections::BTreeMap::new();
    for &[a, b, c] in mesh.index.as_chunks::<3>().0 {
        for (from, to) in [(a, b), (b, c), (c, a)] {
            *sides.entry((from.min(to), from.max(to))).or_insert(0) +=
                if from < to { 1 } else { -1 };
        }
    }
    !sides.is_empty() && sides.values().all(|sum| *sum == 0)
}

fn part() -> impl Strategy<Value = SoftPart> {
    let radius = || [0.05..2.0_f32, 0.05..2.0_f32, 0.05..2.0_f32].prop_map(Vec3::from);
    let shape = prop_oneof![
        radius().prop_map(|radius| Shape::Ball { radius }),
        (0.05..1.0_f32, 0.0..3.0_f32).prop_map(|(radius, length)| Shape::Roll { radius, length }),
        [0.05..2.0_f32, 0.05..2.0_f32].prop_map(|size| Shape::Patch { size: size.into() }),
    ];
    (shape, [-3.0..3.0_f32, -3.0..3.0_f32, -3.0..3.0_f32]).prop_map(|(shape, at)| SoftPart {
        name: "part".to_owned(),
        shape,
        at: at.into(),
        felt: Felt::default(),
        moves: Moves::default(),
    })
}

fn map() -> impl Strategy<Value = Map> {
    let relief = (0.0..40.0_f32, 20.0..120.0_f32, 1..=5_u32);
    let river = (0.0..12.0_f32, 0.0..5.0_f32, -30.0..30.0_f32);
    (relief, river, (0.0..25.0_f32, 0.0..12.0_f32)).prop_map(|(relief, river, hem)| Map {
        size: (256, 256),
        relief: Relief {
            height: relief.0,
            span: relief.1,
            octaves: relief.2,
        },
        river: River {
            width: river.0,
            depth: river.1,
            bend: river.2,
        },
        hem: Hem {
            width: hem.0,
            rise: hem.1,
        },
        moisture_span: 60.0,
        biomes: vec![loom_procgen::BiomeId(1), loom_procgen::BiomeId(2)],
    })
}

proptest! {
    #[test]
    fn prop_any_heap_of_blocks_has_a_closed_skin_also_when_it_is_cut_in_two(
        blocks in blocks(),
        low in corners(),
        bits in any::<u64>(),
        (cut, strips) in (1..WIDE, 1..=4_u8),
    ) {
        let solid = heap(low, bits);
        let wide = u16::try_from(WIDE).unwrap();
        let whole = blocks.mesh(low, [wide; 3], &solid, white);
        let first = u16::try_from(cut).unwrap();
        let near = blocks.mesh(low, [first, wide, wide], &solid, white);
        let other = Blocks { strips, ..blocks };
        let far = other.mesh(low + IVec3::X * cut, [wide - first, wide, wide], &solid, white);
        for mesh in [&whole, &near, &far] {
            sound(mesh);
        }
        let span = Vec3::splat(blocks.size * 1e-3);
        let (from, to) = (blocks.centre(low), blocks.centre(low + WIDE - 1));
        let half = Vec3::splat(blocks.size * 0.5) + span;
        prop_assert!(whole.at.iter().all(|at| at.cmpge(from - half).all() && at.cmple(to + half).all()));
        prop_assert_eq!(whole.index.is_empty(), bits == 0);
        closed(&[whole]);
        closed(&[near, far]);
    }

    #[test]
    fn prop_a_ray_meets_the_first_block_on_its_way_through_the_face_it_names(
        blocks in blocks(),
        low in corners(),
        bits in any::<u64>(),
        (from, towards) in ([-3.0..7.0_f32, -3.0..7.0_f32, -3.0..7.0_f32], [-1.0..1.0_f32, -1.0..1.0_f32, -1.0..1.0_f32]),
        reach in 0.0..12.0_f32,
    ) {
        let towards = Vec3::from(towards);
        prop_assume!(towards.length() > 0.1);
        let solid = heap(low, bits);
        let from = blocks.centre(low) + (Vec3::from(from) - 0.5) * blocks.size;
        let reach = reach * blocks.size;
        let hit = blocks.hit(from, towards, reach, &solid);
        let way = towards.normalize();
        let far = hit.map_or(reach, |hit| hit.at.distance(from));
        for step in 0..200_u8 {
            let at = from + way * (far * f32::from(step) / 200.0);
            let on = blocks.block_at(at);
            let middle = (at - blocks.centre(on)).abs().max_element();
            let clear = middle < blocks.size * 0.499;
            prop_assert!(!(clear && solid(on)) || hit.is_some_and(|hit| hit.block == on));
        }
        if let Some(hit) = hit {
            prop_assert!(solid(hit.block) && far <= reach * 1.0001);
            if hit.face == IVec3::ZERO {
                prop_assert_eq!(blocks.block_at(from), hit.block);
            } else {
                prop_assert_eq!(hit.face.abs().element_sum(), 1);
                prop_assert!(hit.face.as_vec3().dot(way) < 0.0);
                let out = (hit.at - blocks.centre(hit.block)).dot(hit.face.as_vec3());
                prop_assert!((out - blocks.size * 0.5).abs() < blocks.size * 1e-2, "{}", out);
            }
        }
    }

    #[test]
    fn prop_a_ground_of_steps_lies_between_the_tiles_around_it(
        (tile, soft) in (0.2..5.0_f32, 0.02..0.5_f32),
        levels in vec(-4.0..4.0_f32, 16),
        at in [0.0..4.0_f32, 0.0..4.0_f32],
    ) {
        let steps = Steps { tile, soft };
        let level = |[x, z]: [i32; 2]| {
            let [x, z] = [x, z].map(|on| usize::try_from(on.clamp(0, 3)).unwrap());
            levels[x + 4 * z]
        };
        let at = Vec2::from(at) * tile;
        let own = steps.tile_at(at);
        let around = (-1..=1).flat_map(|i| (-1..=1).map(move |j| [own[0] + i, own[1] + j]));
        let (low, high) = around.map(level).fold((f32::MAX, f32::MIN), |(low, high), one| {
            (low.min(one), high.max(one))
        });
        let height = steps.height(level, at);
        prop_assert!((low - 1e-4..=high + 1e-4).contains(&height), "{} {} {}", low, height, high);
        let middle = steps.centre(own);
        prop_assert!((steps.height(level, middle) - level(own)).abs() < 1e-3);
        let normal = steps.normal(level, at);
        prop_assert!((normal.length() - 1.0).abs() < 1e-3 && normal.y > 0.0);
        let mesh = steps.mesh([0, 0], [4, 4], level, |_, _| [255; 4]);
        sound(&mesh);
    }

    #[test]
    fn prop_every_part_of_a_model_is_one_closed_skin_round_its_middle(
        parts in vec(part(), 1..4),
        radius in 0.0..=0.5_f32,
    ) {
        let model = Model { parts };
        let meshes = model.meshes();
        prop_assert_eq!(meshes.len(), model.parts.len());
        for ((mesh, _), part) in meshes.iter().zip(&model.parts) {
            sound(mesh);
            prop_assert!(is_joined(mesh));
            let out = |(at, normal): (&Vec3, &Vec3)| (*at - part.at).dot(*normal) > 0.0;
            prop_assert!(mesh.at.iter().zip(&mesh.normal).all(out));
        }
        let cube = MeshData::rounded_cube(radius).unwrap();
        sound(&cube);
        prop_assert!(cube.at.iter().all(|at| at.abs().max_element() <= 0.5 + 1e-5));
    }

    #[test]
    fn prop_chunks_side_by_side_meet_at_the_heights_of_one_terrain(
        (seed, map) in (any::<u64>(), map()),
        climates in btree_map(1..=2_u16, [0.0..=1.0_f32, 0.0..=1.0_f32], 2),
        (x, z, lod) in (0..3_i16, 0..4_i16, prop_oneof![Just(Lod::Near), Just(Lod::Mid), Just(Lod::Far)]),
    ) {
        let biomes = climates.into_iter().map(|(id, [height, moisture])| {
            let at = loom_procgen::Climate { height, moisture };
            (loom_procgen::BiomeId(id), loom_procgen::Biome { at, felt: Felt::default() })
        });
        let terrain = Terrain::new(Seed(seed), &map, &biomes.collect()).unwrap();
        let [near, far] = [x, x + 1].map(|x| terrain.chunk(ChunkKey { x, z, lod }).ground);
        let edge = f32::from(x + 1) * 64.0;
        let side = |mesh: &MeshData| {
            let on = |at: &&Vec3| at.x.to_bits() == edge.to_bits();
            let bits = mesh.at.iter().filter(on).map(|at| [at.y, at.z].map(f32::to_bits));
            bits.collect::<std::collections::BTreeSet<_>>()
        };
        let shared = side(&near);
        prop_assert!(shared.len() > 16 && shared == side(&far));
        for mesh in [&near, &far] {
            sound(mesh);
        }
        for at in near.at.iter().step_by(97) {
            let over = Vec2::new(at.x, at.z);
            prop_assert!(at.y <= terrain.height(over) + 1e-4);
        }
    }
}
