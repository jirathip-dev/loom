use crate::half::{from_half, to_half};
use crate::recipe::failed;
use crate::{Eye, Gpu, GpuError, Light, Mat4, Module, Scene, Vec3};
use std::sync::Arc;

/// A picture in linear light from another renderer, row by row from the top left.
#[derive(Clone, Copy, Debug)]
pub struct Exposed<'a> {
    pub size: (u32, u32),
    /// The light of each pixel, and how much of it things cover, 0 to 1.
    pub light: &'a [[f32; 4]],
    /// The part of that light which stands before the sky and covers nothing, as a pane, smoke, sparks and sunlight in the air do: it is exposed as if it filled what the things leave open.
    pub front: &'a [[f32; 3]],
    /// The sky's part of that light, which the exposure and the tone curve leave alone.
    pub sky: &'a [[f32; 3]],
}

/// All that a caller can set on a `Gpu`'s list: the exposure's limits, the bloom and the grade.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    exposure: [f32; 4],
    bloom: [f32; 2],
    grade: (f32, Arc<[[f32; 3]]>),
}

fn halves(texels: impl Iterator<Item = [f32; 4]>) -> Vec<u8> {
    let bytes = |texel: [f32; 4]| texel.map(|value| to_half(value).to_ne_bytes());
    texels.flat_map(bytes).flatten().collect()
}

impl Gpu {
    /// What the list is set to now.
    #[must_use]
    pub fn settings(&self) -> Settings {
        let (exposure, bloom) = (&self.modules.exposure, &self.modules.bloom);
        Settings {
            exposure: [exposure.key, exposure.min, exposure.max, exposure.adapt],
            bloom: [bloom.threshold, bloom.intensity],
            grade: self.modules.grade.worn(),
        }
    }

    /// Sets the list to what `settings` gave.
    pub fn set(&mut self, to: &Settings) {
        let (exposure, bloom) = (&mut self.modules.exposure, &mut self.modules.bloom);
        [exposure.key, exposure.min, exposure.max, exposure.adapt] = to.exposure;
        [bloom.threshold, bloom.intensity] = to.bloom;
        self.modules.grade.wear(&to.grade);
    }

    /// The stops the last frame was exposed by.
    pub fn stops(&self) -> Result<f32, GpuError> {
        let texel = self.target_back(self.modules.exposure.ev)?;
        let bits = texel.and_then(|texel| texel.first_chunk().copied());
        Ok(bits.map_or(0.0, |bits| from_half(u16::from_ne_bytes(bits))))
    }

    /// Finishes light that another renderer drew as this list finishes its own under the settings `by`, with the bloom, the grade and the tone curve, `stops` brighter, and gives it as `Device::pixels` does. It forgets the frames before, as `Device::cut` does, and leaves the list set as it was.
    pub fn develop(
        &mut self,
        picture: Exposed<'_>,
        stops: f32,
        by: &Settings,
    ) -> Result<Vec<u8>, GpuError> {
        self.finished_by(picture, stops, by)?;
        self.pixels()
    }

    /// `develop` on a `Gpu::offscreen_linear`, as `Device::linear` gives it.
    pub fn develop_linear(
        &mut self,
        picture: Exposed<'_>,
        stops: f32,
        by: &Settings,
    ) -> Result<Vec<[f32; 3]>, GpuError> {
        self.finished_by(picture, stops, by)?;
        self.linear()
    }

    fn finished_by(
        &mut self,
        picture: Exposed<'_>,
        stops: f32,
        by: &Settings,
    ) -> Result<(), GpuError> {
        let own = self.settings();
        self.set(by);
        let done = self.finished(picture, stops);
        self.set(&own);
        done
    }

    fn finished(&mut self, picture: Exposed<'_>, stops: f32) -> Result<(), GpuError> {
        let (width, height) = picture.size;
        let many = usize::try_from(u64::from(width) * u64::from(height));
        let given = [picture.light.len(), picture.front.len(), picture.sky.len()];
        let whole = given.map(Ok) == [many; 3];
        if !whole || [self.shown(), self.drawn()] != [picture.size; 2] {
            let (shown, drawn) = (self.shown(), self.drawn());
            return Err(failed(format!(
                "a picture of {width}x{height} for a frame of {shown:?} that is drawn at {drawn:?}"
            )));
        }
        self.cut();
        let sun = Light {
            towards: Vec3::Y,
            colour: [0.0; 3],
        };
        let eye = Eye {
            view: Mat4::IDENTITY,
            proj: Mat4::IDENTITY,
        };
        let blank = Scene::new(eye, sun, [0.0; 3], [0.0; 3]);
        let Some(mut frame) = self.device.frame(&blank)? else {
            return Err(failed("a window's frames are not kept"));
        };
        let list = &mut self.modules;
        let sky = picture.sky.iter().zip(picture.light);
        let sky = sky.map(|(&[r, g, b], &[.., cover])| [r, g, b, 1.0 - cover]);
        let front = picture.front.iter().map(|&[r, g, b]| [r, g, b, 0.0]);
        frame.fill(list.lit.hdr, &halves(picture.light.iter().copied()))?;
        frame.fill(list.transparent.light, &halves(front))?;
        frame.fill(list.sky.share, &halves(sky))?;
        frame.fill(list.exposure.ev, &to_half(stops).to_ne_bytes())?;
        list.bloom.record(&mut frame);
        list.grade.record(&mut frame);
        list.tone.record(&mut frame);
        frame.submit()?;
        self.cut();
        Ok(())
    }
}
