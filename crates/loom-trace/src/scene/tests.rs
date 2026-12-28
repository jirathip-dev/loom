use super::{Gathered, Held, Scene, tree};
use crate::gpu::pipeline;
use crate::paint::ROLL;
use crate::take::{Body, Copied, Corner, Mesh, Strands, Surface, Thing, World};
use crate::{PaintError, TraceError, Tracer};

fn tracer() -> Option<Tracer> {
    let must = std::env::var("LOOM_GPU").is_ok_and(|gpu| gpu == "required");
    match Tracer::open() {
        Ok(tracer) => Some(tracer),
        Err(why) => {
            let no_rays = matches!(why, TraceError::NoRays(_));
            assert!(no_rays || !must, "LOOM_GPU=required, but: {why}");
            eprintln!("ray test skipped: {why}");
            None
        }
    }
}

fn world() -> World {
    let corner = |x, y| Corner {
        at: [x, y, 0.0],
        ..Corner::default()
    };
    World {
        meshes: vec![Mesh {
            corners: vec![corner(0.0, 0.0), corner(1.0, 0.0), corner(0.0, 1.0)],
            indices: vec![0, 1, 2],
        }],
        strands: vec![Strands {
            steps: 1,
            points: vec![[0.0, 0.0, 0.0, 0.01], [0.0, 1.0, 0.0, 0.01]],
            colours: vec![[0.5; 3]],
            ..Strands::default()
        }],
        surfaces: vec![Surface::default()],
        pictures: Vec::new(),
    }
}

fn things() -> Vec<Thing> {
    let copies = |far: f32| {
        let copy = |n: u8| Copied {
            place: [
                [1.0, 0.0, 0.0, 2.0 * f32::from(n)],
                [0.0, 1.0, 0.0, far],
                [0.0, 0.0, 1.0, 0.0],
            ],
            tint: [1.0; 4],
        };
        (0..3).map(copy).collect()
    };
    let thing = |body, copies| Thing {
        body,
        surface: 0,
        copies,
        casts: true,
    };
    let moved = [0.0, 1.0, 2.0].map(|n| [n, n * n, 9.0, 0.0, 0.0, 1.0]);
    let mut posed = thing(Body::Posed(0, moved.to_vec()), copies(0.0));
    posed.copies.truncate(1);
    vec![
        thing(Body::Mesh(0), copies(0.0)),
        thing(Body::Strands(0), copies(5.0)),
        thing(Body::Grown(world().strands.remove(0)), copies(8.0)),
        posed,
    ]
}

#[test]
fn posed_copies_are_built_whichever_of_them_has_no_room() {
    let Some(tracer) = tracer() else { return };
    let world = world();
    let held = Held::new(&tracer, &world).unwrap();
    let roll = pipeline(&tracer, &ROLL);
    let flat = [[2.0, 2.0, 0.0, 0.0, 0.0, 1.0]; 3];
    let whole = [0.0, 1.0, 2.0].map(|n| [n, n * n, 9.0, 0.0, 0.0, 1.0]);
    let scene = |copies: &[[[f32; 6]; 3]]| {
        let mut thing = things().remove(0);
        thing.body = Body::Posed(0, copies.concat());
        thing.copies = vec![thing.copies[0]; copies.len()];
        Scene::new(&tracer, &held, &world, &[thing]).unwrap()
    };
    for (copies, tried) in [([flat, whole, flat], 1), ([whole, flat, flat], 0)] {
        let mut scene = scene(&copies);
        let placed: Vec<_> = scene
            .placed
            .iter()
            .map(|one| (one.first, one.tried))
            .collect();
        assert_eq!(placed, [(0, tried)]);
        assert_eq!(scene.lost(&tracer, &roll, &held).unwrap(), [0; 0]);
        scene.world = tree(&tracer, &[]).unwrap();
        assert_eq!(scene.lost(&tracer, &roll, &held).unwrap(), [0]);
    }
    assert!(scene(&[flat; 2]).placed.is_empty());
}

#[test]
fn a_shape_that_is_missing_from_a_scene_is_named() {
    let Some(tracer) = tracer() else { return };
    let world = world();
    let held = Held::new(&tracer, &world).unwrap();
    let roll = pipeline(&tracer, &ROLL);
    let mut scene = Scene::new(&tracer, &held, &world, &things()).unwrap();
    assert_eq!(scene.lost(&tracer, &roll, &held).unwrap(), [0; 0]);
    let whole = scene.placed.len();
    assert_eq!(whole, 10);
    for gone in 0..whole {
        let mut left = Vec::new();
        for (nth, one) in scene.placed.iter().enumerate() {
            if nth != gone {
                left.push(one.clone());
            }
        }
        scene.world = tree(&tracer, &left).unwrap();
        let lost = scene.lost(&tracer, &roll, &held).unwrap();
        assert_eq!(lost, [scene.placed[gone].first]);
    }
}

#[test]
fn posed_copies_are_held_to_each_limit_of_the_gpu() {
    let mesh = Mesh {
        corners: vec![Corner::default(); 4],
        indices: [0, 1, 2].repeat(10),
    };
    let wide = wgpu::Limits {
        max_buffer_size: 20 << 30,
        max_storage_buffer_binding_size: 20 << 30,
        max_blas_primitive_count: 1 << 28,
        ..wgpu::Limits::default()
    };
    let most = |limits: &wgpu::Limits, copies: usize, before: usize| {
        let gathered = Gathered {
            limits: limits.clone(),
            posed: vec![[0.0; 6]; before],
            ..Gathered::default()
        };
        let fits = |copies| match gathered.fits(&mesh, copies) {
            Ok(()) => true,
            Err(why) => {
                assert!(matches!(why, PaintError::TooBig(_)), "{why}");
                false
            }
        };
        assert!(fits(copies) && !fits(copies + 1), "{copies} copies");
    };
    most(&wide, (1 << 28) / 10, 0);
    let few = wgpu::Limits {
        max_blas_primitive_count: 1000,
        ..wide.clone()
    };
    most(&few, 100, 0);
    let small = wgpu::Limits {
        max_buffer_size: 1200,
        ..wide.clone()
    };
    most(&small, 10, 0);
    let bound = wgpu::Limits {
        max_storage_buffer_binding_size: 960,
        ..wide.clone()
    };
    most(&bound, 10, 0);
    most(&bound, 7, 12);
    let gathered = Gathered {
        limits: wide,
        ..Gathered::default()
    };
    assert!(gathered.fits(&mesh, usize::MAX).is_err());
}
