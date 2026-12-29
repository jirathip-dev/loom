use super::cross;
use super::drape;
use super::layer;
use super::met::{Met, SPOTS, arrives, beside, grip, on_firm, on_height, on_soft, on_solid};
use super::near::{Reach, Who, near};
use super::press::Pair;
use super::view::{NEAR, View};
use super::{Ahead, Grip, Seam, Soft, Softs, Thing};
use crate::ground::{Height, Over, on_ground};
use crate::meet::{STEPS, Spot, meet};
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
    /// The places that are pushed, of the other soft piece if it is one and of its own.
    #[serde(skip)]
    pub on: [Grip; 2],
    /// From the core of a round hard piece to its outside there, which does not turn as it rolls.
    #[serde(skip)]
    pub roll: Vec3,
    /// Whether it is on a cloth that gives there, which goes in strides.
    #[serde(skip)]
    pub strides: bool,
    /// Which of the two never gives way there, be it awake or asleep: a pose does not take a cloth through that.
    #[serde(skip)]
    pub firm: [bool; 2],
    /// Whether that cloth has a pose, which holds off what meets it for all of a part of a step.
    #[serde(skip)]
    pub led: bool,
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
    /// Whether it needs more care: two bendy things, long as they are, to stay level, and what meets a cloth that is led, to be stopped where the pose has it.
    #[serde(skip)]
    pub care: bool,
    /// Whether all it is between sleeps, so that nothing is asked of it.
    #[serde(skip)]
    pub idle: bool,
}

impl Dabs {
    pub fn key(&self) -> (u32, Against) {
        (self.soft, self.other)
    }
}

/// All that is looked at in one step: how each soft piece may be met is found once, when it is first asked for.
pub struct Search<'a> {
    pieces: &'a [Option<Piece>],
    softs: &'a [Option<Soft>],
    views: Vec<OnceCell<View<'a>>>,
    sides: BTreeMap<(u32, Against, [u32; 2]), Vec3>,
    sewn: BTreeSet<[Thing; 2]>,
    seams: &'a [Option<Seam>],
    ahead: Ahead,
}

