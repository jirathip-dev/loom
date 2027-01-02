use crate::tracer;
use crate::yard::{self, GALE, SIZE, Set, Yard};
use loom_film::{Film, Shutter};
use loom_render::{Exposed, Gpu, GpuError, Settings};
use loom_trace::{Body, Frame, Missing, Painted, Painter, Reel};
use std::collections::BTreeSet;
use std::ops::Range;

const SAMPLES: u32 = 96;
const BLOCK: usize = 8;

pub struct Taken {
    pub reel: Reel,
    pub frames: Vec<Frame>,
    pub ends: Vec<(loom_film::Moment, f32, Settings)>,
}

pub fn exposed(film: &Painted) -> Exposed<'_> {
    Exposed {
        size: SIZE,
        light: &film.light,
        front: &film.front,
        sky: &film.open,
    }
}

fn taken(gpu: &mut Gpu, set: Set, which: Range<u32>, samples: u32) -> Taken {
    taken_of(gpu, &yard::film(set), which, (samples, 4))
}

pub fn taken_of(
    gpu: &mut Gpu,
    film: &Film<Yard>,
    which: Range<u32>,
    (samples, scenes): (u32, u16),
) -> Taken {
    let mut yard = Yard::new(gpu);
    let (mut reel, mut frames, mut ends) = (Reel::default(), Vec::new(), Vec::new());
    let shutter = Shutter {
        scenes,
        ..Shutter::default()
    };
    let done = film.open((gpu, &mut yard), which, shutter, |gpu, mut frame| {
        let own = (frame.moment.frame, samples);
        let seen = frame.scenes(gpu, |gpu, scene| reel.moment(gpu, scene))?;
        frames.push(reel.frame(gpu, seen, own));
        ends.push((frame.moment, frame.stops, frame.settings));
        Ok::<(), GpuError>(())
    });
    done.unwrap();
    Taken { reel, frames, ends }
}

fn gpu() -> Option<Gpu> {
    let must = std::env::var("LOOM_GPU").is_ok_and(|gpu| gpu == "required");
    let opened = Gpu::offscreen(SIZE);
    assert!(opened.is_ok() || !must, "LOOM_GPU=required, but no GPU");
    opened.ok()
}

fn blocks(pixels: &[u8]) -> Vec<[f32; 3]> {
    let wide = usize::try_from(SIZE.0).unwrap() / BLOCK;
    let tall = usize::try_from(SIZE.1).unwrap() / BLOCK;
    let mut sums = vec![[0.0; 3]; wide * tall];
    for (n, pixel) in pixels.chunks(4).enumerate() {
        let (x, y) = (n % (wide * BLOCK), n / (wide * BLOCK));
        for (sum, own) in sums[y / BLOCK * wide + x / BLOCK].iter_mut().zip(pixel) {
            *sum += f32::from(*own) / 64.0;
        }
    }
    sums
}

fn pair(set: Set, number: u32) -> Option<[Vec<[f32; 3]>; 2]> {
    pair_of(&yard::film(set), number)
}

fn pair_of(film: &Film<Yard>, number: u32) -> Option<[Vec<[f32; 3]>; 2]> {
    let tracer = tracer()?;
    let mut gpu = Gpu::offscreen(SIZE).unwrap();
    let mut yard = Yard::new(&mut gpu);
    let mut drafts = film.pictures(&mut gpu, &mut yard);
    let draft = drafts.nth(usize::try_from(number).unwrap());
    let draft = blocks(&draft.unwrap().unwrap());
    drop(drafts);
    let own = taken_of(&mut gpu, film, number..number + 1, (SAMPLES, 4));
    assert_eq!(own.reel.missing, BTreeSet::new());
    let painter = Painter::new(tracer, own.reel.world).unwrap();
    let light = painter.paint(&own.frames[0]).unwrap();
    let light = exposed(&light);
    let (moment, stops, settings) = &own.ends[0];
    let end = (*moment, *stops, settings);
    let pixels = film.finished(&mut gpu, end, light).unwrap();
    Some([draft, blocks(&pixels)])
}

