use super::seen::{Set, astray};
use super::stage::{self, SMALL};
use crate::{Effects, Live, Quality, Rays};
use loom_render::wgpu::Features;
use loom_render::{Gpu, Look, Mat4, Scene, SmoothEdges, Vec3};

fn busy(set: &Set, edges: bool, step: f32) -> Scene {
    let mut scene = set.blocks(&[stage::at(Vec3::new(step - 1.0, 0.5, 0.0))]);
    let place = Mat4::from_translation(Vec3::new(1.0, 0.7, 0.5));
    scene.figure(set.plush.figure(place, step, true));
    scene.look(Look {
        edges: edges.then(SmoothEdges::default),
        ..Look::default()
    });
    scene
}

fn off_is_a_gpu(edges: bool, turn_off: impl Fn(&mut Live)) {
    let (Some(live), Some(plain)) = (stage::traced(SMALL), stage::opened(SMALL, Rays::Off)) else {
        return;
    };
    let (mut set, mut plain) = (Set::of(live), Set::of(plain));
    for round in 0..2 {
        turn_off(&mut set.live);
        for frame in 0_u8..3 {
            let scene = busy(&set, edges, f32::from(frame) * 0.2);
            let (own, usual) = (set.live.render(&scene), plain.live.gpu.render(&scene));
            let (own, usual) = (own.unwrap(), usual.unwrap());
            assert_eq!((own.draws, own.triangles), (usual.draws, usual.triangles));
            assert_eq!(set.passes(), plain.passes(), "round {round}, frame {frame}");
            let same = set.live.pixels().unwrap() == plain.live.pixels().unwrap();
            assert!(same, "round {round}, frame {frame}: not the same picture");
            assert_eq!(set.live.rays.times(), None);
        }
        let world = set.live.rays.world();
        assert_eq!((world.meshes().count(), world.stood().is_none()), (0, true));
        set.live.rays.set_quality(Quality::High);
        set.live.rays.effects = Effects::default();
        for _ in 0..3 {
            set.live.render(&busy(&set, edges, 0.3)).unwrap();
        }
        assert!(!set.reads_the_map());
        assert!(set.live.rays.world().meshes().count() > 0);
        set.live.cut();
        plain.live.cut();
    }
}

#[test]
fn off_is_the_frame_of_a_gpu_to_the_last_bit_before_the_rays_and_after_them() {
    off_is_a_gpu(false, |live| {
        assert_eq!(live.rays.set_quality(Quality::Off), Quality::Off);
    });
}

#[test]
fn off_is_the_frame_of_a_gpu_under_smooth_edges_too() {
    off_is_a_gpu(true, |live| {
        live.rays.set_quality(Quality::Off);
    });
}

#[test]
fn an_effect_that_is_off_alone_is_drawn_as_without_rays() {
    off_is_a_gpu(false, |live| live.rays.effects.shadows = false);
}

#[test]
fn a_device_without_rays_stays_off_whatever_is_set() {
    let mut live = Live::new(loom_render::Device::recording(SMALL).unwrap());
    assert!(!live.rays.able() && live.rays.targets().is_none());
    for quality in Quality::ALL {
        assert_eq!(live.rays.set_quality(quality), Quality::Off);
        assert_eq!(live.rays.quality(), Quality::Off);
    }
    assert_eq!((live.rays.times(), live.rays.searched()), (None, 0));
}

#[test]
fn a_gpu_that_the_game_opened_itself_is_traced_as_well() {
    let Some(mut set) = Set::traced() else {
        return;
    };
    let scene = set.blocks(&[stage::at(Vec3::Y * 0.5)]);
    let whole = set.shot(&scene);
    let Live { gpu, rays } = set.live;
    drop(rays);
    let mut gpu: Gpu = gpu;
    let mut rays = crate::Traced::new(&mut gpu);
    for _ in 0..4 {
        rays.render(&mut gpu, &scene).unwrap();
    }
    let (size, far) = astray(&whole, &gpu.pixels().unwrap());
    assert!(size > 100 && far == 0, "{far} of {size}");
}

fn bright(image: &[u8]) -> impl Iterator<Item = u32> {
    image.chunks(4).map(|pixel| u32::from(pixel[1]))
}

