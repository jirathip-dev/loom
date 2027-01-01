use crate::cloth::grained;
use crate::saved_before::RATES;
use crate::thick::part;
use loom_physics::{Soft, SoftId, Tear, Tearing, Vec3, World};
use std::collections::BTreeSet;

const GRAIN: f32 = 0.05;
type Box2 = [f32; 4];

fn saved(soft: &Soft, name: &str) -> Vec<serde_json::Value> {
    let all = serde_json::to_value(soft).unwrap();
    all[name].as_array().unwrap().clone()
}

fn parts(soft: &Soft) -> Vec<Vec<u64>> {
    let cells = saved(soft, "cells");
    let cells = cells.iter().map(|cell| {
        let nodes = cell["nodes"].as_array().unwrap().iter();
        nodes.map(|node| node.as_u64().unwrap()).collect()
    });
    let faces = soft.faces().iter();
    let faces = faces.map(|face| face.map(u64::from).to_vec());
    cells.chain(faces).collect()
}

fn groups(soft: &Soft) -> Vec<usize> {
    let mut groups: Vec<(BTreeSet<u64>, usize)> = Vec::new();
    for part in parts(soft) {
        let mut own = (part.into_iter().collect::<BTreeSet<_>>(), 1);
        groups.retain(|(nodes, count)| {
            let apart = nodes.is_disjoint(&own.0);
            if !apart {
                own.0.extend(nodes);
                own.1 += count;
            }
            apart
        });
        groups.push(own);
    }
    groups.into_iter().map(|(_, count)| count).collect()
}

fn longest(soft: &Soft) -> f32 {
    let all = serde_json::to_value(soft).unwrap();
    serde_json::from_value(all["grain"].clone()).unwrap()
}

struct Torn {
    world: World,
    speed: f32,
    least: usize,
    mass: f32,
    places: usize,
    tears: usize,
}

fn all_led(world: &mut World, dt: f32, pose: &dyn Fn(Vec3) -> Vec3) {
    let all: Vec<SoftId> = world.softs().map(|(id, _)| id).collect();
    for id in all {
        world.lead(id, pose, 0.0);
    }
    world.step(dt, &|_| -9.0);
}

fn least(soft: &Soft) -> usize {
    let cap = if soft.faces().is_empty() { 8 } else { 12 };
    parts(soft).len().div_ceil(4).min(cap)
}

impl Torn {
    fn new(mut soft: Soft, rule: &Tearing) -> Self {
        soft.rough = true;
        let mut world = World::default();
        let least = least(&soft);
        let (mass, places) = (soft.mass(), saved(&soft, "rest").len());
        world.add_soft(soft.tearable(rule.clone()));
        Self {
            world,
            speed: rule.speed,
            least,
            mass,
            places,
            tears: 0,
        }
    }

    fn led(&mut self, secs: f32, dt: f32, pose: &dyn Fn(Vec3) -> Vec3) {
        let mut left = secs;
        while left > dt * 0.5 {
            left -= dt;
            all_led(&mut self.world, dt, pose);
            self.looks(dt);
        }
    }

    fn looks(&mut self, dt: f32) {
        if self.world.tears().is_empty() {
            return;
        }
        let mut places = 0;
        let (mut mass, mut side) = (0.0, 0.0_f32);
        for (_, soft) in self.world.softs() {
            let groups = groups(soft);
            assert_eq!(groups.len(), 1, "one thing in loose parts: {groups:?}");
            assert!(groups[0] >= self.least, "a crumb of {groups:?}");
            places += saved(soft, "rest").len();
            mass += soft.mass();
            side = side.max(longest(soft));
        }
        assert!((mass - self.mass).abs() < self.mass * 1e-5);
        let opened = places - self.places;
        let tears = self.world.tears();
        let way = f32::from(u16::try_from(opened.saturating_sub(tears.len())).unwrap()) * GRAIN;
        let each = f32::from(u8::try_from(tears.len()).unwrap());
        let may = (self.speed * dt + side * 1.01) * each;
        assert!(way <= may, "{opened} places opened at once at {dt}");
        assert!(opened > 0, "it told of a tear and nothing opened");
        for tear in tears {
            let heavy = self.world.soft(tear.pieces[0]).unwrap().mass();
            let others = tear.pieces.iter().map(|id| self.world.soft(*id).unwrap());
            assert!(others.map(Soft::mass).all(|mass| mass <= heavy));
            assert_eq!(tear.pieces[0], tear.original);
        }
        self.places = places;
        self.tears += self.world.tears().len();
    }