impl<'a> Search<'a> {
    fn soft(&self, slot: usize) -> Option<&'a Soft> {
        self.softs.get(slot)?.as_ref()
    }

    fn piece(&self, slot: usize) -> Option<&Piece> {
        self.pieces.get(slot)?.as_ref()
    }

    fn view(&self, slot: usize) -> Option<&View<'a>> {
        let soft = self.soft(slot)?;
        let view = self.views.get(slot)?;
        Some(view.get_or_init(|| View::of(soft, &self.ahead(slot))))
    }

    fn ahead(&self, slot: usize) -> Ahead {
        let drapes = self.drapes(Who::Soft(slot));
        let seams = self.seams.iter().flatten().filter(|_| drapes);
        let all = (self.pieces, self.softs);
        Ahead {
            sewn: seams
                .filter_map(|seam| seam.takes(slot, all, &self.ahead))
                .collect(),
            ..self.ahead.clone()
        }
    }

    pub fn bounds(&self, who: Who) -> Option<[Vec3; 2]> {
        match who {
            Who::Piece(slot) => {
                let piece = self.piece(slot)?;
                let reach = Vec3::splat(piece.reach + NEAR);
                let reach = reach + piece.velocity.abs() * (self.ahead.dt * STEPS);
                Some([piece.at - reach, piece.at + reach])
            }
            Who::Soft(slot) => {
                let lies = self.soft(slot)?.lies;
                lies.or_else(|| Some(self.view(slot)?.bounds))
            }
        }
    }

    /// How many soft pieces were looked at closely so far.
    #[cfg(test)]
    pub fn seen(&self) -> usize {
        self.views
            .iter()
            .filter(|view| view.get().is_some())
            .count()
    }

    fn drapes(&self, who: Who) -> bool {
        let Who::Soft(slot) = who else {
            return false;
        };
        self.soft(slot).is_some_and(|soft| soft.web().is_some())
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
                piece.velocity_at(at) * self.ahead.dt
            }
        };
        let solids = (0_u32..).zip(piece.solids());
        let met = |(part, solid)| {
            let key = (number(soft), Against::Piece(number(slot), part));
            let side = |bead| self.sides.get(&(key.0, key.1, [bead, 0])).copied();
            (part, on_solid(view, &solid, &moves, &side))
        };
        solids.map(met).collect()
    }

    fn between(&self, one: usize, other: usize) -> Vec<Met> {
        let Some((first, second)) = self.view(one).zip(self.view(other)) else {
            return Vec::new();
        };
        let key = (number(other), Against::Soft(number(one)));
        let known = |bead, over| self.sides.get(&(key.0, key.1, [bead, over])).copied();
        match (&first.sheet, &second.sheet) {
            (Some(_), Some(own)) if one == other => layer::on_itself((second, own)),
            (Some(beside), Some(own)) => cross::on_cloth((first, beside), (second, own), &known),
            (None, Some(own)) => {
                let side = |[bead, _]: [u32; 2], [over, _]: [u32; 2]| known(bead, over);
                drape::on_soft((second, own), first, &side)
            }
            (Some(own), None) => {
                let side = |[bead, _]: [u32; 2], [over, _]: [u32; 2]| {
                    known(over, bead).map(|side: Vec3| -side)
                };
                let met = drape::on_soft((first, own), second, &side).into_iter();
                met.map(Met::turned).collect()
            }
            (None, None) => on_soft(first, second, &|bead, over| beside(bead, over, &known)),
        }
    }

    fn close(&self, (soft, other): &Pair, height: Height) -> bool {
        let Some(view) = self.view(index(*soft)) else {
            return false;
        };
        let hair = |spots: Vec<Spot>| spots.iter().any(|spot| spot.gap <= NEAR);
        match other {
            None => view.outline().any(|(_, ball)| {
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
                    let near = view.near(&solid);
                    near.map(|ball| meet(&solid, &ball.placed(), NEAR, Vec3::ZERO))
                        .any(hair)
                        || view.covers(solid.points().into_iter())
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

fn sides(softs: &Softs, touching: &[Dabs]) -> BTreeMap<(u32, Against, [u32; 2]), Vec3> {
    let hard = |dabs: &&Dabs| dabs.other != Against::Ground && !softs.sleeps(dabs.soft);
    let each = touching.iter().filter(hard).flat_map(|dabs| {
        let own = dabs.each.iter();
        own.map(|dab| {
            let beside = [dab.bead, dab.over / SPOTS];
            ((dabs.soft, dabs.other, beside), dab.normal)
        })
    });
    each.collect()
}

fn rub(one: Surface, other: Surface) -> f32 {
    (one.friction * other.friction).sqrt()
}

fn clear(on: &[Grip; 2], sewn: &[Vec<u32>; 2]) -> bool {
    on.iter().zip(sewn).all(|(grip, sewn)| {
        let borne = grip.on.nodes.iter().zip(grip.on.shares);
        let mut borne = borne.filter(|(_, share)| *share > 0.0);
        sewn.is_empty() || !borne.any(|(node, _)| sewn.contains(node))
    })
}

type Grasp<'a> = &'a dyn Fn(&Met) -> Option<[Grip; 2]>;

struct Found {
    old: BTreeMap<(u32, Against), Dabs>,
    new: Vec<Dabs>,
    dt: f32,
}

impl Found {
    fn add(&mut self, (soft, other): (usize, Against), friction: f32, met: Vec<Met>, grasp: Grasp) {
        let soft = number(soft);
        let old = self.old.remove(&(soft, other));
        let met = met.into_iter();
        let met = met.filter_map(|met| grasp(&met).map(|on| (met, on)));
        let met: Vec<(Met, [Grip; 2])> = met.collect();
        if met.is_empty() {
            return;
        }
        let old = old.map_or(Vec::new(), |old| old.each);
        let coming = met.iter().filter(|(met, _)| arrives(met));
        let coming = coming.map(|(met, _)| -met.by.dot(met.spot.normal) / self.dt);
        let coming = coming.fold(0.0, f32::max);
        let dab = |(met, on): (Met, [Grip; 2])| {
            let Met {
                bead, over, spot, ..
            } = met;
            let same = |dab: &&Dab| dab.bead == bead && dab.over == over;
            let before = old.iter().find(same);
            Dab {
                bead,
                over,
                ends: spot.ends(),
                normal: spot.normal,
                gap: spot.gap,
                loads: before.map_or([Load::default(); 3], |dab| dab.loads),
                on,
                roll: spot.rolls[0],
                strides: false,
                firm: [false; 2],
                led: false,
                live: Live::default(),
            }
        };
        self.new.push(Dabs {
            soft,
            other,
            friction,
            each: met.into_iter().map(dab).collect(),
            coming,
            care: false,
            idle: false,
        });
    }
}

impl World {
    pub(super) fn search(&self, dt: f32, old: &[Dabs]) -> Search<'_> {
        Search {
            pieces: &self.pieces,
            softs: &self.softs.each,
            views: self.softs.each.iter().map(|_| OnceCell::new()).collect(),
            sides: sides(&self.softs, old),
            sewn: sewn(&self.softs),
            seams: &self.softs.seams,
            ahead: Ahead {
                dt,
                parts: self.substeps.max(1),
                gravity: self.gravity,
                sewn: Vec::new(),
            },
        }
    }

    pub(super) fn mix(
        &self,
        search: &Search,
        asks: &dyn Fn(Who) -> bool,
        bounds: &dyn Fn(Who) -> Option<[Vec3; 2]>,
    ) -> Vec<(Who, usize)> {
        let pieces = (0..search.pieces.len()).map(Who::Piece);
        let each = pieces.chain((0..search.softs.len()).map(Who::Soft));
        let reach = |who: Who| {
            Some(Reach {
                who,
                bounds: bounds(who)?,
                asks: asks(who),
                rough: matches!(who, Who::Soft(slot) if search.soft(slot)?.rough),
            })
        };
        let mut pairs = near(each.filter_map(reach).collect());
        let name = |who: Who| match who {
            Who::Piece(slot) => self.name(number(slot)).map(Thing::Piece),
            Who::Soft(slot) => self.softs.name(slot).map(Thing::Soft),
        };
        pairs.retain(|(other, soft)| {
            let pair = name(*other).zip(name(Who::Soft(*soft)));
            let drapes = search.drapes(Who::Soft(*soft)) || search.drapes(*other);
            pair.is_some_and(|(other, soft)| drapes || !search.sewn.contains(&[other, soft]))
        });
        pairs
    }

    fn sleepers(&self, search: &Search) -> BTreeSet<u32> {
        let mut groups = BTreeSet::new();
        let bounds = |who: Who| search.bounds(who);
        for (other, soft) in self.mix(search, &|who| search.state(who).0, &bounds) {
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
        Self::find_own(&search, &mut found);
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

    fn stitches(&self, slot: usize, other: Who) -> [Vec<u32>; 2] {
        let name = |who: Who| match who {
            Who::Piece(slot) => self.name(number(slot)).map(Thing::Piece),
            Who::Soft(slot) => self.softs.name(slot).map(Thing::Soft),
        };
        let pair = [other, Who::Soft(slot)];
        let things = pair.map(name);
        let seams = self.softs.seams.iter().flatten();
        let seams = seams.filter(|seam| {
            let own = seam.things().map(Some);
            own == things || own == [things[1], things[0]]
        });
        let seams: Vec<&Seam> = seams.collect();
        pair.map(|who| {
            let Who::Soft(slot) = who else {
                return Vec::new();
            };
            let cloth = self.softs.each.get(slot).and_then(Option::as_ref);
            let cloth = cloth.is_some_and(|soft| soft.web().is_some());
            let own = seams.iter().filter(|_| cloth);
            own.flat_map(|seam| seam.nodes(slot)).collect()
        })
    }

    fn find_awake(&self, search: &Search, height: Height, found: &mut Found) {
        let awake = |slot: usize| search.soft(slot).filter(|soft| !soft.asleep());
        for slot in 0..search.softs.len() {
            let seen = awake(slot).and_then(|soft| Some((soft, search.view(slot)?)));
            if let Some((soft, view)) = seen {
                let friction = rub(soft.surface, self.ground);
                let grasp = |met: &Met| on_firm(soft, met, true);
                let met = on_height(view, height);
                found.add((slot, Against::Ground), friction, met, &grasp);
            }
        }
        let asks = |who: Who| matches!(who, Who::Soft(slot) if awake(slot).is_some());
        for (other, slot) in self.mix(search, &asks, &|who| search.bounds(who)) {
            let Some(soft) = search.soft(slot) else {
                continue;
            };
            match other {
                Who::Piece(other) => {
                    let Some(piece) = search.piece(other) else {
                        continue;
                    };
                    let drapes = soft.web().is_some();
                    if !soft.free() && piece.kind != Kind::Free && !drapes {
                        continue;
                    }
                    let friction = rub(soft.surface, piece.surface);
                    let firm = piece.kind != Kind::Free;
                    let sewn = self.stitches(slot, Who::Piece(other));
                    let grasp = |met: &Met| on_firm(soft, met, firm).filter(|on| clear(on, &sewn));
                    for (part, met) in search.on_piece(slot, other) {
                        let other = Against::Piece(number(other), part);
                        found.add((slot, other), friction, met, &grasp);
                    }
                }
                Who::Soft(one) => {
                    let Some(first) = search.soft(one) else {
                        continue;
                    };
                    let friction = rub(first.surface, soft.surface);
                    let met = search.between(one, slot);
                    let sewn = self.stitches(slot, Who::Soft(one));
                    let grasp = |met: &Met| {
                        let [at, own] = met.spot.ends();
                        let out = met.spot.normal;
                        let at = grip(first, met.beside, (at, out), false)?;
                        let own = grip(soft, met.bead, (own, -out), false)?;
                        Some([at, own]).filter(|on| clear(on, &sewn))
                    };
                    found.add((slot, Against::Soft(number(one))), friction, met, &grasp);
                }
            }
        }
    }

    fn find_own(search: &Search, found: &mut Found) {
        for slot in 0..search.softs.len() {
            let own = search
                .soft(slot)
                .filter(|soft| !soft.asleep() && soft.web().is_some() && !soft.rough);
            if let Some(soft) = own {
                let friction = soft.surface.friction;
                let grasp = |met: &Met| {
                    let [at, own] = met.spot.ends();
                    let at = soft.cloth_grasp(met.beside, at)?.0;
                    Some([at.into(), soft.cloth_grasp(met.bead, own)?.0.into()])
                };
                let met = search.between(slot, slot);
                found.add((slot, Against::Soft(number(slot))), friction, met, &grasp);
            }
        }
        let bends = |slot: u32| {
            let soft = search.soft(index(slot));
            soft.is_some_and(|soft| soft.row().is_some())
        };
        let stays = |slot: u32| {
            let piece = search.piece(index(slot));
            piece.is_some_and(|piece| piece.kind != Kind::Free)
        };
        let pinned = |slot: u32, own: &Grip| {
            let web = search.soft(index(slot)).and_then(Soft::web);
            web.is_some_and(|web| web.bears(&own.on))
        };
        for dabs in &mut found.new {
            dabs.care = matches!(dabs.other, Against::Soft(one) if bends(one) && bends(dabs.soft));
            for dab in &mut dabs.each {
                let other = match dabs.other {
                    Against::Ground => true,
                    Against::Piece(slot, _) => stays(slot),
                    Against::Soft(slot) => pinned(slot, &dab.on[0]),
                };
                dab.firm = [other, pinned(dabs.soft, &dab.on[1])];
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
