use crate::bendy_crossed::{Sheet, crossed, kinds, pair, tilted};
use crate::drops_soft::{leaf, sheet, stuffed};
use crate::saved_before::{RATES, filled};
use crate::thick::{DEEP, bed, kinds as matters};
use crate::water::BASE;
use crate::{cube, dense, flat, marks, orb, slice};
use loom_physics::{Drops, Kind, Piece, Quat, SoftId, Thick, Thing, Vec3, Water, World};
use serde::Serialize;
use serde::de::DeserializeOwned;

const RIGHT: f32 = std::f32::consts::FRAC_PI_2;

fn meets(world: &World, id: SoftId) -> bool {
    let mut each = world.presses().iter();
    each.any(|press| press.soft == id && matches!(press.other, Some(Thing::Soft(_))))
}

fn led(world: &mut World, id: SoftId, dt: f32, steps: u16) -> bool {
    let mut met = false;
    for step in 0..steps {
        let far = (f32::from(step) * dt * 0.4).min(0.13);
        let at = Vec3::new(0.12, 0.0, 0.1 - far);
        world.lead(id, &tilted(at, 0.7, 0.0), 0.06);
        world.step(dt, &flat);
        met |= meets(world, id);
    }
    met
}

fn spots(world: &World, ids: &[SoftId]) -> Vec<Vec3> {
    let each = ids.iter();
    let each = each.flat_map(|id| marks(world.soft(*id).unwrap()));
    each.map(|(_, at)| at).collect()
}

fn both_of([one, two]: &[Vec<Vec3>; 2]) -> impl Iterator<Item = [Vec3; 2]> {
    one.iter().zip(two).map(|(one, two)| [*one, *two])
}

#[test]
fn what_else_there_is_goes_to_the_last_bit_as_if_the_two_did_not_meet() {
    let kinds = kinds();
    for dt in RATES {
        let played = |apart: Vec3| {
            let mut world = World::default();
            let far = |x: f32| Vec3::new(2.0 + x, 0.3, 0.0);
            let hard = Piece::new(Kind::Free, [dense(cube(0.04), 300.0)]);
            let hard = [0.0, 0.1].map(|by| {
                let own = hard.clone();
                world.add(own.placed(far(0.0) + Vec3::Y * by, Quat::IDENTITY))
            });
            let strap = &kinds[0].1;
            let mut others = vec![
                world.add_soft(stuffed(orb(0.05), 0.03).placed(far(0.02), Quat::IDENTITY)),
                world.add_soft(sheet(0.08).placed(far(0.5), Quat::IDENTITY)),
                world.add_soft(strap.clone().placed(far(1.0), Quat::from_rotation_z(1.2))),
            ];
            let one = world.add_soft(strap.clone().held(Vec3::ZERO));
            let other = world.add_soft(strap.clone().placed(apart, Quat::IDENTITY));
            others.push(world.add_soft(leaf(0.1, 0.03, 0.002, 4).placed(far(1.5), Quat::IDENTITY)));
            let mut met = false;
            for step in 0..60_u8 {
                let at = apart + Vec3::Z * (0.05 - f32::from(step) * 0.002);
                world.lead(other, &tilted(at + Vec3::X * 0.12, 0.7, 0.0), 0.06);
                world.step(dt, &flat);
                met |= meets(&world, other) || meets(&world, one);
            }
            let hard = hard.map(|id| world.piece(id).unwrap().place());
            (met, format!("{:?} {hard:?}", spots(&world, &others)))
        };
        let [(met, near), (parted, far)] = [Vec3::ZERO, Vec3::Z * -3.0].map(played);
        assert!(met && !parted, "at {dt}: {met} {parted}");
        assert_eq!(near, far, "at {dt}");
    }
}

