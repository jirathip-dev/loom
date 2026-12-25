use crate::recipe::Binding::{Depth, Filtered, Sampler, Texels, Uniform};
use crate::recipe::{FullscreenPass, Recipe, Shared, Step};
use crate::{Attach, Device, Frame, Module, Target, TargetSpec};
use wgpu::TextureFormat;

const SHARE: TextureFormat = TextureFormat::R8Unorm;
const SHARE_AND_DISTANCE: TextureFormat = TextureFormat::Rg16Float;

/// Ambient occlusion from the prepass's depth and normals: how open each pixel is to the sky.
pub struct Ao {
    pub occlusion: Target,
    find: Step,
    rough: Step,
    blur: Step,
}

impl Ao {
    pub fn new(device: &mut Device, depth: Target, normal: Target) -> Self {
        let occlusion = device.target(TargetSpec::screen("occlusion", SHARE));
        let rough = TargetSpec::halved("rough occlusion", SHARE_AND_DISTANCE, 1);
        let rough = device.target(rough);
        let gather = |make: fn(&Device, &[_], _, _) -> _, format| {
            let shader = wgpu::include_wgsl!("../shaders/ao.wgsl");
            let recipe = Recipe::fullscreen("ao", shader, format);
            make(device, &[Depth, Texels, Uniform], Shared::Scene, recipe)
        };
        let find = gather(FullscreenPass::new, SHARE);
        let half = gather(FullscreenPass::on_use, SHARE_AND_DISTANCE);
        let blur = Recipe::screen("ao", include_str!("../shaders/ao_blur.wgsl"), SHARE);
        let blur =
            FullscreenPass::on_use(device, &[Filtered, Depth, Sampler], Shared::Effects, blur);
        let whole = Attach::clear(occlusion);
        let reads = [depth, normal];
        Self {
            occlusion,
            find: Step::new(find, |features| !features.look.soft_occlusion)
                .draws([(reads, [whole])]),
            rough: Step::new(half, |features| features.look.soft_occlusion)
                .draws([(reads, [Attach::clear(rough)])]),
            blur: Step::new(blur, |features| features.look.soft_occlusion)
                .draws([([rough, depth], [whole])]),
        }
    }
}

impl Module for Ao {
    fn record(&mut self, frame: &mut Frame<'_>) {
        let every = |pixels| [pixels, 0.0, 0.0, 0.0];
        self.find.record_with(frame, every(1.0), 1.0);
        self.rough.record_with(frame, every(2.0), 1.0);
        self.blur.record(frame);
    }
}
