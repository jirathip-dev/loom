use crate::recipe::{
    Binding, EFFECTS, HDR, LIT_EFFECTS, LIT_PLAIN, PLACE, Recipe, STYLE, depth, group, layout,
    pipeline, shadow_sampler, wgsl,
};
use crate::{Attach, Device, Frame, Module, Target, TargetSpec};
use wgpu::{BindGroupLayout, BindingResource, CompareFunction, RenderPipeline, Sampler};

const SHADER: &str = include_str!("../shaders/lit.wgsl");
const LIGHT: [Binding; 3] = [Binding::DepthLayers, Binding::Compare, Binding::Texels];
const RELIT: [Binding; 6] = [
    Binding::DepthLayers,
    Binding::Compare,
    Binding::Texels,
    Binding::Texels,
    Binding::DepthLayers,
    Binding::Texels,
];

type Made = (BindGroupLayout, RenderPipeline);

/// The lit scene in HDR: the material model under the sun, its shadows and the ambient occlusion.
pub struct Lit {
    pub hdr: Target,
    depth: Target,
    map: Target,
    occlusion: Target,
    sampler: Sampler,
    plain: Made,
    effects: Option<[Target; 3]>,
    relit: Option<Made>,
}

fn made(device: &Device, parts: &[&str], light: &[Binding], effects: bool) -> Made {
    let gpu = device.wgpu();
    let light = layout(gpu, "light", light);
    let mut layouts = vec![device.scene_layout(), device.material_layout(), &light];
    layouts.extend(effects.then(|| device.effects_layout()));
    let depth = depth(false, CompareFunction::Equal);
    let recipe = Recipe {
        layouts: &layouts,
        ..Recipe::mesh("lit", wgsl("lit", parts), HDR, depth)
    };
    let pipeline = pipeline(gpu, recipe);
    (light, pipeline)
}

impl Lit {
    pub fn new(device: &mut Device, depth_target: Target, map: Target, occlusion: Target) -> Self {
        let parts = [PLACE, STYLE, LIT_PLAIN, SHADER];
        Self {
            hdr: device.target(TargetSpec::screen("hdr", HDR)),
            depth: depth_target,
            map,
            occlusion,
            sampler: shadow_sampler(device.wgpu()),
            plain: made(device, &parts, &LIGHT, false),
            effects: None,
            relit: None,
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
        let mut reads = vec![
            frame.read(self.map),
            BindingResource::Sampler(&self.sampler),
            frame.read(self.occlusion),
        ];
        let (layout, pipeline) = if let Some([paint, lamps, contact]) = effects {
            let paint = (features.decals > 0).then_some(paint);
            let lamps = (features.lamps > 0).then_some(lamps);
            let contact = features.look.contact.map(|_| contact);
            reads.push(frame.read(paint.unwrap_or(self.occlusion)));
            reads.push(frame.read(lamps.unwrap_or(self.map)));
            reads.push(frame.read(contact.unwrap_or(self.occlusion)));
            self.relit.get_or_insert_with(|| {
                let parts = [PLACE, STYLE, EFFECTS, LIT_EFFECTS, SHADER];
                made(frame, &parts, &RELIT, true)
            })
        } else {
            &self.plain
        };
        let light = group(frame.wgpu(), layout, &reads);
        let depth = Some(Attach::keep(self.depth));
        let mut pass = frame.pass("lit", Some(Attach::clear(self.hdr)), depth);
        pass.set_pipeline(pipeline);
        pass.bind_scene(0);
        pass.set_bind_group(2, &light, &[]);
        if effects.is_some() {
            pass.bind_effects(3);
        }
        pass.draw_scene(Some(1));
    }
}
