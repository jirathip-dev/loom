use super::{
    Binding, DEPTH, PLACE, Recipe, depth, group, layout, pipeline, pipeline_into, sampler,
    shadow_sampler, uniform, wgsl,
};
use crate::{Attach, Face, Frame, Pass, Target};
use glam::Mat4;
use std::collections::BTreeMap;
use wgpu::{
    AddressMode, BindGroup, BindGroupLayout, BindingResource, Buffer, CompareFunction,
    DepthStencilState, Device, RenderPipeline, Sampler,
};

/// The device's own bind groups a fullscreen pass reads after its own at group 0: the scene uniform at 1, and with `Effects` those at 2.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shared {
    Nothing,
    Scene,
    Effects,
}

pub(super) struct Reads {
    bindings: Vec<Binding>,
    pub(super) layout: BindGroupLayout,
    settings: Buffer,
    sampler: Sampler,
    compare: Sampler,
}

impl Reads {
    pub(super) fn new(gpu: &Device, label: &str, bindings: &[Binding]) -> Self {
        Self {
            bindings: bindings.to_vec(),
            layout: layout(gpu, label, bindings),
            settings: uniform::<[f32; 4]>(gpu, label),
            sampler: sampler(gpu, AddressMode::ClampToEdge),
            compare: shadow_sampler(gpu),
        }
    }

    pub(super) fn bind(
        &self,
        frame: &Frame<'_>,
        targets: &[Target],
        settings: [f32; 4],
    ) -> BindGroup {
        let mut targets = targets.iter();
        let read = |binding: &Binding| match binding {
            Binding::Uniform => {
                let bytes = bytemuck::bytes_of(&settings);
                frame.queue().write_buffer(&self.settings, 0, bytes);
                Some(self.settings.as_entire_binding())
            }
            Binding::Sampler => Some(BindingResource::Sampler(&self.sampler)),
            Binding::Compare => Some(BindingResource::Sampler(&self.compare)),
            _ => targets.next().map(|&target| frame.read(target)),
        };
        let reads: Vec<_> = self.bindings.iter().filter_map(read).collect();
        group(frame.wgpu(), &self.layout, &reads)
    }
}

/// A pass of one triangle over its targets: a pipeline for each number of them, and at group 0 what it reads, a linear sampler and settings of its own among them.
pub struct FullscreenPass {
    pub(super) recipe: Recipe<'static>,
    shared: Shared,
    reads: Reads,
    pipelines: BTreeMap<usize, RenderPipeline>,
}

impl FullscreenPass {
    /// The pass of `recipe`, whose layouts are `bindings` and then the `shared` groups.
    #[must_use]
    pub fn new(
        device: &crate::Device,
        bindings: &[Binding],
        shared: Shared,
        recipe: Recipe<'static>,
    ) -> Self {
        let mut made = Self::on_use(device, bindings, shared, recipe);
        made.pipeline(device, 1);
        made
    }

    /// `new` for an effect a scene may leave off: no pipeline is made before the pass first records.
    #[must_use]
    pub fn on_use(
        device: &crate::Device,
        bindings: &[Binding],
        shared: Shared,
        recipe: Recipe<'static>,
    ) -> Self {
        Self {
            reads: Reads::new(device.wgpu(), recipe.label, bindings),
            recipe,
            shared,
            pipelines: BTreeMap::new(),
        }
    }

    fn pipeline(&mut self, device: &crate::Device, targets: usize) -> RenderPipeline {
        let make = || {
            let all = [
                &self.reads.layout,
                device.scene_layout(),
                device.effects_layout(),
            ];
            let layouts = match self.shared {
                Shared::Nothing => &all[..1],
                Shared::Scene => &all[..2],
                Shared::Effects => &all[..],
            };
            let recipe = Recipe {
                layouts,
                ..self.recipe.clone()
            };
            let formats: Vec<_> = self.recipe.target.into_iter().collect();
            pipeline_into(device.wgpu(), recipe, &formats.repeat(targets))
        };
        self.pipelines.entry(targets).or_insert_with(make).clone()
    }

    pub(super) fn ready(&mut self, device: &crate::Device, targets: usize) {
        self.pipeline(device, targets);
    }

    /// Draws `targets`, in the order of the texture bindings, into `to`.
    pub fn record(&mut self, frame: &mut Frame<'_>, to: Attach, targets: &[Target]) {
        self.draw(frame, &[to], targets, [0.0; 4], 1.0);
    }

