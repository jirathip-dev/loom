use super::goers::Goers;
use super::near::Pairs;
use super::walls::Walls;
use glam::Vec3;
use std::f32::consts::TAU;

/// How far water feels itself, in grains.
pub const REACH: f32 = 2.0;
/// How near to a thing the middle of a grain gets, in grains.
pub const NEAREST: f32 = 0.5;
const APART: f32 = 0.85;
const PARTS: f32 = 0.25;
const EASE: f32 = 0.05;
const RELAX: f32 = 0.3;

#[derive(Clone, Copy)]
struct Pull {
    off: Vec3,
    way: f32,
    apart: f32,
}

#[derive(Clone, Copy, Default)]
struct Filled {
    full: f32,
    squares: f32,
    way: Vec3,
}

const FULL: f32 = 1.5;
const WALL: f32 = 0.55;

/// How much a wall that is `far` off counts as water would that filled it, and how fast that grows towards it. Both are in grains.
pub fn wall(far: f32) -> [f32; 2] {
    let near = (1.0 - far / REACH).clamp(0.0, 1.0);
    let fifth = near * near * near * near * near;
    let all = WALL * TAU * REACH * REACH * REACH;
    let sum = 1.0 / 6.0 - near * (3.0 / 14.0 - near / 14.0);
    [
        all * fifth * near * sum,
        all * fifth * (1.0 - near * (1.5 - near * 4.0 / 7.0)) / REACH,
    ]
}

/// The water of one step as it is held apart: where each grain is, in grains, and how hard it is pressed.
pub struct Dense<'a> {
    pub at: &'a mut [Vec3],
    pub press: &'a mut [f32],
    pub walls: &'a mut Walls,
    pub goers: &'a mut Goers,
    pub pairs: &'a Pairs,
}

impl Dense<'_> {
    fn go(&mut self, pulls: &[Pull], by: &[f32]) {
        let mut pulls = pulls.iter();
        for (i, beside) in self.pairs.each() {
            let one = by.get(i).copied().unwrap_or(0.0);
            let mut goes = Vec3::ZERO;
            for (j, pull) in beside.iter().zip(&mut pulls) {
                let other = by.get(*j).copied().unwrap_or(0.0);
                let off = pull.off * (pull.way * (one + other) + pull.apart);
                goes += off;
                if let Some(at) = self.at.get_mut(*j) {
                    *at -= off;
                }
            }
            if let Some(at) = self.at.get_mut(i) {
                *at += goes;
            }
        }
        self.walls.press(self.at, by, self.goers);
        self.walls.hold(self.at, self.goers);
    }

    fn look(&mut self, filled: &mut [Filled], pulls: &mut Vec<Pull>) {
        pulls.clear();
        for ((i, at), own) in self.at.iter().enumerate().zip(filled.iter_mut()) {
            *own = Filled::default();
            for beside in self.walls.of(i) {
                let [fills, steep] = wall(beside.off(*at));
                beside.steep = steep * beside.counts / FULL;
                own.full += fills * beside.counts;
                own.way += beside.out * beside.steep;
            }
        }
        for (i, beside) in self.pairs.each() {
            let one = self.at.get(i).copied().unwrap_or_default();
            let mut sum = Filled::default();
            for j in beside {
                let off = one - self.at.get(*j).copied().unwrap_or_default();
                let far = off.length();
                let near = (1.0 - far / REACH).max(0.0);
                let cube = near * near * near;
                let way = cube * (20.0 / (REACH * REACH * FULL));
                let apart = if far < APART {
                    PARTS * (APART - far) / far.max(1e-6)
                } else {
                    0.0
                };
                let fills = cube * near * (5.0 - 4.0 * near);
                let steep = way * way * far * far;
                sum.full += fills;
                sum.squares += steep;
                sum.way += off * way;
                if let Some(own) = filled.get_mut(*j) {
                    own.full += fills;
                    own.squares += steep;
                    own.way -= off * way;
                }
                pulls.push(Pull { off, way, apart });
            }
            if let Some(own) = filled.get_mut(i) {
                own.full += sum.full;
                own.squares += sum.squares;
                own.way += sum.way;
            }
        }
    }

    /// Pushes the grains apart, `turns` times over, where there are too many, beginning with `keeps` of how hard they were pressed in the last step. Gives how full it is round each.
    pub fn part(&mut self, turns: u8, keeps: f32) -> Vec<f32> {
        let mut filled = vec![Filled::default(); self.at.len()];
        let mut pulls = Vec::with_capacity(self.pairs.count());
        self.look(&mut filled, &mut pulls);
        for press in self.press.iter_mut() {
            *press *= keeps;
        }
        let first = self.press.to_vec();
        self.go(&pulls, &first);
        for _ in 0..turns {
            self.look(&mut filled, &mut pulls);
            let each = self.press.iter_mut().zip(&filled);
            let by = each.map(|(press, own)| {
                let over = own.full / FULL - 1.0;
                let gives = own.squares + own.way.length_squared() + EASE;
                let was = *press;
                *press = (was + over * RELAX / gives).max(0.0);
                *press - was
            });
            let by: Vec<f32> = by.collect();
            self.go(&pulls, &by);
        }
        filled.into_iter().map(|own| own.full / FULL).collect()
    }
}
