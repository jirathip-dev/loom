use crate::drops::{NONE, still, wet};
use crate::wet::{Ground, lasting, soak_by};
use crate::{TICK, block};
use loom_physics::{Kind, Part, Piece, Quat, Soak, Stain, Vec2, Vec3, World};

const SLAT: Vec3 = Vec3::new(0.02, 0.01, 0.04);
const WAYS: [f32; 4] = [0.0, 0.4, 1.570_796_4, -2.0];
const SHIFTS: [f32; 4] = [0.0, 0.23, 0.5, 0.81];
const GRAINS: [f32; 3] = [0.003, 0.005, 0.01];

fn thirsty(grain: f32) -> Soak {
    Soak {
        grain,
        soaks: 0.002,
        spreads: 2e-5 * (grain / 0.005) * (grain / 0.005),
        ..Soak::default()
    }
}

struct Laid {
    grain: f32,
    turn: Quat,
    from: Vec3,
    name: String,
}

fn ways(grains: &[f32]) -> Vec<Laid> {
    let mut each = Vec::new();
    for &grain in grains {
        for way in WAYS {
            for shift in SHIFTS {
                each.push(Laid {
                    grain,
                    turn: Quat::from_rotation_y(way),
                    from: Vec3::new(shift * grain, 0.0, shift * grain * 0.7),
                    name: format!("grain {grain} way {way} shift {shift}"),
                });
            }
        }
    }
    each
}

impl Laid {
    fn part(&self, half: Vec3, at: Vec3) -> Part {
        Part {
            at: self.from + self.turn * at,
            turn: self.turn,
            ..Part::from(block(half))
        }
    }

    fn slats(&self, gap: f32, high: f32) -> Vec<Part> {
        let side = |way: f32, y: f32| {
            let x = way * (SLAT.x + gap * 0.5);
            self.part(SLAT, Vec3::new(x, y - SLAT.y, 0.0))
        };
        vec![side(-1.0, 0.0), side(1.0, high)]
    }

    fn wetted(&self, (world, ground): (&World, Ground), at: Vec3) -> Vec<Stain> {
        self.wetted_as(thirsty(self.grain), (world, ground), at)
    }

    fn wetted_as(&self, of: Soak, (world, ground): (&World, Ground), at: Vec3) -> Vec<Stain> {
        let mut drops = still();
        drops.liquid.cling = 100.0;
        drops
            .add(self.from + self.turn * at, 0.0025, Vec3::ZERO)
            .unwrap();
        let before = wet(&drops);
        let mut wetness = lasting(of);
        soak_by((&mut wetness, &mut drops), (world, ground), TICK, 1500);
        let now = wet(&drops) + wetness.volume();
        assert!((now / before - 1.0).abs() < 1e-3, "{now} of {before}");
        let back = |own: &Stain| Stain {
            at: self.turn.inverse() * (own.at - self.from),
            ..*own
        };
        let each: Vec<Stain> = wetness.stains().each().iter().map(back).collect();
        assert!(each.len() > 2, "{}", self.name);
        each
    }

    fn on(&self, parts: Vec<Part>, at: Vec3) -> Vec<Stain> {
        self.wetted((&piece(parts), &NONE), at)
    }
}

fn piece(parts: Vec<Part>) -> World {
    let mut world = World::default();
    world.add(Piece::new(Kind::Fixed, parts));
    world
}

fn beyond(stains: &[Stain], x: f32) -> f32 {
    let far = stains.iter().filter(|own| own.at.x > x);
    far.map(|own| own.damp.soaked + own.damp.film)
        .fold(0.0, f32::max)
}

#[test]
fn water_does_not_cross_a_gap_between_slats_however_they_lie_on_the_grid() {
    for laid in ways(&GRAINS) {
        for gap in [0.001, 0.002, 0.004] {
            for high in [0.0, 0.0005, 0.001, 0.002, -0.001] {
                let from = Vec3::new(-gap * 0.5 - 0.0055, 0.003, 0.0);
                let stains = laid.on(laid.slats(gap, high), from);
                let over = beyond(&stains, gap * 0.4);
                assert_eq!(over, 0.0, "{} gap {gap} high {high}", laid.name);
            }
        }
    }
}

#[test]
fn water_does_not_go_through_a_thin_wall_that_stands_on_a_floor() {
    for laid in ways(&GRAINS) {
        for thick in [0.001, 0.002, 0.004] {
            let wall = Vec3::new(thick * 0.5, 0.04, 0.04);
            let parts = vec![
                laid.part(SLAT.with_x(0.04), Vec3::NEG_Y * SLAT.y),
                laid.part(wall, Vec3::Y * wall.y),
            ];
            let from = Vec3::new(-thick * 0.5 - 0.0055, 0.003, 0.0);
            let stains = laid.on(parts, from);
            let up = stains.iter().any(|own| own.at.y > 0.001);
            assert!(up, "{} thick {thick} is not climbed", laid.name);
            let over = beyond(&stains, thick * 0.4);
            assert_eq!(over, 0.0, "{} thick {thick}", laid.name);
        }
    }
}

#[test]
fn water_crosses_where_slats_touch_however_they_lie_on_the_grid() {
    for laid in ways(&GRAINS) {
        for high in [0.0, 0.0005, 0.0015, -0.0015] {
            let from = Vec3::new(-0.003, 0.003, 0.0);
            let thin = Soak {
                holds: 1e-4,
                ..thirsty(laid.grain)
            };
            let world = piece(laid.slats(0.0, high));
            let stains = laid.wetted_as(thin, (&world, &NONE), from);
            let over = beyond(&stains, 0.001);
            assert!(over > 0.01, "{} high {high}: {over}", laid.name);
        }
    }
}

#[test]
fn water_does_not_cross_a_gap_in_the_ground_however_it_lies_on_the_grid() {
    let world = World::default();
    for laid in ways(&GRAINS) {
        let across = laid.turn * Vec3::X;
        for gap in [0.001, 0.002, 0.004] {
            for low in [f32::NAN, -1.0] {
                for lean in [0.0, 0.3] {
                    let ground = |at: Vec2| {
                        let at = Vec3::new(at.x, 0.0, at.y) - laid.from;
                        let far = at.dot(across);
                        if far.abs() < gap * 0.5 {
                            low
                        } else {
                            far * -lean
                        }
                    };
                    let from = Vec3::new(-gap * 0.5 - 0.0055, 0.005, 0.0);
                    let stains = laid.wetted((&world, &ground), from);
                    let over = beyond(&stains, gap * 0.4);
                    let name = &laid.name;
                    assert_eq!(over, 0.0, "{name} gap {gap} low {low} lean {lean}");
                }
            }
        }
    }
}