    /// `record` into several targets of the recipe's format, the shader's locations in order; one it writes past them is dropped.
    pub fn record_into(&mut self, frame: &mut Frame<'_>, to: &[Attach], targets: &[Target]) {
        self.draw(frame, to, targets, [0.0; 4], 1.0);
    }

    /// `record` with the value of the `Uniform` binding, if there is one, and the blend's constant.
    pub fn record_with(
        &mut self,
        frame: &mut Frame<'_>,
        to: Attach,
        targets: &[Target],
        settings: [f32; 4],
        weight: f32,
    ) {
        self.draw(frame, &[to], targets, settings, weight);
    }

    pub(super) fn draw(
        &mut self,
        frame: &mut Frame<'_>,
        to: &[Attach],
        targets: &[Target],
        settings: [f32; 4],
        weight: f32,
    ) {
        let pipeline = self.pipeline(frame, to.len());
        let own = self.reads.bind(frame, targets, settings);
        let mut pass = frame.pass_into(self.recipe.label, to, None);
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &own, &[]);
        if self.shared != Shared::Nothing {
            pass.bind_scene(1);
        }
        if self.shared == Shared::Effects {
            pass.bind_effects(2);
        }
        let [r, g, b, a] = [f64::from(weight); 4];
        pass.set_blend_constant(wgpu::Color { r, g, b, a });
        pass.fullscreen();
    }
}

/// The depth-only passes of a shadow map: one pipeline, and a matrix of its own for each layer.
pub struct Casters {
    label: &'static str,
    pipeline: RenderPipeline,
    layers: Vec<(Buffer, BindGroup)>,
}

impl Casters {
    #[must_use]
    pub fn new(device: &Device, label: &'static str, layers: usize) -> Self {
        let matrix = layout(device, label, &[Binding::Uniform]);
        let shader = wgsl(label, &[PLACE, include_str!("../shaders/shadow.wgsl")]);
        let bias = wgpu::DepthBiasState {
            constant: 2,
            slope_scale: 2.0,
            clamp: 0.0,
        };
        let depth = DepthStencilState {
            bias,
            ..depth(true, CompareFunction::Less)
        };
        let recipe = Recipe {
            layouts: &[&matrix],
            cull: None,
            target: None,
            ..Recipe::mesh(label, shader, DEPTH, depth)
        };
        let layer = |_| {
            let buffer = uniform::<Mat4>(device, label);
            let bound = group(device, &matrix, &[buffer.as_entire_binding()]);
            (buffer, bound)
        };
        Self {
            label,
            pipeline: pipeline(device, recipe),
            layers: (0..layers).map(layer).collect(),
        }
    }

    /// Draws each layer of `map` through its matrix: the shadow casters the matrix may see, or those its face may.
    pub fn record(
        &self,
        frame: &mut Frame<'_>,
        map: Target,
        casts: impl IntoIterator<Item = (Mat4, Option<Face>)>,
    ) {
        for (layer, (matrix, face)) in casts.into_iter().enumerate() {
            self.layer(frame, map, layer, matrix, |pass| match face {
                Some(face) => pass.draw_seen(face),
                None => pass.draw_casters(matrix),
            });
        }
    }

    /// Draws the scene's sun into `map`, a layer a cascade, leaving those `Frame::sunlit` does.
    pub fn record_sun(&self, frame: &mut Frame<'_>, map: Target) {
        let cascades = frame.scene().cascades;
        for at in frame.sunlit() {
            if let Some(&matrix) = cascades.get(at) {
                self.layer(frame, map, at, matrix, |pass| pass.draw_sunlit(at));
            }
        }
    }

    fn layer(
        &self,
        frame: &mut Frame<'_>,
        map: Target,
        at: usize,
        matrix: Mat4,
        draw: impl FnOnce(&mut Pass<'_>),
    ) {
        let Some(((buffer, bound), layer)) = self.layers.get(at).zip(at.try_into().ok()) else {
            return;
        };
        let bytes = bytemuck::bytes_of(&matrix);
        frame.queue().write_buffer(buffer, 0, bytes);
        let to = Attach::clear(map).layer(layer);
        let mut pass = frame.pass(self.label, None, Some(to));
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, bound, &[]);
        draw(&mut pass);
    }
}
