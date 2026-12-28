use crate::{Device, Frame, Module, Target, TargetSpec};
use std::sync::Arc;
use wgpu::TextureFormat;

/// Colour grading: a lookup table of sRGB colours, a scene's mood, that the tone pass applies by `strength`.
pub struct Grade {
    pub lut: Target,
    pub strength: f32,
    size: u32,
    shifts: Arc<[[f32; 3]]>,
    written: Option<f32>,
}

fn shifts(size: u32, map: impl Fn([f32; 3]) -> [f32; 3]) -> Arc<[[f32; 3]]> {
    let float = |i: u32| f32::from(u16::try_from(i).unwrap_or(u16::MAX));
    let step = |i| float(i) / float(size - 1);
    (0..size)
        .flat_map(|g| (0..size).flat_map(move |b| (0..size).map(move |r| [r, g, b])))
        .map(|at| {
            let [r, g, b] = at.map(step);
            let [to_r, to_g, to_b] = map([r, g, b]);
            [to_r - r, to_g - g, to_b - b]
        })
        .collect()
}

impl Grade {
    /// A table of `size` steps a channel, each colour mapped by `map`.
    pub fn new(device: &mut Device, size: u32, map: impl Fn([f32; 3]) -> [f32; 3]) -> Self {
        let size = size.clamp(2, 64);
        let format = TextureFormat::Rgba32Float;
        Self {
            lut: device.target(TargetSpec::fixed("lut", format, (size * size, size), 1)),
            strength: 1.0,
            size,
            shifts: shifts(size, map),
            written: None,
        }
    }

    /// Replaces the table with a new mood, each colour mapped by `map`.
    pub fn mood(&mut self, map: impl Fn([f32; 3]) -> [f32; 3]) {
        self.put_on(shifts(self.size, map));
    }

    pub(crate) fn worn(&self) -> (f32, Arc<[[f32; 3]]>) {
        (self.strength, Arc::clone(&self.shifts))
    }

    pub(crate) fn wear(&mut self, (strength, shifts): &(f32, Arc<[[f32; 3]]>)) {
        self.strength = *strength;
        self.put_on(Arc::clone(shifts));
    }

    fn put_on(&mut self, shifts: Arc<[[f32; 3]]>) {
        if self.shifts != shifts {
            self.shifts = shifts;
            self.written = None;
        }
    }
}

impl Module for Grade {
    fn record(&mut self, frame: &mut Frame<'_>) {
        if self.written == Some(self.strength) {
            return;
        }
        let by = |shift: &[f32; 3]| {
            let [r, g, b] = shift.map(|value| value * self.strength);
            [r, g, b, 0.0]
        };
        let texels: Vec<[f32; 4]> = self.shifts.iter().map(by).collect();
        frame.write(self.lut, bytemuck::cast_slice(&texels));
        self.written = Some(self.strength);
    }
}
