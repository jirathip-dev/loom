use super::uniform::SceneUniform;
use crate::recipe::{entry, group, layout, linear, texture, uniform};
use crate::{Look, MAX_CUTAWAY_POINTS, MAX_LAMP_SHADOWS, Scene, Visibility};
use glam::camera::rh::{proj::directx, view::look_at_mat4};
use glam::{Mat4, Vec2, Vec3};
use std::f32::consts::FRAC_PI_2;
use wgpu::{BindGroupLayout, BindingType, ShaderStages, TextureSampleType, TextureViewDimension};

/// The faces of a point light's shadow cube in the order of its layers: the axis each looks along and its up.
pub const LAMP_AXES: [(Vec3, Vec3); 6] = [
    (Vec3::X, Vec3::Y),
    (Vec3::NEG_X, Vec3::Y),
    (Vec3::Y, Vec3::Z),
    (Vec3::NEG_Y, Vec3::Z),
    (Vec3::Z, Vec3::Y),
    (Vec3::NEG_Z, Vec3::Y),
];
const LAMP_FACES: usize = LAMP_AXES.len();
/// How many places in a pixel a smoothed frame takes in turn.
pub const JITTERS: u16 = 16;
const LAYERS: usize = MAX_LAMP_SHADOWS * LAMP_FACES;

/// The effects as the shaders read them, matching `recipe::EFFECTS`; the shader says what each `w` holds.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct EffectsUniform {
    pub counts: [u32; 4],
    pub right: [f32; 4],
    pub up: [f32; 4],
    pub cut: [f32; 4],
    pub points: [[f32; 4]; MAX_CUTAWAY_POINTS],
    pub sight_area: [f32; 4],
    pub sight_look: [f32; 4],
    pub lamps: [Mat4; LAYERS],
    pub ground: [f32; 4],
    pub near_light: [f32; 4],
    pub air: [f32; 4],
    pub focus: [f32; 4],
    pub past: Mat4,
    pub settle: [f32; 4],
}

/// Which effects a frame's scene uses, so a module records nothing for the rest.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Features {
    pub decals: usize,
    pub cutaway: bool,
    pub visibility: bool,
    pub lamps: usize,
    pub transparent: bool,
    pub look: Look,
}

impl Features {
    /// Whether an effect changes how opaque surfaces are lit.
    #[must_use]
    pub fn relit(&self) -> bool {
        let look = self.look.environment.is_some() || self.look.contact.is_some();
        self.decals + self.lamps > 0 || self.cutaway || self.visibility || look
    }
}

impl EffectsUniform {
    pub(super) fn new(scene: &Scene, seen: &SceneUniform) -> Self {
        let mut made: Self = bytemuck::Zeroable::zeroed();
        let of = |count: usize| u32::try_from(count).unwrap_or(0);
        let effects = &scene.effects;
        let axes = scene.eye.view.inverse();
        made.right = axes.x_axis.to_array();
        made.up = axes.y_axis.to_array();
        if let Some(cutaway) = &effects.cutaway {
            made.cut = [
                cutaway.radius,
                cutaway.soft,
                cutaway.clearance,
                cutaway.strength,
            ];
            for (slot, point) in made.points.iter_mut().zip(&cutaway.points) {
                *slot = point.extend(1.0).to_array();
            }
        }
        if let Some(mask) = &effects.visibility {
            made.sight_area = mask.area();
            made.sight_look = mask.look();
        }
        let mut lamps = 0;
        if let Some(shadows) = effects.lamp_shadows {
            lamps = usize::try_from(shadows.count)
                .unwrap_or(MAX_LAMP_SHADOWS)
                .min(scene.point_lights.len())
                .min(MAX_LAMP_SHADOWS);
            let (slots, _) = made.lamps.as_chunks_mut::<LAMP_FACES>();
            for (faces, light) in slots.iter_mut().zip(&seen.point_pos).take(lamps) {
                *faces = lamp_faces(*light, shadows.near);
            }
        }
        made.counts = [
            of(effects.cutaway.as_ref().map_or(0, |c| c.points.len())),
            of(lamps),
            u32::from(effects.visibility.is_some()),
            of(effects.decals.len()),
        ];
        made.finish(&scene.look);
        made
    }

