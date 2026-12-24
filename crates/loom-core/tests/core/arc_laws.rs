use std::cell::RefCell;

use glam::{Vec2, Vec3};
use loom_core::{Arc, CellPos, Struck};

use crate::cases::Cases;

struct Shot {
    arc: Arc,
    size: f32,
    tops: Vec<f32>,
}

fn rough(cases: &mut Cases, least: f32, most: f32) -> f32 {
    least + (most - least) * (f32::from(cases.below(30_011)) + 0.37) / 30_012.0
}

impl Shot {
    fn draw(cases: &mut Cases) -> Self {
        let speed = cases.pick(&[0.5, 4.0, 15.0]);
        let mut away = |still| {
            let v = rough(cases, -speed, speed);
            if cases.below(4) == still { 0.0 } else { v }
        };
        let (vx, vz) = (away(0), away(1));
        Self {
            arc: Arc {
                from: Vec3::new(
                    rough(cases, -4.0, 4.0),
                    rough(cases, 0.0, 6.0),
                    rough(cases, -4.0, 4.0),
                ),
                velocity: Vec3::new(vx, rough(cases, -3.0, 9.0), vz),
                gravity: cases.pick(&[0.0, 1.5, 9.81]),
            },
            size: cases.pick(&[0.25, 1.0, 1.7]),
            tops: (0..11).map(|_| rough(cases, 0.5, 5.0)).collect(),
        }
    }

    fn top(&self, cell: CellPos) -> Option<f32> {
        let which = (i64::from(cell.x) * 7 + i64::from(cell.z) * 13).rem_euclid(29);
        self.tops.get(usize::try_from(which).unwrap()).copied()
    }

    fn height(&self, t: f64) -> f64 {
        let [y, vy, g] = [self.arc.from.y, self.arc.velocity.y, self.arc.gravity].map(f64::from);
        y + vy * t - g * t * t / 2.0
    }

    fn sinks(&self, floor: f64) -> f64 {
        let [y, vy, g] = [self.arc.from.y, self.arc.velocity.y, self.arc.gravity].map(f64::from);
        let drop = y - floor;
        if g > 0.0 {
            (vy + (vy * vy + 2.0 * g * drop).sqrt()) / g
        } else if vy < 0.0 {
            drop / -vy
        } else {
            f64::INFINITY
        }
    }

    fn meets(&self, end: f64) -> Option<(f64, CellPos, Struck)> {
        let size = f64::from(self.size);
        let axes = [
            (self.arc.from.x, self.arc.velocity.x),
            (self.arc.from.z, self.arc.velocity.z),
        ]
        .map(|(from, v)| (f64::from(from) / size, f64::from(v) / size));
        let mut changes = vec![0.0, end];
        for (from, v) in axes.into_iter().filter(|&(_, v)| v != 0.0) {
            let (a, b) = (from.min(from + v * end), from.max(from + v * end));
            let mut edge = a.ceil();
            while edge <= b {
                changes.push((edge - from) / v);
                edge += 1.0;
            }
        }
        changes.sort_by(f64::total_cmp);
        changes.windows(2).find_map(|pair| {
            let (enter, leave) = (pair[0], pair[1]);
            let middle = f64::midpoint(enter, leave);
            let [x, z] = axes.map(|(from, v)| {
                let cell = (from + v * middle).floor();
                (-1_000..1_000)
                    .find(|&i| (f64::from(i) - cell).abs() < 0.5)
                    .unwrap()
            });
            let cell = CellPos::new(x, z);
            let top = self.top(cell).map(f64::from);
            let blocked = top.map(|top| {
                if self.height(enter) < top {
                    enter
                } else {
                    self.sinks(top)
                }
            });
            let landed = self.sinks(0.0);
            match blocked.filter(|&t| t <= landed) {
                Some(t) if t < leave => Some((t, cell, Struck::Blocker)),
                _ if landed < leave => Some((landed, cell, Struck::Ground)),
                _ => None,
            }
        })
    }
}

