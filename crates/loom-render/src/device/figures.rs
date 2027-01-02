use super::face::{longest_stretch, roam};
use super::frame::Span;
use super::shell::{self, Shell};
use super::skinning::{Job, Skinning, Uniform, bytes, stored};
use super::{Device, Mesh, Recorded};
use crate::coat::{WIDEST, float, thinned};
use crate::fibres::shown;
use crate::figure::{Clean, Hull};
use crate::recipe::filled;
use crate::wind::Air;
use crate::{
    Bounds, Coat, CoatId, Dressed, Fibres, Figure, GpuError, Instance, MAX_FIBRES,
    MAX_SKINNED_VERTICES, MaterialId, MeshId, Root, Scene, Skin, Vertex, Worn,
};
use glam::{Mat4, Vec3, Vec4, Vec4Swizzles};
use std::ops::Range;

const FINE_PIXELS: f32 = 10.0;
const SEGMENTS: u8 = 4;
const WOOLLY_SEGMENTS: u8 = 9;
const LEAST_HALF_PIXELS: f32 = 0.45;

/// Fibres on this device: their shape and the roots of them that can be used.
pub struct Fur {
    shape: Fibres,
    dressed: bool,
    roots: wgpu::Buffer,
    grown: Option<wgpu::Buffer>,
    count: u32,
    corners: u32,
}

/// Where a skinned figure's bent vertices start in the frame's, in bytes, how far from its origin they reach, and its share of the frame's bones.
#[derive(Clone, Copy)]
pub struct Bent {
    pub start: u64,
    pub reach: f32,
    pub bones: [u32; 2],
}

/// One figure's share of the frame's fibres: ribbons of `corners` vertices each, on the instance `figure`.
pub struct Coated {
    pub figure: usize,
    pub corners: u32,
    pub fibres: Range<u32>,
    pub material: MaterialId,
}

impl Coated {
    pub fn triangles(&self) -> u32 {
        (self.corners - 2).saturating_mul(self.fibres.end - self.fibres.start)
    }
}

/// What the scene's figures add to a frame's draws, and the log line of the pass that made it.
#[derive(Default)]
pub struct Cast {
    pub draws: Vec<Span>,
    pub coats: Vec<Coated>,
    pub shells: Vec<Shell>,
    pub bones: Vec<Mat4>,
    pub log: Option<Recorded>,
}

struct Plan<'a> {
    mesh: &'a Mesh,
    figure: &'a Figure,
    at: Instance,
    reach: f32,
    casts: bool,
    skin: Option<Bend<'a>>,
    growth: Option<Growth<'a>>,
    fur: Option<&'a Fur>,
}

#[derive(Clone, Copy)]
struct Bend<'a> {
    skins: &'a wgpu::Buffer,
    first: u32,
    bones: [u32; 2],
}

struct Growth<'a> {
    fur: &'a Fur,
    air: Air,
    worn: [u32; 2],
    count: u32,
    long: f32,
    pixel: f32,
}

#[derive(Default)]
struct Planned<'a> {
    plans: Vec<Plan<'a>>,
    bent: u32,
    bones: Vec<Mat4>,
    worn: Vec<[f32; 8]>,
}

struct View {
    eye: Mat4,
    pixel: f32,
    air: Air,
}

fn of(count: usize) -> u32 {
    u32::try_from(count).unwrap_or(u32::MAX)
}

fn scale(place: &Mat4) -> f32 {
    place.determinant().abs().cbrt()
}

fn pose(hull: &Hull, palette: &[Mat4]) -> f32 {
    let bones = hull.bones(palette).filter(|(own, _)| own.is_some());
    let (sum, count) = bones.fold((0.0, 0.0_f32), |(sum, count), (_, bone)| {
        (sum + scale(bone), count + 1.0)
    });
    sum / count.max(1.0)
}

fn stretched(plan: &Plan) -> f32 {
    let Figure { palette, at, .. } = plan.figure;
    let bones = plan.mesh.hull.bones(palette);
    let bones = bones.filter(|(own, _)| own.is_some());
    let most = bones.map(|(_, bone)| longest_stretch(*bone));
    most.fold(1.0, f32::max) * longest_stretch(at.place)
}

struct Ball {
    centre: Vec3,
    radius: f32,
    roam: f32,
}

impl View {
    fn new(scene: &Scene, rows: u32) -> Self {
        let rows = float(rows.max(1));
        Self {
            eye: scene.eye.proj * scene.eye.view,
            pixel: 2.0 / (rows * scene.eye.proj.y_axis.y.abs()),
            air: Air::new(scene),
        }
    }

