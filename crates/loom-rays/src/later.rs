use loom_render::recipe::buffer;
use loom_render::wgpu::{self, Buffer, BufferUsages, CommandEncoder, MapMode};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

struct Answer<T> {
    about: T,
    copy: Buffer,
    told: Receiver<Result<(), wgpu::BufferAsyncError>>,
}

/// What the GPU wrote in a frame, read some frames later: nobody waits for it.
pub struct Later<T>(Vec<Answer<T>>);

impl<T> Later<T> {
    pub const fn new() -> Self {
        Self(Vec::new())
    }

    /// Reads the whole of `from` as the GPU has it once it gets here in `encoder`; `about` comes back with it.
    pub fn ask(
        &mut self,
        (gpu, encoder): (&wgpu::Device, &mut CommandEncoder),
        from: &Buffer,
        about: T,
    ) {
        let usage = BufferUsages::MAP_READ.union(BufferUsages::COPY_DST);
        let copy = buffer(gpu, "later", from.size(), usage);
        encoder.copy_buffer_to_buffer(from, 0, &copy, 0, from.size());
        let (tell, told) = channel();
        encoder.map_buffer_on_submit(&copy, MapMode::Read, .., move |ready| {
            drop(tell.send(ready));
        });
        self.0.push(Answer { about, copy, told });
    }

    /// What has come since the last call, the oldest first. A frame that was never submitted tells nothing.
    pub fn answers(&mut self) -> Vec<(T, Vec<u8>)> {
        let mut told = Vec::new();
        for answer in std::mem::take(&mut self.0) {
            match answer.told.try_recv() {
                Err(TryRecvError::Empty) => self.0.push(answer),
                Ok(Ok(())) => {
                    if let Ok(bytes) = answer.copy.get_mapped_range(..) {
                        let bytes = bytes.to_vec();
                        told.push((answer.about, bytes));
                    }
                }
                Ok(Err(_)) | Err(TryRecvError::Disconnected) => {}
            }
        }
        told
    }
}

#[cfg(test)]
impl<T> Later<T> {
    pub fn unread(&self) -> usize {
        self.0.len()
    }
}

#[cfg(test)]
mod tests {
    use super::Later;
    use crate::tests::stage;
    use loom_render::recipe::filled;
    use loom_render::wgpu::{self, BufferUsages, CommandEncoderDescriptor};

    #[test]
    fn what_a_frame_wrote_is_told_once_when_the_gpu_has_done_it_and_never_if_it_was_dropped() {
        let Some(live) = stage::opened(stage::SMALL, crate::Rays::Off) else {
            return;
        };
        let (gpu, plain) = (live.wgpu(), CommandEncoderDescriptor::default());
        let mut later = Later::new();
        let asked = |later: &mut Later<u8>, about: u8| {
            let from = filled(gpu, "from", &[about; 8], BufferUsages::COPY_SRC);
            let mut encoder = gpu.create_command_encoder(&plain);
            later.ask((gpu, &mut encoder), &from, about);
            encoder
        };
        let sent = [asked(&mut later, 1), asked(&mut later, 2)];
        drop(asked(&mut later, 3));
        assert!(later.answers().is_empty(), "none is submitted yet");
        live.queue().submit(sent.map(wgpu::CommandEncoder::finish));
        gpu.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        assert_eq!(later.answers(), [(1, vec![1; 8]), (2, vec![2; 8])]);
        assert!(later.answers().is_empty() && later.0.is_empty());
    }
}
