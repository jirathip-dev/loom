use std::sync::Arc;

use loom_film::Camera;
use loom_physics::{Shape, Vec2};
use loom_render::{
    CoatId, DepthOfField, EnvironmentLight, Fibres, Figure, Gpu, Instance, Light, Look, Mat4,
    Material, MaterialId, MeshId, PbrSurface, PointLight, Posed, Scene, Stylised, TextureId,
    Touchable, Translucent, Vec3, Vertex,
};

use super::cast::{Cast, Hard, Toy, moss};
use super::face::{Bit, face};
use super::form::{Form, linear, mixed, vertex};
use super::made::ground;
use super::script::Mien;
use super::stage::{Tick, Water3};
use crate::number::{real, whole};

const ROUND: u32 = 40;
const NEAR: [Vec2; 2] = [Vec2::new(-0.52, -0.3), Vec2::new(0.6, 0.44)];
const FAR: [Vec2; 2] = [Vec2::new(-1.72, -2.2), Vec2::new(1.8, 0.92)];
const SUNK: f32 = 0.004;
const LOW: f32 = -std::f32::consts::FRAC_PI_2;
const SPOTS: f32 = 0.0005;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Finery {
    pub share: f32,
    pub cell: f32,
}

impl Finery {
    pub(crate) const FILM: Self = Self {
        share: 1.0,
        cell: 0.012,
    };
    pub(crate) const LIVE: Self = Self {
        share: 0.3,
        cell: 0.03,
    };

    fn of(self, fibres: Fibres) -> Fibres {
        let mut own = fibres;
        own.coat.density *= self.share;
        own.coat.width /= self.share.sqrt();
        own
    }
}

struct Body {
    mesh: MeshId,
    material: MaterialId,
    coat: Option<CoatId>,
}

struct Part {
    bit: Bit,
    tint: [f32; 4],
}

pub(crate) struct Wardrobe {
    bodies: Vec<Body>,
    near: Body,
    far: Body,
    hard: (MeshId, MaterialId),
    ball: MeshId,
    bead: MeshId,
    cap: MeshId,
    faces: [Vec<Part>; 2],
    bits: [MaterialId; 6],
    drops: MaterialId,
    water: Option<MeshId>,
}

fn turned(rings: &[(Vec2, Vec2, [f32; 3])]) -> (Vec<Vertex>, Vec<u32>) {
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    let row = ROUND + 1;
    let last = u32::try_from(rings.len()).unwrap_or(0).saturating_sub(1);
    for (nth, (at, out, paint)) in (0..).zip(rings) {
        for step in 0..row {
            let round = Vec2::from_angle(real(step) / real(ROUND) * std::f32::consts::TAU);
            let place = |own: Vec2| Vec3::new(own.x * round.x, own.y, own.x * round.y);
            let own = Vertex {
                at: place(*at).to_array(),
                normal: place(*out).normalize_or(Vec3::Y).to_array(),
                uv: [0.0; 2],
                colour: linear(*paint),
            };
            vertices.push(own);
            if nth < last && step < ROUND {
                let a = nth * row + step;
                indices.extend([a, a + row, a + 1, a + 1, a + row, a + row + 1]);
            }
        }
    }
    (vertices, indices)
}

fn arc(from: f32, to: f32, steps: u32) -> impl Iterator<Item = Vec2> {
    (0..=steps).map(move |own| Vec2::from_angle(from + (to - from) * real(own) / real(steps)))
}

fn globe(from: f32, steps: u32) -> (Vec<Vertex>, Vec<u32>) {
    let quarter = std::f32::consts::FRAC_PI_2;
    let rings: Vec<_> = arc(from, quarter, steps)
        .map(|own| (own, own, [1.0; 3]))
        .collect();
    turned(&rings)
}

fn block(half: Vec3) -> (Vec<Vertex>, Vec<u32>) {
    let ways = [Vec3::X, Vec3::Y, Vec3::Z].into_iter();
    let sides = ways.flat_map(|out| [out, -out]).map(|out| {
        let right = Vec3::new(out.y, out.z, out.x);
        let up = out.cross(right);
        let corner = |[x, y]: [f32; 2]| vertex((out + right * x + up * y) * half, out, [255; 3]);
        [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]].map(corner)
    });
    let order = (0..6_u32).flat_map(|side| [0, 1, 2, 0, 2, 3].map(|own| side * 4 + own));
    (sides.flatten().collect(), order.collect())
}

