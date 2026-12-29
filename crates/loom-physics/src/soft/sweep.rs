use super::find::Search;
use super::near::{Reach, Who, near};
use super::view::NEAR;
use super::{Press, Soft, SoftId, Thing};
use crate::meet::STEPS;
use crate::solve::Path;
use crate::world::SHORTEST;
use crate::{Kind, Piece, World};
use glam::{Vec2, Vec3};
use std::collections::BTreeMap;

const MOST: u8 = 64;
const WHIPS: f32 = 0.2;
const FOLDS: f32 = 8.0;
const CLASHES: f32 = 0.25;

enum Way {
    Bent(Path),
    Straight(Vec<Vec3>),
}

/// A step in which a pose turns something bendy so far past something else that its tip or its edges do not go straight on, or in which a cloth is thrown together or against another so fast that it would be through itself or that before it is looked at again: it is gone in parts, each to where the pose is by then.
pub struct Sweep {
    parts: u8,
    ways: Vec<(usize, Way, Vec<Vec3>)>,
}

impl Soft {
    fn path(&self) -> Option<Path> {
        let led = self.led.as_ref().filter(|led| led.asked)?;
        Some(Path::of(self.row()?, led))
    }

    fn spans(&self) -> [Vec3; 2] {
        let start = [Vec3::INFINITY, Vec3::NEG_INFINITY];
        let each = self.at.iter();
        each.fold(start, |[low, high], at| [low.min(*at), high.max(*at)])
    }

    fn room(&self, dt: f32) -> [Vec3; 2] {
        if let Some(lies) = self.lies.filter(|_| self.asleep()) {
            return lies;
        }
        let far = self.velocity().length() * dt * STEPS + NEAR;
        let [low, high] = self.spans();
        [low - far, high + far]
    }

    fn comes_to(&self, other: &Self, far: f32) -> bool {
        let [own, next] = [self, other].map(Self::spans);
        (own[0] - far).cmple(next[1]).all() && (own[1] + far).cmpge(next[0]).all()
    }

    fn lead_on(&mut self, (way, end): (&Way, &[Vec3]), share: f32) {
        let to = match (way, &self.row) {
            _ if share >= 1.0 => end.to_vec(),
            (Way::Bent(path), Some(row)) => path.at(row, f64::from(share)),
            (Way::Bent(_), None) => return,
            (Way::Straight(from), _) => {
                let each = from.iter().zip(end);
                each.map(|(from, to)| from.lerp(*to, share)).collect()
            }
        };
        if let Some(led) = &mut self.led {
            (led.to, led.asked) = (to, true);
        }
    }
}

struct Turn {
    parts: f64,
    bounds: [Vec3; 2],
}

impl World {
    fn turns(&self) -> BTreeMap<usize, Turn> {
        let each = self.softs.each.iter().enumerate();
        let each = each.filter_map(|(slot, soft)| {
            let soft = soft.as_ref()?;
            let (path, row, led) = (soft.path()?, soft.row()?, soft.led.as_ref()?);
            let parts = path.parts(row, &soft.rest);
            let [low, high] = path.bounds(row);
            let far = led.gives + NEAR;
            let bounds = [low - far, high + far];
            (parts > 1.0).then_some((slot, Turn { parts, bounds }))
        });
        each.collect()
    }

    fn passes(&self, search: &Search, turns: &BTreeMap<usize, Turn>) -> Vec<(Who, usize)> {
        let turn = |who: Who| match who {
            Who::Soft(slot) => turns.get(&slot),
            Who::Piece(_) => None,
        };
        let bounds = |who: Who| match turn(who) {
            Some(turn) => Some(turn.bounds),
            None => search.bounds(who),
        };
        let mut pairs = self.mix(search, &|who| turn(who).is_some(), &bounds);
        pairs.retain(|(other, _)| match other {
            Who::Piece(slot) => self.at(*slot).is_some_and(|own| own.kind == Kind::Free),
            Who::Soft(_) => true,
        });
        pairs
    }

