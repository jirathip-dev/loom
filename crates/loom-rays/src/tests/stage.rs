use crate::open::{experimental, with_rays};
use crate::{Live, Rays};
use loom_render::wgpu::{Adapter, Features, Limits};
use loom_render::{
    Coat, CoatId, Device, Eye, Figure, GpuError, Instance, Light, Mat4, Material, MaterialId,
    MeshId, RAYS, Scene, Skin, Stylised, Vec3, Vertex, Wanted,
};
use std::f32::consts::FRAC_PI_4;

pub const SMALL: (u32, u32) = (320, 180);

/// A GPU that traces, in software too, or none where there is none: `LOOM_GPU=required` fails then, unless it is rays that it lacks.
pub fn traced(size: (u32, u32)) -> Option<Live> {
    traced_by(size, |gpu, ours| forced(gpu, ours, Features::empty()))
}

/// `traced` on a GPU that stamps passes and nothing between them, as those of Apple do.
pub fn traced_by_passes(size: (u32, u32)) -> Option<Live> {
    traced_by(size, |gpu, ours| {
        forced(gpu, ours, Features::TIMESTAMP_QUERY_INSIDE_ENCODERS)
    })
}

fn traced_by(size: (u32, u32), with: fn(&Adapter, Wanted) -> Wanted) -> Option<Live> {
    let live = told(Device::offscreen_with(size, with).map(Live::new))?;
    if !live.rays.able() {
        eprintln!("ray test skipped: no ray queries");
        return None;
    }
    Some(still(live))
}

fn forced(gpu: &Adapter, ours: Wanted, lacks: Features) -> Wanted {
    let features = gpu.features() - lacks;
    if features.contains(RAYS) {
        with_rays((features, gpu.limits()), ours)
    } else {
        ours
    }
}

pub fn told<T>(opened: Result<T, GpuError>) -> Option<T> {
    let must = std::env::var("LOOM_GPU").is_ok_and(|gpu| gpu == "required");
    let told = |why: &GpuError| {
        assert!(!must, "LOOM_GPU=required, but: {why}");
        eprintln!("GPU test skipped: {why}");
    };
    opened.inspect_err(told).ok()
}

fn still(mut live: Live) -> Live {
    let exposure = &mut live.modules.exposure;
    (exposure.min, exposure.max) = (1.0, 1.0);
    live
}

pub fn opened(size: (u32, u32), rays: Rays) -> Option<Live> {
    told(Live::offscreen(size, rays)).map(still)
}

/// A `Live` with rays on wgpu's noop backend, which checks every shader and every call. It makes no ray scene, so no frame that traces one can be submitted there.
pub fn recorded(size: (u32, u32)) -> Live {
    let device = Device::recording_with(size, |gpu, ours| {
        let most = gpu.limits();
        Wanted {
            required_features: RAYS,
            required_limits: Limits {
                max_blas_primitive_count: most.max_blas_primitive_count,
                max_blas_geometry_count: most.max_blas_geometry_count,
                max_tlas_instance_count: 1 << 20,
                max_acceleration_structures_per_shader_stage: 1,
                ..ours.required_limits
            },
            experimental_features: experimental(),
            ..ours
        }
    });
    Live::new(device.unwrap())
}

fn vertex(at: Vec3, normal: Vec3, uv: [f32; 2], colour: [u8; 4]) -> Vertex {
    let (at, normal) = (at.to_array(), normal.to_array());
    Vertex {
        at,
        normal,
        uv,
        colour,
    }
}

/// A square of ground, `half` metres from its middle to each side.
pub fn ground(live: &mut Device, half: f32) -> MeshId {
    let corner = |[x, z]: [f32; 2]| vertex(Vec3::new(x, 0.0, z) * half, Vec3::Y, [x, z], [255; 4]);
    let corners = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]].map(corner);
    live.mesh(&corners, &[0, 3, 2, 0, 2, 1])
}

fn cube(size: Vec3) -> (Vec<Vertex>, Vec<u32>) {
    let (mut corners, mut order) = (Vec::new(), Vec::new());
    for way in [Vec3::X, Vec3::Y, Vec3::Z] {
        for out in [way, -way] {
            let over = Vec3::new(out.y, out.z, out.x);
            let up = out.cross(over);
            let first = u32::try_from(corners.len()).unwrap();
            for (s, u) in [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)] {
                let at = (out * 0.5 + over * s + up * u) * size;
                corners.push(vertex(at, out, [s, u], [255; 4]));
            }
            order.extend([0, 1, 2, 0, 2, 3].map(|n| first + n));
        }
    }
    (corners, order)
}