fn solid(own: &Hard) -> (Vec<Vertex>, Vec<u32>) {
    let quarter = std::f32::consts::FRAC_PI_2;
    let pale = own.colour.map(|own| own * 0.6 + 0.2);
    match own.shape {
        Shape::Block { half } => block(half),
        Shape::Ball { radius } => {
            let ring = |out: Vec2| {
                let band = out.y.abs() < 0.16;
                (out * radius, out, if band { pale } else { own.colour })
            };
            turned(&arc(-quarter, quarter, 48).map(ring).collect::<Vec<_>>())
        }
        Shape::Capsule { half, radius } => {
            let end = |from: f32, to: f32, up: f32| {
                let ring = move |out: Vec2| (out * radius + Vec2::Y * up, out, own.colour);
                arc(from, to, 16).map(ring)
            };
            turned(
                &end(-quarter, 0.0, -half)
                    .chain(end(0.0, quarter, half))
                    .collect::<Vec<_>>(),
            )
        }
        Shape::Drum { half, radius } => {
            let worn = radius * 0.07;
            let edge = |from: f32, to: f32, up: f32| {
                let ring = move |out: Vec2| {
                    let middle = Vec2::new(radius - worn, up * (half - worn));
                    (middle + out * worn, out, own.colour)
                };
                arc(from, to, 6).map(ring)
            };
            let end = |up: f32| {
                let rings = [0.0, 0.28, 0.3, 0.55, 0.57, 0.8, 0.82].map(|far| {
                    let grain = whole(far * 7.3) % 2 == 0;
                    let paint = if grain { pale } else { own.colour };
                    (Vec2::new(radius * far, up * half), Vec2::Y * up, paint)
                });
                rings.into_iter()
            };
            let rings = end(-1.0)
                .chain(edge(-quarter, 0.0, -1.0))
                .chain(edge(0.0, quarter, 1.0))
                .chain(end(1.0).rev());
            turned(&rings.collect::<Vec<_>>())
        }
    }
}

fn soil([low, high]: [Vec2; 2], cell: f32, hole: Option<[Vec2; 2]>) -> (Vec<Vertex>, Vec<u32>) {
    let steps = ((high - low) / cell).round().max(Vec2::ONE);
    let [across, deep] = steps.to_array().map(|own| whole(own).unsigned_abs());
    let cell = (high - low) / steps;
    let place = |x: u32, z: u32| low + cell * Vec2::new(real(x), real(z));
    let row = across + 1;
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    for z in 0..=deep {
        for x in 0..=across {
            let at = place(x, z);
            let slope = |by: Vec2| (ground(at - by * 0.004) - ground(at + by * 0.004)) / 0.008;
            let out = Vec3::new(slope(Vec2::X), 1.0, slope(Vec2::Y)).normalize_or(Vec3::Y);
            let patch = Vec2::from_angle(at.x * 31.0 + 2.0 * Vec2::from_angle(at.y * 37.0).y);
            let wide = Vec2::from_angle(at.y * 11.0 + at.x * 5.0).y;
            let light = (0.5 + 0.3 * patch.x + 0.3 * wide).clamp(0.0, 1.0);
            let paint = mixed([50, 74, 36], [92, 104, 48], light);
            let under = hole.is_some_and(|[low, high]| at.cmpgt(low).all() && at.cmplt(high).all());
            let height = ground(at) - if under { SUNK } else { 0.0 };
            vertices.push(vertex(Vec3::new(at.x, height, at.y), out, paint));
            let open = hole.is_some_and(|[low, high]| {
                at.cmpgt(low + cell).all() && (at + cell).cmplt(high - cell).all()
            });
            if x < across && z < deep && !open {
                let a = z * row + x;
                indices.extend([a, a + row, a + 1, a + 1, a + row, a + row + 1]);
            }
        }
    }
    (vertices, indices)
}

fn smooth(colour: [f32; 3], roughness: f32, texture: TextureId) -> PbrSurface {
    PbrSurface {
        texture,
        metallic: 0.0,
        roughness,
        colour,
        hemisphere: None,
        emissive: [0.0; 3],
        bump: 0.0,
        world_tiles: 0.0,
    }
}

fn woven(fibre: TextureId, sheen: f32) -> Material {
    Material {
        colour: [1.0; 3],
        sheen: [sheen; 3],
        roughness: 0.92,
        fuzz: 0.3,
        fibre,
        stylised: Stylised::default(),
    }
}