fn far(a: &[[f32; 3]], b: &[[f32; 3]]) -> (f32, f32) {
    let far = a.as_flattened().iter().zip(b.as_flattened());
    let far: Vec<f32> = far.map(|(a, b)| (a - b).abs()).collect();
    let many: f32 = far.iter().map(|_| 1.0).sum();
    let mean = far.iter().sum::<f32>() / many;
    (mean, far.into_iter().fold(0.0, f32::max))
}

fn agrees(set: Set, number: u32, most: (f32, f32), what: &str) {
    agrees_of(&yard::film(set), number, most, what);
}

fn agrees_of(film: &Film<Yard>, number: u32, (mean, most): (f32, f32), what: &str) {
    let Some([draft, last]) = pair_of(film, number) else {
        return;
    };
    let (own_mean, own_most) = far(&draft, &last);
    eprintln!("{what}: {own_mean:.1} on average, {own_most:.1} at most");
    assert!(own_mean <= mean, "{what}: {own_mean} of 255 on average");
    assert!(own_most <= most, "{what}: {own_most} of 255 in one block");
}

#[test]
fn a_shot_looks_as_its_draft_does() {
    agrees(yard::things, 9, (5.0, 35.0), "things");
}

#[test]
fn wool_has_the_colour_of_its_draft() {
    agrees(yard::woolly, 3, (4.0, 25.0), "wool");
    agrees(yard::furry, 3, (16.0, 65.0), "fur");
    agrees(yard::dim_wool, 3, (20.0, 85.0), "wool of a dim texture");
}

#[test]
fn a_coat_keeps_the_colour_of_its_tips() {
    let Some(mut gpu) = gpu() else { return };
    let own = taken(&mut gpu, yard::furry, 0..1, 1);
    let [coat] = &own.reel.world.strands[..] else {
        panic!("a coat that holds still is the world's");
    };
    let tip = coat.look.tip;
    let off = tip.into_iter().zip([0.3, 1.9, 1.9]);
    assert!(
        off.map(|(got, own)| (got - own).abs()).sum::<f32>() < 0.02,
        "{tip:?}"
    );
}

#[test]
fn a_moving_thing_is_where_its_draft_has_it() {
    let Some([_, last]) = pair(yard::things, 9) else {
        return;
    };
    let Some([other, _]) = pair(yard::things, 15) else {
        return;
    };
    assert!(far(&other, &last).1 > 60.0, "another time looks different");
}

#[test]
fn water_and_misty_air_look_as_in_the_draft() {
    agrees(yard::pond, 3, (5.0, 35.0), "a pond");
    agrees(yard::misty, 3, (5.0, 35.0), "misty air");
}

#[test]
fn a_mark_on_a_pond_in_a_gale_looks_as_in_the_draft() {
    agrees(yard::marked_pond, 3, (5.0, 35.0), "a marked pond");
    let Some(mut gpu) = gpu() else { return };
    let own = taken(&mut gpu, yard::marked_pond, 3..4, 1);
    let moments = &own.frames[0].moments;
    assert!(moments.iter().all(|moment| moment.studio.wind == GALE));
}

fn reddened(plain: Set, marked: Set) -> Option<[Vec<f32>; 2]> {
    let (plain, marked) = (pair(plain, 3)?, pair(marked, 3)?);
    let red = |[r, g, _]: &[f32; 3]| r - g;
    Some([0, 1].map(|of: usize| {
        let pairs = marked[of].iter().zip(&plain[of]);
        pairs.map(|(own, other)| red(own) - red(other)).collect()
    }))
}

#[test]
fn a_mark_on_fibres_alone_colours_them_as_in_the_draft() {
    agrees(yard::marked_fur, 3, (16.0, 65.0), "marked fur");
    let sets: [(Set, _, _); 2] = [
        (yard::marked_wool, "wool", 30.0),
        (yard::wool_marked_from_above, "wool from above", 40.0),
    ];
    for (marked, what, most) in sets {
        let Some([draft, last]) = reddened(yard::close_wool, marked) else {
            return;
        };
        let [wanted, got] = [&draft, &last].map(|of| of.iter().sum::<f32>());
        let far = draft.iter().zip(&last).map(|(a, b)| (a - b).abs());
        let far = far.fold(0.0, f32::max);
        eprintln!("a mark on {what}: {got:.0} of {wanted:.0}, {far:.1} at most");
        assert!(wanted > 500.0, "{what}: the draft shows {wanted}");
        let off = (got / wanted - 1.0).abs();
        assert!(off < 0.2, "{what}: {got}, not {wanted}");
        assert!(far < most, "{what}: {far} of 255 in one block");
    }
}

