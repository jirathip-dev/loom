use std::collections::BTreeSet;
use std::sync::Arc;
use std::thread;

use loom_audio::{Mixer, Play};
use loom_film::{Cue, Film, Shutter};
use loom_physics::{Quat, Vec2};
use loom_render::{Gpu, GpuError, Mat4, Touchable, Vec3, touch};
use loom_trace::{Reel, TraceError, Tracer};

use super::dress::Finery;
use super::feel::{Thing, touchable};
use super::form::Form;
use super::heard::{MOVES, SITS, Steps};
use super::made::ground;
use super::run::Run;
use super::script::{RAIN, ROLLS, SPLASH};
use super::show::{RATE, SHOWS, Show};
use super::stage::{Detail, Tick};
use super::work::painted;

const SIZE: (u32, u32) = (160, 90);

pub(crate) fn skinned(form: &Form, palette: &[Mat4]) -> Vec<Vec3> {
    let both = form.vertices.iter().zip(&form.skins);
    let place = |(own, skin): (&loom_render::Vertex, &loom_render::Skin)| {
        let pulls = skin.joints.iter().zip(skin.weights);
        let pulls = pulls.map(|(joint, weight)| palette[usize::from(*joint)] * weight);
        let all = pulls.fold(Mat4::ZERO, |all, own| all + own);
        assert!((all.w_axis.w - 1.0).abs() < 1e-4, "the weights add up to 1");
        all.transform_point3(own.at.into())
    };
    both.map(place).collect()
}

fn bodies(run: &Run, tick: &Tick) -> Vec<Vec<Vec3>> {
    let both = run.forms.iter().zip(&tick.palettes);
    both.map(|(form, palette)| skinned(form, palette)).collect()
}

fn apart(one: &[Vec3], other: &[Vec3]) -> f32 {
    let near = |at: &Vec3| {
        other
            .iter()
            .map(|own| own.distance(*at))
            .fold(f32::MAX, f32::min)
    };
    one.iter().map(near).fold(f32::MAX, f32::min)
}

fn tall(body: &[Vec3]) -> f32 {
    let high = body.iter().map(|own| own.y);
    high.clone().fold(f32::MIN, f32::max) - high.fold(f32::MAX, f32::min)
}

fn finite(tick: &Tick) -> bool {
    let bones = tick
        .palettes
        .iter()
        .flatten()
        .chain(tick.faces.iter().flatten());
    let bones = bones
        .chain(tick.beads.iter().map(|own| &own.1))
        .chain([&tick.hard]);
    let worn = tick.worn.iter().flatten().chain(&tick.ground);
    bones.into_iter().all(Mat4::is_finite)
        && worn.into_iter().all(|own| {
            own.at.is_finite()
                && own.radius > 0.0
                && (0.0..=1.0).contains(&own.wet.max(own.pressed))
        })
        && tick
            .water
            .places
            .iter()
            .chain(&tick.water.outs)
            .all(|own| own.is_finite())
}

fn wettest(tick: &Tick, which: usize) -> f32 {
    tick.worn[which]
        .iter()
        .map(|own| own.wet)
        .fold(0.0, f32::max)
}

fn sees(run: &Run, tick: &Tick) -> bool {
    let bodies = bodies(run, tick);
    let cloth = bodies.last().unwrap();
    let eyes = tick.faces.iter().flat_map(|face| [face[0], face[3]]);
    eyes.into_iter().all(|eye| {
        let (at, ahead) = (eye.w_axis.truncate(), eye.z_axis.truncate().normalize());
        !cloth.iter().any(|own| {
            let far = (*own - at).dot(ahead);
            far > 0.0 && (*own - at - ahead * far).length() < 0.012
        })
    })
}

fn middle(form: &Form, body: &[Vec3]) -> Vec<[Vec3; 3]> {
    let (one, other) = body.split_at(body.len() / 2);
    let flat = one
        .iter()
        .zip(other)
        .map(|(one, other)| (*one + *other) * 0.5);
    let flat: Vec<Vec3> = flat.collect();
    let each = form.indices.as_chunks::<3>().0.iter();
    let each = each.take(form.indices.len() / 6);
    each.map(|own| own.map(|at| flat[usize::try_from(at).unwrap()]))
        .collect()
}

