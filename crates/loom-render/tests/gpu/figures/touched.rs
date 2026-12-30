use super::{BEND, SIZE, differ};
use crate::stage::{self, gpu, plush, shot, texel};
use loom_render::{
    Figure, Level, Mat4, Posed, Ray, Scene, Touch, Touchable, Vec2, Vec3, Wind, touch,
};
use std::num::NonZero;
use std::thread;

const FROM: Vec3 = Vec3::new(0.3, 0.7, 2.6);
const TO: Vec3 = Vec3::new(0.0, 0.3, 0.0);
const EVERY: usize = 11;
const PIXEL: f32 = 0.01;
const REACH: f32 = 0.1;

fn alone(figures: Vec<Figure>) -> Scene {
    let light = stage::light(Vec3::Y, [2.5; 3]);
    let eye = stage::eye(FROM, TO, SIZE);
    let mut scene = Scene::new(eye, light, [0.0, 0.0, 0.6], [0.6; 3]).with_time(2.0);
    scene.wind(Wind {
        speed: 6.0,
        along: Vec2::new(1.0, 0.4),
        gusts: 0.5,
    });
    for figure in figures {
        scene.figure(figure);
    }
    scene
}

fn needles(image: &[u8], empty: &[u8], thing: &Posed) -> Vec<(Option<Touch>, bool)> {
    let eye = stage::eye(FROM, TO, SIZE);
    let [wide, high] = [SIZE.0, SIZE.1].map(|side| u16::try_from(side).unwrap());
    let size = Vec2::new(wide.into(), high.into());
    let rows = (0..high).step_by(EVERY);
    let pixels = rows.flat_map(|y| (0..wide).step_by(EVERY).map(move |x| (x, y)));
    let pixels: Vec<_> = pixels.collect();
    let one = |&(x, y): &(u16, u16)| {
        let at = Vec2::new(x.into(), y.into()) + 0.5;
        let ray = Ray::from_screen(&eye, at, size).unwrap();
        let needle = Touchable::hull(&[ray.at(0.0), ray.at(9.0)], &[[0, 1, 1]], 0.0);
        let needle = needle.pose(Mat4::IDENTITY, &[]).unwrap();
        let met = touch(&needle, thing, REACH, Level::Exact);
        let of = |image| texel(image, SIZE, (x.into(), y.into()));
        (met, differ(&of(image), &of(empty)))
    };
    let workers = thread::available_parallelism().map_or(1, NonZero::get);
    thread::scope(|scope| {
        let parts = pixels.chunks(pixels.len().div_ceil(workers));
        let parts = parts.map(|part| scope.spawn(move || part.iter().map(one).collect::<Vec<_>>()));
        let parts: Vec<_> = parts.collect();
        let parts = parts.into_iter().map(|part| part.join().unwrap());
        parts.flatten().collect()
    })
}

#[test]
fn a_figure_is_touched_where_it_is_drawn_bent_and_in_the_wind() {
    let Some(mut gpu) = gpu(SIZE) else { return };
    let plush = plush::plush(&mut gpu);
    let (vertices, skins, indices) = plush::tube();
    let thing = Touchable::skinned(&vertices, &skins, &indices);
    let furred = thing.clone().with_coat(&plush::COAT, &[]);
    let empty = shot(&mut gpu, &alone(vec![]));
    let turned = Mat4::from_translation(Vec3::Y * -0.3) * Mat4::from_rotation_y(0.4);
    for (angle, sway) in [(0.0, 0.0), (BEND, 0.0), (BEND, 0.25)] {
        let at = stage::swaying(turned, 0.7, sway);
        let figure = |coat| Figure {
            at,
            ..plush.tube(Vec3::ZERO, angle, coat)
        };
        let scene = alone(vec![figure(false)]);
        let name = format!("bent {angle}, sway {sway}");
        let image = shot(&mut gpu, &scene);
        let posed = thing.drawn(&scene, at, &plush::bent(angle)).unwrap();
        let mut on = 0;
        for (met, drawn) in needles(&image, &empty, &posed) {
            let gap = met.map_or(REACH, |met| met.skin.gap);
            assert!(gap.abs() < PIXEL || drawn == (gap < 0.0), "{name}: {met:?}");
            on += usize::from(gap < -PIXEL);
        }
        assert!(on > 100, "{name}: {on} needles met it");
        let image = shot(&mut gpu, &alone(vec![figure(true)]));
        let posed = furred.drawn(&scene, at, &plush::bent(angle)).unwrap();
        let (tall, longest) = (plush::COAT.tall(), 2.0 * plush::COAT.length);
        let (mut low, mut covered) = (0_u32, 0_u32);
        for (met, drawn) in needles(&image, &empty, &posed) {
            let (skin, tips) =
                met.map_or((REACH, REACH), |met| (met.skin.gap, met.tips.unwrap().gap));
            assert!(!drawn || skin < longest, "{name}: {met:?}");
            if skin > PIXEL && tips < -0.4 * tall {
                low += 1;
                covered += u32::from(drawn);
            }
        }
        assert!(
            low > 5 && covered * 4 > low * 3,
            "{name}: {covered} of {low}"
        );
    }
}
