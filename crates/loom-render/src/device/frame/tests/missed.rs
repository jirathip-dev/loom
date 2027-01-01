use glam::Vec2;
use wgpu::CurrentSurfaceTexture::{self as Answer, Lost, Occluded, Outdated, Timeout, Validation};

use super::{Stage, staged, triangles};
use crate::recipe::{image, write};
use crate::{
    DefaultModules, Device, FRAMES_IN_FLIGHT, Frame, FrameStats, GpuError, Module, SmoothEdges,
    Visibility,
};

type Told = fn() -> Answer;
const NONE: [Told; 4] = [|| Timeout, || Occluded, || Outdated, || Lost];
const FAILED: Told = || Validation;

fn drawing() -> Option<Stage> {
    match Device::offscreen((64, 32)) {
        Err(why) if std::env::var("LOOM_GPU").as_deref() != Ok("required") => {
            eprintln!("GPU test skipped: {why}");
            None
        }
        opened => Some(staged(opened.unwrap())),
    }
}

fn miss(stage: &mut Stage, told: Told) -> Result<(), GpuError> {
    stage.device.answers.push_back(told());
    let mut scene = stage.scene();
    let seen = vec![Visibility::SEEN; 64 * 64];
    let mask = Visibility::new(seen, (64, 64), Vec2::ZERO, Vec2::ONE);
    scene.visibility(mask.unwrap());
    let frame = stage.device.frame(&scene);
    frame.map(|frame| assert!(frame.is_none(), "there was no picture"))
}

#[test]
fn bug_378_what_waits_to_be_sent_stays_level_however_often_there_is_no_picture() {
    let Some(mut stage) = drawing() else { return };
    let texels = vec![7; 4 * 256 * 256];
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let streamed = image(stage.device.wgpu(), "streamed", format, (256, 256));
    for told in NONE {
        let mut most = 0;
        for turn in 0..100 {
            write(stage.device.queue(), &streamed, &texels);
            let mesh = triangles(&mut stage.device, 9);
            miss(&mut stage, told).unwrap();
            stage.device.free(mesh);
            let Some(report) = stage.device.wgpu().generate_allocator_report() else {
                return eprintln!("GPU test skipped: this backend does not tell its memory");
            };
            let held = report.total_allocated_bytes;
            if turn < 10 {
                most = most.max(held + 1_000_000);
            }
            assert!(held < most, "{:?} {turn}: {held} of {most}", told());
        }
    }
}

#[test]
fn bug_378_each_way_to_get_no_picture_is_counted_and_sends_what_was_written() {
    let mut stage = super::stage();
    for told in NONE.into_iter().chain([FAILED]) {
        for turn in 1..20 {
            let last = |stage: &Stage| format!("{:?}", stage.device.in_flight.back());
            let before = last(&stage);
            let fails = matches!(told(), Validation);
            assert_eq!(miss(&mut stage, told).is_err(), fails, "{:?}", told());
            assert_ne!(last(&stage), before, "{:?} {turn}", told());
            assert!(stage.device.in_flight.len() <= FRAMES_IN_FLIGHT);
            assert_eq!(stage.device.missed(), turn, "{:?}", told());
        }
        let scene = stage.scene();
        assert!(stage.device.frame(&scene).unwrap().is_some());
        assert_eq!(stage.device.missed(), 0, "a picture after {:?}", told());
    }
}

#[test]
fn a_frame_after_many_without_a_picture_is_the_same_to_the_last_bit() {
    type Submit = fn(Frame<'_>) -> Result<FrameStats, GpuError>;
    let submits: [Submit; 2] = [|frame| frame.submit(), |frame| frame.submit_ahead()];
    let drawn = |submit: Submit, smooth: bool, in_turn: bool, misses: [usize; 4]| {
        let mut stage = drawing()?;
        let mut modules = DefaultModules::new(&mut stage.device);
        stage.device.shadows_in_turn(in_turn);
        stage.edges = smooth.then(SmoothEdges::default);
        Some([(2, 0), (3, 1), (4, 2), (5, 3)].map(|(count, nth)| {
            stage.meshes[0] = triangles(&mut stage.device, count);
            for told in NONE.iter().cycle().take(misses[nth]) {
                miss(&mut stage, *told).unwrap();
            }
            let scene = stage.scene();
            let mut frame = stage.device.frame(&scene).unwrap().unwrap();
            modules.record(&mut frame);
            submit(frame).unwrap();
            stage.device.pixels().unwrap()
        }))
    };
    for (smooth, in_turn) in [(false, false), (true, false), (true, true)] {
        for submit in submits {
            let [want, got] = [[0; 4], [2, 1, 9, 0]].map(|n| drawn(submit, smooth, in_turn, n));
            let Some(want) = want else { return };
            let shown = want[0].as_chunks::<4>().0;
            assert!(shown.iter().any(|texel| *texel != shown[0]), "it is empty");
            assert!(got == Some(want), "they differ: {smooth}, {in_turn}");
        }
    }
}
