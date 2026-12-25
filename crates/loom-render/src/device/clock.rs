use super::Device;
use crate::GpuError;
use crate::recipe::{CAN_WAIT, readback};
use std::time::Duration;

const PASSES: u32 = 64;
const STAMP: u64 = 8;

pub(super) struct Clock {
    set: wgpu::QuerySet,
    kept: wgpu::Buffer,
    read: wgpu::Buffer,
    period: f32,
}

impl Clock {
    fn new(gpu: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let size = u64::from(PASSES) * 2 * STAMP;
        let buffer = |label, usage| {
            gpu.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage: usage | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let kept = wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC;
        Self {
            set: gpu.create_query_set(&wgpu::QuerySetDescriptor {
                label: Some("clock"),
                ty: wgpu::QueryType::Timestamp,
                count: PASSES * 2,
            }),
            kept: buffer("clock", kept),
            read: buffer("clock read", wgpu::BufferUsages::MAP_READ),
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

    pub(super) fn close(&self, encoder: &mut wgpu::CommandEncoder, passes: usize) {
        let count = u32::try_from(passes).unwrap_or(PASSES).min(PASSES) * 2;
        if count > 0 {
            encoder.resolve_query_set(&self.set, 0..count, &self.kept, 0);
            let size = u64::from(count) * STAMP;
            encoder.copy_buffer_to_buffer(&self.kept, 0, &self.read, 0, size);
        }
    }

    pub(super) fn times(
        &self,
        gpu: &wgpu::Device,
        passes: &[&'static str],
    ) -> Result<Vec<PassTime>, GpuError> {
        let stamps = readback::<u64>(gpu, &self.read)?;
        self.read.unmap();
        let (pairs, _) = stamps.as_chunks::<2>();
        let mut done = 0;
        let times = passes.iter().zip(pairs).map(|(&pass, &[from, to])| {
            let ticks = to.saturating_sub(from.max(done));
            done = done.max(to);
            let ms = Duration::from_nanos(ticks).as_secs_f32() * 1.0e3 * self.period;
            PassTime { pass, ms }
        });
        Ok(times.collect())
    }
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
