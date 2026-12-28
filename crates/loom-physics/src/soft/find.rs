use super::near::{Reach, Who, near};
use super::press::Pair;
use super::view::{Ball, NEAR, View};
use super::{Soft, Softs, Thing};
use crate::ground::{Height, Over, on_ground};
use crate::meet::{STEPS, Spot, Way, meet, on_way};
use crate::shape::Placed;
use crate::solve::Live;
use crate::world::{index, number};
use crate::{Kind, Piece, Surface, World};
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};

/// What a soft piece is met by: the ground, a part of a hard piece, or another soft piece.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Against {
    Ground,
    Piece(u32, u32),
    Soft(u32),
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct Load {
    pub pushed: f32,
    pub dragged: Vec3,
    /// The force it bore of late, which a step of another length starts from.
    pub bore: Option<Vec3>,
}

/// Where one bead of a soft piece is met, the way that pushes it, and the loads there: its own, and those borne by the poses of either side.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Dab {
    pub bead: u32,
    pub over: u32,
    pub ends: [Vec3; 2],
    pub normal: Vec3,
    pub gap: f32,
    pub loads: [Load; 3],
    #[serde(skip)]
    pub live: Live,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Dabs {
    pub soft: u32,
    pub other: Against,
    pub friction: f32,
    pub each: Vec<Dab>,
    /// How fast the two come together where they meet in this step.
    #[serde(skip)]
    pub coming: f32,
    /// Whether all it is between sleeps, so that nothing is asked of it.
    #[serde(skip)]
    pub idle: bool,
}

impl Dabs {
    pub fn key(&self) -> (u32, Against) {
        (self.soft, self.other)
    }
}

type Met = (u32, u32, Spot, Vec3);

fn way(by: [Vec3; 2]) -> Way {
    Way {
        gone: [Vec3::ZERO; 2],
        by: by[1] - by[0],
        left: STEPS,
        swing: [0.0; 2],
        second: true,
    }
}

type Side<'a> = &'a dyn Fn(u32) -> Option<Vec3>;

fn on_solid(view: &View, solid: &Placed, moves: &dyn Fn(Vec3) -> Vec3, side: Side) -> Vec<Met> {
    let [low, high] = solid.bounds();
    let mut met = Vec::new();
    for (bead, ball) in (0_u32..).zip(&view.balls) {
        let by = [moves(ball.at), ball.by];
        let way = way(by);
        let margin = NEAR + way.by.length().max(view.stir);
        let wide = ball.radius + margin * STEPS;
        if ball.at.cmplt(low - wide).any() || ball.at.cmpgt(high + wide).any() {
            continue;
        }
        let look = |placed: &Placed| on_way(solid, placed, margin, by, way);
        let spots = ball.on(solid, side(bead), &look);
        met.extend(
            (0_u32..)
                .zip(spots)
                .map(|(i, spot)| (bead, i, spot, way.by)),
        );
    }
    met
}

fn on_height(view: &View, height: Height) -> Vec<Met> {
    let mut met = Vec::new();
    for (bead, ball) in (0_u32..).zip(&view.balls) {
        let over = Over {
            height,
            margin: NEAR + ball.by.length(),
            moves: &|_| ball.by,
        };
        let mut spots = on_ground(&ball.placed(), &over);
        let near = !spots.is_empty();
        spots.retain(|spot| ball.faces(spot.normal));
        if near && spots.is_empty() {
            spots = on_ground(&ball.skin(), &over);
        }
        let turned = spots.into_iter().map(|spot| {
            let [own, ground] = spot.ends();
            Spot::here((own + ground) * 0.5, -spot.normal, spot.gap)
        });
        met.extend(
            (0_u32..)
                .zip(turned)
                .map(|(i, spot)| (bead, i, spot, ball.by)),
        );
    }
    met
}

fn nearest(one: &View, other: &View) -> Vec<(u32, u32)> {
    let mut row: Vec<(u32, &Ball)> = (0_u32..).zip(&other.balls).collect();
    row.sort_by(|a, b| a.1.at.x.total_cmp(&b.1.at.x).then(a.0.cmp(&b.0)));
    let widest = other
        .balls
        .iter()
        .map(|ball| ball.radius)
        .fold(0.0, f32::max);
    let quickest = other.balls.iter().map(|ball| ball.by.length());
    let quickest = quickest.fold(0.0, f32::max);
    let mut pairs = Vec::new();
    for (bead, ball) in (0_u32..).zip(&one.balls) {
        let reach = ball.radius + widest + (NEAR + ball.by.length() + quickest) * STEPS;
        let start = row.partition_point(|(_, other)| other.at.x < ball.at.x - reach);
        let mut best: Option<(f32, u32)> = None;
        for (over, other) in row.iter().skip(start) {
            if other.at.x > ball.at.x + reach {
                break;
            }
            let far = other.at.distance(ball.at) - other.radius;
            if far < reach && best.is_none_or(|(least, _)| far < least) {
                best = Some((far, *over));
            }
        }
        pairs.extend(best.map(|(_, over)| (bead, over)));
    }
    pairs
}