fn bare(toy: &Toy) -> Vec<Posed> {
    let (vertices, indices) = globe(LOW, 12);
    let ball = Touchable::mesh(&vertices, &indices);
    let still = Mien {
        gaze: [0.0; 2],
        shut: 0.0,
        open: 0.5,
        smile: 0.5,
    };
    let own = face(toy, &still).into_iter();
    let own = own.filter(|(bit, _)| matches!(bit, Bit::Lid | Bit::Nose | Bit::Throat));
    own.filter_map(|(_, at)| ball.pose(at, &[])).collect()
}

fn body(gpu: &mut Gpu, form: &Form, finery: Finery, bare: &[Posed], flat: TextureId) -> Body {
    let coat = form.fibres.map(|fibres| {
        let own = finery.of(fibres);
        let mut roots = own.coat.roots(&form.vertices, &form.indices, &[]);
        if !bare.is_empty() {
            own.keep_clear(&form.vertices, &mut roots, bare, SPOTS);
        }
        gpu.fibres(&own, &roots)
    });
    Body {
        mesh: gpu.skinned_mesh(&form.vertices, &form.skins, &form.indices),
        material: gpu.material(&woven(flat, 0.04)),
        coat,
    }
}

fn patch(gpu: &mut Gpu, mesh: &(Vec<Vertex>, Vec<u32>), fibres: &Fibres, flat: TextureId) -> Body {
    let roots = fibres.coat.roots(&mesh.0, &mesh.1, &[]);
    let earth = Material {
        colour: [0.55, 0.5, 0.4],
        ..woven(flat, 0.0)
    };
    Body {
        mesh: gpu.mesh(&mesh.0, &mesh.1),
        material: gpu.material(&earth),
        coat: Some(gpu.fibres(fibres, &roots)),
    }
}

fn parts(toy: &Toy) -> Vec<Part> {
    let still = Mien {
        gaze: [0.0; 2],
        shut: 0.0,
        open: 0.0,
        smile: 0.0,
    };
    let own = face(toy, &still).into_iter().map(|(bit, _)| {
        let paint = if bit == Bit::Lid { toy.paint } else { [255; 3] };
        let [red, green, blue, _] = vertex(Vec3::ZERO, Vec3::Y, paint).colour.map(f32::from);
        Part {
            bit,
            tint: [red / 255.0, green / 255.0, blue / 255.0, 1.0],
        }
    });
    own.collect()
}

