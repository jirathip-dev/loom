use glam::{Mat4, Vec3, Vec4};
use std::cell::{RefCell, RefMut};
use std::ops::{Deref, DerefMut};

use super::{ROWS, seen_from, vertex};
use crate::device::skinning::Skinning;
use crate::effects::tests::root;
use crate::recipe::{COAT, buffer, compute, group, readback, wgsl};
use crate::{
    Coat, Device, Dressed, Fibres, Figure, Instance, MeshId, Root, Scene, Skin, Vertex, Water,
};
use wgpu::BufferUsages;

const FIBRES: usize = 16;
const POINTS: usize = 10;
const ROW: usize = POINTS + 4;

const KERNEL: &str = "
@group(0) @binding(0) var<storage, read> strands: array<u32>;
@group(0) @binding(1) var<storage, read_write> got: array<vec4<f32>>;

fn four(at: u32) -> vec4<f32> {
    return bitcast<vec4<f32>>(vec4<u32>(strands[at], strands[at + 1u], strands[at + 2u], strands[at + 3u]));
}

@compute @workgroup_size(1)
fn cs_test(@builtin(global_invocation_id) id: vec3<u32>) {
    let own = id.x * 16u;
    var v = Strand(
        four(own), unpack4x8snorm(strands[own + 4u]), unpack4x8snorm(strands[own + 5u]),
        unpack4x8snorm(strands[own + 6u]), vec2<f32>(0.0), four(own + 8u),
        vec4<f32>(unpack2x16float(strands[own + 12u]), unpack2x16float(strands[own + 13u])),
        unpack4x8unorm(strands[own + 14u]), unpack4x8snorm(strands[own + 15u]),
    );
    got[id.x * 14u] = vec4<f32>(v.at.w, v.rest.w, round(v.tip.w * 127.0), v.shape.z);
    got[id.x * 14u + 1u] = v.direction;
    got[id.x * 14u + 12u] = v.colour;
    got[id.x * 14u + 13u] = vec4<f32>(normalize(v.normal.xyz), 0.0);
    v.tip.w = 9.0 / 127.0;
    for (var i = 0u; i < 10u; i++) {
        let one = ribbon(v, 2u * i).world;
        let other = ribbon(v, 2u * i + 1u).world;
        let far = max(distance(one, v.at.xyz), distance(other, v.at.xyz));
        got[id.x * 14u + 2u + i] = vec4<f32>((one + other) * 0.5, far);
    }
}
";

pub struct Fibre {
    pub long: f32,
    pub wide: f32,
    segments: f32,
    pub bend: f32,
    pub leans: Vec3,
    pub line: [Vec3; POINTS],
    /// How far from its root either edge of its ribbon gets.
    pub reach: f32,
    pub colour: Vec3,
    /// The way its skin faces.
    pub normal: Vec3,
}

struct Body<'a> {
    corners: &'a [[f32; 3]],
    skins: &'a [Skin],
    normal: Vec3,
    grows_on: [u32; 3],
}

impl Body<'_> {
    fn mesh(&self, device: &mut Device) -> MeshId {
        let vertices: Vec<_> = self
            .corners
            .iter()
            .map(|at| Vertex {
                normal: self.normal.to_array(),
                ..vertex(*at)
            })
            .collect();
        let indices: Vec<u32> = (0..).take(vertices.len()).collect();
        device.skinned_mesh(&vertices, self.skins, &indices)
    }
}

/// A device and what it compiled, which takes longer than all a test draws with it.
pub struct Lab {
    device: Device,
    skinning: RefCell<Skinning>,
    kernels: RefCell<Vec<(String, wgpu::ComputePipeline)>>,
}

impl Deref for Lab {
    type Target = Device;

    fn deref(&self) -> &Device {
        &self.device
    }
}

impl DerefMut for Lab {
    fn deref_mut(&mut self) -> &mut Device {
        &mut self.device
    }
}