#[test]
fn a_flight_over_flat_ground_meets_what_solving_it_cell_by_cell_meets() {
    let mut cases = Cases::new(162);
    let mut met = [0; 3];
    for _ in 0..6_000 {
        let shot = Shot::draw(&mut cases);
        let end = rough(&mut cases, 0.5, 5.0);
        let hit = shot
            .arc
            .first_hit(end, shot.size, |_| 0.0, |cell| shot.top(cell));
        let expected = shot.meets(f64::from(end));
        let Some((t, cell, struck)) = expected else {
            assert_eq!(hit, None, "{:?}", shot.arc);
            met[2] += 1;
            continue;
        };
        if f64::from(end) - t < 1e-4 {
            continue;
        }
        let hit = hit.unwrap_or_else(|| panic!("{:?} meets {expected:?}", shot.arc));
        assert!(
            (f64::from(hit.time) - t).abs() < 1e-4,
            "{hit:?}, not {expected:?}"
        );
        assert!(hit.at.distance(shot.arc.at(hit.time)) < 1e-3);
        assert_eq!((hit.cell, hit.struck), (cell, struck), "{:?}", shot.arc);
        met[usize::from(struck == Struck::Ground)] += 1;
    }
    assert!(met.iter().all(|&n| n > 400), "{met:?}");
}

fn asked(arc: Arc, time: f32, size: f32) -> Vec<Vec2> {
    let seen = RefCell::new(Vec::new());
    let ground = |at| {
        seen.borrow_mut().push(at);
        f32::NEG_INFINITY
    };
    assert_eq!(arc.first_hit(time, size, ground, |_| None), None);
    seen.into_inner()
}

#[test]
fn the_ground_is_asked_every_half_cell_of_flight_and_wherever_the_cell_changes() {
    let mut cases = Cases::new(163);
    for _ in 0..400 {
        let mut shot = Shot::draw(&mut cases);
        shot.arc.velocity.x = rough(&mut cases, 1.0, 9.0);
        let (size, arc) = (cases.pick(&[0.5_f32, 1.0, 3.0]), shot.arc);
        let points = asked(arc, 2.0, size);
        let (half, vx) = (f64::from(size) / 2.0, f64::from(arc.velocity.x));
        let times: Vec<f64> = points
            .iter()
            .map(|at| (f64::from(at.x) - f64::from(arc.from.x)) / vx)
            .collect();
        for pair in times.windows(2).filter(|pair| pair[1] - pair[0] > 1e-5) {
            let (t, step) = (pair[0], pair[1] - pair[0]);
            let falling = f64::from(arc.velocity.y) - f64::from(arc.gravity) * t;
            let [x, z] = [arc.velocity.x, arc.velocity.z].map(f64::from);
            let speed = (x * x + falling * falling + z * z).sqrt();
            let flown = speed * step + f64::from(arc.gravity) * step * step / 2.0;
            assert!(flown < half + 1e-3, "{flown} of {half} at {t}, {arc:?}");
            let ends = [t + step, 2.0];
            let edge = [(arc.from.x, x), (arc.from.z, z)].iter().any(|&(from, v)| {
                let along = (f64::from(from) + v * ends[0]) / f64::from(size);
                (along - along.round()).abs() < 1e-4
            });
            let last = (ends[0] - ends[1]).abs() < 1e-4;
            assert!(
                flown > half - 1e-3 || edge || last,
                "{flown} of {half} at {t}, {arc:?}"
            );
        }
    }
}

#[test]
fn a_hovering_flight_is_asked_ever_more_rarely_and_still_to_its_end() {
    let still = Arc {
        from: Vec3::new(0.5, 1.0, 0.5),
        velocity: Vec3::new(0.0, 1.0, 0.0),
        gravity: 0.0,
    };
    let count = asked(still, 1e6, 1.0).len();
    let (even, growing) = (2048.0 / 0.5, 4096.0 * (1e6_f64 / 2048.0).ln());
    let expected = even + growing;
    let count = f64::from(u32::try_from(count).unwrap());
    assert!(
        (count / expected - 1.0).abs() < 0.01,
        "{count}, not {expected}"
    );
}
