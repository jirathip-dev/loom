use super::figures::Coated;
use super::frame::Span;
use super::sheer::Sheer;
use super::uniform::SceneUniform;
use super::{Device, Mesh, Target};
use crate::half::from_half;
use crate::recipe::{STRAND_BYTES, buffer, failed, read_texture, readback};
use crate::{
    Decal, Eye, GpuError, Instance, LampShadows, Look, Material, MaterialId, MeshId, Particle,
    PbrSurface, Scene, TextureId, Translucent, Vertex, Water, Weather,
};
use glam::{Vec3, Vec4};
use std::f32::consts::{PI, TAU};
use std::ops::Range;
use wgpu::BufferUsages;

mod around;
mod falling;
pub use falling::HandedFall;

/// What a material was made from, each number held to what a shader may be given, as the draft draws it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Finish {
    Material(Material),
    Surface(PbrSurface),
    Water(Water),
    Translucent(Translucent),
}

/// A scene as plain data: all that `Device::frame` draws of it, for a renderer on a GPU of its own.
#[derive(Clone, Debug)]
pub struct Handout {
    pub scene: SceneUniform,
    /// The view and the projection apart: far from the middle of the world their product in `scene` has lost what tells the lens.
    pub eye: Eye,
    pub look: Look,
    pub weather: Weather,
    /// Every copy that is drawn, already leaning with the wind.
    pub placed: Vec<Instance>,
    /// The solid draws and then the translucent ones.
    pub draws: Vec<HandedDraw>,
    pub coats: Vec<HandedCoat>,
    pub particles: Vec<Particle>,
    /// The rain and the snow in the air, also under a roof, where none is drawn.
    pub falling: Vec<HandedFall>,
    pub decals: Vec<Decal>,
    pub lamp_shadows: Option<LampShadows>,
    /// Whether the scene has a cutaway, which opens what stands before the eye.
    pub cutaway: bool,
    /// Whether the scene has a visibility mask, which hides what was not seen.
    pub masked: bool,
}

/// One draw of a `Handout`, by its share of `Handout::placed`.
#[derive(Clone, Debug)]
pub struct HandedDraw {
    pub mesh: MeshId,
    pub material: MaterialId,
    pub instances: Range<usize>,
    /// A skinned figure's corners as its bones bend them.
    pub bent: Option<Vec<Vertex>>,
    pub casts: bool,
    pub translucent: bool,
}

/// A figure's fibres in the world: `steps` + 1 points each from the root up, `[x, y, z, half the width]`, and one colour each, which the ribbon multiplies by 0.66 at the root to 1.16 at the tip, and there by `tip` too.
#[derive(Clone, Debug, PartialEq)]
pub struct HandedCoat {
    /// Its colour is multiplied with each fibre's.
    pub material: MaterialId,
    pub steps: u32,
    pub points: Vec<[f32; 4]>,
    pub colours: Vec<[f32; 3]>,
    /// The way the skin faces at the root of each fibre, by which a decal fades on it.
    pub normals: Vec<[f32; 3]>,
    /// What the colour of every fibre is multiplied by at its tip; at the root it is 1, and in between it goes evenly from one to the other.
    pub tip: [f32; 3],
}

/// A texture's size and its RGBA8 texels, row by row from the top left.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HandedTexture {
    pub size: (u32, u32),
    pub texels: Vec<u8>,
}

fn signed(packed: f32) -> [f32; 4] {
    let whole = packed.to_bits().to_le_bytes().map(u8::cast_signed);
    whole.map(|n| (f32::from(n) / 127.0).max(-1.0))
}

fn smooth(share: f32) -> f32 {
    let share = share.clamp(0.0, 1.0);
    share * share * (3.0 - 2.0 * share)
}

struct Spine {
    at: Vec4,
    ways: [Vec3; 3],
    coil: f32,
    shape: [f32; 3],
    stands: f32,
    droop: f32,
    half_width: f32,
    colour: [f32; 3],
}

