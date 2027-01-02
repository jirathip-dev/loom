use crate::clean::{Cleanup, FEW, Reads, Turn};
use crate::quality::Steps;
use crate::scene::{NUMBER, Stood};
use loom_render::recipe::Binding::{Depth, Texels, Uniform};
use loom_render::recipe::{DEPTH, EFFECTS, Recipe, SCREEN, group, pipeline, uniform, wgsl};
use loom_render::wgpu::{
    self, BindGroupLayout, BindGroupLayoutEntry, BindingType, Buffer, BufferBindingType,
    RenderPipeline, ShaderStages, TextureFormat,
};
use loom_render::{Attach, CASCADES, Device, Frame, Target, TargetSpec};

const WIDEST: f32 = 0.2;

/// How the sun's rays are cast, and what stands in their scene.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cast {
    /// The tangent of half the sun's width as seen from the ground: 0 for a hard edge.
    pub soft: f32,
    /// Whether coats stop light too.
    pub fibres: bool,
    /// The most triangles of bent shapes that one frame builds: about 60,000 take a millisecond on an M6. Bodies come first, and one past it has its shadow from the map, which is then read beside the rays. A coat, which has as many as its body, is left out where there is no more room.
    pub most: u32,
}

impl Default for Cast {
    fn default() -> Self {
        Self {
            soft: 0.0047,
            fibres: true,
            most: 300_000,
        }
    }
}

impl Cast {
    fn softness(&self) -> f32 {
        if self.soft.is_finite() {
            self.soft.clamp(0.0, WIDEST)
        } else {
            0.0
        }
    }
}

/// The sun's shadow: what casts it is every mesh of the shadow map, and the coats, which the map leaves out.
pub struct Shadows {
    instead: Target,
    cleanup: Cleanup,
    layout: BindGroupLayout,
    settings: Buffer,
    sun: RenderPipeline,
}

fn layout(gpu: &wgpu::Device) -> BindGroupLayout {
    let types = [
        Depth.ty(),
        Texels.ty(),
        BindingType::AccelerationStructure {
            vertex_return: false,
        },
        Uniform.ty(),
        BindingType::Buffer {
            ty: BufferBindingType::Storage { read_only: true },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
    ];
    let entries: Vec<_> = (0..)
        .zip(types)
        .map(|(binding, ty)| BindGroupLayoutEntry {
            binding,
            visibility: ShaderStages::FRAGMENT,
            ty,
            count: None,
        })
        .collect();
    gpu.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("sun"),
        entries: &entries,
    })
}

impl Shadows {
    pub fn new(device: &mut Device) -> Self {
        let layers = u32::try_from(CASCADES).unwrap_or(1);
        let instead = TargetSpec::fixed("no shadow map", DEPTH, (1, 1), layers);
        let instead = device.target(instead);
        let formats = [TextureFormat::R8Unorm, TextureFormat::R16Float];
        let cleanup = Cleanup::new(device, "sun cleaned", formats, 1.0);
        let gpu = device.wgpu();
        let own = layout(gpu);
        let parts = [
            "enable wgpu_ray_query;",
            NUMBER,
            EFFECTS,
            SCREEN,
            FEW,
            include_str!("shaders/sun.wgsl"),
        ];
        let layouts = [&own, device.scene_layout(), device.effects_layout()];
        let recipe = Recipe {
            layouts: &layouts,
            ..Recipe::fullscreen("sun", wgsl("sun", &parts), TextureFormat::R8Unorm)
        };
        Self {
            sun: pipeline(gpu, recipe),
            settings: uniform::<[f32; 8]>(gpu, "sun"),
            layout: own,
            instead,
            cleanup,
        }
    }

    /// How much of the sun each pixel sees, and the map that shadows nothing: what `Lit::with_traced` takes.
    pub fn targets(&self) -> [Target; 2] {
        [self.cleanup.clean, self.instead]
    }

    pub fn trace(
        &self,
        frame: &mut Frame<'_>,
        (reads, turn): (Reads, Turn),
        (steps, cast): (Steps, Cast),
        stood: &Stood<'_>,
    ) {
        let soft = cast.softness().to_bits();
        let [first, many] = stood.shells;
        let (wide, high) = frame.drawn();
        let wide = turn.columns(wide);
        let Turn { turn, part } = turn;
        let settings = [soft, turn, steps.rays, part, first, many, 0, 0];
        let settings = crate::shapes::bytes(settings);
        frame.queue().write_buffer(&self.settings, 0, &settings);
        let all = [
            frame.read(reads.depth),
            frame.read(reads.normal),
            stood.tree.as_binding(),
            self.settings.as_entire_binding(),
            stood.coats.as_entire_binding(),
        ];
        let bound = group(frame.wgpu(), &self.layout, &all);
        let to = Attach::clear(self.cleanup.rough);
        let mut pass = frame.pass("sun", Some(to), None);
        pass.set_scissor_rect(0, 0, wide, high);
        pass.set_pipeline(&self.sun);
        pass.set_bind_group(0, &bound, &[]);
        pass.bind_scene(1);
        pass.bind_effects(2);
        pass.fullscreen();
    }

    /// Cleans the shadow, and clears the map in its stead where `whole` says that no caster is missing from it.
    pub fn clean(&self, frame: &mut Frame<'_>, (reads, turn): (Reads, Turn), whole: bool) {
        self.cleanup.record(frame, reads, turn);
        for layer in (0..).take(if whole { CASCADES } else { 0 }) {
            let to = Attach::clear(self.instead).layer(layer);
            drop(frame.pass("no shadow map", None, Some(to)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Cast, WIDEST};
    use proptest::prelude::*;

    proptest! {
        #[test]
        fn prop_the_sun_is_never_wider_than_it_may_be(soft in proptest::num::f32::ANY) {
            let cast = Cast { soft, ..Cast::default() };
            prop_assert!((0.0..=WIDEST).contains(&cast.softness()));
        }
    }
}
