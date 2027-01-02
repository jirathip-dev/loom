mod hair;
mod light;
mod places;
mod round;

use crate::stage::{self, SIZE, gpu, once, plush};
use loom_core::Seed;
use loom_procgen::fibre_map;
use loom_render::{
    Eye, Figure, Flesh, Gpu, Instance, Mat4, MaterialId, Scene, TextureId, Vec3, Vertex,
};

const SIDE: Vec3 = Vec3::new(-1.0, 0.0, 0.0);
const FRONT: Vec3 = Vec3::new(-0.5, 0.3, 1.0);

fn skin(pores: TextureId) -> Flesh {
    Flesh {
        colour: [0.4; 3],
        scatter: [0.0; 3],
        roughness: 0.6,
        oil: 0.0,
        pores,
        tiles: 3.0,
        depth: 0.0,
    }
}

fn eye(at: Vec3) -> Eye {
    stage::eye(at + Vec3::Z * 3.0, at, SIZE)
}

fn ball(
    gpu: &mut Gpu,
    of: MaterialId,
    at: Vec3,
    towards: Vec3,
    own: impl Fn(&mut Vertex),
) -> Vec<u8> {
    let (mut vertices, indices) = stage::ball(1.0);
    vertices.iter_mut().for_each(own);
    let mesh = gpu.mesh(&vertices, &indices);
    let light = stage::light(towards, [3.0; 3]);
    let mut scene = Scene::new(eye(at), light, [0.0; 3], [0.0; 3]);
    scene.draw(mesh, of, &once(at));
    gpu.render(&scene).unwrap();
    gpu.pixels().unwrap()
}

fn seen(image: &[u8], normal: Vec3) -> [u8; 3] {
    stage::pixel(image, SIZE, &eye(Vec3::ZERO), normal.normalize())
}

fn smooth(vertex: &mut Vertex) {
    vertex.uv = [0.0; 2];
}

fn flat(gpu: &mut Gpu) -> TextureId {
    gpu.texture(&[128, 128, 255, 255], (1, 1))
}

#[test]
fn pores_show_where_the_mesh_has_them_and_go_where_it_goes() {
    let Some(mut gpu) = gpu(SIZE) else { return };
    let map = fibre_map(Seed(21), 64);
    let pores = gpu.texture(&map.rgba, map.size);
    let own = Flesh {
        depth: 1.0,
        ..skin(pores)
    };
    let (own, none) = (gpu.flesh(&own), gpu.flesh(&skin(pores)));
    let deep = |v: &mut Vertex| v.uv = [0.0, 1.0];
    let bare = ball(&mut gpu, none, Vec3::ZERO, FRONT, deep);
    let without = ball(&mut gpu, own, Vec3::ZERO, FRONT, smooth);
    stage::assert_alike(&without, &bare, "skin without pores");
    let here = ball(&mut gpu, own, Vec3::ZERO, FRONT, deep);
    let there = ball(&mut gpu, own, Vec3::new(0.37, 0.0, 0.0), FRONT, deep);
    let apart = |one: &[u8], two: &[u8]| {
        let far = one.iter().zip(two).filter(|(a, b)| a.abs_diff(**b) > 6);
        far.count()
    };
    let (shown, moved) = (apart(&here, &bare), apart(&here, &there));
    assert!(shown > 2000 && moved * 20 < shown, "{shown} {moved}");
}

#[test]
fn a_figures_skin_looks_as_a_meshs_and_its_pores_move_with_its_bones() {
    let Some(mut gpu) = gpu(SIZE) else { return };
    let map = fibre_map(Seed(21), 64);
    let pores = gpu.texture(&map.rgba, map.size);
    let own = Flesh {
        depth: 1.0,
        scatter: [0.3, 0.1, 0.0],
        ..skin(pores)
    };
    let material = gpu.flesh(&own);
    let (mut corners, skins, order) = plush::tube();
    for corner in &mut corners {
        corner.uv = [0.0, 1.0];
    }
    let still = gpu.mesh(&corners, &order);
    let mesh = gpu.skinned_mesh(&corners, &skins, &order);
    let mut shoot = |at: Vec3, bones: Option<Vec3>| {
        let light = stage::light(FRONT, [3.0; 3]);
        let mut scene = Scene::new(eye(at), light, [0.0; 3], [0.0; 3]);
        if let Some(by) = bones {
            scene.figure(Figure {
                mesh,
                material,
                at: Instance::new(Mat4::IDENTITY, [1.0; 4]),
                palette: vec![Mat4::from_translation(by); 2],
                coat: None,
            });
        } else {
            scene.draw(still, material, &once(at));
        }
        gpu.render(&scene).unwrap();
        gpu.pixels().unwrap()
    };
    let aside = Vec3::X * 0.37;
    for at in [Vec3::ZERO, aside] {
        let (mesh, figure) = (shoot(at, None), shoot(at, Some(at)));
        let far = mesh
            .iter()
            .zip(&figure)
            .filter(|(a, b)| a.abs_diff(**b) > 6);
        let far = far.count();
        assert!(far < 200, "{far} bytes differ at {at}");
    }
}