#[test]
fn each_step_draws_the_shadow_and_a_higher_one_is_nearer_to_the_truth() {
    let Some(mut set) = Set::traced() else {
        return;
    };
    set.cast().soft = 0.08;
    let scene = set.blocks(&[stage::at(Vec3::Y * 1.2)]);
    set.live.rays.set_quality(Quality::High);
    set.shot(&scene);
    let mut truth = vec![0; 320 * 180];
    for _ in 0..32 {
        set.live.render(&scene).unwrap();
        let image = set.live.pixels().unwrap();
        truth
            .iter_mut()
            .zip(bright(&image))
            .for_each(|(all, own)| *all += own);
    }
    let off = [Quality::Low, Quality::Medium, Quality::High].map(|quality| {
        set.live.rays.set_quality(quality);
        set.live.cut();
        let image = set.shot(&scene);
        assert!(!set.reads_the_map(), "{quality:?}");
        let shaded = bright(&image).filter(|own| *own < 140).count();
        assert!(shaded > 500, "{quality:?}: {shaded}");
        let off = bright(&image).zip(&truth);
        off.map(|(own, all)| (own * 32).abs_diff(*all).pow(2) / 1024)
            .sum::<u32>()
    });
    assert!(off[0] > off[1] && off[1] > off[2], "{off:?}");
}

fn stamps_passes_alone() -> Option<Set> {
    stage::traced_by_passes(SMALL).map(Set::of).filter(stamps)
}

fn stamps(set: &Set) -> bool {
    let stamps = set.live.wgpu().features();
    let stamps = stamps.contains(Features::TIMESTAMP_QUERY);
    if !stamps {
        eprintln!("ray test skipped: no stamps");
    }
    stamps
}

fn each_stage_tells(mut set: Set) {
    assert_eq!(set.live.rays.times(), None, "nothing is drawn yet");
    let scene = busy(&set, false, 0.2);
    set.shot(&scene);
    let times = set.live.rays.times().unwrap();
    let all = [
        times.scene,
        times.search,
        times.rays,
        times.cleanup,
        times.shapes,
    ];
    assert!(
        all.iter().all(|one| one.is_finite() && *one > 0.0),
        "{times:?}"
    );
    set.live.rays.set_quality(Quality::Off);
    set.live.render(&scene).unwrap();
    assert_eq!(set.live.rays.times(), None, "nothing is traced any more");
}

#[test]
fn each_stage_tells_its_time_a_frame_or_two_later() {
    if let Some(set) = Set::traced().filter(stamps) {
        each_stage_tells(set);
    }
}

#[test]
fn each_stage_tells_its_time_where_the_gpu_stamps_passes_alone() {
    if let Some(set) = stamps_passes_alone() {
        each_stage_tells(set);
    }
}

#[test]
fn a_still_scene_builds_no_shape_and_its_times_go_on() {
    let Some(mut set) = stamps_passes_alone() else {
        return;
    };
    let scene = set.blocks(&[stage::at(Vec3::Y * 0.5)]);
    for _ in 0..3 {
        set.shot(&scene);
        let times = set.live.rays.times().unwrap();
        assert!(times.scene > 0.0 && times.rays > 0.0, "{times:?}");
        assert!(times.shapes == 0.0, "{times:?}");
    }
}

#[test]
fn a_frame_whose_passes_stamp_for_the_device_has_no_times_and_not_those_of_an_older_one() {
    let Some(mut set) = stamps_passes_alone() else {
        return;
    };
    let scene = busy(&set, false, 0.2);
    set.shot(&scene);
    assert!(set.live.rays.times().is_some());
    assert!(set.live.time_passes());
    set.shot(&scene);
    assert_eq!(set.live.rays.times(), None);
    let passes = set.live.pass_times().iter();
    assert_eq!(passes.filter(|own| own.pass == "sun").count(), 1);
}

#[test]
fn a_game_that_never_asks_for_the_times_piles_up_no_frame() {
    for open in [stage::traced, stage::traced_by_passes] {
        let Some(mut set) = open(SMALL).map(Set::of).filter(stamps) else {
            return;
        };
        let scene = busy(&set, false, 0.2);
        for _ in 0..5 {
            set.shot(&scene);
            let unread = set.live.rays.stages().unread();
            assert!((1..4).contains(&unread), "{unread}");
        }
    }
}
