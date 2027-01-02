use super::{Content, Frame, Last, Span};
use crate::clock::Instant;
use crate::device::Device;
use crate::device::clock::Stamps;
use crate::device::figures::Coated;
use crate::device::meter::GpuTime;
use crate::device::moves::Stood;
use crate::device::picture::Picture;
use crate::recipe::{CAN_WAIT, failed};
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

    fn show(&mut self, encoder: &mut wgpu::CommandEncoder, on: &wgpu::TextureView) {
        let format = self.format(self.output);
        let new = || wgpu::util::TextureBlitter::new(&self.wgpu, format);
        let shower = self.shower.get_or_insert_with(new);
        shower.copy(&self.wgpu, encoder, self.targets.view(self.output), on);
    }

    fn show_again(&mut self, times: u32, unfinished: usize) -> Result<(), GpuError> {
        for _ in 0..times {
            let Some(Picture(Some((image, view)))) = self.acquired()? else {
                break;
            };
            let mut encoder = self
                .wgpu
                .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            self.show(&mut encoder, &view);
            let index = self.queue.submit([encoder.finish()]);
            self.queue.present(image);
            self.in_flight.pop_back();
            self.in_flight.push_back(index);
        }
        if times > 0 {
            self.catch_up(unfinished)?;
        }
        Ok(())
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

    fn close(&mut self) {
        if let Some((_, view)) = self.shown.as_ref().filter(|_| self.again > 0) {
            self.device.show(&mut self.encoder, view);
        }
    }

    fn leave(mut self, unfinished: usize) -> Result<FrameStats, GpuError> {
        self.close();
        let device = self.device;
        let submitted = Instant::now();
        let index = device.queue.submit([self.encoder.finish()]);
        let sent = Instant::now();
        if let Some((frame, _)) = self.shown {
            device.queue.present(frame);
        }
        device.in_flight.push_back(index);
        let stamps = self.stamps.filter(Stamps::told);
        let asked = stamps.map(|stamps| GpuTime::ask(stamps, &device.queue));
        let timed = device.clock.is_some();
        let unfinished = if timed { 0 } else { unfinished };
        device.catch_up(unfinished)?;
        let done = Instant::now();
        if let Some(clock) = &device.clock {
            device.times = clock.times(&device.wgpu, &device.queue, &self.timed)?;
        }
        device.skinning.submitted(self.follows);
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
            follows: self.follows,
            phase: self.phase,
            kept: self.kept,
            stood,
        };
        let asked_again = Instant::now();
        let again = device.show_again(self.again, unfinished);
        let waited = done.duration_since(sent) + asked_again.elapsed();
        let passes = timed.then(|| device.times.iter().map(|time| time.ms).sum());
        let known = passes.or((CAN_WAIT && unfinished == 0).then_some(stats.gpu_ms));
        let gpu = asked.unwrap_or(GpuTime::Known(known));
        device.spend(self.start, waited, gpu, unfinished == 0);
        again.map(|()| stats)
    }
}
