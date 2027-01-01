use super::{Content, Frame, Last, Span};
use crate::clock::Instant;
use crate::device::Device;
use crate::device::figures::Coated;
use crate::device::moves::Stood;
use crate::recipe::failed;
use crate::{FrameStats, GpuError, milliseconds};

/// The most frames the GPU may still be drawing when `Frame::submit_ahead` returns, its own among them.
pub const FRAMES_IN_FLIGHT: usize = 2;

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

    pub(in crate::device) fn send(&mut self) -> Result<(), GpuError> {
        let sent = self.queue.submit([]);
        self.in_flight.push_back(sent);
        self.catch_up(FRAMES_IN_FLIGHT)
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

    fn leave(mut self, unfinished: usize) -> Result<FrameStats, GpuError> {
        let device = self.device;
        if let Some(clock) = &device.clock {
            clock.close(&mut self.encoder, self.timed.len());
        }
        let submitted = Instant::now();
        let index = device.queue.submit([self.encoder.finish()]);
        if let Some((frame, _)) = self.shown {
            device.queue.present(frame);
        }
        device.in_flight.push_back(index);
        let timed = device.clock.is_some();
        device.catch_up(if timed { 0 } else { unfinished })?;
        let done = Instant::now();
        if let Some(clock) = &device.clock {
            device.times = clock.times(&device.wgpu, &self.timed)?;
        }
        device.skinning.submitted(self.smooth);
        device.targets.submitted(&self.wrote);
        device.turns.submitted(self.sun);
        let Content { stood, .. } = self.content;
        let Stood { draws, coats, .. } = &stood;
        let triangles = |span: &Span| {
            let mesh = device.uploaded(span.mesh)?;
            Some((mesh.count / 3).saturating_mul(span.instances.end - span.instances.start))
        };
        let stats = FrameStats {
            cpu_ms: milliseconds(submitted.duration_since(self.start)),
            gpu_ms: milliseconds(done.duration_since(submitted)),
            draws: u32::try_from(draws.len() + coats.len()).unwrap_or(u32::MAX),
            triangles: draws
                .iter()
                .filter_map(triangles)
                .chain(coats.iter().map(Coated::triangles))
                .fold(0, u32::saturating_add),
        };
        device.last = Last {
            recorded: self.log,
            past: Some(self.steady),
            smooth: self.smooth,
            phase: self.phase,
            kept: self.kept,
            stood,
        };
        Ok(stats)
    }
}