    fn finish(&mut self, look: &Look) {
        if let Some(light) = look.environment {
            let [r, g, b] = light.ground;
            self.ground = [r, g, b, light.diffuse];
            self.near_light[0] = light.specular;
        }
        if let Some(shadows) = look.contact {
            self.near_light[1] = shadows.length;
        }
        if let Some(bounce) = look.bounce {
            self.near_light[2] = bounce.strength;
            self.near_light[3] = bounce.radius;
        }
        if let Some(shafts) = look.shafts {
            self.air = [shafts.density, shafts.reach, 0.0, 0.0];
        }
        if let Some(focus) = look.focus {
            self.focus = [focus.distance, focus.range, focus.blur, 0.0];
        }
        if let Some(edges) = look.edges {
            self.settle[0] = edges.history;
        }
    }

    pub(super) fn settled(mut self, phase: u16, past: Option<Mat4>) -> Self {
        self.settle[1] = f32::from(phase);
        self.settle[2] = if past.is_some() { 1.0 } else { 0.0 };
        self.past = past.unwrap_or(Mat4::IDENTITY);
        self
    }

    pub(super) fn features(&self, transparent: bool, look: Look) -> Features {
        let [points, lamps, mask, decals] = self.counts;
        let of = |count| usize::try_from(count).unwrap_or(0);
        Features {
            decals: of(decals),
            cutaway: points > 0,
            visibility: mask > 0,
            lamps: of(lamps),
            transparent,
            look,
        }
    }
}

fn halton(mut index: u16, base: u16) -> f32 {
    let (mut sum, mut part) = (0.0, 1.0);
    while index > 0 {
        part /= f32::from(base);
        sum += part * f32::from(index % base);
        index /= base;
    }
    sum
}

pub fn jitter(phase: u16, (width, height): (u32, u32)) -> Vec2 {
    let side = |n: u32| f32::from(u16::try_from(n.max(1)).unwrap_or(u16::MAX));
    let within = Vec2::new(halton(phase, 2), halton(phase, 3)) - 0.5;
    within * 2.0 / Vec2::new(side(width), side(height))
}

fn lamp_faces([x, y, z, radius]: [f32; 4], near: f32) -> [Mat4; LAMP_FACES] {
    let from = Vec3::new(x, y, z);
    let far = radius.max(0.1);
    let proj = directx::perspective(FRAC_PI_2, 1.0, near.min(far * 0.5), far);
    LAMP_AXES.map(|(along, up)| proj * look_at_mat4(from, from + along, up))
}

/// The effects' bind group: the uniform, the visibility mask and its sampler, made again when the mask's size changes.
pub struct Shared {
    pub layout: BindGroupLayout,
    pub group: wgpu::BindGroup,
    uniform: wgpu::Buffer,
    sampler: wgpu::Sampler,
    mask: Option<wgpu::Texture>,
}

impl Shared {
    pub fn new(device: &wgpu::Device, seen: &wgpu::TextureView) -> Self {
        let layout = layout(
            device,
            "effects",
            &[
                uniform(0, ShaderStages::VERTEX_FRAGMENT),
                texture(
                    1,
                    TextureSampleType::Float { filterable: true },
                    TextureViewDimension::D2,
                ),
                entry(
                    2,
                    ShaderStages::FRAGMENT,
                    BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                ),
            ],
        );
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("effects"),
            size: size_of::<EffectsUniform>().try_into().unwrap_or(0),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sampler = linear(device);
        let group = bound(device, &layout, &uniform, seen, &sampler);
        Self {
            layout,
            group,
            uniform,
            sampler,
            mask: None,
        }
    }

    pub fn write(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        values: &EffectsUniform,
        mask: Option<&Visibility>,
    ) {
        queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(values));
        let Some((texels, (width, height))) = mask.map(Visibility::texels) else {
            return;
        };
        let size = super::targets::extent((width, height));
        let kept = self.mask.take().filter(|made| made.size() == size);
        let made = kept.unwrap_or_else(|| {
            let made = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("visibility"),
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::R8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let view = made.create_view(&wgpu::TextureViewDescriptor::default());
            self.group = bound(device, &self.layout, &self.uniform, &view, &self.sampler);
            made
        });
        queue.write_texture(
            made.as_image_copy(),
            texels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width),
                rows_per_image: None,
            },
            size,
        );
        self.mask = Some(made);
    }
}

fn bound(
    device: &wgpu::Device,
    layout: &BindGroupLayout,
    uniform: &wgpu::Buffer,
    mask: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
) -> wgpu::BindGroup {
    group(
        device,
        layout,
        &[
            uniform.as_entire_binding(),
            wgpu::BindingResource::TextureView(mask),
            wgpu::BindingResource::Sampler(sampler),
        ],
    )
}
