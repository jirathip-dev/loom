use super::{SIZE, TO, tops};
use crate::stage::plush::{self, COAT, Plush, plush};
use crate::stage::{ball, gpu, shot};
use loom_render::{Coat, CoatId, Figure, Gpu, Instance, Mat4, Vec3};

const FROM: Vec3 = Vec3::new(0.0, 0.75, 2.4);

fn grown(gpu: &mut Gpu, coat: Coat) -> CoatId {
    let (vertices, indices) = ball(0.6);
    let roots = COAT.roots(&vertices, &indices, &plush::bare_front(&vertices));
    gpu.coat(&coat, &roots)
}

fn drawn(gpu: &mut Gpu, plush: &Plush, figure: Option<Figure>) -> Vec<u8> {
    let mut scene = plush.scene(FROM, TO, SIZE);
    if let Some(figure) = figure {
        scene.figure(figure);
    }
    shot(gpu, &scene)
}

#[test]
fn fur_grows_with_its_figure_but_not_with_skin_pulled_apart_at_a_joint() {
    let Some(mut gpu) = gpu(SIZE) else { return };
    let plush = plush(&mut gpu);
    let empty = drawn(&mut gpu, &plush, None);
    let mut height = |size: f32, apart: f32| {
        let middle = TO - Vec3::X * apart * size * 0.5;
        let place = Mat4::from_translation(middle) * Mat4::from_scale(Vec3::splat(size));
        let mut rows = |coat| {
            let figure = Figure {
                at: Instance::new(place, [1.0; 4]),
                palette: vec![Mat4::IDENTITY, Mat4::from_translation(Vec3::X * apart)],
                ..plush.tube(TO, 0.0, coat)
            };
            let image = drawn(&mut gpu, &plush, Some(figure));
            tops(&image, &empty).iter().sum::<usize>()
        };
        rows(false) - rows(true)
    };
    let plain = height(1.0, 0.0);
    let pulled = height(1.0, 1.2);
    let grown = height(1.6, 0.0);
    let said = format!("{plain} rows, {pulled} pulled apart, {grown} grown");
    assert!(plain > 200, "{said}");
    assert!(pulled < plain, "{said}");
    assert!(grown * 5 > plain * 7, "{said}");
}

#[test]
fn wool_gathers_a_coat_into_locks_of_its_own_size() {
    let Some(mut gpu) = gpu(SIZE) else { return };
    let plush = plush(&mut gpu);
    let mut woolly = |wool: f32| {
        let coat = grown(&mut gpu, Coat { wool, ..COAT });
        let figure = Figure {
            coat: Some(coat),
            ..plush.ball(TO, false)
        };
        drawn(&mut gpu, &plush, Some(figure))
    };
    let differ = |a: &[u8], b: &[u8]| {
        let pairs = a.chunks(4).zip(b.chunks(4));
        pairs
            .filter(|(a, b)| super::differ([a[0], a[1], a[2]], [b[0], b[1], b[2]]))
            .count()
    };
    let [none, small, large] = [0.0, 0.02, 0.06].map(&mut woolly);
    assert_eq!(differ(&none, &woolly(f32::NAN)), 0, "no number is no wool");
    assert_eq!(differ(&large, &woolly(0.06)), 0, "the same each time");
    let apart = [
        differ(&none, &small),
        differ(&small, &large),
        differ(&none, &large),
    ];
    assert!(apart.iter().all(|count| *count > 1_000), "{apart:?}");
}