#[test]
fn bands_on_a_bent_mesh_stay_where_its_draft_has_them() {
    for number in [0, 10, 20] {
        agrees(yard::banded, number, (5.0, 35.0), "bands");
    }
}

#[test]
fn a_parallel_camera_sees_what_its_draft_does() {
    agrees(yard::plan, 3, (5.0, 35.0), "a parallel camera");
}

#[test]
fn a_pane_beside_a_parallel_camera_has_the_edge_of_its_draft() {
    agrees(yard::rimmed, 3, (3.0, 25.0), "an edge");
    let Some([_, last]) = pair(yard::rimmed, 3) else {
        return;
    };
    let [middle, corner] = [last[4 * 12 + 6], last[0]].map(|[r, ..]| r);
    assert!(middle < 30.0 && corner > 150.0, "{middle} and {corner}");
}

#[test]
fn a_reel_takes_the_scenes_of_one_gpu() {
    let (Some(mut first), Some(mut second)) = (gpu(), gpu()) else {
        return;
    };
    let (one, ids) = yard::painted(&mut first, [200, 0, 0, 255]);
    let (other, same_ids) = yard::painted(&mut second, [0, 200, 0, 255]);
    assert_eq!(ids, same_ids, "the ids of two GPUs collide");
    let mut reel = Reel::default();
    let before = reel.moment(&mut first, &one).unwrap();
    let seen = reel.world.clone();
    assert_eq!(reel.moment(&mut second, &other), Err(GpuError::OtherGpu));
    assert_eq!(reel.world, seen, "nothing of the other GPU is taken");
    assert_eq!(reel.moment(&mut first, &one).unwrap().things, before.things);
    let mut own = Reel::default();
    own.moment(&mut second, &other).unwrap();
    assert_ne!(own.world.pictures, seen.pictures);
}

#[test]
fn a_shot_that_replaces_its_mesh_looks_as_its_draft_does() {
    agrees_of(&yard::remeshed(), 5, (5.0, 35.0), "a replaced mesh");
}

#[test]
fn a_coat_that_moves_is_not_kept_for_the_whole_film() {
    let Some(mut gpu) = gpu() else { return };
    for scenes in [1, 2] {
        let film = yard::film(yard::woolly);
        let own = taken_of(&mut gpu, &film, 0..6, (1, scenes));
        assert_eq!(own.reel.world.strands.len(), 0, "{scenes} scenes a frame");
        let things = own.frames.iter().flat_map(|frame| &frame.moments);
        let things = things.flat_map(|moment| &moment.things);
        let grown = things.filter(|thing| matches!(thing.body, Body::Grown(_)));
        assert_eq!(grown.count(), 6 * usize::from(scenes));
    }
}

#[test]
fn light_that_covers_nothing_shows_before_an_empty_sky_as_in_the_draft() {
    let sets: [(Set, _); 5] = [
        (yard::veiled, "a pane"),
        (yard::smoke, "smoke"),
        (yard::sparks, "sparks"),
        (yard::ward, "a glow"),
        (yard::shafts, "sunlight in the air"),
    ];
    for (set, what) in sets {
        let Some([draft, last]) = pair(set, 3) else {
            return;
        };
        let (mean, most) = far(&draft, &last);
        eprintln!("{what}: {mean:.1} on average, {most:.1} at most");
        assert!(mean <= 3.0 && most <= 25.0, "{what}: {mean}, {most}");
        let bright = |own: &[[f32; 3]]| own.iter().filter(|[r, ..]| *r > 25.0).count();
        let (draft, last) = (bright(&draft), bright(&last));
        assert!(
            draft > 4 && last * 4 >= draft * 3,
            "{what}: {last} of {draft}"
        );
    }
}

#[test]
fn a_camera_far_from_the_middle_of_the_world_sees_what_its_draft_does() {
    agrees_of(&yard::far_off(), 3, (3.0, 35.0), "far off");
}

