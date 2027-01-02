use crate::{render::aimed, stage};
use loom_render::{Gpu, Instance, Mat4, MaterialId, MeshId, Scene, Vec2, Vec3, Water};
use std::f32::consts::FRAC_PI_4;

const SMALL: (u32, u32) = (640, 360);
const LARGE: (u32, u32) = (1280, 720);

struct Lake(Gpu, MeshId, [MaterialId; 2], (u32, u32), bool);

fn lake(size: (u32, u32), smooth: bool) -> Option<Lake> {
    let mut gpu = stage::gpu(size)?;
    let [flat, _] = stage::meshes(&mut gpu);
    let waters = [0.3, 1.1].map(|wave_scale| Water {
        wave_scale,
        ..Water::default()
    });
    let waters = waters.map(|water| gpu.water(&water));
    Some(Lake(gpu, flat, waters, size, smooth))
}

fn mean(of: impl IntoIterator<Item = f32>) -> f32 {
    let sums = of
        .into_iter()
        .fold(Vec2::ZERO, |sums, a| sums + Vec2::new(a, 1.0));
    sums.x / sums.y
}

fn most(of: impl IntoIterator<Item = f32>) -> f32 {
    of.into_iter().fold(0.0, f32::max)
}

fn level(rgb: [u8; 3]) -> f32 {
    mean(rgb.map(f32::from))
}

impl Lake {
    fn drawn(&mut self, [from, to, sun]: [Vec3; 3], water: usize, frames: u32) -> Vec<u8> {
        let eye = aimed(from, to, FRAC_PI_4, 1000.0);
        let sun = stage::light(sun, [3.5, 2.5, 1.5]);
        let mut scene = Scene::new(eye, sun, [0.2, 0.4, 0.6], [0.2; 3]);
        let wide = Mat4::from_scale(Vec3::new(20.0, 1.0, 12.5));
        let deep = Instance::new(wide, [1.0, 1.0, 1.0, 0.0]);
        scene.draw(self.1, self.2[water], &[deep]);
        if self.4 {
            scene.look(stage::smooth());
        }
        stage::after(&mut self.0, &scene, frames)
    }

    fn middle(&mut self, view: [Vec3; 3], water: usize, frames: u32) -> Vec<f32> {
        let image = self.drawn(view, water, frames);
        let [wide, high] = [self.3.0, self.3.1].map(|n| usize::try_from(n).unwrap());
        let rows = image.chunks(wide * 4).skip(high / 4).take(high / 2);
        let pixels = rows.flat_map(|row| row[wide..wide * 3].chunks(4));
        pixels.map(|at| level([at[0], at[1], at[2]])).collect()
    }
}

fn into_the_suns_reflection(away: f32, steep: f32) -> [Vec3; 3] {
    let (up, along) = steep.to_radians().sin_cos();
    let from = Vec3::new(0.0, up, along);
    [from * away, Vec3::ZERO, from.with_z(-along)]
}

fn likeness_to_itself_moved_past_a_fleck(square: &[f32]) -> f32 {
    let alike = |across: usize, down: usize| {
        let inside = (0..64 * (64 - down)).filter(|at| (32..96).contains(&(at % 64 + across)));
        let pairs = inside.map(|at| (square[at], square[at + down * 64 + across - 32]));
        let sums = pairs.fold(Vec3::ZERO, |sums, (a, b)| {
            sums + Vec3::new(a * b, a * a, b * b)
        });
        sums.x / (sums.y * sums.z).sqrt().max(1e-3)
    };
    let moves = (0..65 * 33_usize).map(|at| (at % 65, at / 65));
    let far = moves.filter(|(x, y)| x.abs_diff(32).pow(2) + y * y >= 36);
    most(far.map(|(across, down)| alike(across, down)))
}

#[test]
fn bug_379_a_lake_from_high_up_is_no_printed_pattern() {
    let [from, to] = [Vec3::new(0.0, 100.0, 90.0), Vec3::ZERO];
    let eye = aimed(from, to, FRAC_PI_4, 1000.0);
    for (size, smooth) in [(SMALL, false), (LARGE, false), (SMALL, true), (LARGE, true)] {
        let Some(mut lake) = lake(size, smooth) else {
            return;
        };
        for (water, z) in [(0, -0.43), (0, 0.43), (1, -0.43), (1, 0.43)] {
            let sun = Vec3::new(-0.56, 0.71, z);
            let image = lake.drawn([from, to, sun], water, if smooth { 12 } else { 1 });
            let corners = [(-49.0, 1.0), (6.0, -24.0), (-24.0, -64.0)];
            let found = corners.map(|(x, z)| {
                let light = |at: u16| {
                    let place = Vec3::new((at % 64).into(), 0.0, (at / 64).into()) * 0.75;
                    let place = place + Vec3::new(x, 0.0, z);
                    level(stage::pixel(&image, size, &eye, place))
                };
                let finer = (0..64 * 64).map(|at| light(at) - light(at + 3 * 65));
                likeness_to_itself_moved_past_a_fleck(&finer.collect::<Vec<_>>())
            });
            assert!(
                most(found) < 0.42,
                "a printed pattern: water {water}, sun {sun}: {found:.2?}"
            );
        }
    }
}