    fn pixel_at(&self, ball: &Ball, long: f32, reach: f32) -> Option<f32> {
        let (centre, radius) = (ball.centre, ball.radius + long);
        let last = self.eye.row(3);
        let ahead = last.dot(centre.extend(1.0));
        let near = (radius * 0.25 * last.xyz().length()).max(1e-4);
        let pixel = self.pixel * ahead.max(near);
        let past = ball.radius + ball.roam + reach + pixel * LEAST_HALF_PIXELS;
        let [x, y] = [self.eye.row(0), self.eye.row(1)];
        let outside = |plane: Vec4| plane.dot(centre.extend(1.0)) < -past * plane.xyz().length();
        let hidden = [last + x, last - x, last + y, last - y, last]
            .into_iter()
            .any(outside);
        (!hidden && pixel.is_finite() && pixel > 0.0).then_some(pixel)
    }
}

impl Fur {
    pub fn new(gpu: &wgpu::Device, shape: &Fibres, roots: &[Root]) -> Self {
        let most = usize::try_from(crate::MAX_ROOTS).unwrap_or(0);
        let shape = shape.sanitized();
        let kept: Vec<Root> = roots
            .iter()
            .filter_map(|root| root.sanitized())
            .take(if shape.coat.length > 0.0 { most } else { 0 })
            .collect();
        let last = kept.iter().flat_map(|root| root.corners).max();
        let roots = bytemuck::cast_slice(&kept);
        Self {
            dressed: shape.dressed(),
            shape,
            roots: filled(gpu, "roots", roots, wgpu::BufferUsages::STORAGE),
            grown: shell::lent(gpu, "grown", || shell::grown(&kept)),
            count: of(kept.len()),
            corners: last.map_or(0, |last| last.saturating_add(1)),
        }
    }

    fn grows_on(&self, mesh: &Mesh) -> bool {
        self.count > 0 && self.corners <= mesh.corners
    }

    fn shell(&self, plan: &Plan, figure: usize) -> Option<Shell> {
        let grown = self.grown.clone().filter(|_| self.grows_on(plan.mesh))?;
        let (coat, pose) = (self.shape.coat, pose(&plan.mesh.hull, &plan.figure.palette));
        let thick = shell::thick(&coat) / pose;
        (pose > 0.0 && thick.is_finite()).then(|| Shell {
            figure,
            grown,
            tall: coat.tall() * pose,
            thick,
        })
    }

    fn growth(&self, plan: &Plan, ball: &Ball, view: &View) -> Option<Growth<'_>> {
        if !self.grows_on(plan.mesh) {
            return None;
        }
        let pose = pose(&plan.mesh.hull, &plan.figure.palette);
        let long = self.shape.coat.length * scale(&plan.figure.at.place) * pose;
        let reach = self.shape.furthest() * stretched(plan);
        let pixel = view.pixel_at(ball, long, reach)?;
        let count = thinned(self.count, long / pixel);
        (count > 0).then_some(Growth {
            fur: self,
            air: view.air,
            worn: [0; 2],
            count,
            long,
            pixel,
        })
    }
}

impl Growth<'_> {
    fn segments(&self) -> u8 {
        if self.long / self.pixel <= FINE_PIXELS {
            2
        } else if self.fur.shape.coat.wool > 0.0 {
            WOOLLY_SEGMENTS
        } else {
            SEGMENTS
        }
    }

    fn uniform(&self, at: &Instance, first: u32, skin: Option<Bend>) -> Uniform {
        let coat = self.fur.shape.coat;
        let wider = (float(self.fur.count) / float(self.count.max(1))).sqrt();
        Uniform {
            place: at.place,
            tint: at.tint,
            life: [at.wobble, at.sway, at.blink, at.pad],
            shape: [coat.length, coat.width * 0.5, coat.curl, coat.lean],
            level: [
                wider.min(WIDEST),
                self.pixel * LEAST_HALF_PIXELS,
                self.segments().into(),
                coat.wool,
            ],
            counts: [
                self.count,
                first,
                skin.map_or(0, |bend| bend.bones[0]),
                skin.map_or(0, |bend| bend.first),
            ],
            size: scale(&at.place),
            skinned: skin.is_some().into(),
            worn: self.worn,
            dress: if self.fur.dressed || self.worn[1] > 0 {
                self.fur.shape.dress(&self.air)
            } else {
                bytemuck::Zeroable::zeroed()
            },
            ..bytemuck::Zeroable::zeroed()
        }
    }
}