    fn slits(&self) -> Vec<serde_json::Value> {
        let each = self.world.softs().flat_map(|(_, soft)| {
            let rest = saved(soft, "rest");
            let twice = (1..rest.len()).filter(|at| rest[..*at].contains(&rest[*at]));
            twice.map(|at| rest[at].clone()).collect::<Vec<_>>()
        });
        each.collect()
    }

    fn at(&self, at: Vec3) -> SoftId {
        let pieces: Vec<SoftId> = self.world.softs().map(|(id, _)| id).collect();
        let all = Tear {
            original: pieces[0],
            pieces,
            tip: Vec3::ZERO,
            pull: 0.0,
        };
        all.piece_at(&self.world, at).unwrap()
    }
}

fn quad([x, y, to, up]: Box2) -> [Vec3; 4] {
    [(x, y), (to, y), (to, up), (x, up)].map(|(x, y)| Vec3::new(x, y, 0.0))
}

fn cloth(boxes: &[Box2]) -> Soft {
    Soft::cloth(boxes.iter().copied().map(quad), grained(GRAIN))
}

fn stuffed(boxes: &[Box2]) -> Soft {
    let each = boxes.iter().map(|[x, y, to, up]| {
        let half = Vec3::new(to - x, up - y, 0.1) * 0.5;
        part(
            half,
            Vec3::new(f32::midpoint(*x, *to), f32::midpoint(*y, *up), 0.0),
        )
    });
    Soft::stuffed(each, GRAIN)
}

fn made(boxes: &[Box2], solid: bool) -> (Soft, Tearing) {
    if solid {
        (stuffed(boxes), Tearing::new(1500.0))
    } else {
        (cloth(boxes), Tearing::new(150.0))
    }
}

fn small(x: f32) -> f32 {
    x * 0.5 + ((x - 0.2) * 0.5).clamp(0.0, 0.1)
}

fn down(at: Vec3, (high, wide): (f32, [f32; 2]), by: f32) -> Vec3 {
    let low = ((high - at.y) / GRAIN + 0.5).clamp(0.0, 1.0);
    let beside = ((at.x - wide[1]) / (wide[0] - wide[1])).clamp(0.0, 1.0);
    at - Vec3::Y * (low * beside * by)
}

const LEGS: [Box2; 5] = [
    [0.0, 0.4, 0.2, 0.6],
    [0.2, 0.4, 0.4, 0.6],
    [0.4, 0.4, 0.6, 0.6],
    [0.0, 0.0, 0.2, 0.4],
    [0.4, 0.0, 0.6, 0.4],
];
const CUP: [Box2; 5] = [
    [0.0, 0.0, 0.2, 0.2],
    [0.2, 0.0, 0.4, 0.2],
    [0.4, 0.0, 0.6, 0.2],
    [0.0, 0.2, 0.2, 0.6],
    [0.4, 0.2, 0.6, 0.6],
];
const RING: [Box2; 8] = [
    [0.0, 0.0, 0.2, 0.2],
    [0.2, 0.0, 0.4, 0.2],
    [0.4, 0.0, 0.6, 0.2],
    [0.0, 0.2, 0.2, 0.4],
    [0.4, 0.2, 0.6, 0.4],
    [0.0, 0.4, 0.2, 0.6],
    [0.2, 0.4, 0.4, 0.6],
    [0.4, 0.4, 0.6, 0.6],
];