fn still(at: Mat4) -> Instance {
    Instance::new(at, [1.0; 4])
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Seen {
    pub camera: Camera,
    pub aspect: f32,
    pub clock: f32,
}

impl Wardrobe {
    pub(crate) fn new(gpu: &mut Gpu, cast: &Cast, forms: &Arc<Vec<Form>>, finery: Finery) -> Self {
        let flat = gpu.texture(&[128, 128, 255, 255], (1, 1));
        let [one, other] = &cast.toys;
        let bared = [bare(one), bare(other)];
        let bodies = forms.iter().enumerate().map(|(nth, form)| {
            let bare = bared.get(nth).map_or(&[][..], Vec::as_slice);
            body(gpu, form, finery, bare, flat)
        });
        let bodies = bodies.collect();
        let near = soil(NEAR, finery.cell, None);
        let far = soil(FAR, 0.04, Some(NEAR));
        let wide = Fibres {
            tuft: 0.03,
            ..moss()
        };
        let mut wide = finery.of(wide);
        wide.coat.length *= 1.3;
        wide.coat.width *= 2.2;
        wide.coat.density *= 0.2;
        let (ball, bead, cap) = (globe(LOW, 28), globe(LOW, 10), globe(0.0, 14));
        let hard = solid(&cast.hard);
        let gloss = [
            smooth([0.86, 0.84, 0.8], 0.12, flat),
            smooth([0.035, 0.02, 0.014], 0.08, flat),
            smooth([0.9; 3], 0.75, flat),
            smooth([0.05, 0.03, 0.028], 0.22, flat),
            smooth([0.03, 0.018, 0.016], 0.6, flat),
            smooth([0.16, 0.03, 0.03], 0.7, flat),
        ];
        Self {
            bodies,
            near: patch(gpu, &near, &finery.of(moss()), flat),
            far: patch(gpu, &far, &wide, flat),
            hard: (
                gpu.mesh(&hard.0, &hard.1),
                gpu.surface(&smooth([1.0; 3], 0.32, flat)),
            ),
            ball: gpu.mesh(&ball.0, &ball.1),
            bead: gpu.mesh(&bead.0, &bead.1),
            cap: gpu.mesh(&cap.0, &cap.1),
            faces: [parts(one), parts(other)],
            bits: gloss.map(|own| gpu.surface(&own)),
            drops: gpu.translucent(&Translucent {
                colour: [0.5, 0.62, 0.68, 0.1],
                glow: [0.0; 3],
                edge: 0.32,
            }),
            water: None,
        }
    }

    fn dress(&self, scene: &mut Scene, tick: &Tick) {
        let bodies = self.bodies.iter().zip(&tick.palettes).zip(&tick.worn);
        for ((own, palette), worn) in bodies {
            let figure = Figure {
                mesh: own.mesh,
                material: own.material,
                at: still(Mat4::IDENTITY),
                palette: palette.clone(),
                coat: own.coat,
            };
            scene.figure(figure.worn(worn.iter().copied()));
        }
        for (own, worn) in [(&self.near, tick.ground.as_slice()), (&self.far, &[])] {
            let figure = Figure {
                mesh: own.mesh,
                material: own.material,
                at: still(Mat4::IDENTITY),
                palette: Vec::new(),
                coat: own.coat,
            };
            scene.figure(figure.worn(worn.iter().copied()));
        }
        for (parts, places) in self.faces.iter().zip(&tick.faces) {
            for (part, at) in parts.iter().zip(places) {
                let which = [
                    Bit::White,
                    Bit::Iris,
                    Bit::Lid,
                    Bit::Nose,
                    Bit::Thread,
                    Bit::Throat,
                ];
                let bits = which.iter().zip(&self.bits);
                let Some((_, material)) = bits.into_iter().find(|own| *own.0 == part.bit) else {
                    continue;
                };
                let mesh = if part.bit == Bit::Lid {
                    self.cap
                } else {
                    self.ball
                };
                scene.draw(mesh, *material, &[Instance::new(*at, part.tint)]);
            }
        }
        scene.draw(self.hard.0, self.hard.1, &[still(tick.hard)]);
    }

    fn wet(&mut self, gpu: &mut Gpu, scene: &mut Scene, tick: &Tick) {
        if let Some(last) = self.water.take() {
            gpu.free(last);
        }
        let Water3 {
            places,
            outs,
            faces,
        } = &tick.water;
        if !faces.is_empty() {
            let corners = places.iter().zip(outs);
            let corners: Vec<_> = corners
                .map(|(at, out)| vertex(*at, *out, [255; 3]))
                .collect();
            let mesh = gpu.mesh(&corners, faces.as_flattened());
            scene.translucent(mesh, self.drops, &[still(Mat4::IDENTITY)]);
            self.water = Some(mesh);
        }
        let size = |own: &Mat4| own.determinant().abs();
        let mut beads: Vec<_> = tick.beads.iter().map(|own| own.1).collect();
        beads.sort_by(|one, other| size(other).total_cmp(&size(one)));
        let beads: Vec<_> = beads.into_iter().map(still).collect();
        if !beads.is_empty() {
            scene.translucent(self.bead, self.drops, &beads);
        }
    }

    pub(crate) fn scene(&mut self, gpu: &mut Gpu, tick: &Tick, seen: Seen) -> Scene {
        let sun = Light {
            towards: Vec3::new(-0.55, 0.75, 0.55),
            colour: [2.6, 2.25, 1.85],
        };
        let (sky, ambient) = ([0.52, 0.62, 0.66], [0.24, 0.27, 0.28]);
        let mut scene = Scene::new(seen.camera.eye(seen.aspect), sun, sky, ambient);
        scene = scene.with_time(seen.clock).with_shadow_range(12.0);
        self.dress(&mut scene, tick);
        self.wet(gpu, &mut scene, tick);
        scene.point_light(PointLight {
            position: Vec3::new(0.75, 0.6, -0.55),
            colour: [1.0, 0.75, 0.45],
            radius: 1.8,
        });
        scene.look(Look {
            environment: Some(EnvironmentLight::default()),
            focus: Some(DepthOfField {
                distance: seen.camera.at.distance(seen.camera.target),
                range: 0.3,
                blur: 0.007,
            }),
            soft_occlusion: true,
            ..Look::default()
        });
        scene
    }
}
