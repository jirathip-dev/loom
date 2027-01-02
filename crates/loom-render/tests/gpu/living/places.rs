use super::{FRONT, ball, eye, flat, seen, skin, smooth};
use crate::handout::half;
use crate::stage::{self, SIZE, gpu, once, plush};
use loom_render::{Figure, Flesh, Gpu, Instance, Look, Mat4, MeshId, Scene, Vec3, Vertex};
use std::f32::consts::FRAC_PI_2;

fn peak(gpu: &Gpu) -> f32 {
    let hdr = gpu.target_back(gpu.modules.lit.hdr).unwrap().unwrap();
    let greens = hdr.chunks(8).map(|texel| half([texel[2], texel[3]]));
    greens.fold(0.0, f32::max)
}

#[test]
fn what_is_wet_shines_as_much_as_what_is_dry_or_more_however_smooth_it_is() {
    let Some(mut gpu) = gpu(SIZE) else { return };
    let pores = flat(&mut gpu);
    for roughness in [0.05, 0.1, 0.16, 0.2, 0.3, 0.6, 1.0_f32] {
        let own = gpu.flesh(&Flesh {
            colour: [0.0; 3],
            roughness,
            ..skin(pores)
        });
        let [dry, damp, wet] = [0.0, -0.5, -1.0].map(|wet| {
            ball(&mut gpu, own, Vec3::ZERO, FRONT, |v| v.uv = [0.0, wet]);
            peak(&gpu)
        });
        let what = format!("{roughness}: {dry} {damp} {wet}");
        assert!(damp >= dry && wet >= damp, "{what}");
        assert!(roughness < 0.2 || wet > dry * 1.5, "{what}");
    }
}

#[test]
fn oil_makes_the_highlight_brighter_and_narrower() {
    let Some(mut gpu) = gpu(SIZE) else { return };
    let pores = flat(&mut gpu);
    let [dull, oily] = [0.0, 1.0].map(|oil| {
        let own = gpu.flesh(&Flesh {
            colour: [0.0; 3],
            oil,
            ..skin(pores)
        });
        let image = ball(&mut gpu, own, Vec3::ZERO, FRONT, smooth);
        let mirror = (FRONT.normalize() + Vec3::Z).normalize();
        [0.0, 0.7].map(|off| stage::sum(seen(&image, mirror + Vec3::X * off)))
    });
    assert!(
        oily[0] > dull[0] + 20 && oily[1] < dull[1],
        "{oily:?} {dull:?}"
    );
}

type Put = fn(&mut Vertex);

#[test]
fn each_place_of_one_skin_looks_as_a_whole_skin_of_its_kind() {
    let Some(mut gpu) = gpu(SIZE) else { return };
    let pores = gpu.texture(&[128, 128, 255, 90], (1, 1));
    let own = gpu.flesh(&Flesh {
        scatter: [0.5, 0.2, 0.1],
        depth: 1.0,
        roughness: 0.5,
        ..skin(pores)
    });
    let (side, mirror) = (Vec3::new(0.0, 0.4, 0.8), Vec3::new(0.0, 0.8, 0.6));
    let kinds: [(f32, Vec3, Put); 4] = [
        (0.0, mirror, |v| v.uv = [0.0, -1.0]),
        (-0.4, side, |v| v.uv = [1.0, 0.0]),
        (0.3, side, |v| v.uv = [0.0, 1.0]),
        (0.6, side, |v| {
            v.uv = [0.0; 2];
            v.colour = [255, 90, 60, 255];
        }),
    ];
    let towards = Vec3::new(0.0, 1.0, -0.3);
    let many = ball(&mut gpu, own, Vec3::ZERO, towards, |v| {
        let nearest = |x: f32| (x - v.at[0]).abs();
        let (.., put) = kinds
            .iter()
            .min_by(|a, b| nearest(a.0).total_cmp(&nearest(b.0)))
            .unwrap();
        put(v);
    });
    let plain = ball(&mut gpu, own, Vec3::ZERO, towards, smooth);
    for (x, at, put) in kinds {
        let whole = ball(&mut gpu, own, Vec3::ZERO, towards, put);
        let [many, whole, plain] =
            [&many, &whole, &plain].map(|image| seen(image, at + Vec3::X * x));
        assert!(
            stage::apart(&many, &whole).1 <= 1,
            "{x}: {many:?} {whole:?}"
        );
        assert!(stage::apart(&many, &plain).1 > 4, "{x}: {many:?} {plain:?}");
    }
}

