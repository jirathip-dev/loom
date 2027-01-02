use crate::recipe::{
    Binding, EFFECTS, OVER_LIT, PLACE, Recipe, SHEER, depth, filled, group, layout, pipeline_into,
    shadow_sampler, wgsl,
};
use crate::{Attach, Device, Frame, Module, Target, TargetSpec};
use wgpu::{
    BindGroupLayout, BindingResource, BufferUsages, CompareFunction, RenderPipeline, Sampler,
    TextureFormat,
};

const SPARE: [u8; 48] = [0; 48];

/// Translucent meshes and soft particles over the lit scene, farthest first. Records nothing for a scene with neither.
pub struct Transparent {
    /// The light that stands before the sky or a `Cel`, without what is behind it, so `Tone` can expose the one and not the other.
    pub light: Target,
    hdr: Target,
    depth: Target,
    map: Target,
    open: Target,
    format: TextureFormat,
    particles: BindGroupLayout,
    around: BindGroupLayout,
    sampler: Sampler,
    pipelines: Option<[RenderPipeline; 2]>,
}

impl Transparent {
    pub fn new(device: &mut Device, hdr: Target, depth: Target, map: Target) -> Self {
        let format = device.format(hdr);
        let light = device.target(TargetSpec::screen("sheer", format));
        let gpu = device.wgpu();
        let around = [
            Binding::Depth,
            Binding::DepthLayers,
            Binding::Compare,
            Binding::Texels,
        ];
        Self {
            light,
            hdr,
            depth,
            map,
            open: device.blank(),
            format,
            particles: layout(gpu, "particles", &[Binding::Storage]),
            around: layout(gpu, "around", &around),
            sampler: shadow_sampler(gpu),
            pipelines: None,
        }
    }

    /// Takes a pixel for the sky's where `open`, a `Sky`'s, says so, and not only where the depth is clear.
    #[must_use]
    pub fn with_open(self, open: Target) -> Self {
        Self { open, ..self }
    }

    fn pipelines(&self, device: &Device) -> [RenderPipeline; 2] {
        let made = |label, own, group, mesh: bool| {
            let shader = wgsl(label, &[PLACE, EFFECTS, SHEER, own]);
            let (scene, effects) = (device.scene_layout(), device.effects_layout());
            let depth = depth(false, CompareFunction::LessEqual);
            let recipe = Recipe {
                layouts: &[scene, group, effects, &self.around],
                mesh,
                blend: Some(OVER_LIT),
                ..Recipe::mesh(label, shader, self.format, depth)
            };
            pipeline_into(device.wgpu(), recipe, &[self.format; 2])
        };
        let mesh = include_str!("../shaders/translucent.wgsl");
        let particle = include_str!("../shaders/particles.wgsl");
        [
            made("translucent", mesh, device.material_layout(), true),
            made("particles", particle, &self.particles, false),
        ]
    }
}

impl Module for Transparent {
    fn record(&mut self, frame: &mut Frame<'_>) {
        if !frame.features().transparent {
            return;
        }
        let made = self.pipelines.take();
        let made = made.unwrap_or_else(|| self.pipelines(frame));
        let [mesh, particle] = self.pipelines.insert(made);
        let rows = match bytemuck::cast_slice(frame.particles()) {
            [] => &SPARE,
            rows => rows,
        };
        let gpu = frame.wgpu();
        let rows = filled(gpu, "particles", rows, BufferUsages::STORAGE);
        let particles = group(gpu, &self.particles, &[rows.as_entire_binding()]);
        let open = if frame.wrote(self.open) {
            self.open
        } else {
            frame.blank()
        };
        let around = [
            frame.read(self.depth),
            frame.read(self.map),
            BindingResource::Sampler(&self.sampler),
            frame.read(open),
        ];
        let around = group(gpu, &self.around, &around);
        let to = [Attach::keep(self.hdr), frame.onto(self.light)];
        let mut pass = frame.pass_into("transparent", &to, Some(Attach::read(self.depth)));
        pass.bind_scene(0);
        pass.bind_effects(2);
        pass.set_bind_group(3, &around, &[]);
        pass.draw_sheer(mesh, particle, &particles);
    }
}