fn on_soft(one: &View, other: &View) -> Vec<Met> {
    let mut pairs: BTreeSet<(u32, u32)> = nearest(other, one).into_iter().collect();
    pairs.extend(
        nearest(one, other)
            .into_iter()
            .map(|(own, bead)| (bead, own)),
    );
    let mut met = Vec::new();
    for (bead, over) in pairs {
        let balls = (one.balls.get(index(over)), other.balls.get(index(bead)));
        let (Some(from), Some(to)) = balls else {
            continue;
        };
        let by = [from.by, to.by];
        let way = way(by);
        let margin = NEAR + way.by.length();
        let spots = on_way(&from.placed(), &to.placed(), margin, by, way);
        let faces = |spot: &Spot| from.faces(spot.normal) && to.faces(-spot.normal);
        let spots = spots.into_iter().filter(faces);
        met.extend(spots.map(|spot| (bead, over, spot, way.by)));
    }
    met
}

fn arrives((_, _, spot, by): &Met) -> bool {
    spot.gap + by.dot(spot.normal).min(0.0) < NEAR
}

struct Search<'a> {
    pieces: &'a [Option<Piece>],
    softs: &'a [Option<Soft>],
    views: Vec<OnceCell<View>>,
    sides: BTreeMap<(u32, Against, u32), Vec3>,
    sewn: BTreeSet<[Thing; 2]>,
    dt: f32,
}

impl Search<'_> {
    fn soft(&self, slot: usize) -> Option<&Soft> {
        self.softs.get(slot)?.as_ref()
    }

    fn piece(&self, slot: usize) -> Option<&Piece> {
        self.pieces.get(slot)?.as_ref()
    }

    fn view(&self, slot: usize) -> Option<&View> {
        let soft = self.soft(slot)?;
        Some(
            self.views
                .get(slot)?
                .get_or_init(|| View::of(soft, self.dt)),
        )
    }

    fn bounds(&self, who: Who) -> Option<[Vec3; 2]> {
        match who {
            Who::Piece(slot) => {
                let piece = self.piece(slot)?;
                let reach = Vec3::splat(piece.reach + NEAR);
                let reach = reach + piece.velocity.abs() * (self.dt * STEPS);
                Some([piece.at - reach, piece.at + reach])
            }
            Who::Soft(slot) => {
                let lies = self.soft(slot)?.lies;
                lies.or_else(|| Some(self.view(slot)?.bounds))
            }
        }
    }

    fn state(&self, who: Who) -> (bool, Option<u32>) {
        let state = match who {
            Who::Piece(slot) => self.piece(slot).map(|own| (own.stirs(), own.asleep)),
            Who::Soft(slot) => self.soft(slot).map(|own| (own.stirs(), own.asleep)),
        };
        state.unwrap_or_default()
    }

    fn on_piece(&self, soft: usize, slot: usize) -> Vec<(u32, Vec<Met>)> {
        let (Some(view), Some(piece)) = (self.view(soft), self.piece(slot)) else {
            return Vec::new();
        };
        let moves = |at: Vec3| {
            if piece.asleep() {
                Vec3::ZERO
            } else {
                piece.velocity_at(at) * self.dt
            }
        };
        let solids = (0_u32..).zip(piece.solids());
        let met = |(part, solid)| {
            let key = (number(soft), Against::Piece(number(slot), part));
            let side = |bead| self.sides.get(&(key.0, key.1, bead)).copied();
            (part, on_solid(view, &solid, &moves, &side))
        };
        solids.map(met).collect()
    }

    fn between(&self, one: usize, other: usize) -> Vec<Met> {
        let views = self.view(one).zip(self.view(other));
        views.map_or(Vec::new(), |(one, other)| on_soft(one, other))
    }

    fn close(&self, (soft, other): &Pair, height: Height) -> bool {
        let Some(view) = self.view(index(*soft)) else {
            return false;
        };
        let hair = |spots: Vec<Spot>| spots.iter().any(|spot| spot.gap <= NEAR);
        match other {
            None => view.balls.iter().any(|ball| {
                let over = Over {
                    height,
                    margin: NEAR,
                    moves: &|_| Vec3::ZERO,
                };
                hair(on_ground(&ball.placed(), &over))
            }),
            Some(Thing::Piece(id)) => {
                let solids = self.piece(index(id.slot)).map(Piece::solids);
                solids.into_iter().flatten().any(|solid| {
                    let near = view.near(solid.bounds());
                    near.map(|ball| meet(&solid, &ball.placed(), NEAR, Vec3::ZERO))
                        .any(hair)
                })
            }
            Some(Thing::Soft(id)) => self
                .view(index(id.slot))
                .is_some_and(|other| view.touches(other)),
        }
    }

    fn arrives(&self, other: Who, soft: usize) -> bool {
        match other {
            Who::Piece(slot) => {
                let mut parts = self.on_piece(soft, slot).into_iter();
                parts.any(|(_, met)| met.iter().any(arrives))
            }
            Who::Soft(slot) => self.between(slot, soft).iter().any(arrives),
        }
    }
}

