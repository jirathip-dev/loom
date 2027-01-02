use crate::find::{Seen, near};
use crate::joint::Joint;
use crate::puts::{self, Places};
use crate::ray::{Strike, cast};
use crate::shape::{at_most, finite_or, unit};
use crate::sleep;
use crate::soft::{Softs, Thing};
use crate::solve::{Step, Touching, run};
use crate::turn::Turn;
use crate::water::Pool;
use crate::{Kind, Piece, PieceId, Soft, Surface};
use glam::{Quat, Vec2, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::sync::Arc;

pub const LONGEST: f32 = 0.05;
pub const SHORTEST: f32 = 1e-6;
const HEAVIEST: f32 = 1e6;
const LOUD: f32 = 0.4;
const ROUNDING: f32 = 1e-6;
const GROUND: u32 = u32::MAX;
/// The name of what is no piece: the ground, to a car that stands on it.
pub const NOTHING: PieceId = PieceId {
    slot: GROUND,
    born: 0,
};

/// Two pieces, or a piece and the ground, that met this step: where, how fast they came together and the hardest push.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Knock {
    pub piece: PieceId,
    pub other: Option<PieceId>,
    pub at: Vec3,
    pub speed: f32,
    pub impulse: f32,
}

/// Every piece and what they touch. It moves only when stepped, and the same calls give the same bits.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct World {
    pub gravity: Vec3,
    /// How the ground feels to every piece on it.
    pub ground: Surface,
    /// How many parts a step is solved in: 4 holds a stack, more holds a taller one.
    pub substeps: u8,
    pub(crate) pieces: Vec<Option<Piece>>,
    born: Vec<u32>,
    pub(crate) joints: Vec<Option<Joint>>,
    pub(crate) joined: Vec<u32>,
    pub(crate) touching: Vec<Touching>,
    pub(crate) leaning: Vec<[PieceId; 2]>,
    felt: (Vec3, Surface),
    #[serde(default)]
    pub(crate) softs: Softs,
    #[serde(default)]
    pub(crate) bedded: Vec<(Thing, f32)>,
    #[serde(default)]
    pub(crate) came: Places,
    #[serde(default)]
    pub(crate) lent: Places,
    #[serde(default)]
    pub(crate) puts: u32,
    #[serde(skip)]
    pub(crate) knocks: Vec<Knock>,
    #[serde(skip)]
    pools: Vec<Arc<Pool>>,
}

impl Default for World {
    fn default() -> Self {
        Self {
            gravity: Vec3::new(0.0, -9.81, 0.0),
            ground: Surface::default(),
            substeps: 4,
            pieces: Vec::new(),
            born: Vec::new(),
            joints: Vec::new(),
            joined: Vec::new(),
            touching: Vec::new(),
            leaning: Vec::new(),
            felt: (Vec3::ZERO, Surface::default()),
            softs: Softs::default(),
            bedded: Vec::new(),
            came: Places::default(),
            lent: Places::default(),
            puts: 0,
            knocks: Vec::new(),
            pools: Vec::new(),
        }
    }
}

pub fn index(slot: u32) -> usize {
    usize::try_from(slot).unwrap_or(usize::MAX)
}

pub fn number(slot: usize) -> u32 {
    u32::try_from(slot).unwrap_or(GROUND)
}

impl World {
    pub(crate) fn floods(&mut self, mut pool: Pool) -> Arc<Pool> {
        let gap = (0..).zip(&self.pools).position(|(at, own)| own.name != at);
        let at = gap.unwrap_or(self.pools.len());
        pool.name = number(at);
        let pool = Arc::new(pool);
        self.pools.insert(at, Arc::clone(&pool));
        pool
    }

    pub(crate) fn drains(&mut self, pool: &Arc<Pool>) {
        self.pools.retain(|own| !Arc::ptr_eq(own, pool));
    }

    pub(crate) fn pools(&self) -> Vec<Arc<Pool>> {
        self.pools.clone()
    }

