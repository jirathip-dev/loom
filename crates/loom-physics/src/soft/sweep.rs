use super::find::Search;
use super::near::Who;
use super::view::NEAR;
use super::{Press, Soft, SoftId, Thing};
use crate::solve::Path;
use crate::world::SHORTEST;
use crate::{Kind, Piece, World};
use glam::{Vec2, Vec3};
use std::collections::BTreeMap;

const MOST: u8 = 64;

enum Way {
    Bent(Path),
    Straight(Vec<Vec3>),
}

/// A step in which a pose turns something bendy so far past something else that its tip or its edges do not go straight on: it is gone in parts, each to where the pose is by then.
pub struct Sweep {
    parts: u8,
    ways: Vec<(usize, Way, Vec<Vec3>)>,
}

impl Soft {
    fn path(&self) -> Option<Path> {
        let led = self.led.as_ref().filter(|led| led.asked)?;
        Some(Path::of(self.row()?, led))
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

    fn needs(&self, dt: f32) -> f64 {
        let turns = self.turns();
        if turns.is_empty() {
            return 1.0;
        }
        let pairs = self.passes(&self.search(dt, &[]), &turns).into_iter();
        let slots = pairs.flat_map(|(other, soft)| match other {
            Who::Soft(other) => [Some(other), Some(soft)],
            Who::Piece(_) => [None, Some(soft)],
        });
        let parts = slots.flatten().filter_map(|slot| turns.get(&slot));
        parts.map(|turn| turn.parts).fold(1.0, f64::max)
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
    use crate::{Kind, Piece, Quat, Shape, Slice, Soft, SoftId, Vec3, World};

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
}
