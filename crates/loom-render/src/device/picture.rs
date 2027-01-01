use super::{Device, open};
use crate::GpuError;
use crate::clock::Instant;
use wgpu::CurrentSurfaceTexture;

/// What a frame draws into: the window's next image and its view, or none for the device's own.
pub struct Picture(pub Option<(wgpu::SurfaceTexture, wgpu::TextureView)>);

impl Device {
    /// How many calls of `frame` in a row, the last among them, had no picture to draw into: 0 after one that had.
    pub fn missed(&self) -> u32 {
        self.missed
    }

    pub(super) fn picture(&mut self) -> Result<Option<Picture>, GpuError> {
        let asked = Instant::now();
        let picture = self.acquired();
        if matches!(picture, Ok(Some(_))) {
            self.missed = 0;
        } else {
            self.missed = self.missed.saturating_add(1);
            self.send()?;
        }
        if let Some(meter) = &mut self.meter {
            meter.waited(asked.elapsed());
        }
        picture
    }

    pub(super) fn acquired(&mut self) -> Result<Option<Picture>, GpuError> {
        let Some(answer) = self.answer() else {
            return Ok(Some(Picture(None)));
        };
        match answer {
            CurrentSurfaceTexture::Success(image) => {
                let view = wgpu::TextureViewDescriptor {
                    format: Some(open::seen(image.texture.format())),
                    ..wgpu::TextureViewDescriptor::default()
                };
                let view = image.texture.create_view(&view);
                return Ok(Some(Picture(Some((image, view)))));
            }
            CurrentSurfaceTexture::Suboptimal(image) => {
                drop(image);
                self.fit();
            }
            CurrentSurfaceTexture::Outdated | CurrentSurfaceTexture::Lost => self.fit(),
            CurrentSurfaceTexture::Timeout | CurrentSurfaceTexture::Occluded => {}
            CurrentSurfaceTexture::Validation => {
                return Err(GpuError::NoSurface("acquiring a frame failed".into()));
            }
        }
        Ok(None)
    }

    fn answer(&mut self) -> Option<CurrentSurfaceTexture> {
        #[cfg(test)]
        if let Some(told) = self.answers.pop_front() {
            return Some(told);
        }
        let (surface, _) = self.window.as_ref()?;
        Some(surface.get_current_texture())
    }

    pub(super) fn fit(&self) {
        if let Some((surface, config)) = &self.window {
            surface.configure(&self.wgpu, config);
        }
    }
}