    fn folds(&self, dt: f32) -> f32 {
        let each = self.softs.each.iter().flatten();
        let each = each.filter(|soft| !soft.rough && !soft.asleep());
        let whips = each.filter_map(|soft| Some(soft.web()?.whips(&soft.speeds)));
        let most = whips.fold(0.0, f32::max) * dt / WHIPS;
        most.max(self.clashes(dt) / CLASHES).clamp(1.0, FOLDS)
    }

    fn neighbours(&self, dt: f32) -> Vec<[&Soft; 2]> {
        let softs = &self.softs.each;
        let each = softs.iter().enumerate();
        let each = each.filter_map(|(slot, soft)| {
            let soft = soft.as_ref().filter(|soft| soft.web().is_some())?;
            Some(Reach {
                who: Who::Soft(slot),
                bounds: soft.room(dt),
                asks: !soft.asleep(),
                rough: soft.rough,
            })
        });
        let pairs = near(each.collect()).into_iter();
        let pairs = pairs.filter_map(|(one, other)| match one {
            Who::Soft(one) => Some([softs.get(one)?.as_ref()?, softs.get(other)?.as_ref()?]),
            Who::Piece(_) => None,
        });
        pairs.collect()
    }

    fn clashes(&self, dt: f32) -> f32 {
        let each = self.neighbours(dt).into_iter().map(|[one, other]| {
            let far = one.velocity().distance(other.velocity()) * dt;
            let times = far / one.grain.min(other.grain);
            if times > CLASHES && one.comes_to(other, far * STEPS + NEAR) {
                times
            } else {
                0.0
            }
        });
        each.fold(0.0, f32::max)
    }

    fn needs(&self, dt: f32) -> f64 {
        let turns = self.turns();
        let folds = f64::from(self.folds(dt));
        if turns.is_empty() {
            return folds;
        }
        let pairs = self.passes(&self.search(dt, &[]), &turns).into_iter();
        let slots = pairs.flat_map(|(other, soft)| match other {
            Who::Soft(other) => [Some(other), Some(soft)],
            Who::Piece(_) => [None, Some(soft)],
        });
        let parts = slots.flatten().filter_map(|slot| turns.get(&slot));
        parts.map(|turn| turn.parts).fold(folds, f64::max)
    }

    pub(crate) fn sweep(&self, dt: f32) -> Option<Sweep> {
        let softs = self.softs.each.iter().enumerate();
        let needs = self.needs(dt).min(f64::from(dt / SHORTEST));
        let parts = (1..MOST).find(|parts| f64::from(*parts) >= needs);
        let parts = parts.unwrap_or(MOST);
        let ways = softs.filter_map(|(slot, soft)| {
            let soft = soft.as_ref()?;
            let led = soft.led.as_ref().filter(|led| led.asked)?;
            let way = soft
                .path()
                .map_or_else(|| Way::Straight(led.from.clone()), Way::Bent);
            Some((slot, way, led.to.clone()))
        });
        (parts > 1).then(|| Sweep {
            parts,
            ways: ways.collect(),
        })
    }

    pub(crate) fn go_along(&mut self, sweep: &Sweep, dt: f32, ground: &dyn Fn(Vec2) -> f32) {
        let forces = |piece: &Option<Piece>| {
            let piece = piece.as_ref();
            piece.map_or_else(Default::default, |own| (own.pressed, own.wrung))
        };
        let forces: Vec<(Vec3, Vec3)> = self.pieces.iter().map(forces).collect();
        let (leaning, substeps) = (self.leaning.clone(), self.substeps);
        let mut knocks = Vec::new();
        let mut presses = BTreeMap::new();
        let count = f32::from(sweep.parts);
        self.substeps = substeps.max(1).div_ceil(sweep.parts);
        for part in 1..=sweep.parts {
            for (slot, way, end) in &sweep.ways {
                if let Some(soft) = self.softs.each.get_mut(*slot).and_then(Option::as_mut) {
                    soft.lead_on((way, end), f32::from(part) / count);
                }
            }
            if part > 1 {
                for (piece, own) in self.pieces.iter_mut().zip(&forces) {
                    if let Some(piece) = piece {
                        (piece.pressed, piece.wrung) = *own;
                    }
                }
                self.leaning.clone_from(&leaning);
                self.softs.each.iter_mut().flatten().for_each(Soft::blow_on);
            }
            let whole = (part == sweep.parts).then_some(dt);
            self.advance((dt / count, whole), ground);
            knocks.append(&mut self.knocks);
            for press in &self.softs.presses {
                add(&mut presses, *press);
            }
        }
        self.substeps = substeps;
        self.knocks = knocks;
        let whole = presses.into_values().map(|press| Press {
            force: press.force / count,
            ..press
        });
        self.softs.presses = whole.collect();
    }
}

