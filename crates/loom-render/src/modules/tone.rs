use crate::coat::float;
use crate::recipe::Binding::{Filtered, Sampler, Texels, Uniform};
use crate::recipe::{FullscreenPass, HDR, Read, Recipe, Shared, Step};
use crate::{Attach, Device, Frame, Module, Target, TargetSpec};
use wgpu::TextureFormat;

fn toned(shown: TextureFormat) -> TextureFormat {
    if shown == HDR {
        HDR
    } else {
        TextureFormat::Rgba8UnormSrgb
    }
}

/// Tone mapping with FXAA, from the lit image into the output, under an exposure and a grade when given.
pub struct Tone {
    reads: [Target; 3],
    toned: Target,
    step: Step,
    edges: Step,
    smoothed: Step,
    enlarge: Step,
}

impl Tone {
    pub fn new(
        device: &mut Device,
        hdr: Target,
        output: Target,
        exposure: Option<Target>,
        lut: Option<Target>,
    ) -> Self {
        let none = device.blank();
        let shown = device.format(output);
        let format = toned(shown);
        let [toned, smooth] =
            ["toned", "smooth"].map(|label| device.target(TargetSpec::screen(label, format)));
        let step = |make: fn(&Device, &[_], _, _) -> _, reads: &[_], (label, shader, format)| {
            let recipe = Recipe::fullscreen(label, shader, format);
            Step::new(make(device, reads, Shared::Nothing, recipe), |_| true)
        };
        let (ready, on_use) = (FullscreenPass::new, FullscreenPass::on_use);
        let tone = wgpu::include_wgsl!("../shaders/tone.wgsl");
        let edges = wgpu::include_wgsl!("../shaders/edges.wgsl");
        let small = ("tone", edges.clone(), format);
        let enlarge = wgpu::include_wgsl!("../shaders/enlarge.wgsl");
        let made = Self {
            reads: [hdr, exposure.unwrap_or(none), lut.unwrap_or(none)],
            toned,
            step: step(ready, &[Texels; 5], ("tone", tone, format)),
            edges: step(ready, &[Texels], ("tone", edges, shown))
                .draws([([toned], [Attach::clear(output)])]),
            smoothed: step(on_use, &[Texels], small).draws([([toned], [Attach::clear(smooth)])]),
            enlarge: step(
                on_use,
                &[Filtered, Sampler, Uniform],
                ("enlarge", enlarge, shown),
            )
            .draws([([smooth], [Attach::clear(output)])]),
        };
        made.with_effects(none, none)
    }

    /// Exposes and tone maps the `light` that stands before the sky as it is before a surface, and leaves the sky's `share` of a blended pixel alone.
    #[must_use]
    pub fn with_effects(self, light: Target, share: Target) -> Self {
        let reads = self.reads.map(Read::from).into_iter();
        let reads = reads.chain([light, share].map(Read::wrote));
        let step = self.step.draws([(reads, [Attach::clear(self.toned)])]);
        Self { step, ..self }
    }
}

impl Module for Tone {
    fn record(&mut self, frame: &mut Frame<'_>) {
        self.step.record(frame);
        if frame.pace().is_some() {
            self.smoothed.ready(frame);
            self.enlarge.ready(frame);
        }
        if frame.drawn() == frame.shown() {
            return self.edges.record(frame);
        }
        self.smoothed.record(frame);
        let (width, height) = frame.shown();
        let settings = [float(width).recip(), float(height).recip(), 0.0, 0.0];
        self.enlarge.record_with(frame, settings, 1.0);
    }
}
