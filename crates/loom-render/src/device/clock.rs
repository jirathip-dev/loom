use super::Device;
use crate::recipe::{CAN_WAIT, buffer, readback};
use crate::{GpuError, milliseconds};
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use wgpu::BufferUsages;

const PASSES: u32 = 64;
const STAMP: u64 = 8;

pub(super) type Told = Arc<OnceLock<bool>>;

pub(super) struct Clock {
    set: wgpu::QuerySet,
    kept: wgpu::Buffer,
    read: wgpu::Buffer,
    period: f32,
}

impl Clock {
    fn new(gpu: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let size = u64::from(PASSES) * 2 * STAMP;
        let buffer =
            |label, usage: BufferUsages| buffer(gpu, label, size, usage | BufferUsages::COPY_DST);
        let kept = BufferUsages::QUERY_RESOLVE | BufferUsages::COPY_SRC;
        Self {
            set: gpu.create_query_set(&wgpu::QuerySetDescriptor {
                label: Some("clock"),
                ty: wgpu::QueryType::Timestamp,
                count: PASSES * 2,
            }),
            kept: buffer("clock", kept),
            read: buffer("clock read", BufferUsages::MAP_READ),
            period: queue.get_timestamp_period(),
        }
    }

    pub(super) fn stamps(&self, at: usize) -> Option<wgpu::RenderPassTimestampWrites<'_>> {
        let first = u32::try_from(at).ok().filter(|&at| at < PASSES)? * 2;
        Some(wgpu::RenderPassTimestampWrites {
            query_set: &self.set,
            beginning_of_pass_write_index: Some(first),
            end_of_pass_write_index: Some(first + 1),
        })
    }

    fn copy(&self, gpu: &wgpu::Device, queue: &wgpu::Queue, count: u32) {
        let mut encoder = gpu.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        encoder.resolve_query_set(&self.set, 0..count, &self.kept, 0);
        let size = u64::from(count) * STAMP;
        encoder.copy_buffer_to_buffer(&self.kept, 0, &self.read, 0, size);
        queue.submit([encoder.finish()]);
    }

    pub(super) fn times(
        &self,
        gpu: &wgpu::Device,
        queue: &wgpu::Queue,
        passes: &[&'static str],
    ) -> Result<Vec<PassTime>, GpuError> {
        let count = u32::try_from(passes.len()).unwrap_or(PASSES).min(PASSES) * 2;
        if count == 0 {
            return Ok(Vec::new());
        }
        self.copy(gpu, queue, count);
        let stamps = readback::<u64>(gpu, &self.read)?;
        self.read.unmap();
        let (pairs, _) = stamps.as_chunks::<2>();
        let mut done = 0;
        let times = passes.iter().zip(pairs).map(|(&pass, &[from, to])| {
            let ticks = to.saturating_sub(from.max(done));
            done = done.max(to);
            let ms = self.ms(ticks);
            PassTime { pass, ms }
        });
        Ok(times.collect())
    }

    fn ms(&self, ticks: u64) -> f32 {
        milliseconds(Duration::from_nanos(ticks)) * self.period
    }
}

pub(super) struct Stamps {
    clock: Clock,
    begun: bool,
    ends: u32,
}

impl Stamps {
    pub(super) fn new(gpu: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        Self {
            clock: Clock::new(gpu, queue),
            begun: false,
            ends: 0,
        }
    }

    pub(super) fn next(&mut self, shows: bool) -> Option<wgpu::RenderPassTimestampWrites<'_>> {
        let first = !std::mem::replace(&mut self.begun, true);
        let ends = shows && self.ends + 1 < PASSES * 2;
        self.ends += u32::from(ends);
        (first || ends).then_some(wgpu::RenderPassTimestampWrites {
            query_set: &self.clock.set,
            beginning_of_pass_write_index: first.then_some(0),
            end_of_pass_write_index: ends.then_some(self.ends),
        })
    }

    pub(super) fn told(&self) -> bool {
        self.ends > 0
    }

    pub(super) fn fetch(&self, gpu: &wgpu::Device, queue: &wgpu::Queue) -> Told {
        self.clock.copy(gpu, queue, self.ends + 1);
        let told = Told::default();
        let tell = Arc::clone(&told);
        let read = &self.clock.read;
        read.map_async(wgpu::MapMode::Read, .., move |mapped| {
            tell.get_or_init(|| mapped.is_ok());
        });
        told
    }

    pub(super) fn read(&mut self, done: &mut u64) -> Option<f32> {
        let ends = usize::try_from(std::mem::take(&mut self.ends)).unwrap_or(0);
        self.begun = false;
        let read = &self.clock.read;
        let ticks = read.get_mapped_range(..).ok().and_then(|stamps| {
            let stamps = bytemuck::cast_slice::<u8, u64>(&stamps);
            let (first, after) = stamps.split_first()?;
            spanned(*first, after.get(..ends)?, done)
        });
        read.unmap();
        ticks.map(|ticks| self.clock.ms(ticks))
    }
}