#[test]
fn the_lamps_that_throw_shadows_in_the_draft_do_and_no_others() {
    let mut last: Vec<Vec<[f32; 3]>> = Vec::new();
    for (count, what) in [(None, "none"), (Some(1), "one"), (Some(9), "all")] {
        let film = yard::lamplit(count);
        let what = format!("shadows of {what} of the lamps");
        agrees_of(&film, 3, (5.0, 35.0), &what);
        let Some([_, own]) = pair_of(&film, 3) else {
            return;
        };
        let apart = last.iter().all(|other| far(other, &own).1 > 20.0);
        assert!(apart, "{what} look like others");
        last.push(own);
    }
}

#[test]
fn a_thing_nearer_or_farther_than_the_camera_sees_is_in_neither_picture() {
    let Some([draft, last]) = pair(yard::too_near_and_too_far, 3) else {
        return;
    };
    for own in [&draft, &last] {
        let most = own.as_flattened().iter().copied().fold(0.0, f32::max);
        assert!(most < 2.0, "{most} of 255 in one block");
    }
}

#[test]
fn a_material_of_broken_numbers_looks_as_in_the_draft() {
    agrees(yard::broken, 3, (5.0, 35.0), "broken numbers");
}

#[test]
fn weather_lies_where_the_draft_has_it() {
    agrees(yard::wet, 3, (7.5, 35.0), "wet ground");
    agrees(yard::white, 3, (5.0, 35.0), "lying snow");
    agrees(yard::snowing, 3, (5.0, 35.0), "rain and snow");
}

#[test]
fn a_frame_of_a_shot_is_the_same_alone_and_in_a_range() {
    let Some(tracer) = tracer() else { return };
    let mut gpu = Gpu::offscreen(SIZE).unwrap();
    let mut drawn = |set: Set, which: Range<u32>| -> Vec<Painted> {
        let own = taken(&mut gpu, set, which, 8);
        let painter = Painter::new(tracer.clone(), own.reel.world).unwrap();
        let frames = own.frames.iter();
        frames.map(|frame| painter.paint(frame).unwrap()).collect()
    };
    for set in [yard::things, yard::woolly] {
        let range = drawn(set, 4..7);
        assert_eq!(drawn(set, 5..6), range[1..2], "the bytes of frame 5");
        assert_ne!(range[0].light, range[1].light, "the film moves");
    }
}

#[test]
fn what_a_frame_does_not_show_is_told() {
    let Some(mut gpu) = gpu() else { return };
    let own = taken(&mut gpu, yard::lacking, 0..1, 1);
    let told: Vec<_> = own.reel.missing.iter().copied().collect();
    let wanted = [
        Missing::Cutaway,
        Missing::Visibility,
        Missing::WrappedLight,
        Missing::TintedAmbient,
        Missing::Rim,
        Missing::WeatherOnFibres,
        Missing::MirrorStrength,
        Missing::LightInSkin,
        Missing::ShineAlongHair,
    ];
    assert_eq!(told, wanted);
    assert!(told.iter().all(|what| what.to_string().len() > 10));
    let mut reel = Reel::default();
    reel.moment(&mut gpu, &yard::stretched()).unwrap();
    assert_eq!(reel.missing, BTreeSet::from([Missing::StretchedView]));
    let (now, ..) = own.ends[0];
    let yard = Yard::new(&mut gpu);
    let odd = [
        Missing::PatternOnFibres,
        Missing::PatternOnFibres,
        Missing::GlowOnFibres,
        Missing::ShineOnFibres,
        Missing::ShineOnFibres,
    ];
    for (scene, what) in yard::odd_wools(&yard, now).iter().zip(odd) {
        let mut reel = Reel::default();
        reel.moment(&mut gpu, scene).unwrap();
        assert_eq!(reel.missing, BTreeSet::from([what]));
        assert!(what.to_string().len() > 10);
    }
    let plainest = yard::plainest(&mut gpu, &yard, now);
    for (scene, what) in plainest
        .iter()
        .zip([Missing::LightInSkin, Missing::ShineAlongHair])
    {
        let mut reel = Reel::default();
        reel.moment(&mut gpu, scene).unwrap();
        assert_eq!(reel.missing, BTreeSet::from([what]), "at no strength");
    }
    for scene in yard::skewed(now) {
        let mut reel = Reel::default();
        reel.moment(&mut gpu, &scene).unwrap();
        assert!(reel.missing.contains(&Missing::SkewedView));
    }
}
