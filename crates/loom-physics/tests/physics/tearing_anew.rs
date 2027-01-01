use crate::cloth::{grained, sheet};
use crate::saved_before::RATES;
use crate::tearing::{rule, samples};
use crate::thick::{dough, part, places};
use crate::water::deep;
use crate::{block, cube, dense, fixed, free, orb, roughly};
use loom_physics::{Drops, Press, Quat, Soft, SoftId, Tearing, Thick, Vec3, Water, World};

#[derive(Clone)]
struct All {
    world: World,
    water: Water,
    thick: Thick,
    drops: Drops,
    full: [f32; 2],
}

type Told = Vec<(&'static str, Vec<f32>)>;

impl All {
    fn new(soft: Soft, centre: Vec3) -> (Self, SoftId) {
        let mut world = World::default();
        let mut thick = Thick::live(dough());
        let mut water = Water::live();
        let mut drops = Drops::default();
        let lump = part(Vec3::new(0.05, 0.02, 0.05), Vec3::Y * 0.02);
        thick.fill(lump, Vec3::ZERO, &world, &|_| 0.0);
        water.fill(deep(0.04, 0.05), Vec3::ZERO, &world, &|_| 0.0);
        let id = world.add_soft(soft.tearable(rule(centre)));
        let load = dense(cube(0.015), 300.0);
        world.add(free(load, Vec3::new(0.05, 0.17, 0.0)));
        for x in [-0.03, 0.0, 0.03] {
            let at = Vec3::new(x, 0.13, 0.0);
            drops.add(at, 0.001, Vec3::NEG_Y).unwrap();
        }
        let all = Self {
            full: [water.volume(), thick.volume()],
            world,
            water,
            thick,
            drops,
        };
        (all, id)
    }

    fn follows(&mut self, dt: f32) {
        self.water.step(dt, &mut self.world, &|_| 0.0);
        self.thick.step(dt, &mut self.world, &|_| 0.0);
        self.drops.step(dt, &self.world, &|_| 0.0);
        self.drops.push(&mut self.world);
        let now = [self.water.volume(), self.thick.volume()];
        let same = now.iter().zip(self.full).all(|(a, b)| (a - b).abs() < 1e-6);
        assert!(same, "{now:?} of {:?}", self.full);
        let told = self.told().into_iter().flat_map(|(_, own)| own);
        assert!(told.into_iter().all(f32::is_finite));
    }

    fn added_anew(&self) -> Self {
        let mut anew = self.clone();
        let ids: Vec<SoftId> = anew.world.softs().map(|(id, _)| id).collect();
        let parts: Vec<Soft> = ids
            .iter()
            .map(|id| anew.world.remove_soft(*id).unwrap())
            .collect();
        for part in parts {
            anew.world.add_soft(part);
        }
        anew
    }

    fn told(&self) -> Told {
        let flat = |all: Vec<Vec3>| all.into_iter().flat_map(|at| at.to_array()).collect();
        let softs = || self.world.softs().map(|(_, soft)| soft);
        let skins = softs().flat_map(|soft| soft.skin().map(|(at, _)| at));
        let goes = softs().map(Soft::velocity);
        let hard = self.world.pieces();
        let hard = hard.flat_map(|(_, own)| [own.centre(), own.velocity, own.spin]);
        let sleeps = self.world.pieces().map(|(_, own)| own.asleep());
        let sleeps = sleeps.chain(softs().map(Soft::asleep));
        let sleeps = sleeps.map(|own| f32::from(u8::from(own)));
        let touches = self.water.touches().iter();
        let splashes = self.water.splashes().iter();
        let splashes = splashes.flat_map(|own| [own.speed, own.impulse]);
        let beads = self.drops.beads().flat_map(|own| [own.at, own.velocity]);
        let landings = self.drops.landings().iter().map(|own| own.impulse);
        let loads = self.thick.loads().iter().map(|own| own.push);
        vec![
            ("outside", flat(skins.collect())),
            ("speed", flat(goes.collect())),
            ("hard", flat(hard.collect())),
            ("asleep", sleeps.collect()),
            ("touches", touches.map(|own| own.area).collect()),
            ("splashes", splashes.collect()),
            ("beads", flat(beads.collect())),
            ("landings", landings.collect()),
            ("loads", flat(loads.collect())),
            ("dough", flat(places(&self.thick))),
        ]
    }
}

#[test]
fn each_part_of_a_cloth_goes_on_as_if_it_had_been_added_there() {
    goes_on_as_if_added(0);
}

#[test]
fn each_part_of_a_cushion_goes_on_as_if_it_had_been_added_there() {
    goes_on_as_if_added(1);
}

#[test]
fn each_part_of_a_stem_goes_on_as_if_it_had_been_added_there() {
    goes_on_as_if_added(2);
}

fn goes_on_as_if_added(kind: usize) {
    for dt in RATES {
        let (soft, centre) = samples()[kind].clone();
        let (mut all, id) = All::new(soft, centre);
        let (mut slits, mut ends) = (0, 0);
        for step in 0..90 {
            let by = if step < 8 { 1.0 } else { 1.25 };
            let pose = |at: Vec3| (at - centre) * Vec3::new(by, 1.0, 1.0) + Vec3::Y * 0.06;
            all.world.lead(id, &pose, 0.0);
            all.world.step(dt, &|_| 0.0);
            let Some(tear) = all.world.tears().first() else {
                all.follows(dt);
                continue;
            };
            let split = tear.pieces.len() > 1;
            (slits, ends) = (slits + usize::from(!split), ends + usize::from(split));
            let both = [all.clone(), all.added_anew()];
            let [own, anew] = both.map(|mut all| {
                all.follows(dt);
                let mut told = vec![all.told()];
                for _ in 0..4 {
                    all.world.step(dt, &|_| 0.0);
                    all.follows(dt);
                    told.push(all.told());
                }
                told
            });
            for (after, (own, anew)) in own.iter().zip(&anew).enumerate() {
                for ((name, own), (_, anew)) in own.iter().zip(anew) {
                    assert!(own == anew, "{name}, {after} after, {kind} at {dt}");
                }
            }
            if split {
                break;
            }
            all.follows(dt);
        }
        assert_eq!(ends, 1, "{kind} at {dt}");
        assert!(slits > 0 || kind == 2, "no slit, {kind} at {dt}");
    }
}

fn slung(wide: f32) -> Soft {
    let mut sheet = sheet(wide, wide, grained(0.05));
    for at in sheet.places().to_vec() {
        if (at.x - wide * 0.5).abs() > wide * 0.49 {
            sheet.hold(at);
        }
    }
    sheet
}

fn struck(strength: Option<f32>, fast: f32) -> (World, SoftId) {
    let mut sheet = roughly(slung(0.5), true);
    let middle = [Vec3::X * 0.25, Vec3::new(0.25, 0.0, 0.5)];
    sheet.set_tearing(strength.map(|own| Tearing::new(own).along(middle, 0.25)));
    let mut world = World::default();
    let at = Vec3::new(-0.25, 0.55, -0.25);
    let id = world.add_soft(sheet.placed(at, Quat::IDENTITY));
    let mut ball = free(orb(0.07), Vec3::Y * 0.70);
    ball.velocity = Vec3::NEG_Y * fast;
    world.add(ball);
    (world, id)
}

#[test]
fn a_fast_weight_still_meets_the_support_behind_the_slit() {
    for dt in RATES {
        let (mut world, _) = struck(Some(5.0), 10.0);
        let (ball, _) = world.pieces().next().unwrap();
        let support = block(Vec3::new(0.4, 0.02, 0.4));
        world.add(fixed(support, Vec3::Y * 0.38));
        let mut tore = false;
        for _ in 0..24 {
            world.step(dt, &|_| 0.0);
            tore |= !world.tears().is_empty();
            assert!(world.piece(ball).unwrap().centre().y > 0.39);
        }
        assert!(tore, "did not open at {dt}");
    }
}

#[test]
fn the_hit_that_tears_it_is_told_of_as_if_it_had_held() {
    for dt in RATES {
        for fast in [2.0, 5.0, 10.0] {
            let (mut torn, id) = struck(Some(5.0), fast);
            let (mut whole, same) = struck(None, fast);
            let mut opened = false;
            for _ in 0..144 {
                torn.step(dt, &|_| 0.0);
                whole.step(dt, &|_| 0.0);
                let told = |world: &World| -> Vec<Press> { world.presses().to_vec() };
                let (own, other) = (told(&torn), told(&whole));
                assert_eq!(own.len(), other.len(), "{fast} at {dt}");
                for (own, other) in own.iter().zip(&other) {
                    let soft = if own.soft == id { same } else { own.soft };
                    assert_eq!(Press { soft, ..*own }, *other, "{fast} at {dt}");
                }
                opened = !torn.tears().is_empty();
                if opened {
                    assert!(own.iter().any(|own| own.impulse > 0.0), "{fast} at {dt}");
                    break;
                }
            }
            assert!(opened, "it held {fast} at {dt}");
        }
    }
}

#[test]
fn a_load_that_hangs_from_a_sheet_falls_out_of_it_and_is_not_thrown() {
    for dt in RATES {
        for strength in [0.3, 1.0, 3.0] {
            for seams in [1, 3] {
                let mut world = World::default();
                let id = world.add_soft(slung(0.4).placed(Vec3::Y * 2.0, Quat::IDENTITY));
                let load = free(dense(orb(0.03), 300.0), Vec3::new(0.2, 1.9, 0.2));
                let load = world.add(load);
                let all = [(0.17, 0.2), (0.23, 0.2), (0.2, 0.23)];
                for (x, z) in all.into_iter().take(seams) {
                    assert!(world.sew(id, load, Vec3::new(x, 2.0, z)).is_some());
                }
                let steps = (1.0 / dt).round();
                let steps = (0..u16::MAX).take_while(|i| f32::from(*i) < steps);
                for _ in steps.clone() {
                    world.step(dt, &|_| -9.0);
                }
                let own = world.soft_mut(id).unwrap();
                own.set_tearing(Some(Tearing::new(strength)));
                for i in steps.clone().chain(steps) {
                    world.step(dt, &|_| -9.0);
                    let own = world.piece(load).unwrap();
                    let fast = own.velocity.length();
                    let told = format!("{strength} with {seams} at {dt}, step {i}");
                    assert!(fast < 15.0, "{fast} metres a second, {told}");
                    assert!(own.centre().y < 2.1, "{told}");
                    for (_, soft) in world.softs() {
                        let fast = (soft.energy() * 2.0 / soft.mass()).sqrt();
                        assert!(fast < 15.0, "{fast} metres a second, {told}");
                    }
                }
            }
        }
    }
}