fn sewn(softs: &Softs) -> BTreeSet<[Thing; 2]> {
    let seams = softs.seams.iter().flatten();
    seams
        .flat_map(|seam| {
            let [a, b] = seam.things();
            [[a, b], [b, a]]
        })
        .collect()
}

fn sides(softs: &Softs, touching: &[Dabs]) -> BTreeMap<(u32, Against, u32), Vec3> {
    let hard = |dabs: &&Dabs| matches!(dabs.other, Against::Piece(..)) && !softs.sleeps(dabs.soft);
    let each = touching.iter().filter(hard).flat_map(|dabs| {
        let own = dabs.each.iter();
        own.map(|dab| ((dabs.soft, dabs.other, dab.bead), dab.normal))
    });
    each.collect()
}

fn rub(one: Surface, other: Surface) -> f32 {
    (one.friction * other.friction).sqrt()
}

struct Found {
    old: BTreeMap<(u32, Against), Dabs>,
    new: Vec<Dabs>,
    dt: f32,
}

impl Found {
    fn add(&mut self, soft: usize, other: Against, friction: f32, met: Vec<Met>) {
        let soft = number(soft);
        let old = self.old.remove(&(soft, other));
        if met.is_empty() {
            return;
        }
        let old = old.map_or(Vec::new(), |old| old.each);
        let coming = met.iter().filter(|met| arrives(met));
        let coming = coming.map(|(_, _, spot, by)| -by.dot(spot.normal) / self.dt);
        let coming = coming.fold(0.0, f32::max);
        let dab = |(bead, over, spot, _): Met| {
            let same = |dab: &&Dab| dab.bead == bead && dab.over == over;
            let before = old.iter().find(same);
            Dab {
                bead,
                over,
                ends: spot.ends(),
                normal: spot.normal,
                gap: spot.gap,
                loads: before.map_or([Load::default(); 3], |dab| dab.loads),
                live: Live::default(),
            }
        };
        self.new.push(Dabs {
            soft,
            other,
            friction,
            each: met.into_iter().map(dab).collect(),
            coming,
            idle: false,
        });
    }
}

