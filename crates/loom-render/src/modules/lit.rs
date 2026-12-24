use crate::recipe::{
    Binding, COAT, EFFECTS, HDR, LIT_EFFECTS, LIT_PLAIN, PLACE, Recipe, STYLE, coated, depth,
    group, layout, pipeline, shadow_sampler, skinned, wgsl,
};
use crate::{Attach, Device, Frame, Module, Target, TargetSpec};
use wgpu::{BindGroupLayout, BindingResource, CompareFunction, RenderPipeline, Sampler};

const SHADER: &str = include_str!("../shaders/lit.wgsl");
const FIGURES: &str = include_str!("../shaders/figures/lit_figures.wgsl");
const PLAIN: &[&str] = &[PLACE, STYLE, LIT_PLAIN, SHADER];
const EFFECTED: &[&str] = &[PLACE, STYLE, EFFECTS, LIT_EFFECTS, SHADER];
const LIGHT: [Binding; 3] = [Binding::DepthLayers, Binding::Compare, Binding::Texels];
const RELIT: [Binding; 6] = [
    Binding::DepthLayers,
    Binding::Compare,
    Binding::Texels,
    Binding::Texels,
    Binding::DepthLayers,
    Binding::Texels,
];

struct Made {
    parts: &'static [&'static str],
    effects: bool,
    light: BindGroupLayout,
    solid: RenderPipeline,
    bent: Option<RenderPipeline>,
    coat: Option<RenderPipeline>,
}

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

fn made(
    device: &Device,
    parts: &[&str],
    light: &BindGroupLayout,
    effects: bool,
    make: impl FnOnce(&wgpu::Device, Recipe) -> RenderPipeline,
) -> RenderPipeline {
    let mut layouts = vec![device.scene_layout(), device.material_layout(), light];
    layouts.extend(effects.then(|| device.effects_layout()));
    let depth = depth(false, CompareFunction::Equal);
    let recipe = Recipe {
        layouts: &layouts,
        ..Recipe::mesh("lit", wgsl("lit", parts), HDR, depth)
    };
    make(device.wgpu(), recipe)
}

impl Made {
    fn new(
        device: &Device,
        parts: &'static [&'static str],
        light: &[Binding],
        effects: bool,
    ) -> Self {
        let light = layout(device.wgpu(), "light", light);
        Self {
            solid: made(device, parts, &light, effects, pipeline),
            parts,
            effects,
            light,
            bent: None,
            coat: None,
        }
    }

    fn grow(&mut self, device: &Device, (bent, fibres): (bool, bool)) {
        let parts = [self.parts, &[COAT, FIGURES]].concat();
        if bent && self.bent.is_none() {
            let bent = made(device, &parts, &self.light, self.effects, skinned);
            self.bent = Some(bent);
        }
        if fibres && self.coat.is_none() {
            let both_sides = |gpu: &wgpu::Device, recipe: Recipe| {
                coated(
                    gpu,
                    Recipe {
                        cull: None,
                        ..recipe
                    },
                )
            };
            let coat = made(device, &parts, &self.light, self.effects, both_sides);
            self.coat = Some(coat);
        }
    }
}

impl Lit {
    pub fn new(device: &mut Device, depth_target: Target, map: Target, occlusion: Target) -> Self {
        Self {
            hdr: device.target(TargetSpec::screen("hdr", HDR)),
            depth: depth_target,
            map,
            occlusion,
            sampler: shadow_sampler(device.wgpu()),
            plain: Made::new(device, PLAIN, &LIGHT, false),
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
        let made = if let Some([paint, lamps, contact]) = effects {
            let paint = (features.decals > 0).then_some(paint);
            let lamps = (features.lamps > 0).then_some(lamps);
            let contact = features.look.contact.map(|_| contact);
            reads.push(frame.read(paint.unwrap_or(self.occlusion)));
            reads.push(frame.read(lamps.unwrap_or(self.map)));
            reads.push(frame.read(contact.unwrap_or(self.occlusion)));
            self.relit
                .get_or_insert_with(|| Made::new(frame, EFFECTED, &RELIT, true))
        } else {
            &mut self.plain
        };
        made.grow(frame, frame.figures());
        let light = group(frame.wgpu(), &made.light, &reads);
        let depth = Some(Attach::keep(self.depth));
        let mut pass = frame.pass("lit", Some(Attach::clear(self.hdr)), depth);
        pass.set_pipeline(&made.solid);
        pass.bind_scene(0);
        pass.set_bind_group(2, &light, &[]);
        if effects.is_some() {
            pass.bind_effects(3);
        }
        pass.draw_rigid(Some(1));
        if let Some(bent) = &made.bent {
            pass.set_pipeline(bent);
            pass.draw_skinned(Some(1));
        }
        if let Some(coat) = &made.coat {
            pass.set_pipeline(coat);
            pass.draw_coats(Some(1));
        }
    }
}
