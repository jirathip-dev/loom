use crate::stage::{self, once};
use loom_render::{Gpu, Material, Scene, Stylised, TextureId, Triplanar, Vec3};

const SIZE: (u32, u32) = (320, 180);

fn threads() -> Vec<u8> {
    let pair = [[60, 128, 240, 255], [196, 128, 240, 90]];
    let row = pair.into_iter().cycle().take(64).flatten();
    row.cycle().take(64 * 64 * 4).collect()
}

fn floor(gpu: &mut Gpu, fibre: TextureId, tiles: f32, height: f32) -> Vec<u8> {
    let stylised = Stylised {
        triplanar: Some(Triplanar { tiles }),
        ..Stylised::default()
    };
    let cloth = gpu.material(&Material {
        colour: [0.5; 3],
        sheen: [0.0; 3],
        roughness: 0.9,
        fuzz: 0.0,
        fibre,
        stylised,
    });
    let [ground, _] = stage::meshes(gpu);
    let light = stage::light(Vec3::new(-1.0, 1.0, 0.3), [3.0; 3]);
    let eye = stage::eye(Vec3::new(0.0, height, height * 0.02), Vec3::ZERO, SIZE);
    let mut scene = Scene::new(eye, light, [0.3; 3], [0.3; 3]);
    scene.draw(ground, cloth, &once(Vec3::ZERO));
    stage::shot(gpu, &scene)
}

fn middle(image: &[u8]) -> Vec<u32> {
    let spots = (70..110).flat_map(|y| (140..180).map(move |x| (x, y)));
    spots
        .map(|at| stage::sum(stage::texel(image, SIZE, at)))
        .collect()
}

fn spread(image: &[u8]) -> u32 {
    let seen = middle(image);
    seen.iter().max().unwrap() - seen.iter().min().unwrap()
}

fn brightness(image: &[u8]) -> u32 {
    let seen = middle(image);
    seen.iter().sum::<u32>() / u32::try_from(seen.len()).unwrap()
}

fn cloth(size: (u32, u32), shade: impl Fn(u32, u32) -> u8) -> Vec<u8> {
    let places = (0..size.1).flat_map(|y| (0..size.0).map(move |x| (x, y)));
    places
        .flat_map(|(x, y)| [128, 128, 255, shade(x, y)])
        .collect()
}

#[test]
fn a_fine_weave_is_even_from_afar_and_unchanged_from_near() {
    let Some(mut gpu) = stage::gpu(SIZE) else {
        return;
    };
    let plain = gpu.texture(&threads(), (64, 64));
    let levels = gpu.texture_with_levels(&threads(), (64, 64));
    let [far_plain, far] = [plain, levels].map(|fibre| floor(&mut gpu, fibre, 1.0, 9.0));
    assert!(spread(&far_plain) > 60, "stripes {}", spread(&far_plain));
    assert!(spread(&far) < 12, "stripes {}", spread(&far));
    let [near_plain, near] = [plain, levels].map(|fibre| floor(&mut gpu, fibre, 1.0, 0.5));
    assert!(spread(&near) > 60, "threads {}", spread(&near));
    stage::assert_alike(&near, &near_plain, "near");
}

#[test]
fn cloth_from_afar_is_as_bright_wherever_its_repeating_stripe_starts() {
    let Some(mut gpu) = stage::gpu(SIZE) else {
        return;
    };
    for size in [(8, 8), (12, 12), (12, 20), (48, 12), (12, 1), (1, 12)] {
        let mut seen = |texels: &[u8]| {
            let fibre = gpu.texture_with_levels(texels, size);
            brightness(&floor(&mut gpu, fibre, 32.0, 9.0))
        };
        for (side, is_across) in [(size.0, true), (size.1, false)] {
            if side == 1 {
                continue;
            }
            let quarter = side / 4;
            let even = seen(&cloth(size, |_, _| 90));
            for start in [0, side / 3, side - quarter] {
                let stripe = start..start + quarter;
                let striped = seen(&cloth(size, |x, y| {
                    let is_bright = stripe.contains(if is_across { &x } else { &y });
                    if is_bright { 240 } else { 40 }
                }));
                let what = format!("{size:?} from {start}, across {is_across}");
                assert!(striped.abs_diff(even) < 9, "{what}: {striped}, not {even}");
            }
        }
    }
}

#[test]
fn a_texture_with_levels_is_handed_back_at_its_own_size() {
    let Some(mut gpu) = stage::gpu(SIZE) else {
        return;
    };
    let id = gpu.texture_with_levels(&threads(), (64, 64));
    let back = gpu.texture_back(id).unwrap().unwrap();
    assert_eq!((back.size, back.texels), ((64, 64), threads()));
}