#[test]
fn one_that_is_led_against_another_and_held_there_does_not_tremble() {
    for kind in &kinds() {
        for dt in RATES {
            let name = format!("{} at {dt}", kind.0);
            let (mut world, both) = pair(kind, kind);
            let ids = both.each_ref().map(|own| own.0);
            let pose = tilted(Vec3::new(0.12, 0.0, -0.03), 0.7, 0.0);
            let ticks = |secs: f32| (0_u16..).take_while(move |tick| f32::from(*tick) * dt < secs);
            assert!(
                led(&mut world, ids[1], dt, 1 + ticks(5.0).last().unwrap()),
                "{name}"
            );
            let from = spots(&world, &ids);
            let mut last = [from.clone(), from.clone()];
            for tick in ticks(1.0) {
                world.lead(ids[1], &pose, 0.06);
                world.step(dt, &flat);
                let now = spots(&world, &ids);
                for ((now, from), [one, two]) in now.iter().zip(&from).zip(both_of(&last)) {
                    let (moved, shook) = (now.distance(*from), (*now + one - two * 2.0).length());
                    assert!(moved < 2e-4, "{name}: it went {moved} m");
                    assert!(tick < 2 || shook < 3e-6, "{name}: it shook {shook} m");
                }
                last = [last[1].clone(), now];
            }
            assert!(!crossed(&world, &both), "{name}");
        }
    }
}

#[test]
fn any_two_that_lean_on_each_other_stay_there_and_stir_less_than_can_be_seen() {
    let kinds = kinds();
    for (nth, one) in kinds.iter().enumerate() {
        for other in &kinds[nth + 1..] {
            for dt in RATES {
                let name = format!("{} and {} at {dt}", one.0, other.0);
                let (mut world, both) = pair(one, other);
                let ids = both.each_ref().map(|own| own.0);
                let ticks =
                    |secs: f32| (0_u16..).take_while(move |own| f32::from(*own) * dt < secs);
                let steps = u16::try_from(ticks(4.0).count()).unwrap();
                assert!(led(&mut world, ids[1], dt, steps), "{name}");
                let from = spots(&world, &ids);
                for _ in ticks(0.5) {
                    world.lead(ids[1], &tilted(Vec3::new(0.12, 0.0, -0.03), 0.7, 0.0), 0.06);
                    world.step(dt, &flat);
                    for (now, from) in spots(&world, &ids).iter().zip(&from) {
                        let far = now.distance(*from);
                        assert!(far < 2e-3, "{name}: it went {far} m");
                    }
                    assert!(!crossed(&world, &both), "{name}");
                }
            }
        }
    }
}

#[test]
fn two_that_fall_across_each_other_come_to_rest_and_sleep_one_on_the_other() {
    for (name, soft, slices) in &kinds() {
        for dt in RATES {
            let mut world = World::default();
            let lain = Quat::from_rotation_x(RIGHT);
            let lays = |high: f32, turn: f32| {
                let turn = Quat::from_rotation_y(turn) * lain;
                let mid = turn * (Vec3::Y * 0.15);
                soft.clone().placed(Vec3::Y * high - mid, turn)
            };
            let ids = [(0.01, 0.0), (0.04, 1.2)].map(|(high, turn)| {
                let own = lays(high, turn);
                (world.add_soft(own), Sheet::of(soft, slices))
            });
            let mut met = false;
            let ticks = (0_u16..).take_while(|tick| f32::from(*tick) * dt < 3.0);
            for tick in ticks {
                world.step(dt, &flat);
                met |= meets(&world, ids[1].0) || meets(&world, ids[0].0);
                assert!(!crossed(&world, &ids), "{name} at {dt}, step {tick}");
            }
            assert!(met, "{name} at {dt}: they never met");
            let mut each = world.softs();
            assert!(each.all(|(_, own)| own.asleep()), "{name} at {dt}");
        }
    }
}

#[derive(Clone)]
struct All {
    world: World,
    water: Water,
    drops: Drops,
    thick: Thick,
    ids: [SoftId; 2],
}

fn hangs(who: usize, high: f32, far: f32) -> (Vec3, Quat) {
    let side = [-1.0, 1.0][who];
    let turn = Quat::from_rotation_z(-RIGHT + side * 0.3);
    (Vec3::new(side * -0.02, high, side * (0.01 - far)), turn)
}

fn copied<T: Serialize + DeserializeOwned>(own: &T) -> T {
    serde_json::from_str(&serde_json::to_string(own).unwrap()).unwrap()
}

impl All {
    fn new((mut world, water, thick): (World, Water, Thick), high: f32) -> (Self, [Sheet; 2]) {
        let strap = || leaf(0.12, 0.02, 0.002, 6);
        let slices = [0.0, 0.5, 1.0].map(|at| slice(Vec3::X * at * 0.12, 0.02, 0.002));
        let ids = [0, 1].map(|who| {
            let id = world.add_soft(strap());
            let (at, turn) = hangs(who, high, 0.0);
            world.soft_mut(id).unwrap().put(at, turn);
            id
        });
        let drops = Drops::default();
        let own = Self {
            world,
            water,
            drops,
            thick,
            ids,
        };
        (
            own,
            [0, 1].map(|_| Sheet::across(&strap(), &slices, Vec3::Z)),
        )
    }