#[test]
fn pores_stay_on_their_own_skin_where_a_joint_bends_it() {
    let Some(mut gpu) = gpu(SIZE) else { return };
    let bands: Vec<u8> = (0u32..64)
        .flat_map(|x| [128, 128, 255, if x < 32 { 255 } else { 0 }])
        .collect();
    let pores = gpu.texture(&bands, (64, 1));
    let material = gpu.flesh(&Flesh {
        tiles: 4.0,
        depth: 1.0,
        ..skin(pores)
    });
    let (mut corners, skins, order) = plush::tube();
    for corner in &mut corners {
        corner.uv = [0.0, 1.0];
    }
    let mesh = gpu.skinned_mesh(&corners, &skins, &order);
    let mut along = |angle: f32| {
        let light = stage::light(Vec3::Z, [3.0; 3]);
        let mut scene = Scene::new(eye(Vec3::ZERO), light, [0.0; 3], [0.0; 3]);
        let palette = plush::bent(angle);
        scene.figure(Figure {
            mesh,
            material,
            at: Instance::new(Mat4::IDENTITY, [1.0; 4]),
            palette: palette.clone(),
            coat: None,
        });
        let image = stage::shot(&mut gpu, &scene);
        let front = corners
            .iter()
            .zip(&skins)
            .filter(|(v, _)| v.normal[2] > 0.999);
        let seen = front.map(|(v, skin)| {
            let at = Vec3::from(v.at);
            let [one, two] = [0, 1].map(|i| palette[i].transform_point3(at) * skin.weights[i]);
            stage::pixel(&image, SIZE, &eye(Vec3::ZERO), one + two)[1]
        });
        seen.collect::<Vec<_>>()
    };
    let rest = along(0.0);
    let (low, high) = (rest.iter().min().unwrap(), rest.iter().max().unwrap());
    for angle in [-0.6, 0.6, plush::BEND] {
        let bent = along(angle);
        let pairs = || rest.iter().zip(&bent);
        let slid = pairs()
            .filter(|(a, b)| a.abs_diff(**b) > (high - low) / 2)
            .count();
        assert!(
            high - low > 20 && slid <= 4,
            "{angle}: {slid} of {}",
            rest.len()
        );
    }
}

fn lip_and_lid(gpu: &mut Gpu) -> MeshId {
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    for (x, still) in [(-0.9, 255), (0.9, 0)] {
        let (mut part, order) = stage::ball(0.4);
        for v in &mut part {
            v.at[0] += x;
            v.uv = [0.0, -1.0];
            v.colour[3] = still;
        }
        let first = u32::try_from(vertices.len()).unwrap();
        indices.extend(order.iter().map(|i| i + first));
        vertices.extend(part);
    }
    gpu.mesh(&vertices, &indices)
}

fn halves(all: &[u8]) -> [Vec<u8>; 2] {
    let side = all.len() / usize::try_from(SIZE.1 * 2).unwrap();
    [0, 1].map(|which| {
        all.chunks(side)
            .skip(which)
            .step_by(2)
            .flatten()
            .copied()
            .collect()
    })
}

#[test]
fn a_blink_moves_the_lids_and_leaves_wet_skin_in_place_in_every_pass() {
    let Some(mut gpu) = gpu(SIZE) else { return };
    let own = Flesh {
        scatter: [0.3, 0.1, 0.0],
        ..skin(flat(&mut gpu))
    };
    let own = gpu.flesh(&own);
    let face = lip_and_lid(&mut gpu);
    let (wall, cloth) = (
        stage::meshes(&mut gpu)[0],
        stage::felt(&mut gpu, [0.5; 3], 0.0, 0.0),
    );
    let mut seen = |blink: f32, look: Look| {
        let light = stage::light(Vec3::new(0.0, 1.0, 1.0), [2.0; 3]);
        let mut scene = Scene::new(eye(Vec3::ZERO), light, [0.1; 3], [0.1; 3]);
        scene.look(look);
        let back = stage::pane(Vec3::Z * -0.5, FRAC_PI_2, Vec3::ONE);
        scene.draw(wall, cloth, &[back]);
        let still = once(Vec3::ZERO)[0];
        scene.draw(face, own, &[Instance { blink, ..still }]);
        let image = stage::shot(&mut gpu, &scene);
        let modules = &gpu.modules;
        let [moved, normals] = [modules.motion.moved, modules.prepass.normal];
        let back = [moved, normals].map(|target| gpu.target_back(target).unwrap());
        (image, back)
    };
    let [(open, [_, open_normals]), (shut, [_, normals])] =
        [0.0, 1.0].map(|blink| seen(blink, Look::default()));
    let normals = [open_normals, normals].map(Option::unwrap);
    for (pass, [before, after]) in [("colour and shadow", [open, shut]), ("depth", normals)] {
        let ([still, lid], [stays, shut]) = (halves(&before), halves(&after));
        stage::assert_alike(&still, &stays, pass);
        let moved = stage::unlike(&lid, &shut);
        assert!(moved > 1000, "the lid moves {moved} pixels of {pass}");
    }
    seen(0.0, stage::smooth());
    let (_, [moved, _]) = seen(1.0, stage::smooth());
    let [lip, lid] = halves(&moved.unwrap()).map(|side| {
        let by = side.chunks(2).map(|by| half([by[0], by[1]]).abs());
        by.fold(0.0, f32::max)
    });
    assert!(
        lip < 1e-5 && lid > 0.01,
        "the lip went {lip}, the lid {lid}"
    );
}