    /// Adds a piece, awake, and gives its name.
    pub fn add(&mut self, mut piece: Piece) -> PieceId {
        piece.sane();
        let empty = self.pieces.iter().position(Option::is_none);
        let slot = empty.unwrap_or(self.pieces.len());
        if let Some(own) = self.pieces.get_mut(slot) {
            *own = Some(piece);
        } else {
            self.pieces.push(Some(piece));
            self.born.push(0);
        }
        let id = PieceId {
            slot: number(slot),
            born: self.born.get(slot).copied().unwrap_or(0),
        };
        self.number(&BTreeSet::from([id.into()]));
        id
    }

    /// Takes a piece out, waking what leant on it.
    pub fn remove(&mut self, id: PieceId) -> Option<Piece> {
        self.piece(id)?;
        self.wake(id);
        let slot = index(id.slot);
        self.leaves(id);
        self.drop_joints_of(id);
        self.forget_soft_touch(id);
        self.leaning.retain(|pair| !pair.contains(&id));
        let gone = self.pieces.get_mut(slot).and_then(Option::take);
        if let Some(born) = self.born.get_mut(slot) {
            *born = born.wrapping_add(1);
        }
        gone
    }

    #[must_use]
    pub fn piece(&self, id: PieceId) -> Option<&Piece> {
        let slot = index(id.slot);
        (self.born.get(slot) == Some(&id.born)).then_some(())?;
        self.pieces.get(slot)?.as_ref()
    }

    /// The piece to change, awake from now on.
    pub fn piece_mut(&mut self, id: PieceId) -> Option<&mut Piece> {
        self.lend(id.into());
        self.woken(id)
    }

    fn woken(&mut self, id: PieceId) -> Option<&mut Piece> {
        self.wake(id);
        self.own(id)
    }

    /// Every piece, in the order of their names.
    pub fn pieces(&self) -> impl Iterator<Item = (PieceId, &Piece)> {
        let each = self.pieces.iter().zip(&self.born).enumerate();
        each.filter_map(|(slot, (piece, born))| {
            let slot = number(slot);
            Some((PieceId { slot, born: *born }, piece.as_ref()?))
        })
    }

    /// Pushes a free piece at a point of the world, in newton seconds, at once.
    pub fn push(&mut self, id: PieceId, impulse: Vec3, at: Vec3) {
        if !impulse.is_finite() || !at.is_finite() {
            return;
        }
        if let Some(piece) = self.woken(id) {
            piece.push(impulse, at);
        }
    }

    /// Presses on a free piece at a point of the world all through the next step, in newtons: wind, a rocket, water under a boat. A step too short to move anything drops it too.
    pub fn press(&mut self, id: PieceId, force: Vec3, at: Vec3) {
        self.lean(id, force, at);
        self.stir(id);
    }

    pub(crate) fn stir(&mut self, id: PieceId) {
        if let Some(piece) = self.woken(id) {
            piece.still = 0.0;
        }
    }

    pub(crate) fn own(&mut self, id: PieceId) -> Option<&mut Piece> {
        self.piece(id)?;
        self.pieces.get_mut(index(id.slot))?.as_mut()
    }

    pub(crate) fn lean(&mut self, id: PieceId, force: Vec3, at: Vec3) {
        if !force.is_finite() || !at.is_finite() {
            return;
        }
        self.number_new(id.into());
        if let Some(piece) = self.woken(id) {
            piece.lean(force, at);
        }
    }

    /// Puts a piece somewhere else at once, pushing nothing on the way; what sleeps there wakes. It goes on as fast as it went, and nothing presses it there that did before.
    pub fn put(&mut self, id: PieceId, at: Vec3, turn: Quat) {
        if let Some(piece) = self.woken(id) {
            piece.put(at, turn);
            if piece.puts == puts::NONE {
                self.number(&BTreeSet::from([id.into()]));
            }
        }
    }

