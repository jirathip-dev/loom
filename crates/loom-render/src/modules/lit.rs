use crate::recipe::{
    EFFECTS, LIT_EFFECTS, LIT_PLAIN, PLACE, Recipe, STYLE, depth, entry, group, layout, pipeline,
    shadow_sampler, texture, wgsl,
};
use crate::{Attach, Device, Extent, Features, Frame, Module, Target, TargetSpec};
use wgpu::{
    BindGroupLayout, BindGroupLayoutEntry, BindingResource, BindingType, CompareFunction, Face,
    RenderPipeline, Sampler, ShaderStages, TextureFormat, TextureSampleType, TextureViewDimension,
};

const HDR: TextureFormat = TextureFormat::Rgba16Float;
const SHADER: &str = include_str!("../shaders/lit.wgsl");

struct Relit {
    paint: Target,
    lamps: Target,
    contact: Target,
    light: BindGroupLayout,
    layouts: [BindGroupLayout; 3],
    pipeline: Option<RenderPipeline>,
}

/// The lit scene in HDR: the material model under the sun, its shadows and the ambient occlusion.
pub struct Lit {
    pub hdr: Target,
    depth: Target,
    map: Target,
    occlusion: Target,
    light_layout: BindGroupLayout,
    sampler: Sampler,
    pipeline: RenderPipeline,
    relit: Option<Relit>,
}

fn light_entries() -> [BindGroupLayoutEntry; 6] {
    let float = TextureSampleType::Float { filterable: false };
    [
        texture(0, TextureSampleType::Depth, TextureViewDimension::D2Array),
        entry(
            1,
            ShaderStages::FRAGMENT,
            BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
        ),
        texture(2, float, TextureViewDimension::D2),
        texture(3, float, TextureViewDimension::D2),
        texture(4, TextureSampleType::Depth, TextureViewDimension::D2Array),
        texture(5, float, TextureViewDimension::D2),
    ]
}

fn made(gpu: &wgpu::Device, parts: &[&str], layouts: &[&BindGroupLayout]) -> RenderPipeline {
    pipeline(
        gpu,
        Recipe {
            label: "lit",
            shader: wgsl("lit", parts),
            layouts,
            mesh: true,
            cull: Some(Face::Back),
            target: Some(HDR),
            blend: None,
            depth: Some(depth(false, CompareFunction::Equal)),
        },
    )
}

impl Lit {
    pub fn new(device: &mut Device, depth_target: Target, map: Target, occlusion: Target) -> Self {
        let hdr = device.target(TargetSpec {
            label: "hdr",
            format: HDR,
            extent: Extent::Screen,
        });
        let gpu = device.wgpu();
        let [map_entry, sampler_entry, occlusion_entry, ..] = light_entries();
        let light_layout = layout(gpu, "light", &[map_entry, sampler_entry, occlusion_entry]);
        let pipeline = made(
            gpu,
            &[PLACE, STYLE, LIT_PLAIN, SHADER],
            &[
                device.scene_layout(),
                device.material_layout(),
                &light_layout,
            ],
        );
        Self {
            hdr,
            depth: depth_target,
            map,
            occlusion,
            light_layout,
            sampler: shadow_sampler(gpu),
            pipeline,
            relit: None,
        }
    }

    /// Lets a scene's decals (`paint`), point light shadows (`lamps`), contact shadows, environment light and visibility mask reach the surfaces.
    #[must_use]
    pub fn with_effects(
        self,
        device: &Device,
        paint: Target,
        lamps: Target,
        contact: Target,
    ) -> Self {
        Self {
            relit: Some(Relit {
                paint,
                lamps,
                contact,
                light: layout(device.wgpu(), "relit", &light_entries()),
                layouts: [
                    device.scene_layout().clone(),
                    device.material_layout().clone(),
                    device.effects_layout().clone(),
                ],
                pipeline: None,
            }),
            ..self
        }
    }
}

impl Relit {
    fn reads(&self, features: Features, flat: Target, layered: Target) -> [Target; 3] {
        [
            if features.decals > 0 {
                self.paint
            } else {
                flat
            },
            if features.lamps > 0 {
                self.lamps
            } else {
                layered
            },
            if features.look.contact.is_some() {
                self.contact
            } else {
                flat
            },
        ]
    }

    fn pipeline(&mut self, gpu: &wgpu::Device) -> &RenderPipeline {
        let [scene, material, effects] = &self.layouts;
        self.pipeline.get_or_insert_with(|| {
            made(
                gpu,
                &[PLACE, STYLE, EFFECTS, LIT_EFFECTS, SHADER],
                &[scene, material, &self.light, effects],
            )
        })
    }
}

impl Module for Lit {
    fn record(&mut self, frame: &mut Frame<'_>) {
        let features = frame.features();
        let shared = [
            BindingResource::TextureView(frame.view(self.map)),
            BindingResource::Sampler(&self.sampler),
            BindingResource::TextureView(frame.view(self.occlusion)),
        ];
        let relit = self.relit.as_mut().filter(|_| features.relit());
        let effects = relit.is_some();
        let (light, pipeline) = if let Some(relit) = relit {
            let own = relit
                .reads(features, self.occlusion, self.map)
                .map(|target| BindingResource::TextureView(frame.view(target)));
            let light = group(frame.wgpu(), &relit.light, &[&shared[..], &own].concat());
            (light, relit.pipeline(frame.wgpu()))
        } else {
            let light = group(frame.wgpu(), &self.light_layout, &shared);
            (light, &self.pipeline)
        };
        let mut pass = frame.pass(
            "lit",
            Some(Attach::clear(self.hdr)),
            Some(Attach::keep(self.depth)),
        );
        pass.bind_scene(0);
        pass.set_bind_group(2, &light, &[]);
        pass.set_pipeline(pipeline);
        if effects {
            pass.bind_effects(3);
        }
        pass.draw_scene(Some(1));
    }
}
