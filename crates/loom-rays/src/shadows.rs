use crate::lost::Lost;
use crate::scene::{Casters, NUMBER, World};
use crate::ticket::Ticket;
use loom_render::recipe::Binding::{Depth, Texels};
use loom_render::recipe::{
    DEPTH, EFFECTS, FullscreenPass, Recipe, SCREEN, Shared, group, pipeline, uniform, wgsl,
};
use loom_render::wgpu::{
    self, BindGroupLayout, BindingType, Buffer, BufferBindingType, RenderPipeline, ShaderStages,
    TextureFormat, TextureSampleType, TextureViewDimension,
};
use loom_render::{Attach, CASCADES, Device, Frame, MeshId, Module, RAYS, Target, TargetSpec};

const SHARE: TextureFormat = TextureFormat::R8Unorm;
const WIDEST: f32 = 0.2;

/// How the sun's rays are cast.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cast {
    /// The tangent of half the sun's width as seen from the ground: 0 for a hard edge.
    pub soft: f32,
    /// Whether fibres throw shadows too.
    pub fibres: bool,
    /// The most triangles of bent shapes that one frame builds: about 60,000 take a millisecond on an M6. Bodies come first, and one past it has its shadow from the map, which is then read beside the rays. Coats share the rest, with fewer and wider fibres where it is short.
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

/// The sun's shadow, traced by one ray a pixel: what casts it is every mesh of the shadow map, and the fibres, which the map leaves out. A thing that bends throws the shadow it had a frame or two before, where it stands now.
pub struct Shadows {
    /// How much of the sun each pixel sees: with `instead`, what `Lit::with_traced` takes.
    pub shade: Target,
    /// The map that shadows nothing, which a frame clears when every caster is in `shade`.
    pub instead: Target,
    pub cast: Cast,
    rough: Target,
    reads: [Target; 2],
    layout: BindGroupLayout,
    settings: Buffer,
    sun: RenderPipeline,
    clean: FullscreenPass,
    pub(crate) world: World,
}

fn layout(gpu: &wgpu::Device) -> BindGroupLayout {
    let texture = |sample_type| BindingType::Texture {
        sample_type,
        view_dimension: TextureViewDimension::D2,
        multisampled: false,
    };
    let types = [
        texture(TextureSampleType::Depth),
        texture(TextureSampleType::Float { filterable: false }),
        BindingType::AccelerationStructure {
            vertex_return: false,
        },
        BindingType::Buffer {
            ty: BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
    ];
    let entries: Vec<_> = (0..)
        .zip(types)
        .map(|(binding, ty)| wgpu::BindGroupLayoutEntry {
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
    /// The pass over the prepass's `depth` and `normal`, or none on a device that was opened without rays: the scene then keeps its shadow map.
    pub fn new(device: &mut Device, depth: Target, normal: Target) -> Option<Self> {
        if !device.wgpu().features().contains(RAYS) {
            return None;
        }
        let layers = u32::try_from(CASCADES).unwrap_or(1);
        let instead = TargetSpec::fixed("no shadow map", DEPTH, (1, 1), layers);
        let instead = device.target(instead);
        let rough = device.target(TargetSpec::screen("rough sun", SHARE));
        let shade = device.target(TargetSpec::screen("sun", SHARE));
        let clean = Recipe::screen("sun cleaned", include_str!("shaders/clean.wgsl"), SHARE);
        let gpu = device.wgpu();
        let own = layout(gpu);
        let parts = [
            "enable wgpu_ray_query;",
            NUMBER,
            EFFECTS,
            SCREEN,
            include_str!("shaders/sun.wgsl"),
        ];
        let layouts = [&own, device.scene_layout(), device.effects_layout()];
        let recipe = Recipe {
            layouts: &layouts,
            ..Recipe::fullscreen("sun", wgsl("sun", &parts), SHARE)
        };
        Some(Self {
            sun: pipeline(gpu, recipe),
            settings: uniform::<[f32; 4]>(gpu, "sun"),
            world: World::new(gpu),
            clean: FullscreenPass::new(device, &[Texels, Depth], Shared::Effects, clean),
            layout: own,
            shade,
            instead,
            cast: Cast::default(),
            rough,
            reads: [depth, normal],
        })
    }

    /// The shapes that were last found missing from a scene, and how many were in all. The shadow map is read beside the rays from when one is known until none is.
    #[must_use]
    pub fn lost(&self) -> (&[Lost], u64) {
        let (last, all) = &self.world.lost;
        (last, *all)
    }

    /// How many frames' shapes have been looked for and answered for: an answer comes a frame or two late.
    #[must_use]
    pub fn searched(&self) -> u64 {
        self.world.searched()
    }

    fn trace(&self, frame: &mut Frame<'_>, bound: &wgpu::BindGroup) {
        let mut pass = frame.pass("sun", Some(Attach::clear(self.rough)), None);
        pass.set_pipeline(&self.sun);
        pass.set_bind_group(0, bound, &[]);
        pass.bind_scene(1);
        pass.bind_effects(2);
        pass.fullscreen();
    }
}

impl Module for Shadows {
    fn record(&mut self, frame: &mut Frame<'_>) {
        let casters = Casters {
            bodies: frame.casters(),
            coats: frame.caster_coats(),
        };
        let cast = self.cast;
        let soft = cast.soft;
        let soft = if soft.is_finite() {
            soft.clamp(0.0, WIDEST)
        } else {
            0.0
        };
        let settings: Vec<u8> = [soft, 0.0, 0.0, 0.0]
            .into_iter()
            .flat_map(f32::to_ne_bytes)
            .collect();
        frame.queue().write_buffer(&self.settings, 0, &settings);
        let on = frame.output();
        let ticket = Ticket::of(on.encoder);
        let stood = self
            .world
            .stand((on.gpu, on.encoder), &casters, cast, &ticket);
        if let Some((tree, whole)) = stood {
            let [depth, normal] = self.reads;
            let reads = [
                frame.read(depth),
                frame.read(normal),
                tree.as_binding(),
                self.settings.as_entire_binding(),
            ];
            let bound = group(frame.wgpu(), &self.layout, &reads);
            self.trace(frame, &bound);
            let to = Attach::clear(self.shade);
            self.clean.record(frame, to, &[self.rough, depth]);
            for layer in (0..).take(if whole { CASCADES } else { 0 }) {
                let to = Attach::clear(self.instead).layer(layer);
                drop(frame.pass("no shadow map", None, Some(to)));
            }
        }
        let freed = self.world.meshes().filter(|mesh| !frame.holds(*mesh));
        let freed: Vec<MeshId> = freed.collect();
        let on = frame.output();
        self.world
            .build((on.gpu, on.encoder), &casters, cast, &ticket, &freed);
    }
}
