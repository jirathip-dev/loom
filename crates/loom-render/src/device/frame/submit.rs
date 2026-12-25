use super::{Content, Frame, Span};
use crate::clock::Instant;
use crate::device::Device;
use crate::device::figures::Coated;
use crate::recipe::failed;
use crate::{FrameStats, GpuError};
use std::ops::Range;

/// The most frames the GPU may still be drawing when `Frame::submit_ahead` returns, its own among them.
pub const FRAMES_IN_FLIGHT: usize = 2;

fn ms(range: Range<Instant>) -> f32 {
    range.end.duration_since(range.start).as_secs_f32() * 1000.0
}

impl Device {
    fn catch_up(&mut self, unfinished: usize) -> Result<(), GpuError> {
        let done = self.in_flight.len().saturating_sub(unfinished);
        let Some(last) = self.in_flight.drain(..done).next_back() else {
            return Ok(());
        };
        let waited = self.wgpu.poll(wgpu::PollType::Wait {
            submission_index: (unfinished > 0).then_some(last),
            timeout: None,
        });
        match waited {
            Ok(_) | Err(wgpu::PollError::WrongSubmissionIndex(..)) => Ok(()),
            Err(why) => Err(failed(why)),
        }
    }
}

impl Frame<'_> {
    /// Submits the frame, presents it on a window and waits for the GPU to finish it.
    pub fn submit(self) -> Result<FrameStats, GpuError> {
        self.leave(0)
    }

    /// `submit` without the wait for this frame: it waits only until at most `FRAMES_IN_FLIGHT` are unfinished, and `gpu_ms` is that wait.
    pub fn submit_ahead(self) -> Result<FrameStats, GpuError> {
        self.leave(FRAMES_IN_FLIGHT)
    }

    fn leave(self, unfinished: usize) -> Result<FrameStats, GpuError> {
        let device = self.device;
        let submitted = Instant::now();
        let index = device.queue.submit([self.encoder.finish()]);
        if let Some((frame, _)) = self.shown {
            device.queue.present(frame);
        }
        device.in_flight.push_back(index);
        device.catch_up(unfinished)?;
        device.recorded = self.log;
        device.past = self.steady;
        device.wrote = self.wrote;
        let Content { draws, coats, .. } = &self.content;
        let triangles = |span: &Span| {
            let mesh = device.uploaded(span.mesh)?;
            Some((mesh.count / 3).saturating_mul(span.instances.end - span.instances.start))
        };
        Ok(FrameStats {
            cpu_ms: ms(self.start..submitted),
            gpu_ms: ms(submitted..Instant::now()),
            draws: u32::try_from(draws.len() + coats.len()).unwrap_or(u32::MAX),
            triangles: draws
                .iter()
                .filter_map(triangles)
                .chain(coats.iter().map(Coated::triangles))
                .fold(0, u32::saturating_add),
        })
    }
}