impl Spine {
    fn new(row: &[f32; STRAND_BYTES / 4]) -> Self {
        let [
            x,
            y,
            z,
            long,
            normal,
            _,
            ahead,
            _,
            _,
            _,
            _,
            wide,
            warm,
            cool,
            shape,
            _,
        ] = *row;
        let [nx, ny, nz, turn] = signed(normal);
        let [ax, ay, az, droop] = signed(ahead);
        let normal = Vec3::new(nx, ny, nz).normalize_or(Vec3::Y);
        let ahead = Vec3::new(ax, ay, az).reject_from_normalized(normal);
        let ahead = ahead.normalize_or(Vec3::X);
        let [curl, lean, chance, _] = shape.to_bits().to_le_bytes().map(|n| f32::from(n) / 255.0);
        let part = |two: f32, up: u32| {
            let bits = two.to_bits() >> up & 0xFFFF;
            from_half(u16::try_from(bits).unwrap_or(0))
        };
        Self {
            at: Vec4::new(x, y, z, long),
            ways: [normal, ahead, normal.cross(ahead)],
            coil: turn,
            shape: [curl, lean, chance],
            stands: part(cool, 16),
            droop,
            half_width: wide,
            colour: [part(warm, 0), part(warm, 16), part(cool, 0)],
        }
    }

    fn point(&self, t: f32) -> [f32; 4] {
        let ([normal, ahead, side], [curl, lean, chance]) = (self.ways, self.shape);
        let arch = (PI * t).sin();
        let rise = 1.0 - 0.8 * lean;
        let run = (1.0 - rise * rise).max(0.0).sqrt();
        let way = if self.coil > 0.0 {
            let (sin, cos) = (TAU * (1.5 * t + chance)).sin_cos();
            let round = side * cos + (normal * run - ahead * rise) * sin;
            let wide = self.coil * self.coil * smooth(t / 0.35);
            normal * (rise * t * 0.8 * self.stands) + ahead * (run * t * 0.6) + round * wide
        } else {
            let lift = rise * t + arch * curl * 0.55 - 0.08 * (1.0 - t);
            let onward = t + (t * t - t) * self.droop;
            normal * (lift * self.stands)
                + ahead * (run * onward)
                + side * ((chance - 0.5) * arch * curl * 1.3)
        };
        let at = self.at.truncate() + way * self.at.w;
        at.extend(self.half_width * (1.0 - 0.88 * t * t)).to_array()
    }
}

pub(super) fn combed(
    rows: &[[f32; STRAND_BYTES / 4]],
    corners: u32,
    material: MaterialId,
) -> HandedCoat {
    let steps = u16::try_from(corners / 2).unwrap_or(0).max(2) - 1;
    let [tip @ .., _] = signed(rows.first().map_or(0.0, |[.., tip]| *tip));
    let mut coat = HandedCoat {
        material,
        steps: steps.into(),
        points: Vec::new(),
        colours: Vec::new(),
        normals: Vec::new(),
        tip: tip.map(|more| 1.0 + more),
    };
    for spine in rows.iter().map(Spine::new) {
        let along = (0..=steps).map(|n| f32::from(n) / f32::from(steps));
        coat.points.extend(along.map(|t| spine.point(t)));
        coat.colours.push(spine.colour);
        let [normal, ..] = spine.ways;
        coat.normals.push(normal.to_array());
    }
    coat
}

fn slots(range: Range<u32>) -> Range<usize> {
    let [start, end] = [range.start, range.end].map(|n| usize::try_from(n).unwrap_or(usize::MAX));
    start..end
}

fn share<T: Copy>(all: &[T], start: u64, count: usize) -> Vec<T> {
    let start = usize::try_from(start).unwrap_or(usize::MAX);
    let own = all.get(start..start.saturating_add(count));
    own.unwrap_or_default().to_vec()
}

impl Device {
    /// `scene` as plain data, read back from the GPU. It draws nothing, and the next frame is the same as without it.
    pub fn hand_out(&mut self, scene: &Scene) -> Result<Handout, GpuError> {
        self.reads()?;
        let whole = wgpu::CommandEncoderDescriptor::default();
        let mut encoder = self.wgpu.create_command_encoder(&whole);
        let (stood, clear, _) = self.stand(scene, &mut encoder)?;
        self.queue.submit([encoder.finish()]);
        let uniform = SceneUniform::new(scene, None);
        let eye = Vec4::from_array(uniform.eye).truncate();
        let sheer = Sheer::new(scene, &clear, &stood.placed, eye);
        let bent = stood.draws.iter().any(|span| span.bent.is_some());
        let posed = self.back(self.skinning.posed.as_ref().filter(|_| bent))?;
        let combs = !stood.coats.is_empty();
        let strands = self.back(self.skinning.strands.as_ref().filter(|_| combs))?;
        let from = &*self;
        let draws = [(&stood.draws, false), (&clear, true)];
        let draws = draws.into_iter().flat_map(|(spans, translucent)| {
            let posed = &posed;
            let own = move |span| from.handed(span, posed, translucent);
            spans.iter().map(own)
        });
        let coat = |coat: &Coated| {
            let rows = slots(coat.fibres.clone());
            combed(
                strands.get(rows).unwrap_or_default(),
                coat.corners,
                coat.material,
            )
        };
        Ok(Handout {
            eye: scene.eye,
            look: scene.look,
            weather: scene.weather,
            draws: draws.collect(),
            coats: stood.coats.iter().map(coat).collect(),
            placed: stood.placed,
            particles: sheer.particles,
            falling: falling::falling(scene, &uniform),
            decals: scene.effects.decals.clone(),
            lamp_shadows: scene.effects.lamp_shadows,
            cutaway: scene.effects.cutaway.is_some(),
            masked: scene.effects.visibility.is_some(),
            scene: uniform,
        })
    }