type Presses = BTreeMap<(SoftId, Option<Thing>), Press>;

fn add(all: &mut Presses, press: Press) {
    let Some(own) = all.get_mut(&(press.soft, press.other)) else {
        all.insert((press.soft, press.other), press);
        return;
    };
    let force = own.force + press.force;
    let share = if force > 0.0 {
        press.force / force
    } else {
        0.5
    };
    *own = Press {
        at: own.at.lerp(press.at, share),
        normal: own.normal.lerp(press.normal, share).normalize_or_zero(),
        depth: own.depth.max(press.depth),
        speed: own.speed.max(press.speed),
        slide: own.slide + (press.slide - own.slide) * share,
        impulse: own.impulse.max(press.impulse),
        force,
        ..*own
    };
}

#[cfg(test)]
mod tests {
    use super::{CLASHES, NEAR, STEPS};
    use crate::{Cloth, Kind, Piece, Quat, Shape, Slice, Soft, SoftId, Vec3, World};

    const DT: f32 = 1.0 / 60.0;

    fn sheets(count: u16, gap: f32, fine: u16) -> (World, Vec<SoftId>) {
        let ends = [0.0, 0.3].map(|up| Slice {
            at: Vec3::Y * up,
            wide: 0.3,
            thick: 0.004,
        });
        let sheet = Soft::bendy(ends, Vec3::X, 500.0, 3);
        let mut world = World::default();
        let ids = (0..count).map(|i| {
            let mut sheet = sheet.clone();
            sheet.rough = i >= fine;
            let at = Vec3::X * (f32::from(i) * gap);
            world.add_soft(sheet.placed(at, Quat::IDENTITY))
        });
        let ids = ids.collect();
        (world, ids)
    }

    fn turn(world: &mut World, ids: &[SoftId]) {
        for id in ids {
            let (at, _) = world.soft(*id).unwrap().place();
            let turn = Quat::from_rotation_y(1.5);
            world.lead(*id, &|own| turn * own + at, 0.25);
        }
    }

    fn looks(world: &World) -> [usize; 3] {
        let (search, turns) = (world.search(DT, &[]), world.turns());
        let pairs = world.passes(&search, &turns).len();
        [turns.len(), pairs, search.seen()]
    }

    #[test]
    fn many_that_turn_look_no_further_than_what_they_may_meet() {
        for count in [200, 400, 800] {
            let all = usize::from(count);
            for (gap, fine) in [(2.0, 0), (2.0, count), (0.0, 0)] {
                let (mut world, ids) = sheets(count, gap, fine);
                turn(&mut world, &ids);
                assert_eq!(looks(&world), [all, 0, 0], "{gap} apart, {fine} fine");
                assert!(world.sweep(DT).is_none());
            }
            let (mut world, ids) = sheets(count, 0.0, 1);
            turn(&mut world, &ids);
            assert_eq!(looks(&world), [all, all - 1, 0]);
            assert!(world.sweep(DT).is_some());
            let (mut world, ids) = sheets(count, 2.0, 0);
            turn(&mut world, &ids[1..2]);
            assert_eq!(looks(&world), [1, 0, all - 1], "only one turns");
        }
    }

    #[test]
    fn a_pose_that_turns_goes_in_one_by_what_it_never_meets() {
        let ball = |kind: Kind, at: Vec3| {
            let ball = Piece::new(kind, [Shape::Ball { radius: 0.01 }]);
            ball.placed(at, Quat::IDENTITY)
        };
        let beside = Vec3::new(0.0, 0.15, 0.1);
        let sweeps = |kind: Kind, at: Vec3, sewn: bool| {
            let (mut world, ids) = sheets(1, 0.0, 0);
            let ball = world.add(ball(kind, at));
            if sewn {
                assert!(world.sew(ids[0], ball, at).is_some());
            }
            turn(&mut world, &ids);
            world.sweep(DT).is_some()
        };
        assert!(sweeps(Kind::Free, beside, false));
        assert!(!sweeps(Kind::Free, beside * 9.0, false));
        assert!(!sweeps(Kind::Free, beside, true));
        assert!(!sweeps(Kind::Fixed, beside, false));
        assert!(!sweeps(Kind::Moved, beside, false));
    }