fn pierced([a, b, c]: [Vec3; 3], other: [Vec3; 3]) -> bool {
    let up = (b - a).cross(c - a);
    let edges = [[0, 1], [1, 2], [2, 0]].map(|edge| edge.map(|at| other[at]));
    edges.into_iter().any(|[from, to]| {
        let [high, low] = [from, to].map(|at| (at - a).dot(up));
        let at = from.lerp(to, high / (high - low));
        let within = |[one, next]: [Vec3; 2]| (next - one).cross(at - one).dot(up) >= 0.0;
        (high > 0.0) != (low > 0.0) && [[a, b], [b, c], [c, a]].into_iter().all(within)
    })
}

fn crossed(one: &[[Vec3; 3]], other: &[[Vec3; 3]]) -> bool {
    one.iter().any(|own| {
        let mut others = other.iter();
        others.any(|next| pierced(*own, *next) || pierced(*next, *own))
    })
}

struct Seen<'a> {
    run: &'a Run,
    ears: usize,
}

impl Seen<'_> {
    fn at(&self, secs: f32) -> Tick {
        self.run.at(secs)
    }

    fn leaf(&self) -> usize {
        2 + self.ears
    }

    fn sheet(&self) -> usize {
        3 + self.ears
    }

    fn all_that_should_touch_does(&self) {
        let met = &self.run.met;
        let wanted: BTreeSet<(Thing, Thing)> = MOVES.into_iter().chain(SITS).collect();
        let missed: Vec<_> = wanted.difference(met).collect();
        assert!(missed.is_empty(), "{missed:?} never touched, but {met:?}");
    }

    fn the_toys_lean_and_squash(&self) {
        let own = [0.0, 1.0, 2.7, SPLASH + 0.3].map(|at| bodies(self.run, &self.at(at)));
        for who in [0, 1] {
            let high = own.iter().map(|own| tall(&own[who]));
            let (most, least) = (
                high.clone().fold(0.0, f32::max),
                high.fold(f32::MAX, f32::min),
            );
            assert!(
                least < most * 0.93,
                "toy {who} is {least} m at the least, of {most}"
            );
        }
        let share = self.run.least_volume;
        assert!((0.8..0.99).contains(&share), "pressed to {share}");
    }

    fn one_holds_the_leaf_and_the_cloth_rests_on_the_other(&self) {
        let mut tips = Vec::new();
        for step in 0..=80_u8 {
            let at = f32::from(step) * 0.1;
            let own = bodies(self.run, &self.at(at));
            let root = own[self.leaf()][0];
            tips.push(own[self.leaf()].last().unwrap().distance(root));
            if step % 5 > 0 {
                continue;
            }
            let held = apart(&own[self.leaf()], &own[0]);
            assert!(held < 0.012, "the leaf is {held} m from its toy at {at}");
            let rests = apart(&own[self.sheet()], &own[1]);
            assert!(rests < 0.015, "the cloth is {rests} m from its toy at {at}");
        }
        let (long, short) = (
            tips.iter().copied().fold(0.0, f32::max),
            tips.iter().copied(),
        );
        let short = short.fold(f32::MAX, f32::min);
        assert!(short < long * 0.99, "a bendy leaf: {short} of {long}");
    }

    fn nothing_goes_through_another(&self) {
        let all: Vec<Touchable> = self.run.forms.iter().map(bare).collect();
        for step in 0..=16_u8 {
            let at = f32::from(step) * 0.5;
            let tick = self.at(at);
            let pose = |which: usize| all[which].pose(Mat4::IDENTITY, &tick.palettes[which]);
            let own = [0, 1].map(|which| pose(which).unwrap());
            let found = touch(&own[0], &own[1], 0.0, loom_render::Level::LIVE);
            let deep = found.map_or(0.0, |own| own.skin.gap);
            assert!(deep > -0.02, "one toy is {deep} m in the other at {at}");
            for (which, body) in bodies(self.run, &tick).iter().enumerate().take(2) {
                let low = body
                    .iter()
                    .map(|own| own.y - ground(Vec2::new(own.x, own.z)))
                    .fold(f32::MAX, f32::min);
                assert!(low > -0.03, "toy {which} is {low} m in the ground at {at}");
            }
        }
    }

    fn no_ear_goes_through_an_ear_of_the_other(&self) {
        let ears = |who: usize| (2..2 + self.ears).filter(move |own| (own - 2) / 2 == who);
        for (nth, tick) in self.run.ticks.iter().enumerate() {
            let bodies = bodies(self.run, tick);
            let flat = |own: usize| middle(&self.run.forms[own], &bodies[own]);
            for (one, other) in ears(0).flat_map(|one| ears(1).map(move |other| (one, other))) {
                let through = crossed(&flat(one), &flat(other));
                assert!(!through, "{one} goes through {other} in step {nth}");
            }
        }
        let inner = (Thing::Ear(0), Thing::Ear(3));
        assert!(
            self.ears == 0 || self.run.met.contains(&inner),
            "the inner ears meet"
        );
    }

    fn drops_and_a_splash_wet_the_fibres(&self) {
        let dry = self.at(RAIN[0] - 0.1);
        let wet = self.at(RAIN[1]);
        for which in [0, 1, self.leaf(), self.sheet()] {
            let own = [&dry, &wet].map(|tick| wettest(tick, which));
            assert!(own[0] <= 0.0 && own[1] > 0.1, "body {which}: {own:?}");
        }
        assert!(dry.beads.is_empty() && !wet.beads.is_empty());
        let [before, after] = [-0.1, 0.1].map(|by| self.at(SPLASH + by));
        assert!(before.water.faces.is_empty() && !after.water.faces.is_empty());
        let most = self
            .run
            .ticks
            .iter()
            .flat_map(|own| own.worn.iter().map(Vec::len));
        let most = most
            .chain(self.run.ticks.iter().map(|own| own.ground.len()))
            .max();
        assert!(
            most.unwrap() <= 256,
            "a coat takes no more places than 256: {most:?}"
        );
    }

    fn the_hard_thing_rolls(&self) {
        let own = [0.0, ROLLS - 0.1, 8.0].map(|at| self.at(at).hard);
        let [first, still, last] = own.map(|own| own.w_axis.truncate());
        assert!(first.distance(still) < 0.002 && still.distance(last) > 0.12);
        let turned = (1..=20_u8).map(|by| self.at(ROLLS + f32::from(by) * 0.05).hard);
        let turned = turned.map(|own| {
            let still = self.at(0.0).hard;
            own.x_axis
                .dot(still.x_axis)
                .min(own.y_axis.dot(still.y_axis))
        });
        assert!(
            turned.fold(1.0, f32::min) < 0.0,
            "it rolls and does not slide"
        );
    }

    fn the_faces_stay_on_and_move(&self) {
        for step in 0..=8_u8 {
            let tick = self.at(f32::from(step));
            for (body, face) in bodies(self.run, &tick).iter().zip(&tick.faces) {
                for part in face {
                    let far = apart(&[part.w_axis.truncate()], body);
                    assert!(far < 0.016, "a part of a face is {far} m off at {step}");
                }
            }
        }
        for step in 0..=16_u8 {
            let at = f32::from(step) * 0.5;
            assert!(
                sees(self.run, &self.at(at)),
                "the cloth hides an eye at {at}"
            );
        }
        for who in [0, 1] {
            let look = |at: f32| self.at(at).faces[who].clone();
            let moved = look(0.0)
                .iter()
                .zip(&look(4.75))
                .filter(|own| own.0 != own.1)
                .count();
            assert_eq!(moved, look(0.0).len());
        }
    }

    fn no_lid_lets_a_pupil_through(&self) {
        let ups = (0..=24_u8).map(|own| Quat::from_rotation_x((f32::from(own) * 7.5).to_radians()));
        let ball = ups.flat_map(|up| {
            let rounds = (0..48_u8).map(|own| (f32::from(own) * 7.5).to_radians());
            rounds.map(move |own| Quat::from_rotation_y(own) * up * Vec3::Y)
        });
        let ball: Vec<Vec3> = ball.collect();
        let (mut nearest, mut least_seen) = (0.0_f32, f32::MAX);
        for face in self.run.ticks.iter().flat_map(|own| &own.faces) {
            for [white, iris, lid] in [[0, 1, 2], [3, 4, 5]].map(|eye| eye.map(|own| face[own])) {
                let [on_white, on_lid] = [white, lid].map(|own| own.inverse() * iris);
                let under = ball.iter().map(|own| on_lid.transform_point3(*own));
                let under = under.filter(|own| own.y > 0.0).map(Vec3::length);
                nearest = nearest.max(under.fold(0.0, f32::max));
                let out = ball
                    .iter()
                    .map(|own| on_white.transform_point3(*own).length());
                least_seen = least_seen.min(out.fold(0.0, f32::max));
            }
        }
        assert!(nearest < 0.98, "a pupil comes to {nearest} of its lid");
        assert!(
            least_seen > 1.05,
            "a pupil is sunk in the white: {least_seen}"
        );
    }

    fn between_two_steps_is_between_them(&self) {
        let (rate, nth) = (60.0, 150);
        let own = [0.0, 0.5, 1.0].map(|by| self.at((150.0 + by) / rate));
        let ticks = [&self.run.ticks[nth], &self.run.ticks[nth + 1]];
        assert_eq!(own[0].palettes, ticks[0].palettes);
        let far = |own: &Tick| own.hard.w_axis.x;
        let middle = f32::midpoint(far(ticks[0]), far(ticks[1]));
        assert!((far(&own[1]) - middle).abs() < 1e-5);
        assert!((far(&own[2]) - far(ticks[1])).abs() < 1e-5);
        for past in [-1.0, 1e9, f32::NAN] {
            assert!(finite(&self.at(past)), "{past}");
        }
    }
}