fn flicker_as_the_eye_moves(lake: &mut Lake, away: f32, steep: f32, slides: f32) -> f32 {
    let [from, to, sun] = into_the_suns_reflection(away, steep);
    let view = |frame: u8| {
        let by = Vec3::new(1.0, 0.0, -0.4) * 0.000_575 * away * slides * f32::from(frame);
        let turn = Mat4::from_rotation_y(0.000_35 * (1.0 - slides) * f32::from(frame));
        [from + by, to + by, turn.transform_vector3(sun)]
    };
    lake.drawn(view(0), 0, 12);
    let shots: Vec<_> = (1..6).map(|frame| lake.middle(view(frame), 0, 1)).collect();
    most(shots.windows(3).map(|of| {
        let pixels = of[0].iter().zip(&of[1]).zip(&of[2]);
        mean(pixels.map(|((a, b), c)| (a - 2.0 * b + c).abs()))
    }))
}

#[test]
fn far_water_flickers_no_more_than_water_close_by() {
    for (smooth, slides) in [(false, 1.0), (false, 0.0), (true, 1.0), (true, 0.0)] {
        let Some(mut lake) = lake(SMALL, smooth) else {
            return;
        };
        let [near, far] = [&[5.0, 10.0][..], &[15.0, 20.0, 100.0, 300.0]].map(|away| {
            let views = away.iter().flat_map(|away| [(*away, 70.0), (*away, 12.0)]);
            most(
                views.map(|(away, steep)| flicker_as_the_eye_moves(&mut lake, away, steep, slides)),
            )
        });
        assert!(
            far <= near,
            "{far} far off, {near} near by, smooth {smooth}"
        );
    }
}

#[test]
fn a_glint_is_as_bright_from_any_distance_and_sparkles_longer_in_a_larger_picture() {
    let Some(mut small) = lake(SMALL, false) else {
        return;
    };
    for (steep, steps) in [(70.0, 14), (30.0, 14), (20.0, 8)] {
        let glint = |step: u8| {
            let [from, to, sun] = into_the_suns_reflection(15.0 * 1.2_f32.powi(step.into()), steep);
            mean(
                [(0.0, 0.0), (17.0, 9.0), (-29.0, 5.0), (41.0, -13.0)].map(|(x, z)| {
                    let by = Vec3::new(x, 0.0, z);
                    let mut light = |sun| mean(small.middle([from + by, to + by, sun], 1, 1));
                    light(sun) - light(sun.with_z(-sun.z))
                }),
            )
        };
        let steps: Vec<f32> = (0..steps).map(glint).collect();
        let least = steps.iter().copied().fold(255.0, f32::min);
        assert!(
            most(steps.clone()) < least * 1.3,
            "{steep} degrees: {steps:.1?}"
        );
    }
    let sparkle = |lake: &mut Lake| {
        let seen = lake.middle(into_the_suns_reflection(50.0, 70.0), 0, 1);
        let all = mean(seen.clone());
        mean(seen.into_iter().map(|light| (light - all).abs()))
    };
    let mut large = lake(LARGE, false).unwrap();
    let [small, large] = [&mut small, &mut large].map(sparkle);
    assert!(large > small * 1.25, "{small} small, {large} large");
}

#[test]
fn the_suns_road_over_the_water_reaches_the_horizon() {
    let Some(mut lake) = lake(SMALL, false) else {
        return;
    };
    let from = Vec3::new(0.0, 6.0, 40.0);
    let image = lake.drawn([from, Vec3::ZERO, Vec3::new(0.0, 6.0, -40.0)], 0, 1);
    let [road, beside] = [280, 40].map(|from| {
        let pixels = (0..80 * 18).map(|at| (from + at % 80, 136 + at / 80));
        mean(pixels.map(|at| level(stage::texel(&image, SMALL, at))))
    });
    assert!(road > beside + 28.0, "{road} against {beside}");
}

#[test]
fn water_close_by_looks_as_it_did_before_379() {
    let Some(mut lake) = lake(SMALL, false) else {
        return;
    };
    let image = lake.drawn(into_the_suns_reflection(6.0, 60.0), 0, 1);
    let before = [
        104, 104, 107, 159, 177, 103, 103, 161, 110, 122, 104, 104, 103, 153, 105, 137, 103, 103,
        103, 104, 103, 103, 103, 103, 104, 159, 133, 162, 104, 103,
    ];
    for (i, before) in before.into_iter().enumerate() {
        let at = (64 + i % 6 * 100, 30 + i / 6 * 75);
        let now = stage::sum(stage::texel(&image, SMALL, at)) / 3;
        assert!(now.abs_diff(before) <= 6, "{at:?}: {before}, now {now}");
    }
}