impl Plan<'_> {
    fn span(&self, at: u32) -> Span {
        Span {
            mesh: self.figure.mesh,
            material: self.figure.material,
            instances: at..at + 1,
            bent: self.skin.map(|bend| Bent {
                start: u64::from(bend.first) * bytes(size_of::<Vertex>()),
                reach: self.reach,
                bones: bend.bones,
            }),
            casts: self.casts,
        }
    }
}

fn share_out(plans: &mut [Plan]) {
    let growths = || plans.iter().filter_map(|plan| plan.growth.as_ref());
    let wanted: u64 = growths().map(|growth| u64::from(growth.count)).sum();
    let most = u64::from(MAX_FIBRES);
    let wanted = wanted.max(most);
    for growth in plans.iter_mut().filter_map(|plan| plan.growth.as_mut()) {
        let fair = u64::from(growth.count) * most / wanted;
        growth.count = u32::try_from(fair).unwrap_or(0);
    }
}

impl Device {
    /// A mesh that bends with a `Figure`'s palette, one `Skin` a vertex: a missing one follows joint 0, weights are shared out to 1, and a triangle with an index past the vertices is left out. Given to `Scene::draw` it stays at rest.
    pub fn skinned_mesh(&mut self, vertices: &[Vertex], skins: &[Skin], indices: &[u32]) -> MeshId {
        let clean = Clean::new(vertices, skins, indices);
        let hull = Hull::skinned(&clean);
        self.upload_mesh(&clean.vertices, &clean.indices, Some(&clean.skins), hull)
    }

    /// The box around `mesh` as `palette` bends it, for a `Pickable`; a rigid mesh ignores the palette, and a bone whose matrix is not finite stays at rest, as when drawn. `None` for a freed mesh, one with no finite vertex, or a box past what a float holds.
    pub fn bounds(&self, mesh: MeshId, palette: &[Mat4]) -> Option<Bounds> {
        let mesh = self.meshes.get(mesh.0)?.as_ref()?;
        mesh.hull.posed(palette)
    }

    /// Uploads `coat` grown from `roots`, for the mesh they were scattered on; figures may share it. On a mesh whose vertices pass the device's `max_storage_buffer_binding_size` it draws nothing.
    pub fn coat(&mut self, coat: &Coat, roots: &[Root]) -> CoatId {
        self.fibres(&Fibres::from(*coat), roots)
    }

    /// Uploads the live level of `fibres` grown from `roots`, those of `Fibres::coat`, as `coat` does.
    pub fn fibres(&mut self, fibres: &Fibres, roots: &[Root]) -> CoatId {
        self.coats.push(Some(Fur::new(&self.wgpu, fibres, roots)));
        CoatId(self.coats.len() - 1)
    }

    pub fn free_coat(&mut self, coat: CoatId) {
        if let Some(slot) = self.coats.get_mut(coat.0) {
            *slot = None;
        }
    }

    pub(super) fn figures(
        &mut self,
        scene: &Scene,
        placed: &mut Vec<Instance>,
        encoder: &mut wgpu::CommandEncoder,
    ) -> Result<Cast, GpuError> {
        if scene.figures.is_empty() {
            return Ok(Cast::default());
        }
        let mut skinning = std::mem::take(&mut self.skinning);
        let cast = self.cast(&mut skinning, scene, placed, encoder);
        self.skinning = skinning;
        cast
    }

    pub(super) fn known(&self, mesh: MeshId, material: MaterialId) -> Result<&Mesh, GpuError> {
        let found = self.meshes.get(mesh.0).and_then(Option::as_ref);
        let found = found.ok_or(GpuError::FreedMesh(mesh))?;
        let bound = self.materials.get(material.0);
        bound.ok_or(GpuError::UnknownMaterial(material))?;
        Ok(found)
    }