    fn goes(&mut self, dt: f32) {
        self.world.step(dt, &flat);
        self.water.step(dt, &mut self.world, &flat);
        self.drops.step(dt, &self.world, &flat);
        self.thick.step(dt, &mut self.world, &flat);
    }

    fn leans(&mut self, high: f32, far: f32) {
        for (who, id) in self.ids.into_iter().enumerate() {
            let (at, turn) = hangs(who, high, far);
            self.world.lead(id, &|own| at + turn * own, 0.03);
        }
    }

    fn told(&self) -> String {
        let each = [
            serde_json::to_string(&self.world),
            serde_json::to_string(&self.water),
            serde_json::to_string(&self.drops),
            serde_json::to_string(&self.thick),
        ];
        each.map(Result::unwrap).concat()
    }

    fn again(&self) -> Self {
        Self {
            world: copied(&self.world),
            water: copied(&self.water),
            drops: copied(&self.drops),
            thick: copied(&self.thick),
            ids: self.ids,
        }
    }
}

type Act = fn(&mut World, [SoftId; 2]);

const ACTS: [(&str, Act); 5] = [
    ("they go on", |_, _| {}),
    ("one is put away", |world, [one, _]| {
        let one = world.soft_mut(one).unwrap();
        one.put(Vec3::Y * 2.0, Quat::IDENTITY);
    }),
    ("the other is taken out", |world, [_, other]| {
        world.remove_soft(other).unwrap();
    }),
    ("one is let go", |world, [one, _]| {
        world.soft_mut(one).unwrap().let_go();
    }),
    ("one is swapped for the other", |world, [one, other]| {
        *world.soft_mut(one).unwrap() = world.soft(other).unwrap().clone();
    }),
];

#[test]
fn what_remembers_two_that_lean_on_each_other_goes_on_from_a_copy_and_a_save_whatever_happens() {
    let wet = || {
        let ((world, water, _), _) = filled(Kind::Fixed);
        (world, water, Thick::live(matters()[0].1))
    };
    let mut around = vec![("water", wet(), BASE + 0.13)];
    for (name, matter) in matters() {
        let (world, thick) = bed(matter, 0.025);
        around.push((name, (world, Water::live(), thick), DEEP + 0.09));
    }
    for (name, own, high) in around {
        for dt in RATES {
            let told = format!("{name} at {dt}");
            let (mut all, sheets) = All::new(own.clone(), high);
            let ids = all.ids;
            for x in [-0.004, 0.0, 0.004] {
                let at = Vec3::new(x, high - 0.02, 0.0);
                all.drops.add(at, 0.002, Vec3::ZERO).unwrap();
            }
            let mut sheets = sheets.into_iter();
            let both = ids.map(|id| (id, sheets.next().unwrap()));
            let (mut met, mut landed, mut soaked) = (false, false, false);
            let on = |own: Option<Thing>| ids.iter().any(|id| own == Some((*id).into()));
            for step in 0..24_u8 {
                all.leans(high, (f32::from(step) * 0.001).min(0.016));
                all.goes(dt);
                met |= ids.iter().any(|id| meets(&all.world, *id));
                landed |= all.drops.landings().iter().any(|own| on(own.on));
                soaked |= all.water.touches().iter().any(|own| on(own.on));
                assert!(!crossed(&all.world, &both), "{told}, step {step}");
            }
            assert!(
                met && landed,
                "{told}: they met {met}, a drop landed {landed}"
            );
            assert!(
                soaked == (name == "water"),
                "{told}: the water met them: {soaked}"
            );
            for (what, act) in ACTS {
                let mut each = [all.clone(), all.clone(), all.again()];
                for own in &mut each {
                    act(&mut own.world, ids);
                    for _ in 0..4 {
                        own.goes(dt);
                    }
                }
                let [now, copy, saved] = each.map(|own| own.told());
                assert!(now == copy, "{told}, {what}: a copy goes elsewhere");
                assert!(now == saved, "{told}, {what}: a save goes elsewhere");
            }
        }
    }
}