    /// Sets a moved piece going so that a step of `dt`, held to a twentieth as in `step`, brings it to `at` and `turn`, pushing what is in the way.
    pub fn carry(&mut self, id: PieceId, at: Vec3, turn: Quat, dt: f32) {
        let Some(piece) = self.woken(id) else {
            return;
        };
        let Some(turn) = unit(turn).filter(|_| at.is_finite()) else {
            return;
        };
        if piece.kind != Kind::Moved || dt.is_nan() || dt < SHORTEST {
            return;
        }
        let dt = dt.min(LONGEST);
        let to = at + turn.turns(piece.middle);
        let off = to - piece.at;
        let there = off.length() <= ROUNDING * to.length().max(1.0);
        piece.velocity = if there { Vec3::ZERO } else { off / dt };
        let by = turn * piece.turn.inverse();
        let by = if by.w < 0.0 { -by } else { by };
        let by = by.to_scaled_axis();
        let there = by.length() <= ROUNDING;
        piece.spin = if there { Vec3::ZERO } else { by / dt };
    }

    /// Wakes a piece and all that fell asleep with it.
    pub fn wake(&mut self, id: PieceId) {
        let group = self.piece(id).and_then(|piece| piece.asleep);
        if let Some(group) = group {
            self.rouse_group(group);
        }
    }

    /// Wakes all within `reach` of `at`, as when the ground there has changed.
    pub fn wake_near(&mut self, at: Vec3, reach: f32) {
        let near = |piece: &&Piece| piece.at.distance(at) <= reach + piece.reach;
        let groups = self.pieces.iter().flatten().filter(near);
        let mut groups: Vec<u32> = groups.filter_map(|piece| piece.asleep).collect();
        let softs = self.softs.each.iter().flatten();
        let softs = softs.filter(|soft| soft.near(at, reach));
        groups.extend(softs.filter_map(|soft| soft.asleep));
        for group in groups {
            self.rouse_group(group);
        }
    }

    pub(crate) fn leaves(&mut self, id: PieceId) {
        self.wake_beside(id.slot);
        self.touching
            .retain(|touch| touch.key[0] != id.slot && touch.key[2] != id.slot);
    }

    fn wake_beside(&mut self, slot: u32) {
        if let Some(id) = self.name(slot) {
            self.rouse_beside(Thing::Piece(id));
        }
        let touched = self
            .touching
            .iter()
            .map(|touch| [touch.key[0], touch.key[2]]);
        let joined = self.joints.iter().flatten().map(Joint::pieces);
        let held = joined.chain(self.leaning.iter().copied());
        let pairs = touched.chain(held.map(|pair| pair.map(|id| id.slot)));
        let beside: Vec<u32> = pairs
            .filter_map(|[a, b]| match slot {
                own if own == a => Some(b),
                own if own == b => Some(a),
                _ => None,
            })
            .collect();
        for other in beside {
            let piece = self.pieces.get(index(other)).and_then(Option::as_ref);
            if let Some(group) = piece.and_then(|piece| piece.asleep) {
                self.rouse_group(group);
            }
        }
    }

    /// Moves the world on by `dt` seconds, at most a twentieth and not at all for less than a millionth, over ground as high as `ground` says; where it is not finite there is none.
    pub fn step(&mut self, dt: f32, ground: &dyn Fn(Vec2) -> f32) {
        let dt = finite_or(dt, 0.0).clamp(0.0, LONGEST);
        self.knocks.clear();
        self.softs.tears.clear();
        self.number_all();
        self.match_lips();
        self.sane();
        self.unburden();
        if dt < SHORTEST {
            self.let_go();
            return;
        }
        self.pools.clear();
        self.came = self.comes();
        let stood = self.stood();
        for piece in self.pieces.iter_mut().flatten() {
            piece.turned = Vec3::ZERO;
        }
        if let Some(sweep) = self.sweep(dt) {
            self.go_along(&sweep, dt, ground);
        } else {
            self.advance((dt, Some(dt)), ground);
        }
        for piece in self.pieces.iter_mut().flatten() {
            piece.turned /= dt;
        }
        self.open_tears(dt);
        self.unbear_softs();
        self.bedded.clear();
        for (id, at, turn) in stood {
            if let Some(own) = self.own(id).filter(|own| own.asleep()) {
                (own.at, own.turn) = (at, turn);
            }
        }
    }

