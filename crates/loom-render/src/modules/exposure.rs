use crate::recipe::Binding::{Depth, Texels, Uniform};
use crate::recipe::{EFFECTS, FullscreenPass, HDR, MEASURE, Recipe, Shared, Step, wgsl};
use crate::{Attach, Device, Frame, Module, Target, TargetSpec};
use wgpu::{BlendComponent, BlendFactor, BlendState, TextureFormat};

const EV: TextureFormat = TextureFormat::R16Float;
const TOWARDS: BlendComponent = BlendComponent {
    src_factor: BlendFactor::Constant,
    dst_factor: BlendFactor::OneMinusConstant,
    operation: wgpu::BlendOperation::Add,
};

const GRID: u32 = 32;
const ARRIVED: f32 = 1.0e-3;

struct Held {
    gain: f32,
    left: f32,
    left_once_submitted: f32,
    recorded_after: u64,
}

/// Auto exposure: the lit pixels' mean luminance sets the exposure, which moves `adapt` of the way there each frame. With `min` equal to `max` it stops measuring once there.
pub struct Exposure {
    pub ev: Target,
    pub key: f32,
    pub min: f32,
    pub max: f32,
    pub adapt: f32,
    hdr: Target,
    grid: Target,
    held: Held,
    whole: Step,
    seen: Step,
    mean: Step,
}

fn recipe(parts: &[&str]) -> Recipe<'static> {
    let grid = format!("const GRID: f32 = {GRID}.0;");
    let shader = wgsl("exposure", &[&[&*grid, MEASURE], parts].concat());
    Recipe::fullscreen("exposure", shader, HDR)
}

impl Exposure {
    pub fn new(device: &mut Device, hdr: Target) -> Self {
        let ev = device.target(TargetSpec::fixed("exposure", EV, (1, 1), 1));
        let grid = device.target(TargetSpec::fixed("exposure grid", HDR, (GRID, GRID), 1));
        let whole = recipe(&[include_str!("../shaders/exposure.wgsl")]);
        let whole = FullscreenPass::new(device, &[Texels], Shared::Nothing, whole);
        let seen = recipe(&[EFFECTS, include_str!("../shaders/exposure_seen.wgsl")]);
        let seen = FullscreenPass::on_use(device, &[Texels, Depth], Shared::Effects, seen);
        let mean = wgpu::include_wgsl!("../shaders/exposure_mean.wgsl");
        let mean = Recipe {
            blend: Some(BlendState {
                color: TOWARDS,
                alpha: TOWARDS,
            }),
            ..Recipe::fullscreen("exposure", mean, EV)
        };
        let mean = FullscreenPass::new(device, &[Texels, Uniform], Shared::Nothing, mean);
        Self {
            ev,
            key: 0.18,
            min: 1.0 / 64.0,
            max: 64.0,
            adapt: 0.05,
            hdr,
            grid,
            held: Held {
                gain: 0.0,
                left: 1.0,
                left_once_submitted: 1.0,
                recorded_after: 0,
            },
            whole: Step::new(whole, |_| true).draws([([hdr], [Attach::clear(grid)])]),
            seen: Step::new(seen, |features| features.visibility),
            mean: Step::new(mean, |_| true).draws([([grid], [Attach::keep(ev)])]),
        }
    }

    /// Measures only what a scene's visibility mask shows in sight, found through `depth`; with nothing in sight the exposure holds, unless `min` equal to `max` fixes it.
    #[must_use]
    pub fn with_effects(mut self, depth: Target) -> Self {
        self.whole.on = |features| !features.visibility;
        let to = [Attach::clear(self.grid)];
        let seen = self.seen.draws([([self.hdr, depth], to)]);
        Self { seen, ..self }
    }

    fn fixed(&self) -> bool {
        self.min >= self.max
    }

    fn arrived(&mut self, written: u64) -> bool {
        let same = self.held.gain.to_bits() == self.max.to_bits();
        if written == 0 || !self.fixed() || !same {
            self.held = Held {
                gain: self.max,
                left: 1.0,
                left_once_submitted: 1.0,
                recorded_after: written,
            };
        } else if self.held.recorded_after != written {
            self.held.left = self.held.left_once_submitted;
        }
        self.held.left < ARRIVED
    }
}

impl Module for Exposure {
    fn record(&mut self, frame: &mut Frame<'_>) {
        let written = frame.written(self.ev);
        if self.arrived(written) {
            return;
        }
        let (measured, adapt) = if written > 0 {
            (1.0, self.adapt)
        } else {
            (0.0, 1.0)
        };
        let holds = if frame.features().visibility && !self.fixed() {
            measured
        } else {
            0.0
        };
        let [key, min, max] = [self.key, self.min, self.max].map(f32::log2);
        self.whole.record(frame);
        self.seen.record(frame);
        self.mean.record_with(frame, [key, min, max, holds], adapt);
        if self.fixed() {
            self.held.left_once_submitted = self.held.left * (1.0 - adapt);
            self.held.recorded_after = written;
        }
    }
}
