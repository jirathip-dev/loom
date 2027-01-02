use crate::modules::{ran, two_draws};
use crate::stage::{self, SIZE, gpu, plush};
use loom_render::{FRAMES_IN_FLIGHT, Frame, FrameStats, Gpu, GpuError, Module, Scene, Vec3, wgpu};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

pub type Render = fn(&mut Gpu, &Scene) -> Result<FrameStats, GpuError>;
type Submit = fn(Frame<'_>) -> Result<FrameStats, GpuError>;

const LARGE: (u32, u32) = (1920, 1080);

fn passing(plush: &plush::Plush, frame: u8, size: (u32, u32)) -> Scene {
    let along = f32::from(frame) * 0.1;
    let (from, to) = (Vec3::new(along, 1.7, 5.0), Vec3::Y * 0.75);
    let tube = plush.tube(Vec3::Y * 0.42, along, true);
    let mut scene = plush.scene(from, to, size, [tube]);
    scene.look(stage::smooth());
    scene
}

#[test]
fn frames_drawn_ahead_are_the_frames_that_were_waited_for() {
    let run = |render: Render| {
        let mut gpu = stage::gpu(SIZE)?;
        let plush = plush::plush(&mut gpu);
        let drew: Vec<_> = (0..12)
            .map(|frame| {
                let stats = render(&mut gpu, &passing(&plush, frame, SIZE)).unwrap();
                (stats.draws, stats.triangles, ran(&gpu.device))
            })
            .collect();
        Some((drew, gpu.pixels().unwrap()))
    };
    let (Some(waited), Some(ahead)) = (run(Gpu::render), run(Gpu::render_ahead)) else {
        return;
    };
    assert_eq!(waited.0, ahead.0);
    stage::assert_alike(&waited.1, &ahead.1, "the last images");
}

fn counting(count: &Arc<AtomicUsize>) -> impl Fn() + Send + Sync + use<> {
    let count = Arc::clone(count);
    move || {
        count.fetch_add(1, Ordering::SeqCst);
    }
}

#[test]
fn the_gpu_is_never_more_than_the_bound_behind() {
    let Some(mut gpu) = gpu(LARGE) else { return };
    let plush = plush::plush(&mut gpu);
    let finished = Arc::new(AtomicUsize::new(0));
    let (mut behind, mut unwaited) = (false, false);
    for frame in 0..60 {
        gpu.render_ahead(&passing(&plush, frame, LARGE)).unwrap();
        let unfinished = usize::from(frame) + 1 - finished.load(Ordering::SeqCst);
        gpu.queue().on_submitted_work_done(counting(&finished));
        assert!(
            unfinished <= FRAMES_IN_FLIGHT,
            "{unfinished} after frame {frame}"
        );
        let waits = usize::from(frame) >= FRAMES_IN_FLIGHT;
        behind |= waits && unfinished == FRAMES_IN_FLIGHT;
        gpu.device.wgpu().poll(wgpu::PollType::Poll).unwrap();
        unwaited |= waits && finished.load(Ordering::SeqCst) <= usize::from(frame);
    }
    assert!(unwaited, "every frame was waited for");
    let draws_in_submit = gpu.device.wgpu().adapter_info().device_type == wgpu::DeviceType::Cpu;
    assert!(behind || draws_in_submit, "never the whole bound behind");
}

#[test]
fn a_waited_frame_is_finished_when_render_returns() {
    let Some(mut gpu) = gpu(LARGE) else { return };
    gpu.device.wgpu().on_uncaptured_error(Arc::new(|_| ()));
    let plush = plush::plush(&mut gpu);
    let finished = Arc::new(AtomicUsize::new(0));
    for frame in 0..20 {
        gpu.render_ahead(&passing(&plush, frame, LARGE)).unwrap();
        gpu.render(&passing(&plush, frame, LARGE)).unwrap();
        gpu.queue().on_submitted_work_done(counting(&finished));
        gpu.device.wgpu().poll(wgpu::PollType::Poll).unwrap();
        let waited = finished.load(Ordering::SeqCst);
        assert_eq!(waited, usize::from(frame) * 2 + 1, "frame {frame}");
        gpu.render_ahead(&passing(&plush, frame, LARGE)).unwrap();
        gpu.queue().on_submitted_work_done(counting(&finished));
        let scene = passing(&plush, frame, LARGE);
        let mut refused = gpu.device.frame(&scene).unwrap().unwrap();
        use_a_destroyed_buffer(&mut refused);
        refused.submit().unwrap();
        gpu.device.wgpu().poll(wgpu::PollType::Poll).unwrap();
        let waited = finished.load(Ordering::SeqCst);
        assert_eq!(waited, usize::from(frame) * 2 + 2, "a refused {frame}");
    }
}

fn use_a_destroyed_buffer(frame: &mut Frame<'_>) {
    let output = frame.output();
    let buffer = output.gpu.create_buffer(&wgpu::BufferDescriptor {
        label: Some("destroyed"),
        size: 4,
        usage: wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    output.encoder.clear_buffer(&buffer, 0, None);
    buffer.destroy();
}

#[test]
fn a_frame_wgpu_refuses_reaches_the_error_handler_alone() {
    let mut gpu = Gpu::recording(SIZE).unwrap();
    let refused = Arc::new(AtomicUsize::new(0));
    let count = counting(&refused);
    gpu.device
        .wgpu()
        .on_uncaptured_error(Arc::new(move |_| count()));
    let scene = two_draws(&mut gpu);
    let waited: Submit = |frame| frame.submit();
    let ahead: Submit = |frame| frame.submit_ahead();
    let mut reported = 0;
    let mut run = |submit: Submit, frames: usize, bad: bool| {
        for _ in 0..frames {
            let mut frame = gpu.device.frame(&scene).unwrap().unwrap();
            if bad {
                gpu.modules.record(&mut frame);
                use_a_destroyed_buffer(&mut frame);
                reported += 1;
            }
            let stats = submit(frame).unwrap();
            assert_eq!((stats.draws, stats.triangles), (2, 3));
            assert_eq!(gpu.device.recorded().is_empty(), !bad);
            assert_eq!(refused.load(Ordering::SeqCst), reported);
        }
    };
    run(waited, 1, true);
    run(ahead, 5, true);
    run(ahead, 3, false);
    run(waited, 1, true);
    run(ahead, 5, true);
    run(waited, 1, false);
}