fn bare(form: &Form) -> Touchable {
    touchable(&Form {
        fibres: None,
        ..form.clone()
    })
}

fn sound(mixer: &Mixer, plays: &[(f32, Play)]) -> Vec<f32> {
    let film: Film<()> = Film::new(
        (2, 2),
        RATE,
        vec![{
            let mut shot = loom_film::Shot::new("heard", 8.0, |_, (), _| unreachable!());
            let cues = plays
                .iter()
                .map(|(at, own)| Cue::sound(f64::from(*at), *own));
            shot.cues = cues.collect();
            shot
        }],
    )
    .unwrap();
    film.sound(mixer)
}

fn twice<T: Send>(make: impl Fn() -> T + Sync) -> [T; 2] {
    thread::scope(|own| {
        let first = own.spawn(&make);
        let second = make();
        [first.join().unwrap(), second]
    })
}

fn plays_the_same_twice_and_all_of_it_happens(show: Show, ears: usize) {
    let (steps, run, again) = thread::scope(|own| {
        let again = own.spawn(|| show.run(Detail::LIVE).unwrap());
        let (steps, run) = Steps::of(show);
        (steps, run, again.join().unwrap())
    });
    for (nth, (one, other)) in run.ticks.iter().zip(&again.ticks).enumerate() {
        assert!(one == other, "step {nth} is another");
        assert!(finite(one), "step {nth} is no number");
    }
    assert_eq!(run.ticks.len(), 481);
    assert_eq!(
        (run.ticks.len(), &run.plays),
        (again.ticks.len(), &again.plays)
    );
    let [one, other] = twice(|| sound(&run.mixer, &run.plays));
    assert!(
        one == other && one == sound(&again.mixer, &again.plays),
        "every sample is the same"
    );
    let film = show.film(&run, SIZE, 0.0).unwrap();
    assert!(film.sound(&run.mixer) == one, "the film has every sound");
    let loudest = one.iter().map(|own| own.abs()).fold(0.0, f32::max);
    assert!((0.02..=1.0).contains(&loudest), "{loudest}");
    let seen = Seen { run: &run, ears };
    seen.all_that_should_touch_does();
    steps.each_touch_and_the_splash_are_heard_among_all_others(&run);
    seen.the_toys_lean_and_squash();
    seen.one_holds_the_leaf_and_the_cloth_rests_on_the_other();
    seen.nothing_goes_through_another();
    seen.no_ear_goes_through_an_ear_of_the_other();
    seen.drops_and_a_splash_wet_the_fibres();
    seen.the_hard_thing_rolls();
    seen.the_faces_stay_on_and_move();
    seen.no_lid_lets_a_pupil_through();
    seen.between_two_steps_is_between_them();
}