    fn stood(&self) -> Vec<(PieceId, Vec3, Quat)> {
        let bedded = self.bedded.iter().filter_map(|(on, _)| match on {
            Thing::Piece(id) => Some((*id, self.piece(*id)?)),
            Thing::Soft(_) => None,
        });
        let bedded = bedded.filter(|(_, own)| !own.asleep());
        bedded.map(|(id, own)| (id, own.at, own.turn)).collect()
    }

    fn comes(&self) -> Places {
        let pieces = self.pieces().filter(|(_, own)| own.put);
        let softs = self.softs().filter(|(_, own)| own.put);
        Places {
            pieces: pieces
                .map(|(id, own)| (id, own.puts, own.at, own.turn))
                .collect(),
            softs: softs
                .map(|(id, own)| (id, own.puts, own.at.clone()))
                .collect(),
        }
    }

    pub(crate) fn advance(
        &mut self,
        (dt, whole): (f32, Option<f32>),
        ground: &dyn Fn(Vec2) -> f32,
    ) {
        self.rouse_joined();
        self.rouse_leaning();
        self.ready_soft(dt);
        let (seen, pairs) = self.roused(dt);
        self.touch(&seen, &pairs, (ground, dt));
        self.meet_soft(ground, dt);
        let count = self.substeps.max(1);
        let step = Step {
            h: dt / f32::from(count),
            count,
            gravity: self.gravity,
        };
        let (mut touching, idle): (Vec<_>, Vec<_>) = self
            .touching
            .drain(..)
            .partition(|touch| awake(&self.pieces, touch.pair()));
        let held = (self.joints.as_mut_slice(), &mut self.softs);
        run(&mut self.pieces, &mut touching, held, &step);
        if let Some(whole) = whole {
            self.snap(whole);
        }
        self.feel(dt);
        self.knocks = self.heard(&touching);
        for touch in &mut touching {
            touch.heard |= touch.hardest().is_some();
        }
        let touched = touching
            .iter()
            .map(|touch| (touch.pair(), touch.hardest().is_some()));
        let joints = self.joints.iter().flatten();
        let held = joints.map(|joint| (joint.pair(), joint.borne > 0.0));
        let leant = self
            .leaning
            .iter()
            .map(|pair| (pair.map(|id| index(id.slot)), true));
        let driving = self.joints.iter().flatten().filter(|joint| joint.drives());
        let busy: BTreeSet<usize> = driving.flat_map(Joint::pair).collect();
        let pairs = touched.chain(held).chain(leant).chain(self.soft_pairs());
        let floats = self.gravity == Vec3::ZERO;
        let all = (self.pieces.as_mut_slice(), self.softs.each.as_mut_slice());
        sleep::settle(all, pairs, (&busy, floats), dt);
        for piece in self.pieces.iter_mut().flatten() {
            piece.put = false;
        }
        for soft in self.softs.each.iter_mut().flatten() {
            soft.put = false;
        }
        self.forget_leaning();
        touching.extend(idle);
        touching.sort_by_key(|touch| touch.key);
        self.touching = touching;
    }

    fn roused(&mut self, dt: f32) -> (Vec<Seen>, Vec<(usize, usize)>) {
        loop {
            self.rouse_soft(dt);
            let seen = self.seen(dt);
            let pairs = near(&seen, &self.apart());
            let slept = self.softs.sleeping();
            self.rouse(&seen, &pairs, dt);
            if self.softs.sleeping() == slept {
                return (seen, pairs);
            }
        }
    }

    fn let_go(&mut self) {
        for piece in self.pieces.iter_mut().flatten() {
            piece.let_go();
        }
        self.let_go_soft();
        self.forget_leaning();
    }

    fn sane(&mut self) {
        self.gravity = self.pull();
        self.ground = self.ground.sound();
        let mut changed = Vec::new();
        for (slot, piece) in self.pieces.iter_mut().enumerate() {
            let Some(piece) = piece.as_mut() else {
                continue;
            };
            piece.sane();
            if std::mem::replace(&mut piece.felt, piece.surface) != piece.surface {
                changed.push(number(slot));
            }
        }
        for slot in changed {
            self.wake_beside(slot);
        }
        self.softs.each.iter_mut().flatten().for_each(Soft::sane);
        let feels = (self.gravity, self.ground);
        if self.felt != feels {
            self.felt = feels;
            self.pieces.iter_mut().flatten().for_each(Piece::wake);
            self.softs.each.iter_mut().flatten().for_each(Soft::wake);
        }
    }

