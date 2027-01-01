use super::{Soft, pick};
use crate::World;
use crate::meet::nearest_two;
use crate::soft::tile::mixed;
use crate::soft::{SoftId, nearest, shares};
use glam::Vec3;
use std::collections::{BTreeMap, BTreeSet};

type Key = [u32; 3];

fn key(at: Vec3) -> Key {
    at.to_array().map(f32::to_bits)
}

fn sides([a, b, c]: [Vec3; 3]) -> [(Vec3, Vec3); 3] {
    [(a, b), (b, c), (c, a)]
}

fn pierces((from, to): (Vec3, Vec3), face: [Vec3; 3]) -> bool {
    let [a, b, c] = face;
    let out = (b - a).cross(c - a);
    let [own, next] = [from, to].map(|at| (at - a).dot(out));
    let along = own / (own - next);
    let within = |at: Vec3| shares(face, at).iter().all(|share| *share >= 0.0);
    (0.0..=1.0).contains(&along) && within(from.lerp(to, along))
}

fn near(one: [Vec3; 3], other: [Vec3; 3], off: f32) -> bool {
    let on = |face: [Vec3; 3], at: Vec3| mixed(face, nearest(face, at)).distance(at) <= off;
    let beside = |own: (Vec3, Vec3), next: (Vec3, Vec3)| {
        let (here, there) = nearest_two(own, next);
        here.distance(there) <= off
    };
    let (own, next) = (sides(one), sides(other));
    one.iter().any(|at| on(other, *at))
        || other.iter().any(|at| on(one, *at))
        || own
            .iter()
            .any(|own| next.iter().any(|next| beside(*own, *next)))
        || own.iter().any(|side| pierces(*side, other))
        || next.iter().any(|side| pierces(*side, one))
}

#[derive(Clone, Copy)]
struct Lip {
    of: usize,
    node: u32,
    lay: bool,
}

struct Torn<'a> {
    id: SoftId,
    soft: &'a Soft,
    kin: Option<u32>,
    came: bool,
    radius: f32,
}

impl<'a> Torn<'a> {
    fn of((id, soft): (SoftId, &'a Soft)) -> Option<Self> {
        let own = soft.tearing.as_ref()?;
        let radius = soft.web()?.radius;
        (!own.lips.is_empty()).then_some(Self {
            id,
            soft,
            kin: own.kin,
            came: own.kin.is_none(),
            radius,
        })
    }

    fn lips(&self, of: usize) -> Vec<(Key, Lip)> {
        let Some(own) = &self.soft.tearing else {
            return Vec::new();
        };
        let keys = |all: &[Vec3]| all.iter().map(|at| key(*at)).collect::<BTreeSet<Key>>();
        let (lips, lying) = (keys(&own.lips), keys(&own.lying));
        let nodes = (0..).zip(&self.soft.rest);
        let nodes = nodes.filter(|(_, at)| lips.contains(&key(**at)));
        let each = nodes.map(|(node, at)| {
            let lay = lying.contains(&key(*at));
            (key(*at), Lip { of, node, lay })
        });
        each.collect()
    }

    fn at(&self, node: u32) -> Vec3 {
        pick(&self.soft.at, node)
    }

    fn round(&self, node: u32) -> Vec<[Vec3; 3]> {
        let all = self.soft.faces().iter();
        let all = all.filter(|face| face.contains(&node));
        all.map(|face| face.map(|node| self.at(node))).collect()
    }
}

struct Twins<'a, 'b> {
    lips: [Lip; 2],
    of: [&'b Torn<'a>; 2],
}

impl Twins<'_, '_> {
    fn off(&self) -> f32 {
        self.of.iter().map(|own| own.radius).sum()
    }

    fn are_there(&self) -> bool {
        let ([own, next], [one, other]) = (self.of, self.lips);
        own.at(one.node).distance(next.at(other.node)) <= self.off()
    }

    fn touch(&self) -> bool {
        let ([own, next], [one, other]) = (self.of, self.lips);
        let (own, next) = (own.round(one.node), next.round(other.node));
        let mut own = own.iter();
        own.any(|own| next.iter().any(|next| near(*own, *next, self.off())))
    }

    fn lie(&self) -> bool {
        let [one, other] = self.of;
        if one.kin != other.kin {
            return false;
        }
        let lay = self.lips.iter().all(|lip| lip.lay);
        let came = self.of.iter().any(|own| own.came);
        ((lay || came) && self.are_there()) || (lay && self.touch())
    }
}

struct All<'a> {
    torn: Vec<Torn<'a>>,
    pairs: Vec<(Key, [Lip; 2])>,
}