impl Lab {
    fn with_no_earlier_frame(&self) -> RefMut<'_, Skinning> {
        let mut skinning = self.skinning.borrow_mut();
        (skinning.posed, skinning.strands) = (None, None);
        skinning.was = [None, None];
        skinning
    }

    fn kernel(&self, shader: wgpu::ShaderModuleDescriptor) -> wgpu::ComputePipeline {
        let wgpu::ShaderSource::Wgsl(text) = &shader.source else {
            panic!("a kernel is WGSL");
        };
        let text = text.to_string();
        let mut kernels = self.kernels.borrow_mut();
        let known = kernels.iter().find(|(known, _)| *known == text);
        if let Some((_, pipeline)) = known {
            return pipeline.clone();
        }
        let pipeline = compute(self.wgpu(), shader, "cs_test");
        kernels.push((text, pipeline.clone()));
        pipeline
    }
}

pub fn opened() -> Option<Lab> {
    match Device::offscreen((600, ROWS)) {
        Err(why) if std::env::var("LOOM_GPU").as_deref() != Ok("required") => {
            eprintln!("GPU test skipped: {why}");
            None
        }
        opened => Some(Lab {
            device: opened.unwrap(),
            skinning: RefCell::default(),
            kernels: RefCell::default(),
        }),
    }
}

pub fn measured<T: bytemuck::Pod>(
    device: &Lab,
    mut encoder: wgpu::CommandEncoder,
    shader: wgpu::ShaderModuleDescriptor,
    reads: &[&wgpu::Buffer],
    count: u32,
) -> Vec<T> {
    let gpu = device.wgpu();
    let size = u64::from(count) * u64::try_from(size_of::<T>()).unwrap();
    let [got, back] = [
        ("got", BufferUsages::STORAGE | BufferUsages::COPY_SRC),
        ("back", BufferUsages::COPY_DST | BufferUsages::MAP_READ),
    ]
    .map(|(label, usage)| buffer(gpu, label, size, usage));
    let pipeline = device.kernel(shader);
    let bound: Vec<_> = reads
        .iter()
        .chain([&&got])
        .map(|buffer| buffer.as_entire_binding())
        .collect();
    let bound = group(gpu, &pipeline.get_bind_group_layout(0), &bound);
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &bound, &[]);
        pass.dispatch_workgroups(count, 1, 1);
    }
    encoder.copy_buffer_to_buffer(&got, 0, &back, 0, size);
    device.queue().submit([encoder.finish()]);
    readback(gpu, &back).unwrap()
}

const TINY: [[f32; 3]; 3] = half_square(1.0 / 4096.0);
const STILL: [Skin; 3] = [Skin::rigid(0); 3];

const fn half_square(edge: f32) -> [[f32; 3]; 3] {
    [[0.0; 3], [edge, 0.0, 0.0], [0.0, edge, 0.0]]
}

const fn level<'a>(corners: &'a [[f32; 3]], skins: &'a [Skin]) -> Body<'a> {
    Body {
        corners,
        skins,
        normal: Vec3::Y,
        grows_on: [0, 1, 2],
    }
}

fn combed(device: &mut Lab, coat: &Coat, body: &Body, place: Mat4, palette: &[Mat4]) -> Vec<Fibre> {
    let mesh = body.mesh(device);
    let at = Instance::new(place, [1.0; 4]);
    let roots = [root(body.grows_on); FIBRES];
    fibres(device, coat, mesh, &roots, at, palette)
}

/// A figure of `mesh` that wears `fibres` grown from `roots`.
pub fn wearing(
    device: &mut Lab,
    (fibres, roots): (&Fibres, &[Root]),
    mesh: MeshId,
    at: Instance,
    palette: &[Mat4],
) -> Figure {
    Figure {
        mesh,
        material: device.water(&Water::default()),
        at,
        palette: palette.to_vec(),
        coat: Some(device.fibres(fibres, roots)),
    }
}

