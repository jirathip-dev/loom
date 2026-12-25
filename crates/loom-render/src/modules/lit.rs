use crate::recipe::Binding::{Compare, DepthLayers, Texels};
use crate::recipe::{
    COAT, EFFECTS, HDR, LIT_EFFECTS, LIT_PLAIN, PLACE, STYLE, Surface, SurfacePass,
};
use crate::{Attach, Device, Frame, Module, Target, TargetSpec};
use wgpu::CompareFunction;

const SHADER: &str = include_str!("../shaders/lit.wgsl");
const FIGURES: &str = include_str!("../shaders/figures/lit_figures.wgsl");
const PLAIN: Surface = Surface {
    label: "lit",
    target: HDR,
    depth: CompareFunction::Equal,
    reads: Some(&[DepthLayers, Compare, Texels]),
    effects: false,
    solid: &[PLACE, STYLE, LIT_PLAIN, SHADER],
    coat: &[PLACE, STYLE, LIT_PLAIN, SHADER, COAT, FIGURES],
};
const RELIT: Surface = Surface {
    reads: Some(&[DepthLayers, Compare, Texels, Texels, DepthLayers, Texels]),
    effects: true,
    solid: &[PLACE, STYLE, EFFECTS, LIT_EFFECTS, SHADER],
    coat: &[PLACE, STYLE, EFFECTS, LIT_EFFECTS, SHADER, COAT, FIGURES],
    ..PLAIN
};

/// The lit scene in HDR: the material model under the sun, its shadows and the ambient occlusion.
pub struct Lit {
    pub hdr: Target,
    depth: Target,
    map: Target,
    occlusion: Target,
    effects: Option<[Target; 3]>,
    plain: SurfacePass,
    relit: SurfacePass,
}

impl Lit {
    pub fn new(device: &mut Device, depth: Target, map: Target, occlusion: Target) -> Self {
        Self {
            hdr: device.target(TargetSpec::screen("hdr", HDR)),
            depth,
            map,
            occlusion,
            effects: None,
            plain: SurfacePass::new(device, PLAIN),
            relit: SurfacePass::new(device, RELIT),
        }
    }

    /// Lets a scene's decals (`paint`), point light shadows (`lamps`), contact shadows, environment light and visibility mask reach the surfaces.
    #[must_use]
    pub fn with_effects(self, paint: Target, lamps: Target, contact: Target) -> Self {
        Self {
            effects: Some([paint, lamps, contact]),
            ..self
        }
    }
}

impl Module for Lit {
    fn record(&mut self, frame: &mut Frame<'_>) {
        let features = frame.features();
        let effects = self.effects.filter(|_| features.relit());
        let mut reads = vec![self.map, self.occlusion];
        let mut pass = &mut self.plain;
        if let Some([paint, lamps, contact]) = effects {
            let paint = (1..).contains(&features.decals).then_some(paint);
            let lamps = (1..).contains(&features.lamps).then_some(lamps);
            let contact = features.look.contact.map(|_| contact);
            reads.push(paint.unwrap_or(self.occlusion));
            reads.push(lamps.unwrap_or(self.map));
            reads.push(contact.unwrap_or(self.occlusion));
            pass = &mut self.relit;
        }
        let to = [Attach::clear(self.hdr), Attach::keep(self.depth)];
        pass.record(frame, to, &reads);
    }
}