impl<'a> All<'a> {
    fn of(softs: impl Iterator<Item = (SoftId, &'a Soft)>) -> Self {
        let torn: Vec<Torn> = softs.filter_map(Torn::of).collect();
        let mut at: BTreeMap<Key, Vec<Lip>> = BTreeMap::new();
        let lips = torn.iter().enumerate();
        for (key, lip) in lips.flat_map(|(of, own)| own.lips(of)) {
            at.entry(key).or_default().push(lip);
        }
        let mut pairs = Vec::new();
        for (key, lips) in at {
            for (at, one) in lips.iter().enumerate() {
                let after = lips.iter().skip(at + 1);
                pairs.extend(after.map(|other| (key, [*one, *other])));
            }
        }
        Self { torn, pairs }
    }

    fn twins(&self) -> impl Iterator<Item = (Key, Twins<'a, '_>)> {
        let pairs = self.pairs.iter();
        pairs.filter_map(|(key, lips)| {
            let [one, other] = lips.map(|lip| self.torn.get(lip.of));
            let of = [one?, other?];
            Some((*key, Twins { lips: *lips, of }))
        })
    }

    fn number(&mut self, last: &mut u32) {
        if self.torn.iter().all(|own| !own.came) {
            return;
        }
        let there = self.twins().filter(|(_, twins)| twins.are_there());
        let there = there.map(|(_, twins)| twins.lips.map(|lip| lip.of));
        let there: Vec<[usize; 2]> = there.collect();
        loop {
            let kin = |of: usize| self.torn.get(of).and_then(|own| own.kin);
            let both = there.iter();
            let both = both.flat_map(|[one, other]| [(*one, *other), (*other, *one)]);
            let mut both = both.filter(|(own, _)| kin(*own).is_none());
            let beside = both.find_map(|(own, by)| Some((own, kin(by)?)));
            let (of, kin) = if let Some(beside) = beside {
                beside
            } else if let Some(alone) = self.torn.iter().position(|own| own.kin.is_none()) {
                *last = last.wrapping_add(1);
                (alone, *last)
            } else {
                return;
            };
            if let Some(own) = self.torn.get_mut(of) {
                own.kin = Some(kin);
            }
        }
    }

    fn lying(&self) -> BTreeSet<(usize, Key)> {
        let twins = self.twins().filter(|(_, twins)| twins.lie());
        let each = twins.flat_map(|(key, twins)| twins.lips.map(|lip| (lip.of, key)));
        each.collect()
    }
}

impl Soft {
    pub(in crate::soft) fn kin(&self) -> Option<u32> {
        self.tearing.as_ref()?.kin
    }

    pub(crate) fn leaves_kin(&mut self) {
        if let Some(own) = &mut self.tearing {
            own.kin = None;
        }
    }