type Form = (&'static str, &'static [Box2], [usize; 2], [Vec3; 2]);

fn forms() -> [Form; 3] {
    let at = |x, y| Vec3::new(x, y, 0.0);
    [
        ("legs", &LEGS, [2, 3], [at(0.1, 0.05), at(0.5, 0.05)]),
        ("cup", &CUP, [2, 3], [at(0.1, 0.55), at(0.5, 0.55)]),
        ("ring", &RING, [1, 2], [at(0.3, 0.05), at(0.3, 0.55)]),
    ]
}

#[test]
fn a_limb_comes_off_alone_and_a_ring_only_once_it_is_torn_twice() {
    for dt in RATES {
        for (name, boxes, counts, apart) in forms() {
            for solid in [false, true] {
                let size = if solid { small } else { |x| x };
                let boxes: Vec<Box2> = boxes.iter().map(|own| own.map(size)).collect();
                let (soft, rule) = made(&boxes, solid);
                let places = |at: [Vec3; 2]| at.map(|at| Vec3::new(size(at.x), size(at.y), 0.0));
                let apart = places(apart);
                let mut torn = Torn::new(soft, &rule);
                for (step, count) in counts.into_iter().enumerate() {
                    let wide = [[0.2, 0.4], [0.4, 0.2]][step].map(size);
                    let high = if solid { 0.225 } else { 0.325 };
                    torn.led(1.0, dt, &|at| down(at, (high, wide), 0.025));
                    let told = format!("{name}, solid {solid}, limb {step} at {dt}");
                    assert_eq!(torn.world.softs().count(), count, "{told}");
                    if count > 1 {
                        let [one, other] = apart.map(|at| torn.at(at));
                        assert_ne!(one, other, "{told}");
                    }
                    if step == 0 && count == 2 {
                        let body = if name == "legs" { 0.5 } else { 0.1 };
                        let body = places([Vec3::new(0.3, body, 0.0); 2])[0];
                        let [body, limb] = [body, apart[1]].map(|at| torn.at(at));
                        assert_eq!(body, limb, "the other limb came off: {told}");
                    }
                    torn.led(0.3, dt, &|at| at);
                }
            }
        }
    }
}

fn flat(wide: f32, high: f32) -> Soft {
    cloth(&[[0.0, 0.0, wide, high]])
}

fn wider(at: Vec3, pulls: &[(f32, f32)]) -> Vec3 {
    let each = pulls.iter().map(|(x, by)| {
        let along = ((at.x - x) / GRAIN + 0.5).clamp(0.0, 1.0);
        along * by * GRAIN
    });
    at + Vec3::X * each.sum::<f32>()
}

const EDGE: f32 = 0.025;
const MIDDLE: f32 = 0.225;

#[test]
fn a_tear_that_cannot_go_on_saves_no_way_up_for_later() {
    for dt in RATES {
        for speed in [0.5, 2.0] {
            let mut rule = Tearing::new(150.0);
            rule.speed = speed;
            let mut torn = Torn::new(flat(0.4, 0.1), &rule);
            torn.led(2.0, dt, &|at| wider(at, &[(EDGE, 0.5)]));
            assert_eq!(torn.tears, 0, "the edge leaves too little at {dt}");
            torn.led(1.0, dt, &|at| wider(at, &[(MIDDLE, 0.5)]));
            assert_eq!(torn.world.softs().count(), 2, "{speed} at {dt}");
            assert!(torn.tears > 1, "all of it opened at once at {dt}");
        }
    }
}