#[test]
fn round_toys_play_the_same_twice_and_all_of_the_scene_happens() {
    plays_the_same_twice_and_all_of_it_happens(Show::named("round").unwrap(), 0);
}

#[test]
fn long_limbed_toys_play_the_same_twice_and_all_of_the_scene_happens() {
    plays_the_same_twice_and_all_of_it_happens(Show::named("long").unwrap(), 4);
}

#[test]
fn a_cloth_laid_down_as_finely_as_in_a_film_hides_no_eye() {
    let cast = Show::named("round").unwrap().cast();
    let run = Run::new(cast, Detail::FILM, (1.0, RATE)).unwrap();
    for step in 0..=4_u8 {
        let at = f32::from(step) * 0.25;
        assert!(sees(&run, &run.at(at)), "the cloth hides an eye at {at}");
    }
}

fn gpu() -> Option<Gpu> {
    let gpu = Gpu::offscreen_linear(SIZE);
    if let Err(why) = &gpu {
        let required = std::env::var("LOOM_GPU").is_ok_and(|gpu| gpu == "required");
        assert!(!required, "LOOM_GPU=required, but: {why}");
        eprintln!("GPU test skipped: {why}; set LOOM_GPU=required to fail instead");
    }
    gpu.ok()
}

fn asked(show: Show, run: &Arc<Run>) -> Option<Vec<Vec<u8>>> {
    let mut gpu = gpu()?;
    let film = show.film(run, SIZE, 0.0).unwrap();
    let mut props = Show::props(&mut gpu, run, Finery::LIVE);
    let mut all = Vec::new();
    for shot in 0..film.shots().len() {
        let first = u32::try_from(shot).unwrap() * film.frames() / 2;
        let two = Shutter {
            scenes: 2,
            ..Shutter::default()
        };
        film.open(
            (&mut gpu, &mut props),
            first..first + 2,
            two,
            |gpu, mut frame| {
                let mut reel = Reel::default();
                let seen = frame.scenes(gpu, |gpu, scene| reel.moment(gpu, scene))?;
                assert!(reel.missing.is_empty(), "{:?}", reel.missing);
                let ask = reel.frame(gpu, seen, (frame.moment.frame, 8));
                all.extend([ask.into_bytes().unwrap(), reel.world.into_bytes().unwrap()]);
                Ok::<(), GpuError>(())
            },
        )
        .unwrap();
    }
    for own in film.raw(&mut gpu, &mut props, 0..2) {
        all.push(own.unwrap().1.bytes());
    }
    Some(all)
}

