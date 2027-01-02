use super::light::lit_from;
use super::{SIDE, flat, skin};
use crate::stage::{self, SIZE, gpu, once};
use glam::Quat;
use loom_render::{Flesh, Gpu, Instance, Mat4, MaterialId, MeshId, Vec3};

struct Body {
    what: &'static str,
    half: Vec3,
    towards: Vec3,
}

const fn body(what: &'static str, half: [f32; 3], towards: Vec3) -> Body {
    let half = Vec3::from_array(half);
    Body {
        what,
        half,
        towards,
    }
}

const LAMPS: [Option<f32>; 3] = [None, Some(0.5), Some(3.0)];
const ASLANT: Vec3 = Vec3::new(-1.0, 0.6, 0.0);
const FINE: (u32, u32) = (640, 360);
const ARMS: [Body; 2] = [
    body("an arm", [0.04, 0.3, 0.04], SIDE),
    body("an arm, lit aslant", [0.04, 0.3, 0.04], ASLANT),
];
const BODIES: [Body; 6] = [
    body("a round head", [0.1; 3], SIDE),
    body("a child's head", [0.07; 3], SIDE),
    body("a long head", [0.08, 0.12, 0.1], SIDE),
    body("a long head, lit aslant", [0.08, 0.12, 0.1], ASLANT),
    body("a trunk", [0.18, 0.3, 0.12], SIDE),
    body("a giant's head", [1.0; 3], SIDE),
];

impl Body {
    fn mesh(&self, gpu: &mut Gpu) -> MeshId {
        let (mut vertices, indices) = stage::ball(1.0);
        for v in &mut vertices {
            let round = Vec3::from(v.at);
            v.at = (round * self.half).into();
            v.normal = (round / self.half).normalize().into();
            v.uv = [0.0; 2];
        }
        gpu.mesh(&vertices, &indices)
    }

    fn past_the_edge(&self, lamp: Option<f32>, past: f32) -> Vec3 {
        let way = self.towards.normalize();
        let at = |turn: f32| {
            let normal = Vec3::Z * (1.0 - turn * turn).sqrt() - way * turn;
            self.half * self.half * normal / (self.half * normal).length()
        };
        let turned = |turn: f32| {
            let place = at(turn);
            let to = lamp.map_or(way, |far| way * far - place);
            let normal = (place / (self.half * self.half)).normalize();
            -normal.dot(to.normalize())
        };
        let (mut low, mut high) = (-0.9_f32, 0.9);
        for _ in 0..20 {
            let middle = f32::midpoint(low, high);
            if turned(middle) < past {
                low = middle;
            } else {
                high = middle;
            }
        }
        at(low)
    }

    fn reach(&self) -> f32 {
        (self.half * self.towards.normalize()).length()
    }
}

struct Board {
    wide: f32,
    off: f32,
}

fn red(
    (gpu, size): (&mut Gpu, (u32, u32)),
    (body, mesh, own): (&Body, MeshId, MaterialId),
    (lamp, past): (Option<f32>, f32),
    board: Option<Board>,
) -> u8 {
    let far = body.half.max_element() * 3.0;
    let mut scene = lit_from(lamp, body.towards, Vec3::Z * far);
    scene.draw(mesh, own, &once(Vec3::ZERO));
    if let Some(board) = board {
        let (vertices, indices) = stage::plane();
        let level = gpu.mesh(&vertices, &indices);
        let cloth = stage::felt(gpu, [0.5; 3], 0.0, 0.0);
        let way = body.towards.normalize();
        for face in [way, -way] {
            let place = Mat4::from_translation(way * (body.reach() + board.off))
                * Mat4::from_quat(Quat::from_rotation_arc(Vec3::Y, face))
                * Mat4::from_scale(Vec3::splat(board.wide / 20.0));
            scene.draw(level, cloth, &[Instance::new(place, [1.0; 4])]);
        }
    }
    let eye = stage::eye(Vec3::Z * far, Vec3::ZERO, size);
    let place = body.past_the_edge(lamp, past);
    stage::pixel(&stage::shot(gpu, &scene), size, &eye, place)[0]
}

fn assert_light_goes_round(bodies: &[Body], size: (u32, u32)) {
    let Some(mut gpu) = gpu(size) else { return };
    let mut wrong = Vec::new();
    for scatter in [0.6, 0.9] {
        let own = Flesh {
            scatter: [scatter, 0.3, 0.1],
            ..skin(flat(&mut gpu))
        };
        let own = gpu.flesh(&own);
        for (body, off_skin) in bodies.iter().flat_map(|body| LAMPS.map(|off| (body, off))) {
            let lamp = off_skin.map(|off| body.reach() + off);
            let mesh = body.mesh(&mut gpu);
            let wide = body.half.max_element() * 2.0 + 0.1;
            for past in [0.05, 0.15, 0.25, 0.4, 0.5_f32] {
                let mut red = |board| red((&mut gpu, size), (body, mesh, own), (lamp, past), board);
                let open = red(None);
                let blocked = [0.1, 0.3].map(|off| red(Some(Board { wide, off })));
                let least = if past < scatter - 0.3 { 12 } else { 1 };
                if open <= least || blocked.iter().any(|red| *red > 2) {
                    let what = body.what;
                    wrong.push(format!(
                        "{what}, lamp {off_skin:?}, {scatter}, {past}: {open} {blocked:?}"
                    ));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn light_goes_round_a_body_of_any_size_and_a_board_just_wider_than_it_blocks_all_of_it() {
    assert_light_goes_round(&BODIES, SIZE);
}

#[test]
fn light_goes_round_an_arm_and_a_board_just_wider_than_it_blocks_all_of_it() {
    assert_light_goes_round(&ARMS, FINE);
}

#[test]
fn light_does_not_go_round_the_flat_side_of_a_box() {
    let Some(mut gpu) = gpu(SIZE) else { return };
    let own = Flesh {
        scatter: [0.9, 0.3, 0.1],
        ..skin(flat(&mut gpu))
    };
    let own = gpu.flesh(&own);
    let (mut vertices, indices) = stage::plane();
    vertices.iter_mut().for_each(super::smooth);
    let level = gpu.mesh(&vertices, &indices);
    for lamp in [None, Some(0.8), Some(3.0)] {
        for past in [0.3, 0.5] {
            let towards = Vec3::new(-1.0, 0.0, -past);
            let mut scene = lit_from(lamp, towards, Vec3::Z);
            for face in Vec3::AXES.into_iter().flat_map(|axis| [axis, -axis]) {
                let place = Mat4::from_translation(face * 0.15)
                    * Mat4::from_quat(Quat::from_rotation_arc(Vec3::Y, face))
                    * Mat4::from_scale(Vec3::splat(0.015));
                scene.draw(level, own, &[Instance::new(place, [1.0; 4])]);
            }
            let eye = stage::eye(Vec3::Z, Vec3::ZERO, SIZE);
            let image = stage::shot(&mut gpu, &scene);
            let middle = stage::pixel(&image, SIZE, &eye, Vec3::Z * 0.15);
            assert!(middle[0] <= 2, "{lamp:?}, {past}: {middle:?}");
        }
    }
}