pub fn fibres(
    device: &mut Lab,
    coat: &Coat,
    mesh: MeshId,
    roots: &[Root],
    at: Instance,
    palette: &[Mat4],
) -> Vec<Fibre> {
    let numbered = (0..).zip(roots);
    let numbered = numbered.map(|(number, root)| Root { number, ..*root });
    let numbered: Vec<Root> = numbered.collect();
    let figure = wearing(device, (&Fibres::from(*coat), &numbered), mesh, at, palette);
    let drawn = drawn(device, figure.into(), seen_from(3.0));
    assert_eq!(drawn.len(), roots.len());
    drawn
}

/// The fibres that the frame of `scene` draws of `dressed`, as it combs them, looking at its last bone.
pub fn drawn(device: &Lab, dressed: Dressed, mut scene: Scene) -> Vec<Fibre> {
    let Figure { at, palette, .. } = &dressed.figure;
    let bone = palette.last().unwrap_or(&Mat4::IDENTITY);
    scene.eye.view *= Mat4::from_translation(-(at.place * *bone).w_axis.truncate());
    scene.figure(dressed);
    let gpu = device.wgpu();
    let mut encoder = gpu.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let mut skinning = device.with_no_earlier_frame();
    let cast = device.cast(&mut skinning, &scene, &mut Vec::new(), &mut encoder);
    let count = cast.unwrap().coats[0].fibres.end;
    let strands = skinning.strands.take().unwrap();
    let shader = wgsl("fibres", &[COAT, KERNEL]);
    let rows: Vec<[[f32; 4]; ROW]> = measured(device, encoder, shader, &[&strands], count);
    let fibres = rows.iter().map(|row| Fibre {
        long: row[0][0],
        wide: row[0][1],
        segments: row[0][2],
        bend: row[0][3],
        leans: Vec3::from_slice(&row[1]),
        line: std::array::from_fn(|i| Vec3::from_slice(&row[i + 2])),
        reach: row[2..POINTS + 2]
            .iter()
            .map(|at| at[3])
            .fold(0.0, f32::max),
        colour: Vec3::from_slice(&row[POINTS + 2]),
        normal: Vec3::from_slice(&row[POINTS + 3]),
    });
    fibres.collect()
}

fn grown(now: &[Fibre], still: &[Fibre]) -> Vec<[f32; 2]> {
    assert!(still.iter().all(|fibre| fibre.long > 0.0));
    let pairs = now.iter().zip(still);
    pairs
        .map(|(now, still)| [now.long / still.long, now.wide / still.wide])
        .collect()
}

pub fn lean_dot(a: &Fibre, b: &Fibre) -> f32 {
    a.leans.normalize().dot(b.leans.normalize())
}

fn all_near(got: &[[f32; 2]], want: [f32; 2], slack: f32, what: &str) {
    let near = |got: &[f32; 2]| (0..2).all(|i| (got[i] / want[i] - 1.0).abs() < slack);
    assert!(got.iter().all(near), "{what}: {got:?}, not {want:?}");
}

fn pulled() -> [Mat4; 2] {
    [Mat4::IDENTITY, Mat4::from_translation(Vec3::X * 3.0)]
}

pub const SHAPE: Coat = Coat {
    length: 0.1,
    width: 0.05,
    curl: 0.7,
    lean: 0.6,
    wool: 0.0,
    density: 0.0,
    seed: 0,
};