/// A box with flat sides, one metre wide, high and deep, its middle at the origin.
pub fn block(live: &mut Device) -> MeshId {
    let (corners, order) = cube(Vec3::ONE);
    live.mesh(&corners, &order)
}

pub fn plain(live: &mut Device, colour: [f32; 3]) -> MaterialId {
    let fibre = live.texture(&[128, 128, 255, 255], (1, 1));
    live.material(&Material {
        colour,
        sheen: [0.0; 3],
        roughness: 0.9,
        fuzz: 0.0,
        fibre,
        stylised: Stylised::default(),
    })
}

pub fn eye(from: Vec3, to: Vec3, (wide, high): (u32, u32)) -> Eye {
    let side = |n: u32| f32::from(u16::try_from(n).unwrap());
    let (ahead, far, near) = ((to - from).normalize(), 100.0, 0.1);
    let right = ahead.cross(Vec3::Y).normalize();
    let turn = Mat4::from_cols(
        right.extend(0.0),
        right.cross(ahead).extend(0.0),
        (-ahead).extend(0.0),
        Vec3::ZERO.extend(1.0),
    );
    let tall = 1.0 / (FRAC_PI_4 * 0.5).tan();
    let deep = far / (near - far);
    Eye {
        view: turn.transpose() * Mat4::from_translation(-from),
        proj: Mat4::from_cols_array_2d(&[
            [tall * side(high) / side(wide), 0.0, 0.0, 0.0],
            [0.0, tall, 0.0, 0.0],
            [0.0, 0.0, deep, -1.0],
            [0.0, 0.0, deep * near, 0.0],
        ]),
    }
}

/// A scene with a sun and a dim sky.
pub fn sunny(eye: Eye, towards: Vec3) -> Scene {
    let light = Light {
        towards,
        colour: [3.0; 3],
    };
    Scene::new(eye, light, [0.4, 0.6, 0.9], [0.3; 3])
}

pub fn at(place: Vec3) -> Instance {
    Instance::new(Mat4::from_translation(place), [1.0; 4])
}

/// The brightness, 0 to 765, of the pixel that shows `world`.
pub fn seen(image: &[u8], eye: &Eye, (wide, high): (u32, u32), world: Vec3) -> u32 {
    let clip = eye.proj * eye.view * world.extend(1.0);
    let on = |part: f32, side: u32| {
        let side = f32::from(u16::try_from(side).unwrap());
        (0..u32::MAX)
            .take_while(|n| f64::from(*n) < f64::from(part * side))
            .count()
            - 1
    };
    let x = on(0.5 + 0.5 * clip.x / clip.w, wide);
    let y = on(0.5 - 0.5 * clip.y / clip.w, high);
    let first = (y * usize::try_from(wide).unwrap() + x) * 4;
    image[first..first + 3].iter().map(|c| u32::from(*c)).sum()
}

/// A bar whose two bones meet in its middle, and its coat.
pub struct Plush {
    pub bar: MeshId,
    pub coat: CoatId,
    pub cloth: MaterialId,
}

pub fn plush(live: &mut Live) -> Plush {
    let coat = Coat {
        length: 0.08,
        width: 0.006,
        density: 6000.0,
        ..Coat::default()
    };
    let (corners, order) = cube(Vec3::new(1.6, 0.5, 0.5));
    let skin = |corner: &Vertex| Skin {
        joints: [u8::from(corner.at[0] > 0.0), 0, 0, 0],
        weights: [1.0, 0.0, 0.0, 0.0],
    };
    let skins: Vec<_> = corners.iter().map(skin).collect();
    let roots = coat.roots(&corners, &order, &[]);
    Plush {
        bar: live.skinned_mesh(&corners, &skins, &order),
        coat: live.coat(&coat, &roots),
        cloth: plain(live, [0.7, 0.5, 0.4]),
    }
}

impl Plush {
    pub fn figure(&self, place: Mat4, bend: f32, coated: bool) -> Figure {
        Figure {
            mesh: self.bar,
            material: self.cloth,
            at: Instance::new(place, [1.0; 4]),
            palette: vec![Mat4::IDENTITY, Mat4::from_rotation_z(bend)],
            coat: coated.then_some(self.coat),
        }
    }
}