    fn cloths(count: u16, gap: f32, fine: u16) -> (World, Vec<SoftId>) {
        let corners = [Vec3::ZERO, Vec3::X, Vec3::X + Vec3::Z, Vec3::Z];
        let of = Cloth {
            grain: 0.2,
            ..Cloth::default()
        };
        let cloth = Soft::cloth([corners.map(|at| at * 0.2)], of);
        let mut world = World::default();
        world.gravity = Vec3::ZERO;
        let ids = (0..count).map(|i| {
            let mut cloth = cloth.clone();
            cloth.rough = i >= fine;
            let at = Vec3::X * (f32::from(i) * gap);
            world.add_soft(cloth.placed(at, Quat::IDENTITY))
        });
        let ids = ids.collect();
        (world, ids)
    }

    #[test]
    fn cloths_that_sleep_or_are_rough_or_far_apart_are_not_looked_at_two_by_two() {
        for count in [250, 500, 1000] {
            let all = usize::from(count);
            for (gap, fine) in [(2.0, 0), (0.0, 0), (2.0, count)] {
                let (mut world, _) = cloths(count, gap, fine);
                assert_eq!(world.neighbours(DT).len(), 0, "{gap} apart, {fine} fine");
                for _ in 0..200 {
                    world.step(DT, &|_| f32::NEG_INFINITY);
                }
                assert_eq!(world.softs.sleeping(), all);
                assert_eq!(world.neighbours(DT).len(), 0, "{gap} apart, {fine} fine");
                assert!(world.sweep(DT).is_none());
            }
            let (world, _) = cloths(count, 0.0, 1);
            assert_eq!(world.neighbours(DT).len(), all - 1, "one is fine");
            let (world, _) = cloths(count, 0.21, count);
            assert_eq!(world.neighbours(DT).len(), all - 1, "each beside the next");
        }
    }

    #[test]
    fn it_finds_the_same_clash_as_looking_at_all_of_them_does() {
        let mut dice = 11_u32;
        let mut next = |most: u16| {
            dice = dice.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            f32::from(u16::try_from(dice >> 17).unwrap() % most)
        };
        let mut found = [0; 2];
        for round in 0..200_u8 {
            let (mut world, ids) = cloths(12, 0.0, 12);
            for id in &ids {
                let at = Vec3::new(next(9), next(9), next(9)) * 0.4;
                let way = Vec3::new(next(9), next(9), next(9)) - 4.0;
                let speed = [0.0, 1.0, 5.0, 40.0][usize::from(round) % 4];
                let (rough, asleep) = (next(3) < 1.0, next(3) < 1.0);
                let soft = world.soft_mut(*id).unwrap();
                soft.put(at, Quat::IDENTITY);
                soft.rough = rough;
                if asleep {
                    soft.asleep = Some(0);
                    soft.lie();
                } else {
                    soft.throw(way * speed, Vec3::ZERO);
                }
            }
            let mut most = 0.0_f32;
            let each: Vec<&Soft> = world.softs().map(|(_, soft)| soft).collect();
            for (at, one) in each.iter().enumerate() {
                for other in each.iter().skip(at + 1) {
                    let far = one.velocity().distance(other.velocity()) * DT;
                    let times = far / one.grain.min(other.grain);
                    let sees = !(one.rough && other.rough || one.asleep() && other.asleep());
                    if sees && times > CLASHES && one.comes_to(other, far * STEPS + NEAR) {
                        most = most.max(times);
                    }
                }
            }
            assert_eq!(world.clashes(DT).to_bits(), most.to_bits(), "{round}");
            found[usize::from(most > 0.0)] += 1;
        }
        assert!(found.iter().all(|count| *count > 20), "{found:?}");
    }
}