    fn handed(&self, span: &Span, posed: &[Vertex], translucent: bool) -> HandedDraw {
        let corners = self.uploaded(span.mesh).map_or(0, |mesh| mesh.corners);
        let bent = span.bent.map(|bent| {
            let start = bent.start / super::skinning::bytes(size_of::<Vertex>());
            share(posed, start, slots(0..corners).end)
        });
        HandedDraw {
            mesh: span.mesh,
            material: span.material,
            instances: slots(span.instances.clone()),
            bent,
            casts: span.casts,
            translucent,
        }
    }

    /// The corners of an uploaded mesh and the three of each of its triangles.
    pub fn mesh_back(&self, mesh: MeshId) -> Result<(Vec<Vertex>, Vec<u32>), GpuError> {
        self.reads()?;
        let found = self.uploaded(mesh).ok_or(GpuError::FreedMesh(mesh))?;
        let Mesh {
            vertices, indices, ..
        } = found;
        Ok((self.back(Some(vertices))?, self.back(Some(indices))?))
    }

    /// An uploaded texture, or none for one that is not on this device.
    pub fn texture_back(&self, id: TextureId) -> Result<Option<HandedTexture>, GpuError> {
        self.reads()?;
        let Some(view) = self.textures.get(id.0) else {
            return Ok(None);
        };
        let texture = view.texture();
        let texels = read_texture(&self.wgpu, &self.queue, texture)?;
        let size = (texture.width(), texture.height());
        Ok(Some(HandedTexture { size, texels }))
    }

    /// The texels of a one-layer colour target as the last submitted frame left them, one that `Frame::keep` gave it too. None if no frame wrote it since the last `Device::cut` or resize, or if what it held went to a history when the next frame began.
    pub fn target_back(&self, target: Target) -> Result<Option<Vec<u8>>, GpuError> {
        self.reads()?;
        let left = self.targets.left(self.holder(target));
        let texels = left.map(|texture| read_texture(&self.wgpu, &self.queue, texture));
        texels.transpose()
    }

    /// What `material` was made from, as it is drawn: a number that is none or out of range is held as the draft holds it.
    pub fn finish(&self, material: MaterialId) -> Result<Finish, GpuError> {
        self.reads()?;
        let found = self.materials.get(material.0).map(|(_, from)| *from);
        found.ok_or(GpuError::UnknownMaterial(material))
    }

    fn reads(&self) -> Result<(), GpuError> {
        if self.recording {
            return Err(failed("a recording device keeps nothing"));
        }
        Ok(())
    }

    pub(super) fn back<T: bytemuck::AnyBitPattern>(
        &self,
        from: Option<&wgpu::Buffer>,
    ) -> Result<Vec<T>, GpuError> {
        let row = super::skinning::bytes(size_of::<T>()).max(1);
        let Some((from, size)) = from
            .map(|from| (from, from.size() / row * row))
            .filter(|(_, size)| *size > 0)
        else {
            return Ok(Vec::new());
        };
        let usage = BufferUsages::COPY_DST.union(BufferUsages::MAP_READ);
        let copy = buffer(&self.wgpu, "handout", size, usage);
        let whole = wgpu::CommandEncoderDescriptor::default();
        let mut encoder = self.wgpu.create_command_encoder(&whole);
        encoder.copy_buffer_to_buffer(from, 0, &copy, 0, size);
        self.queue.submit([encoder.finish()]);
        readback(&self.wgpu, &copy)
    }
}