    pub(crate) fn pull(&self) -> Vec3 {
        at_most(self.gravity, HEAVIEST)
    }

    pub(crate) fn rouse_pair(&mut self, pair: [usize; 2]) {
        let [one, other] = pair.map(|slot| {
            let piece = self.at(slot);
            piece.map(|piece| (piece.stirs(), piece.asleep))
        });
        let group = match (one, other) {
            (Some((true, _)), Some((_, group))) | (Some((_, group)), Some((true, _))) => group,
            _ => None,
        };
        if let Some(group) = group {
            self.rouse_group(group);
        }
    }

    pub(crate) fn name(&self, slot: u32) -> Option<PieceId> {
        let born = self.born.get(index(slot)).copied();
        born.map(|born| PieceId { slot, born })
    }

    fn heard(&self, touching: &[Touching]) -> Vec<Knock> {
        let new = touching.iter().filter(|touch| !touch.heard);
        new.filter_map(|touch| {
            let (at, speed, impulse) = touch.hardest()?;
            let knock = Knock {
                piece: self.name(touch.key[0])?,
                other: self.name(touch.key[2]),
                at,
                speed,
                impulse,
            };
            (speed > LOUD).then_some(knock)
        })
        .collect()
    }

    /// What met in the last step that had not touched before it, for sounds and damage.
    #[must_use]
    pub fn knocks(&self) -> &[Knock] {
        &self.knocks
    }

    /// The nearest piece a ray from `from` along `way` meets within `reach`, leaving out `but`. None if `reach` is negative or a number is no good.
    #[must_use]
    pub fn ray(&self, from: Vec3, way: Vec3, reach: f32, but: Option<PieceId>) -> Option<Strike> {
        self.nearest(from, way, reach, &|id, _| Some(id) != but)
    }

    pub(crate) fn nearest(
        &self,
        from: Vec3,
        way: Vec3,
        reach: f32,
        counts: &dyn Fn(PieceId, &Piece) -> bool,
    ) -> Option<Strike> {
        let way = way.try_normalize()?;
        if reach.is_nan() || reach < 0.0 || !from.is_finite() {
            return None;
        }
        let mut best: Option<Strike> = None;
        for (id, piece) in self.pieces().filter(|(id, piece)| counts(*id, piece)) {
            let off = piece.at - from;
            let along = off.dot(way).clamp(0.0, reach);
            if (off - way * along).length() > piece.reach {
                continue;
            }
            for solid in piece.solids() {
                let Some((far, normal)) = cast(&solid, from, way) else {
                    continue;
                };
                if far <= reach && best.is_none_or(|strike| far < strike.far) {
                    best = Some(Strike {
                        piece: id,
                        at: from + way * far,
                        normal,
                        far,
                    });
                }
            }
        }
        best
    }

    pub(crate) fn at(&self, slot: usize) -> Option<&Piece> {
        self.pieces.get(slot).and_then(Option::as_ref)
    }

    pub(crate) fn fresh(&self, key: [u32; 4], slots: [usize; 2], parts: [usize; 2]) -> Touching {
        let pieces = slots.map(|slot| self.at(slot));
        let surfaces = pieces.map(|piece| piece.map_or(self.ground, |piece| piece.surface));
        let radius = |(piece, part): (Option<&Piece>, usize)| {
            let part = piece
                .filter(|piece| piece.kind == Kind::Free)?
                .parts
                .get(part)?;
            Some(part.shape.rolls_on())
        };
        let rounds = pieces.into_iter().zip(parts).filter_map(radius);
        Touching::new(key, surfaces, rounds.fold(0.0, f32::max))
    }
}

pub fn awake(pieces: &[Option<Piece>], pair: [usize; 2]) -> bool {
    pair.iter().any(|slot| {
        let piece = pieces.get(*slot).and_then(Option::as_ref);
        piece.is_some_and(|piece| piece.kind == Kind::Free && !piece.asleep())
    })
}