#[test]
fn a_narrow_triangle_keeps_its_fur_as_short_as_a_wide_one_does() {
    let Some(mut device) = opened() else { return };
    let turn = Mat4::from_rotation_z(0.7) * Mat4::from_rotation_x(0.4);
    let far = Mat4::from_translation(Vec3::new(300.0, 2.0, -200.0)) * turn;
    let places = [(Mat4::IDENTITY, 0.0), (turn, 1e-5), (far, 1e-5)];
    for high in [1.0, 1e-1, 1e-2, 1e-3, 1e-4, 1e-5, 1e-6] {
        for grows_on in [[0, 1, 2], [1, 2, 0], [2, 0, 1]] {
            let body = Body {
                corners: &[[0.0; 3], [1.0, 0.0, 0.0], [1.0, high, 0.0]],
                skins: &[0, 1, 1].map(Skin::rigid),
                normal: Vec3::Y,
                grows_on,
            };
            let still = combed(&mut device, &SHAPE, &body, Mat4::IDENTITY, &[]);
            for (place, least) in places {
                let got = combed(&mut device, &SHAPE, &body, place, &pulled());
                let got = grown(&got, &still);
                let what = format!("{high} high, on {grows_on:?}, at {}", place.w_axis);
                let short = |got: &[f32; 2]| got[0] < 1.21 && got[1] < 1.61;
                assert!(got.iter().all(short), "{what}: {got:?}");
                if high >= least {
                    all_near(&got, [1.2, 1.6], 0.01, &what);
                }
            }
        }
    }
}

#[test]
fn a_larger_bone_grows_its_own_fur_and_loosens_no_other() {
    let Some(mut device) = opened() else { return };
    let corner = [[0.0; 3], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0]];
    let corners = [corner, corner].concat();
    let [first, second] = pulled();
    let palette = [first, second, Mat4::from_scale(Vec3::splat(4.0))];
    for (grows_on, want) in [([0, 1, 2], [1.2, 1.6]), ([3, 4, 5], [4.0, 4.0])] {
        let body = Body {
            corners: &corners,
            skins: &[0, 1, 1, 2, 2, 2].map(Skin::rigid),
            normal: Vec3::Y,
            grows_on,
        };
        let still = combed(&mut device, &SHAPE, &body, Mat4::IDENTITY, &[]);
        for size in [0.5, 1.0, 2.0] {
            let place = Mat4::from_scale(Vec3::splat(size));
            let got = grown(&combed(&mut device, &SHAPE, &body, place, &palette), &still);
            let what = format!("on {grows_on:?}, {size} large");
            all_near(&got, want.map(|times| times * size), 0.01, &what);
        }
    }
}

#[test]
fn the_smallest_lock_still_coils_its_fibres_as_wide_as_it_is() {
    let Some(mut device) = opened() else { return };
    let body = level(&[[0.0; 3], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0]], &STILL);
    let mut coils = |wool: f32| {
        let shape = Coat { wool, ..SHAPE };
        let fibres = combed(&mut device, &shape, &body, Mat4::IDENTITY, &[]);
        let bows = fibres.into_iter().map(|fibre| {
            assert_eq!(fibre.segments, if wool > 0.0 { 9.0 } else { 4.0 });
            let [.., a, b, c] = fibre.line;
            (a - b * 2.0 + c).length() / fibre.long
        });
        bows.collect::<Vec<_>>()
    };
    let plain = coils(0.0);
    assert!(plain.iter().all(|bow| *bow > 0.01), "no lock: {plain:?}");
    for wool in [0.05, 0.02, 0.005, 0.003, 0.002, 0.001, 1e-4, 1e-6] {
        let want = 0.17 * wool / SHAPE.length;
        let got = coils(wool);
        let near = |got: &f32| (got - want).abs() < 0.15 * want + 1e-4;
        assert!(got.iter().all(near), "{wool} m: {got:?}, not {want}");
    }
}

#[test]
fn a_moved_figure_keeps_the_fur_its_larger_bone_grew() {
    let Some(mut device) = opened() else { return };
    let corners = half_square(1.0 / 1024.0);
    let body = level(&corners, &STILL);
    let still = combed(&mut device, &SHAPE, &body, Mat4::IDENTITY, &[]);
    let turn = Mat4::from_rotation_z(0.7) * Mat4::from_rotation_x(0.4);
    let larger = [Mat4::from_scale(Vec3::splat(4.0))];
    for way in [Vec3::X, Vec3::Y, Vec3::Z, Vec3::new(-1.0, 0.5, -1.0)] {
        for metres in [0.0, 1.0, 512.0, 1024.0, 2048.0, 10_000.0] {
            for turn in [Mat4::IDENTITY, turn] {
                let place = Mat4::from_translation(way * metres) * turn;
                let got = grown(&combed(&mut device, &SHAPE, &body, place, &larger), &still);
                all_near(&got, [4.0; 2], 0.01, &format!("at {}", place.w_axis));
            }
        }
    }
}

