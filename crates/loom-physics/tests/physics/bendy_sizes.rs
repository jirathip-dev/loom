use crate::bendy_strict::still;
use crate::{block, free, run};
use loom_physics::{Quat, Shape, Slice, Soft, Vec2, Vec3, World};

const LONG: f32 = 0.3;
pub(crate) const LINKS: [u8; 8] = [1, 2, 3, 4, 5, 8, 24, 64];

fn none(_: Vec2) -> f32 {
    f32::NAN
}

fn beam(sizes: &[(f32, f32)], links: u8) -> Soft {
    let last = u8::try_from(sizes.len() - 1).unwrap();
    let slices = (0_u8..).zip(sizes).map(|(i, (wide, thick))| Slice {
        at: Vec3::Y * (LONG * f32::from(i) / f32::from(last)),
        wide: *wide,
        thick: *thick,
    });
    let mut beam = Soft::bendy(slices, Vec3::X, 500.0, links);
    beam.firmness = 1e10;
    (0..=links).fold(beam, |beam, i| {
        beam.held(Vec3::Y * (LONG * f32::from(i) / f32::from(links)))
    })
}

struct Flown {
    told: bool,
    from: Vec3,
    at: Vec3,
    way: Vec<Vec3>,
}

impl Flown {
    fn straight(&self) -> bool {
        let off = self.at - self.from;
        !self.told && off.x.abs().max(off.y.abs()) < 1e-6 && off.z > 0.2
    }

    fn stopped(&self, half: f32) -> bool {
        let beside = |at: &Vec3| at.x.abs() > half || !(0.0..LONG).contains(&at.y);
        self.told && self.way.iter().all(|at| at.z < 0.0 || beside(at))
    }
}

fn flies(beam: Soft, shape: Shape, from: Vec3) -> Flown {
    let mut world = still();
    world.add_soft(beam);
    let mut shot = free(shape, from);
    shot.velocity = Vec3::Z;
    let shot = world.add(shot);
    let (mut told, mut at, mut way) = (false, from, Vec::new());
    for _ in 0..30 {
        run(&mut world, 1, &none);
        told |= !world.presses().is_empty();
        at = world.piece(shot).unwrap().centre();
        way.push(at);
    }
    Flown {
        told,
        from,
        at,
        way,
    }
}

fn ball(beam: Soft, aside: f32, up: f32) -> Flown {
    let shot = Shape::Ball { radius: 0.005 };
    flies(beam, shot, Vec3::new(aside, up, -0.15))
}

pub(crate) fn ball_past(soft: Soft, from: Vec3) -> bool {
    let own = flies(soft, Shape::Ball { radius: 0.005 }, from);
    assert_eq!(own.straight(), !own.told, "from {from} to {}", own.at);
    own.told
}

#[test]
fn a_round_taper_is_met_as_wide_as_it_is_there_with_any_links() {
    for links in LINKS {
        for up in [0.02, 0.1, 0.15, 0.2, 0.28] {
            let half = 0.05 - 0.045 * up / LONG;
            for (off, clear) in [(0.007, true), (0.003, false)] {
                for side in [-1.0, 1.0] {
                    let round = beam(&[(0.1, 0.1), (0.01, 0.01)], links);
                    let own = ball(round, side * (half + off), up);
                    let which = format!("{links} links, {off} beside it, {up} up: {}", own.at);
                    assert_eq!(own.straight(), clear, "{which}");
                    assert_eq!(own.told, !clear, "{which}");
                }
            }
        }
        let own = ball(beam(&[(0.1, 0.1), (0.01, 0.01)], links), 0.03, 0.28);
        assert!(own.straight(), "{links} links: it is turned to {}", own.at);
    }
}

#[test]
fn a_box_and_a_rod_go_by_the_thin_end_of_a_taper_too() {
    let [tall, broad] = [Vec3::new(0.005, 0.01, 0.005), Vec3::new(0.01, 0.005, 0.005)];
    for links in LINKS {
        for (half, up) in [(tall, 0.27), (broad, 0.27), (tall, 0.15), (broad, 0.15)] {
            let wide = 0.05 - 0.045 * (up - half.y) / LONG;
            for (off, clear) in [(0.003, true), (-0.004, false)] {
                let round = beam(&[(0.1, 0.1), (0.01, 0.01)], links);
                let from = Vec3::new(wide + half.x + off, up, -0.15);
                let own = flies(round.clone(), block(half), from);
                let which = format!("{links} links, a box {half}, {off}, {up} up: {}", own.at);
                assert_eq!(own.straight(), clear, "{which}");
                let rod = [-1.0, 1.0].map(|end| Slice {
                    at: Vec3::Y * (end * 0.01),
                    wide: 0.01,
                    thick: 0.01,
                });
                let mut rod = Soft::bendy(rod, Vec3::X, 500.0, 1);
                rod.firmness = 1e9;
                let from = Vec3::new(wide + 0.005 + off * 1.5, up, -0.15);
                let mut rod = rod.placed(from, Quat::IDENTITY);
                rod.throw(Vec3::Z, Vec3::ZERO);
                let mut world = still();
                world.add_soft(round);
                let rod = world.add_soft(rod);
                let mut told = false;
                for _ in 0..30 {
                    run(&mut world, 1, &none);
                    told |= !world.presses().is_empty();
                }
                let which = format!("{links} links, a rod, {off}, {up} up");
                assert_eq!(told, !clear || half == broad && off < 0.0, "{which}");
                let by = world.soft(rod).unwrap().centre() - from;
                assert_eq!(by.x.abs() < 1e-5, clear, "{which}: it went {by}");
            }
        }
    }
}