    pub(in crate::soft) fn lips(&self) -> Vec<Option<Vec3>> {
        let lips = self.tearing.as_ref().map(|own| own.lying.as_slice());
        let Some(lips) = lips.filter(|lips| !lips.is_empty()) else {
            return Vec::new();
        };
        let each = self.rest.iter();
        each.map(|at| lips.contains(at).then_some(*at)).collect()
    }
}

impl World {
    pub(crate) fn match_lips(&mut self) {
        let mut all = All::of(self.softs());
        if all.torn.is_empty() {
            return;
        }
        let mut last = self.softs.torn.unwrap_or(0);
        all.number(&mut last);
        let lying = all.lying();
        let each = all.torn.iter().enumerate();
        let each = each.map(|(of, own)| (of, own.id, own.kin));
        let each: Vec<(usize, SoftId, Option<u32>)> = each.collect();
        self.softs.torn = Some(last);
        for (of, id, kin) in each {
            let Some(soft) = self.own_soft(id) else {
                continue;
            };
            if let Some(own) = &mut soft.tearing {
                own.kin = kin;
                let lips = own.lips.iter().copied();
                let lips = lips.filter(|at| lying.contains(&(of, key(*at))));
                own.lying = lips.collect();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::sheet;
    use super::*;
    use crate::{Quat, Tearing};

    const MID: f32 = 0.1;
    const RATES: [f32; 3] = [1.0 / 24.0, 1.0 / 60.0, 1.0 / 144.0];

    fn torn(grain: f32, speed: f32, times: usize) -> (World, Vec<SoftId>) {
        let (x, z) = (Vec3::X * 0.2, Vec3::Z * 0.2);
        let mut rule = Tearing::new(0.1).along([x * 0.5, x * 0.5 + z], 0.1);
        rule.speed = speed;
        let mut world = World::default();
        world.gravity = Vec3::ZERO;
        let id = world.add_soft(sheet(0.2, 0.2, grain).tearable(rule));
        let own = world.own_soft(id).unwrap();
        let pull = Vec3::new(1.3, 1.0, 1.0);
        own.at = own.rest.iter().map(|rest| *rest * pull).collect();
        for _ in 0..times {
            world.open_tears(grain);
        }
        let tear = world.tears().last().unwrap();
        let pieces = tear.pieces.clone();
        for id in &pieces {
            let own = world.own_soft(*id).unwrap();
            own.set_tearing(None);
            own.put(Vec3::ZERO, Quat::IDENTITY);
        }
        (world, pieces)
    }

    fn halves(grain: f32) -> (World, [SoftId; 2]) {
        let (world, pieces) = torn(grain, 100.0, 1);
        (world, pieces.try_into().unwrap())
    }

    fn lie(world: &World, id: SoftId) -> usize {
        let own = world.soft(id).map_or_default(Soft::lips);
        own.iter().flatten().count()
    }

    fn moves(world: &mut World, id: SoftId, by: Vec3) {
        let own = world.own_soft(id).unwrap();
        own.at.iter_mut().for_each(|at| *at += by);
    }

    #[test]
    fn prop_lips_lie_in_each_other_until_they_are_clear_or_it_is_put_back() {
        for grain in [0.05, 0.025] {
            for way in [Vec3::X, Vec3::Y, Vec3::NEG_Y, Vec3::new(1.0, 1.0, 0.0)] {
                let (mut world, [one, other]) = halves(grain);
                world.match_lips();
                let all = lie(&world, one);
                assert!(all > 4 && lie(&world, other) == all);
                let radius = world.soft(one).and_then(Soft::web).unwrap().radius;
                let sides = [one, other].map(|id| world.soft(id).map_or(0.0, |own| own.centre().x));
                let way = way.normalize() * (sides[1] - sides[0]).signum() * radius * 2.0;
                moves(&mut world, other, way * 0.9);
                world.match_lips();
                assert_eq!([one, other].map(|id| lie(&world, id)), [all; 2], "{way}");
                moves(&mut world, other, way * 0.2);
                world.match_lips();
                assert_eq!([one, other].map(|id| lie(&world, id)), [0; 2], "{way}");
                moves(&mut world, other, way * -1.1);
                world.match_lips();
                assert_eq!([one, other].map(|id| lie(&world, id)), [0; 2], "{way}");
                let back = world.remove_soft(other).unwrap();
                let other = world.add_soft(back);
                world.match_lips();
                assert_eq!([one, other].map(|id| lie(&world, id)), [all; 2], "{way}");
            }
        }
    }

    #[test]
    fn prop_lips_that_slid_along_each_other_lie_so_until_they_are_clear() {
        let (mut world, [one, other]) = halves(0.05);
        world.match_lips();
        let all = lie(&world, one);
        moves(&mut world, other, Vec3::Z * 0.02);
        world.match_lips();
        assert_eq!([one, other].map(|id| lie(&world, id)), [all; 2]);
        moves(&mut world, other, Vec3::Y * 0.02);
        world.match_lips();
        assert_eq!([one, other].map(|id| lie(&world, id)), [0; 2]);
    }

    #[test]
    fn prop_what_comes_shares_a_number_only_with_what_it_lies_in() {
        let (mut world, pieces) = halves(0.05);
        world.match_lips();
        let own = pieces.map(|id| world.soft(id).unwrap().clone());
        let kin = |world: &World, ids: &[SoftId]| -> Vec<Option<u32>> {
            let each = ids.iter().map(|id| world.soft(*id).and_then(Soft::kin));
            each.collect()
        };
        assert_eq!(kin(&world, &pieces), [Some(1); 2]);
        let mut add = |parts: &[usize], up: f32| -> Vec<SoftId> {
            let parts = parts.iter().filter_map(|at| own.get(*at)).cloned();
            let each = parts.map(|own| own.placed(Vec3::Y * up, Quat::IDENTITY));
            let ids = each.map(|own| world.add_soft(own)).collect();
            world.match_lips();
            ids
        };
        let pair = add(&[1, 0], 1.0);
        let alone = add(&[0], 2.0);
        let later = add(&[1], 2.0);
        let far = add(&[1], 3.0);
        assert_eq!(kin(&world, &pieces), [Some(1); 2]);
        assert_eq!(kin(&world, &pair), [Some(2); 2]);
        assert_eq!(kin(&world, &alone), [Some(3)]);
        assert_eq!(kin(&world, &later), [Some(3)]);
        assert_eq!(kin(&world, &far), [Some(4)]);
        assert_eq!(lie(&world, pair[0]), lie(&world, pieces[0]));
        assert_eq!(lie(&world, later[0]), lie(&world, pieces[0]));
        assert_eq!(lie(&world, far[0]), 0);
    }

    fn folded(world: &mut World, id: SoftId) {
        let own = world.own_soft(id).unwrap();
        let mut sides = [BTreeSet::new(), BTreeSet::new()];
        for face in own.faces() {
            let middle = face.map(|node| pick(&own.at, node).x).iter().sum::<f32>() / 3.0;
            sides[usize::from(middle > MID)].extend(*face);
        }
        let [left, _] = sides;
        for (node, at) in (0..).zip(&mut own.at) {
            if !left.contains(&node) {
                let share = (1.0 - at.z / 0.2).clamp(0.0, 1.0);
                *at += Vec3::new(-0.04, 0.03, 0.0) * share;
            }
        }
        for (node, held) in (0..).zip(&mut own.web.as_mut().unwrap().held) {
            *held = left.contains(&node);
        }
    }

    #[test]
    fn prop_a_slit_whose_sides_were_apart_goes_on_as_if_it_had_no_lips() {
        for (grain, times) in [(0.05, 3), (0.025, 6)] {
            for dt in RATES {
                let (mut world, pieces) = torn(grain, 1.0, times);
                let [id] = pieces.try_into().unwrap();
                world.match_lips();
                let whole = lie(&world, id);
                assert!(whole > times, "{whole} lips");
                folded(&mut world, id);
                world.gravity = Vec3::NEG_Y * 9.81;
                world.match_lips();
                let left = lie(&world, id);
                assert!(left < whole, "{left} of {whole} lips lie");
                let mut bare = world.clone();
                let own = bare.own_soft(id).unwrap().tearing.as_mut().unwrap();
                own.lips.clear();
                own.lying.clear();
                for step in 0..40 {
                    world.step(dt, &|_| f32::NEG_INFINITY);
                    bare.step(dt, &|_| f32::NEG_INFINITY);
                    let [own, other] =
                        [&world, &bare].map(|world| world.soft(id).map(Soft::places));
                    assert!(own.is_some() && own == other, "{step}, {grain} at {dt}");
                }
            }
        }
    }

    #[test]
    fn prop_a_line_pierces_a_face_where_it_passes_through_its_plane() {
        for up in [-3.0, 0.0, 2.0] {
            let at = |x: f32, y: f32, z: f32| Vec3::new(x, y + up, z);
            let face = [at(0.0, 0.0, 0.0), at(1.0, 0.0, 0.0), at(0.0, 0.0, 1.0)];
            let lines = [
                (at(0.2, -1.0, 0.2), at(0.2, 4.0, 0.2), true),
                (at(0.0, -1.0, 0.2), at(1.5, 4.0, 0.2), true),
                (at(-0.5, -1.0, 0.2), at(1.5, 4.0, 0.2), false),
                (at(0.2, 1.0, 0.2), at(0.2, 4.0, 0.2), false),
                (at(0.2, -4.0, 0.2), at(0.2, -1.0, 0.2), false),
                (at(-1.0, 0.0, 0.2), at(2.0, 0.0, 0.2), false),
            ];
            for (from, to, through) in lines {
                assert_eq!(pierces((from, to), face), through, "{from} to {to}");
                assert_eq!(pierces((to, from), face), through, "{to} to {from}");
            }
        }
    }

    #[test]
    fn prop_faces_are_near_by_a_corner_a_side_or_right_through() {
        let flat = [Vec3::ZERO, Vec3::X, Vec3::Z];
        let at = |x: f32, y: f32, z: f32| Vec3::new(x, y, z);
        let over = |up: f32| [at(0.2, up, 0.2), at(0.2, 1.0, 0.2), at(0.3, 1.0, 0.2)];
        let side = |off: f32| [at(0.5, -0.5, -off), at(0.5, 0.5, -off), at(0.5, 0.0, -1.0)];
        let through = [at(0.2, -5.0, 0.2), at(0.2, 5.0, 0.2), at(0.2, 5.0, 0.3)];
        for turned in [false, true] {
            let near = |own: [Vec3; 3]| {
                if turned {
                    near(own, flat, 0.1)
                } else {
                    near(flat, own, 0.1)
                }
            };
            assert!(near(over(0.09)) && !near(over(0.11)));
            assert!(near(side(0.09)) && !near(side(0.11)));
            assert!(near(through));
            assert!(!near(through.map(|own| own + Vec3::NEG_X)));
        }
    }
}
