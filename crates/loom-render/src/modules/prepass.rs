use crate::recipe::{COAT, DEPTH, EFFECTS, PLACE, Surface, SurfacePass};
use crate::{Attach, Device, Frame, Module, Target, TargetSpec};
use wgpu::{CompareFunction, TextureFormat};

const SOLID: &str = include_str!("../shaders/prepass.wgsl");
const SOLID_CUT: &str = include_str!("../shaders/prepass_cut.wgsl");
const FIBRES: &str = include_str!("../shaders/figures/depth.wgsl");
const KEPT: &str = include_str!("../shaders/figures/depth_whole.wgsl");
const DITHERED: &str = include_str!("../shaders/figures/depth_cut.wgsl");
const WHOLE: Surface = Surface {
    label: "prepass",
    target: TextureFormat::Rgba16Float,
    depth: CompareFunction::Less,
    reads: None,
    effects: false,
    solid: &[PLACE, SOLID],
    coat: &[KEPT, COAT, FIBRES],
};
const CUT: Surface = Surface {
    effects: true,
    solid: &[PLACE, EFFECTS, SOLID_CUT],
    coat: &[EFFECTS, DITHERED, COAT, FIBRES],
    ..WHOLE
};

/// The scene's depth and normals, drawn before anything is lit.
pub struct Prepass {
    pub depth: Target,
    pub normal: Target,
    cuts: bool,
    whole: SurfacePass,
    cut: SurfacePass,
}

impl Prepass {
    pub fn new(device: &mut Device) -> Self {
        Self {
            depth: device.target(TargetSpec::screen("depth", DEPTH)),
            normal: device.target(TargetSpec::screen("normal", WHOLE.target)),
            cuts: false,
            whole: SurfacePass::new(device, WHOLE),
            cut: SurfacePass::new(device, CUT),
        }
    }

    /// Leaves the gaps of a scene's cutaway in the depth and normals; a pass that lights the scene must draw only what equals that depth, as `Lit` does.
    #[must_use]
    pub fn with_effects(self) -> Self {
        Self { cuts: true, ..self }
    }
}

impl Module for Prepass {
    fn record(&mut self, frame: &mut Frame<'_>) {
        let cuts = self.cuts && frame.features().cutaway;
        let to = [self.normal, self.depth].map(Attach::clear);
        if cuts {
            self.whole.record_beside(frame, to, &mut self.cut);
        } else {
            self.whole.record(frame, to, &[]);
        }
    }
}