#[test]
fn a_pull_that_would_leave_too_little_keeps_no_other_from_tearing() {
    for dt in RATES {
        let mut first = Vec::new();
        for edge in [0.0, 0.6] {
            let mut torn = Torn::new(flat(0.4, 0.1), &Tearing::new(150.0));
            let mut left = 8;
            while torn.tears == 0 && left > 0 {
                torn.led(dt, dt, &|at| wider(at, &[(EDGE, edge), (MIDDLE, 0.5)]));
                left -= 1;
            }
            assert!(torn.tears > 0, "nothing tore with {edge} at {dt}");
            first.push(left);
            torn.led(1.0, dt, &|at| wider(at, &[(EDGE, edge), (MIDDLE, 0.5)]));
            assert_eq!(torn.world.softs().count(), 2, "{edge} at {dt}");
        }
        assert_eq!(first[0], first[1], "the edge held it up at {dt}");
    }
}

#[test]
fn a_second_tear_begins_far_from_a_slit_that_stays_as_it_is() {
    let high = |at: Vec3| (1.0 - (at.y - 0.05) / 0.1).clamp(0.0, 1.0);
    for dt in RATES {
        for slit in [true, false] {
            let mut torn = Torn::new(flat(0.6, 0.4), &Tearing::new(150.0));
            if slit {
                torn.led(0.4, dt, &|at| at.lerp(wider(at, &[(0.125, 0.5)]), high(at)));
                assert_eq!(torn.world.softs().count(), 1);
                torn.led(0.5, dt, &|at| at);
            }
            let (tears, before) = (torn.tears, torn.slits());
            assert_eq!(tears > 0, slit, "at {dt}");
            torn.led(0.5, dt, &|at| at);
            assert_eq!((torn.tears, torn.slits()), (tears, before.clone()));
            torn.led(2.0, dt, &|at| wider(at, &[(0.425, 0.5)]));
            let [one, other] = [0.1, 0.5].map(|x| torn.at(Vec3::new(x, 0.3, 0.0)));
            assert_ne!(one, other, "slit {slit} at {dt}");
            let after = torn.slits();
            let kept = before.iter().all(|at| after.contains(at));
            assert!(kept, "the slit is gone at {dt}");
        }
    }
}

fn sizes(world: &World) -> Vec<usize> {
    let mut each: Vec<usize> = world.softs().flat_map(|(_, soft)| groups(soft)).collect();
    each.sort_unstable();
    each
}

const LOOSE: f32 = 0.625;

#[test]
fn a_panel_that_never_hung_on_comes_away_whole_however_small_and_is_not_torn_smaller() {
    for dt in RATES {
        for solid in [false, true] {
            for loose in [[0.05, 0.05], [0.1, 0.05], [0.1, 0.1]] {
                let small = [LOOSE, 0.0, LOOSE + loose[0], loose[1]];
                let boxes = [[0.0, 0.0, 0.4, 0.1], small];
                let (soft, rule) = made(&boxes, solid);
                let told = format!("{loose:?}, solid {solid} at {dt}");
                let count = parts(&soft).len();
                let least = least(&soft);
                let mut world = World::default();
                world.add_soft(soft.tearable(rule));
                let own = sizes(&world);
                let [small, large] = own[..] else {
                    panic!("{own:?}")
                };
                assert!(small < 2 * least && large >= 2 * least, "{own:?}, {told}");
                assert!(solid || small < least, "{own:?}, {told}");
                let steps = || (0..u16::MAX).take_while(|at| f32::from(*at) * dt < 1.0);
                for _ in steps() {
                    all_led(&mut world, dt, &|at| wider(at, &[(LOOSE + EDGE, 0.5)]));
                    assert_eq!(world.tears(), [], "{told}");
                }
                assert_eq!(world.softs().count(), 1, "nothing tore, {told}");
                for _ in steps() {
                    all_led(&mut world, dt, &|at| wider(at, &[(MIDDLE, 0.5)]));
                    let own = sizes(&world);
                    assert_eq!(own[0], small, "{told}");
                    assert!(own[1..].iter().all(|own| *own >= least), "{own:?}, {told}");
                    assert_eq!(own.iter().sum::<usize>(), count, "{told}");
                }
                assert_eq!(world.softs().count(), 3, "{told}");
                assert_eq!(sizes(&world).len(), 3, "{told}");
            }
        }
    }
}