    fn plan<'a>(
        &'a self,
        figure: &'a Figure,
        view: &View,
        bent: &mut u32,
        bones: &mut Vec<Mat4>,
    ) -> Result<Option<Plan<'a>>, GpuError> {
        let mesh = self.known(figure.mesh, figure.material)?;
        let coat = figure.coat.map(|id| {
            let found = self.coats.get(id.0).and_then(Option::as_ref);
            found.ok_or(GpuError::UnknownCoat(id))
        });
        let coat = coat.transpose()?;
        let Some(bounds) = mesh.hull.posed(&figure.palette).filter(|_| mesh.count > 0) else {
            return Ok(None);
        };
        if mesh.skins.is_some() && mesh.corners > MAX_SKINNED_VERTICES.saturating_sub(*bent) {
            return Ok(None);
        }
        let skin = mesh.skins.as_ref().map(|skins| {
            let (first, start) = (*bent, of(bones.len()));
            bones.extend(mesh.hull.bones(&figure.palette).map(|(_, bone)| bone));
            *bent += mesh.corners;
            Bend {
                skins,
                first,
                bones: [start, of(bones.len())],
            }
        });
        let most = self.wgpu.limits().max_storage_buffer_binding_size;
        let mut plan = Plan {
            mesh,
            figure,
            at: view.air.bends(figure.at),
            reach: bounds.min.abs().max(bounds.max.abs()).length(),
            casts: self.throws(figure.material),
            skin,
            growth: None,
            fur: coat.filter(|_| mesh.vertices.size() <= most),
        };
        let centre = (bounds.min + bounds.max) * 0.5;
        let stretch = longest_stretch(figure.at.place);
        let ball = Ball {
            centre: figure.at.place.transform_point3(centre),
            radius: bounds.min.distance(centre) * stretch,
            roam: roam(plan.reach, &plan.at) * stretch,
        };
        plan.growth = plan.fur.and_then(|fur| fur.growth(&plan, &ball, view));
        Ok(Some(plan))
    }

    fn planned<'a>(&'a self, scene: &'a Scene) -> Result<Planned<'a>, GpuError> {
        let view = View::new(scene, self.drawn().1);
        let mut all = Planned::default();
        for Dressed { figure, worn } in &scene.figures {
            let mut plan = self.plan(figure, &view, &mut all.bent, &mut all.bones)?;
            if let Some(growth) = plan.as_mut().and_then(|plan| plan.growth.as_mut()) {
                let first = all.worn.len();
                all.worn.extend(shown(worn).map(Worn::row));
                growth.worn = [of(first), of(all.worn.len() - first)];
            }
            all.plans.extend(plan);
        }
        share_out(&mut all.plans);
        Ok(all)
    }

    fn cast(
        &self,
        skinning: &mut Skinning,
        scene: &Scene,
        placed: &mut Vec<Instance>,
        encoder: &mut wgpu::CommandEncoder,
    ) -> Result<Cast, GpuError> {
        let all = self.planned(scene)?;
        let growths = all.plans.iter().filter_map(|plan| plan.growth.as_ref());
        let fibres = growths.map(|growth| growth.count).sum::<u32>();
        let posed = skinning.posed(&self.wgpu, all.bent);
        let strands = skinning.strands(&self.wgpu, fibres);
        let palettes = stored(&self.wgpu, "bones", &all.bones, Mat4::IDENTITY);
        let pressed = stored(&self.wgpu, "worn", &all.worn, [0.0; 8]);
        let mut cast = Cast::default();
        let (mut skins, mut combs) = (Vec::new(), Vec::new());
        let mut next = 0;
        for plan in &all.plans {
            let rest = &plan.mesh.vertices;
            let vertices = if plan.skin.is_some() { &posed } else { rest };
            if let Some(bend) = plan.skin {
                skins.push(Job {
                    uniform: Uniform {
                        counts: [plan.mesh.corners, bend.first, bend.bones[0], 0],
                        ..bytemuck::Zeroable::zeroed()
                    },
                    reads: vec![rest, bend.skins, &palettes],
                    to: &posed,
                });
            }
            if let Some(growth) = &plan.growth {
                let bends = plan.skin.map_or(rest, |bend| bend.skins);
                combs.push(Job {
                    uniform: growth.uniform(&plan.at, next, plan.skin),
                    reads: vec![
                        rest,
                        &growth.fur.roots,
                        vertices,
                        bends,
                        &palettes,
                        &pressed,
                    ],
                    to: &strands,
                });
                cast.coats.push(Coated {
                    figure: placed.len(),
                    corners: u32::from(growth.segments()) * 2 + 2,
                    fibres: next..next + growth.count,
                    material: plan.figure.material,
                });
                next += growth.count;
            }
            let shell = plan.fur.and_then(|fur| fur.shell(plan, placed.len()));
            cast.shells.extend(shell);
            cast.draws.push(plan.span(of(placed.len())));
            placed.push(plan.at);
        }
        cast.bones = all.bones;
        let jobs = skinning.run(&self.wgpu, encoder, &skins, &combs);
        cast.log = (jobs > 0).then_some(Recorded {
            pass: "figures",
            colour: None,
            depth: None,
            draws: jobs,
            triangles: 0,
        });
        Ok(cast)
    }
}

#[cfg(test)]
mod tests;