#[test]
fn a_film_gives_every_renderer_the_same_twice_and_leaves_nothing_out() {
    for show in SHOWS.into_iter().filter(|own| own.name.ends_with("moving")) {
        let run = Arc::new(show.run(Detail::LIVE).unwrap());
        let [one, other] = twice(|| asked(show, &run));
        let (Some(one), Some(other)) = (one, other) else {
            return;
        };
        assert_eq!(one.len(), 10);
        for (nth, (one, other)) in one.iter().zip(&other).enumerate() {
            assert!(one == other, "{}: {nth} is another", show.name);
        }
    }
}

#[test]
fn a_final_frame_drawn_twice_is_the_same_to_the_last_byte() {
    let tracer = match Tracer::open() {
        Ok(tracer) => tracer,
        Err(why) => {
            let required = std::env::var("LOOM_GPU").is_ok_and(|gpu| gpu == "required");
            let fine = matches!(why, TraceError::NoRays(_)) || !required;
            assert!(fine, "LOOM_GPU=required, but: {why}");
            eprintln!("ray test skipped: {why}");
            return;
        }
    };
    let show = Show::named("long-moving").unwrap();
    let run = Arc::new(show.run(Detail::LIVE).unwrap());
    let film = show.film(&run, SIZE, 0.0).unwrap();
    let mut gpu = gpu().unwrap();
    let mut props = Show::props(&mut gpu, &run, Finery::LIVE);
    let mut drawn = Vec::new();
    for _ in 0..2 {
        let two = Shutter {
            scenes: 2,
            ..Shutter::default()
        };
        film.open((&mut gpu, &mut props), 60..61, two, |gpu, mut frame| {
            let (light, missing) = painted(gpu, &mut frame, &tracer, (4, 0.2)).unwrap();
            assert!(missing.is_empty());
            let clean = light.clone().cleaned();
            assert!(clean.light.iter().flatten().all(|own| own.is_finite()));
            drawn.push([light, clean].map(|own| own.into_bytes().unwrap()));
            Ok::<(), GpuError>(())
        })
        .unwrap();
    }
    assert!(drawn[0] == drawn[1], "every byte is the same");
}