#[test]
fn a_beam_that_is_broad_one_way_and_then_the_other_is_met_in_its_middle() {
    let told = [(0.2, 0.004), (0.102, 0.102), (0.004, 0.2)];
    let untold = [told[0], told[2]];
    for links in LINKS {
        for sizes in [&told[..], &untold[..]] {
            for aside in [0.0, 0.02, -0.04] {
                let own = ball(beam(sizes, links), aside, 0.15);
                let which = format!("{links} links, {} slices, {aside}", sizes.len());
                assert!(own.stopped(0.045), "{which}: {} {}", own.told, own.at);
            }
            for (aside, up) in [(0.03, 0.27), (0.0725, 0.15), (-0.06, 0.2)] {
                let own = ball(beam(sizes, links), aside, up);
                let which = format!("{links} links, {} slices, {aside} {up}", sizes.len());
                assert!(own.straight(), "{which}: it is turned to {}", own.at);
            }
            for aside in [0.0, 0.05, -0.09] {
                let own = ball(beam(sizes, links), aside, 0.015);
                let which = format!("{links} links, {} slices, {aside}", sizes.len());
                assert!(own.stopped(0.08), "{which}: {} {}", own.told, own.at);
            }
        }
    }
}

#[test]
fn a_bow_between_two_links_is_met_where_it_is() {
    for links in LINKS {
        let bow = || {
            let slices = [0.0, 0.05, 0.0].into_iter().zip([0.0, 0.5, 1.0]);
            let slices = slices.map(|(aside, share)| Slice {
                at: Vec3::new(aside, LONG * share, 0.0),
                wide: 0.01,
                thick: 0.01,
            });
            let mut bow = Soft::bendy(slices, Vec3::X, 500.0, links);
            bow.firmness = 1e10;
            bow.held(Vec3::ZERO).held(Vec3::Y * LONG)
        };
        let own = ball(bow(), 0.05, 0.15);
        assert!(own.told, "{links} links: it goes through to {}", own.at);
        let own = ball(bow(), 0.0, 0.15);
        assert!(own.straight(), "{links} links: it is turned to {}", own.at);
    }
}

#[test]
fn a_taper_lies_on_the_ground_on_all_its_length() {
    for links in LINKS {
        let mut taper = Soft::bendy(
            [(0.0, 0.1), (LONG, 0.01)].map(|(up, wide)| Slice {
                at: Vec3::Y * up,
                wide,
                thick: wide,
            }),
            Vec3::X,
            500.0,
            links,
        );
        (taper.firmness, taper.damping) = (1e9, 10.0);
        let marks = [0.0, LONG].map(|up| taper.bind(Vec3::Y * up));
        let lying = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
        let mut world = World::default();
        let id = world.add_soft(taper.placed(Vec3::Y * 0.06, lying));
        run(&mut world, 600, &|_| 0.0);
        let soft = world.soft(id).unwrap();
        let [thick, thin] = marks.map(|mark| soft.at(&mark).y);
        let which = format!("{links} links: {thick} and {thin} up");
        assert!(soft.asleep(), "{which}");
        assert!((thick - 0.05).abs() < 0.002, "{which}");
        assert!((thin - 0.005).abs() < 0.004, "{which}");
    }
}

fn lerped(sizes: &[(f32, f32)], up: f32) -> (f32, f32) {
    let last = u8::try_from(sizes.len() - 1).unwrap();
    let mut left = up / LONG * f32::from(last);
    let mut pairs = sizes.iter().zip(&sizes[1..]).peekable();
    while let Some((one, next)) = pairs.next() {
        if left <= 1.0 || pairs.peek().is_none() {
            let at = |from: f32, to: f32| from + (to - from) * left.min(1.0);
            return (at(one.0, next.0), at(one.1, next.1));
        }
        left -= 1.0;
    }
    sizes[0]
}

#[test]
fn any_row_of_sizes_is_met_as_told_and_alike_with_any_links() {
    let mut seed = 7_u32;
    let mut next = || {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        f32::from(u16::try_from(seed >> 16).unwrap()) / 65_536.0
    };
    for case in 0..60_usize {
        let sizes = (0..2 + case % 4).map(|_| [(); 2].map(|()| 0.004 + 0.116 * next() * next()));
        let sizes: Vec<(f32, f32)> = sizes.map(|[wide, thick]| (wide, thick)).collect();
        let up = 0.02 + 0.26 * next();
        let reach = (0..=1000_u16).map(|i| {
            let at = LONG * f32::from(i) / 1000.0;
            let (wide, thick) = lerped(&sizes, at);
            let round = wide.min(thick) * 0.5 + 0.005;
            let level = round * round - (at - up) * (at - up);
            (wide - wide.min(thick)) * 0.5 + level.max(0.0).sqrt()
        });
        let within = lerped(&sizes, up).0 * 0.5 * 0.9 * next();
        for (aside, hit) in [(within, true), (reach.fold(0.0, f32::max) + 0.0015, false)] {
            for links in LINKS {
                let own = ball(beam(&sizes, links), aside, up);
                let which = format!("{sizes:?} of {links} links, {aside} aside, {up} up");
                assert_eq!(own.told, hit, "{which}");
                assert_eq!(own.straight(), !hit, "{which}: {}", own.at);
            }
        }
    }
}