impl World {
    fn search(&self, dt: f32, old: &[Dabs]) -> Search<'_> {
        Search {
            pieces: &self.pieces,
            softs: &self.softs.each,
            views: self.softs.each.iter().map(|_| OnceCell::new()).collect(),
            sides: sides(&self.softs, old),
            sewn: sewn(&self.softs),
            dt,
        }
    }

    fn mix(&self, search: &Search, asks: &dyn Fn(Who) -> bool) -> Vec<(Who, usize)> {
        let pieces = (0..search.pieces.len()).map(Who::Piece);
        let each = pieces.chain((0..search.softs.len()).map(Who::Soft));
        let reach = |who: Who| {
            Some(Reach {
                who,
                bounds: search.bounds(who)?,
                asks: asks(who),
            })
        };
        let mut pairs = near(each.filter_map(reach).collect());
        let name = |who: Who| match who {
            Who::Piece(slot) => self.name(number(slot)).map(Thing::Piece),
            Who::Soft(slot) => self.softs.name(slot).map(Thing::Soft),
        };
        pairs.retain(|(other, soft)| {
            let pair = name(*other).zip(name(Who::Soft(*soft)));
            pair.is_some_and(|(other, soft)| !search.sewn.contains(&[other, soft]))
        });
        pairs
    }

    fn sleepers(&self, search: &Search) -> BTreeSet<u32> {
        let mut groups = BTreeSet::new();
        for (other, soft) in self.mix(search, &|who| search.state(who).0) {
            let states = (search.state(other), search.state(Who::Soft(soft)));
            let (((true, None), (_, Some(group))) | ((_, Some(group)), (true, None))) = states
            else {
                continue;
            };
            if !groups.contains(&group) && search.arrives(other, soft) {
                groups.insert(group);
            }
        }
        groups
    }

    pub(crate) fn rouse_soft(&mut self, dt: f32) {
        while !self.softs.none() {
            let groups = self.sleepers(&self.search(dt, &[]));
            if groups.is_empty() {
                return;
            }
            for group in groups {
                self.rouse_group(group);
            }
        }
    }

    pub(crate) fn meet_soft(&mut self, height: Height, dt: f32) {
        let mut old = self.forget_moved();
        if self.softs.each.iter().flatten().all(Soft::asleep) {
            for dabs in &mut old {
                dabs.idle = true;
            }
            self.softs.touching = old;
            return;
        }
        let search = self.search(dt, &old);
        let mut pressed = self.softs.pressed.clone();
        pressed.retain(|pair| self.softs.sleeps(pair.0) || search.close(pair, height));
        let mut found = Found {
            old: old.into_iter().map(|dabs| (dabs.key(), dabs)).collect(),
            new: Vec::new(),
            dt,
        };
        self.find_awake(&search, height, &mut found);
        let Found { old, mut new, .. } = found;
        let idle = old.into_values().filter(|dabs| {
            let beside = match dabs.other {
                Against::Soft(slot) => self.softs.sleeps(slot),
                Against::Ground | Against::Piece(..) => true,
            };
            beside && self.softs.sleeps(dabs.soft)
        });
        new.extend(idle.map(|dabs| Dabs { idle: true, ..dabs }));
        new.sort_by_key(Dabs::key);
        self.softs.touching = new;
        self.softs.pressed = pressed;
    }

    fn find_awake(&self, search: &Search, height: Height, found: &mut Found) {
        let awake = |slot: usize| search.soft(slot).filter(|soft| !soft.asleep());
        for slot in 0..search.softs.len() {
            let seen = awake(slot).and_then(|soft| Some((soft, search.view(slot)?)));
            if let Some((soft, view)) = seen {
                let friction = rub(soft.surface, self.ground);
                found.add(slot, Against::Ground, friction, on_height(view, height));
            }
        }
        let asks = |who: Who| matches!(who, Who::Soft(slot) if awake(slot).is_some());
        for (other, slot) in self.mix(search, &asks) {
            let Some(soft) = search.soft(slot) else {
                continue;
            };
            match other {
                Who::Piece(other) => {
                    let Some(piece) = search.piece(other) else {
                        continue;
                    };
                    if !soft.free() && piece.kind != Kind::Free {
                        continue;
                    }
                    let friction = rub(soft.surface, piece.surface);
                    for (part, met) in search.on_piece(slot, other) {
                        found.add(slot, Against::Piece(number(other), part), friction, met);
                    }
                }
                Who::Soft(one) => {
                    let Some(first) = search.soft(one) else {
                        continue;
                    };
                    let friction = rub(first.surface, soft.surface);
                    let met = search.between(one, slot);
                    found.add(slot, Against::Soft(number(one)), friction, met);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Found;
    use crate::{Quat, Shape, Soft, Vec3, World};
    use std::collections::BTreeMap;

    #[test]
    fn one_that_is_awake_looks_at_none_that_sleep_far_from_it() {
        let ball = Soft::stuffed([Shape::Ball { radius: 0.1 }], 0.1);
        let mut world = World::default();
        let place = |i: u8| Vec3::new(f32::from(i), 0.1, 0.0);
        let ids = [0, 1, 2, 3, 4, 5].map(|i| {
            let soft = ball.clone().placed(place(i), Quat::IDENTITY);
            world.add_soft(soft)
        });
        for _ in 0..200 {
            world.step(0.02, &|_| 0.0);
        }
        assert_eq!(world.softs.sleeping(), ids.len());
        assert!(world.soft_mut(ids[3]).is_some());
        world.ready_soft(0.02);
        let search = world.search(0.02, &[]);
        let mut found = Found {
            old: BTreeMap::new(),
            new: Vec::new(),
            dt: 0.02,
        };
        assert!(world.sleepers(&search).is_empty());
        world.find_awake(&search, &|_| 0.0, &mut found);
        let seen = search.views.iter().map(|view| view.get().is_some());
        let seen: Vec<bool> = seen.collect();
        assert_eq!(seen, [false, false, false, true, false, false]);
        assert!(found.new.iter().all(|dabs| dabs.soft == 3));
        assert_eq!(found.new.len(), 1);
    }
}