fn spanned(from: u64, ends: &[u64], done: &mut u64) -> Option<u64> {
    let to = ends.iter().copied().max()?;
    if from == 0 || to < from {
        return None;
    }
    let before = std::mem::replace(done, to);
    let own = if before > to { from } else { from.max(before) };
    Some(to - own)
}

/// The GPU time one render pass added to the frame: a tiled GPU overlaps passes, so each counts from when the one before it ended.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PassTime {
    pub pass: &'static str,
    pub ms: f32,
}

impl Device {
    /// Times every render pass from the next frame on, and says whether this GPU can; a page never can. Each frame then costs one more read back.
    pub fn time_passes(&mut self) -> bool {
        let able = self
            .wgpu
            .features()
            .contains(wgpu::Features::TIMESTAMP_QUERY);
        if able && CAN_WAIT && !self.recording && self.clock.is_none() {
            self.clock = Some(Clock::new(&self.wgpu, &self.queue));
        }
        self.clock.is_some()
    }

    /// The render passes of the last submitted frame and their times, in order; empty until `time_passes`.
    #[must_use]
    pub fn pass_times(&self) -> &[PassTime] {
        &self.times
    }
}

#[cfg(test)]
mod tests {
    use super::{Stamps, spanned};
    use crate::effects::tests::{drawing, scene};
    use crate::recipe::{buffer, readback};
    use crate::{Attach, Device, TargetSpec};
    use wgpu::BufferUsages;

    fn stamped(gpu: &mut Device) -> Vec<u64> {
        let to = gpu.target(TargetSpec::screen("stamped", wgpu::TextureFormat::R8Unorm));
        let set = gpu.wgpu.create_query_set(&wgpu::QuerySetDescriptor {
            label: None,
            ty: wgpu::QueryType::Timestamp,
            count: 4,
        });
        let mut frame = gpu.frame(&scene()).unwrap().unwrap();
        drop(frame.pass("before", Some(Attach::clear(to)), None));
        frame.stamp_next(&set, [Some(1), Some(2)]);
        drop(frame.pass("stamped", Some(Attach::clear(to)), None));
        drop(frame.pass("after", Some(Attach::clear(to)), None));
        frame.submit().unwrap();
        let kept = BufferUsages::QUERY_RESOLVE | BufferUsages::COPY_SRC;
        let kept = buffer(&gpu.wgpu, "kept", 32, kept);
        let read = BufferUsages::MAP_READ | BufferUsages::COPY_DST;
        let read = buffer(&gpu.wgpu, "read", 32, read);
        let mut encoder = gpu
            .wgpu
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        encoder.resolve_query_set(&set, 0..4, &kept, 0);
        encoder.copy_buffer_to_buffer(&kept, 0, &read, 0, 32);
        gpu.queue.submit([encoder.finish()]);
        readback(&gpu.wgpu, &read).unwrap()
    }

    #[test]
    fn a_pass_stamps_for_a_module_that_asked_and_for_none_while_the_device_times_it() {
        let Some(mut gpu) = drawing((8, 8)) else {
            return;
        };
        if !gpu
            .wgpu
            .features()
            .contains(wgpu::Features::TIMESTAMP_QUERY)
        {
            return;
        }
        let stamps = stamped(&mut gpu);
        assert!(0 < stamps[1] && stamps[1] <= stamps[2], "{stamps:?}");
        assert_eq!([stamps[0], stamps[3]], [0; 2]);
        assert!(gpu.time_passes());
        assert_eq!(stamped(&mut gpu), [0; 4]);
        assert!(gpu.pass_times().iter().any(|own| own.pass == "stamped"));
    }

    #[test]
    fn a_frame_takes_from_its_first_pass_to_its_last_but_not_what_the_one_before_took() {
        let mut done = 0;
        for (from, ends, want, ended) in [
            (100, &[140, 180][..], Some(80), 180),
            (150, &[260], Some(80), 260),
            (300, &[350, 0], Some(50), 350),
            (0, &[400], None, 350),
            (400, &[390], None, 350),
            (400, &[], None, 350),
            (40, &[70], Some(30), 70),
            (60, &[90], Some(20), 90),
        ] {
            assert_eq!(spanned(from, ends, &mut done), want, "{from} {ends:?}");
            assert_eq!(done, ended, "{from} {ends:?}");
        }
    }

    #[test]
    fn the_first_pass_stamps_its_beginning_and_each_into_the_output_its_end() {
        let Some(mut gpu) = drawing((8, 8)) else {
            return;
        };
        if !gpu.time_passes() {
            return;
        }
        let mut stamps = Stamps::new(&gpu.wgpu, &gpu.queue);
        let mut next = |shows| {
            let of = stamps.next(shows)?;
            Some([of.beginning_of_pass_write_index, of.end_of_pass_write_index])
        };
        assert_eq!([false; 2].map(&mut next), [Some([Some(0), None]), None]);
        assert_eq!(next(true), Some([None, Some(1)]));
        assert_eq!(next(true), Some([None, Some(2)]));
    }
}