#[test]
fn a_bone_moved_far_off_keeps_the_fur_it_grew() {
    let Some(mut device) = opened() else { return };
    let shared = |joints, first| Skin {
        joints,
        weights: [first, 1.0 - first, 0.0, 0.0],
    };
    let blend = [
        shared([1, 2, 0, 0], 0.3),
        shared([2, 1, 0, 0], 0.6),
        shared([1, 2, 0, 0], 0.9),
    ];
    for skins in [
        [1, 1, 1].map(Skin::rigid),
        [1, 2, 2].map(Skin::rigid),
        blend,
    ] {
        let body = level(&TINY, &skins);
        let still = combed(&mut device, &SHAPE, &body, Mat4::IDENTITY, &[]);
        for way in [Vec3::X, Vec3::Y, Vec3::Z, Vec3::new(-1.0, 0.5, -1.0)] {
            for metres in [0.0, 128.0, 256.0, 512.0, 10_000.0] {
                let moved = Mat4::from_translation(way * metres);
                let larger = moved * Mat4::from_scale(Vec3::splat(4.0));
                let palette = [Mat4::IDENTITY, larger, larger];
                let got = combed(&mut device, &SHAPE, &body, moved.inverse(), &palette);
                let what = format!("{metres} m along {way}, on {skins:?}");
                all_near(&grown(&got, &still), [4.0; 2], 0.01, &what);
            }
        }
    }
}

#[test]
fn a_joint_that_pulls_nothing_changes_no_fur() {
    let Some(mut device) = opened() else { return };
    let moved = Mat4::from_translation(Vec3::X * 128.0);
    let palette = [
        Mat4::IDENTITY,
        moved * Mat4::from_scale(Vec3::splat(4.0)),
        moved * Mat4::from_scale(Vec3::splat(4.0)) * Mat4::from_translation(Vec3::Y * 0.01),
    ];
    let mut grow = |skins: [Skin; 3], place, palette: &[Mat4]| {
        let body = level(&TINY, &skins);
        combed(&mut device, &SHAPE, &body, place, palette)
    };
    let still = grow([Skin::rigid(1); 3], Mat4::IDENTITY, &[]);
    for idle in [0, 200] {
        for (first, second) in (0..4).flat_map(|a| (0..4).map(move |b| (a, b))) {
            for share in [1.0, 0.4] {
                let mut skin = Skin {
                    joints: [idle; 4],
                    weights: [0.0; 4],
                };
                (skin.joints[second], skin.weights[second]) = (2, 1.0 - share);
                (skin.joints[first], skin.weights[first]) = (1, share);
                let reversed = Skin {
                    joints: std::array::from_fn(|i| skin.joints[3 - i]),
                    weights: std::array::from_fn(|i| skin.weights[3 - i]),
                };
                let got = grow([skin, reversed, skin], moved.inverse(), &palette);
                let what = format!("{skin:?} beside {reversed:?}");
                all_near(&grown(&got, &still), [4.0; 2], 0.01, &what);
            }
        }
    }
}

#[test]
fn bones_that_pull_every_corner_alike_leave_the_fur_as_long() {
    let Some(mut device) = opened() else { return };
    let long = Coat {
        length: 0.2,
        ..SHAPE
    };
    let mut grow = |skins: &[Skin; 3], palette: &[Mat4]| {
        let body = level(&TINY, skins);
        combed(&mut device, &long, &body, Mat4::IDENTITY, palette)
    };
    let still = grow(&[Skin::rigid(0); 3], &[]);
    let skin = |joints, weights| Skin { joints, weights };
    let halves = |first, second| skin([first, second, 0, 0], [0.5, 0.5, 0.0, 0.0]);
    let blends = [
        [halves(0, 1); 3],
        [
            halves(0, 1),
            halves(1, 0),
            skin([1, 0, 1, 0], [0.25, 0.5, 0.25, 0.0]),
        ],
        [
            skin([0, 1, 4, 0], [0.45, 0.45, 0.1, 0.0]),
            skin([4, 1, 0, 0], [0.1, 0.45, 0.45, 0.0]),
            skin([1, 4, 0, 1], [0.15, 0.1, 0.45, 0.3]),
        ],
        [halves(0, 1), halves(2, 3), halves(3, 0)],
    ];
    for way in [Vec3::X, Vec3::Y, Vec3::Z, Vec3::new(-1.0, 0.5, -1.0)] {
        for metres in [0.0, 1.0, 48.0] {
            let larger = Mat4::from_scale(Vec3::splat(4.0));
            let [one, other] =
                [metres, -metres].map(|far| Mat4::from_translation(way * far) * larger);
            for skins in &blends {
                let got = grow(skins, &[one, other, one, other, larger]);
                let what = format!("{metres} m along {way}, on {skins:?}");
                all_near(&grown(&got, &still), [4.0; 2], 0.01, &what);
            }
        }
    }
}

#[test]
fn sway_and_blink_pull_the_skin_as_a_bone_that_moves_it_as_far_does() {
    let Some(mut device) = opened() else { return };
    let mut mesh = |low: f32, lids: u8| {
        let corners = [[0.0, low, 0.0], [1.0, low, 0.0], [0.0, low + 1.0, 0.0]];
        let vertices = [(0, 255), (1, 255), (2, lids)].map(|(i, still)| Vertex {
            normal: [0.0, 0.0, 1.0],
            colour: [255, 255, 255, still],
            ..vertex(corners[i])
        });
        device.skinned_mesh(&vertices, &[], &[0, 1, 2])
    };
    let cases = [
        (mesh(0.0, 255), 0.8, 0.0, Vec3::new(0.8, 1.0, 0.0)),
        (mesh(1.0, 255), 0.4, 0.0, Vec3::new(1.2, 1.0, 0.0)),
        (mesh(-0.5, 255), 2.0, 0.0, Vec3::new(0.5, 1.0, 0.0)),
        (mesh(-1.5, 255), 2.0, 0.0, Vec3::Y),
        (mesh(0.0, 0), 0.0, 1.0, Vec3::new(0.0, 1.0, -0.25)),
    ];
    for (mesh, sway, blink, up) in cases {
        let still = Instance::new(Mat4::IDENTITY, [1.0; 4]);
        let alive = Instance {
            wobble: std::f32::consts::FRAC_PI_2,
            sway,
            blink,
            ..still
        };
        let bone = Mat4::from_cols(Vec4::X, up.extend(0.0), Vec4::Z, Vec4::W);
        let roots = [root([0, 1, 2]); FIBRES];
        let mut grow =
            |at, palette: &[Mat4]| fibres(&mut device, &SHAPE, mesh, &roots, at, palette);
        let (plain, bent, got) = (grow(still, &[]), grow(still, &[bone]), grow(alive, &[]));
        let want = grown(&bent, &plain)[0];
        let turned = plain.iter().zip(&bent).any(|(a, b)| lean_dot(a, b) < 0.99);
        assert!(up == Vec3::Y || turned || want[0] > 1.01, "{want:?}");
        let what = format!("{sway} sway, {blink} blink, up to {up}");
        all_near(&grown(&got, &plain), want, 1e-3, &what);
        for (got, bent) in got.iter().zip(&bent) {
            assert!(lean_dot(got, bent) > 0.999, "{what}");
        }
    }
}
