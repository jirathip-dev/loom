use crate::drops::{still, wet};
use crate::drops_soft::sheet;
use crate::water::{BASE, Ground, THICK, cup, deep, pass};
use crate::wet::lasting;
use crate::{TICK, block, flat, none};
use loom_physics::{
    Drops, Kind, Part, Piece, Quat, Soak, Soft, Tap, Thing, Vec3, Water, Wetness, World,
};

struct Wets {
    water: Water,
    drops: Drops,
    wetness: Wetness,
}

impl Wets {
    fn new(water: Water, wetness: Wetness) -> Self {
        let drops = still();
        Self {
            water,
            drops,
            wetness,
        }
    }

    fn pass(&mut self, world: &mut World, ground: Ground, ticks: usize) {
        for _ in 0..ticks {
            pass((world, &mut self.water), ground, TICK, 1);
            self.drops.step(TICK, world, ground);
            self.wetness.step(TICK, &mut self.drops, world, ground);
            self.water.mix(&mut self.drops);
            self.wetness.dip(&mut self.water, world, ground);
        }
    }

    fn all(&self) -> f32 {
        self.water.volume() + wet(&self.drops) + self.wetness.volume()
    }
}

fn falls(at: Vec3, half: f32) -> Part {
    Part {
        at,
        ..block(Vec3::splat(half)).into()
    }
}

#[test]
fn what_the_water_touched_is_wet_and_nothing_else() {
    let mut world = World::default();
    let board = Piece::new(Kind::Fixed, [block(Vec3::new(0.2, 0.01, 0.2))]);
    let on = world.add(board.placed(Vec3::Y * 0.2, Quat::from_rotation_z(0.2)));
    let dry = world.add(cup(Kind::Fixed, 0.03, 0.05, THICK).placed(Vec3::X, Quat::IDENTITY));
    let mut water = Water::live();
    water.falls = 0.2;
    water.fill(
        falls(Vec3::new(0.05, 0.26, 0.05), 0.015),
        Vec3::ZERO,
        &world,
        &none,
    );
    let mut wets = Wets::new(water, lasting(Soak::default()));
    let mut touched = Vec::new();
    for _ in 0..40 {
        wets.pass(&mut world, &none, 1);
        touched.extend(wets.water.touches().iter().map(|own| (own.on, own.at)));
        touched.extend(wets.drops.beads().filter_map(|own| {
            let turn = Quat::from_rotation_z(0.2);
            own.normal?;
            Some((own.on, turn.inverse() * (own.at - Vec3::Y * 0.2)))
        }));
    }
    let stains = wets.wetness.stains();
    let own = stains.each().iter().filter(|own| own.on == Some(on.into()));
    assert!(own.count() > 20);
    assert_eq!(stains.on(Some(dry.into())), []);
    for stain in stains.each() {
        let near = touched.iter().filter(|(on, _)| *on == stain.on);
        let near = near.map(|(_, at)| at.distance(stain.at));
        let near = near.fold(f32::INFINITY, f32::min);
        assert!(near < 0.06, "{near} {stain:?}");
    }
}

#[test]
fn no_water_is_lost_or_made_as_it_wets_things_and_trades_drops() {
    let soaks = [Soak::default(), Soak::hard()];
    for soak in soaks {
        let mut world = World::default();
        let tray = Piece::new(Kind::Fixed, crate::water::walls(0.09, 0.2, THICK));
        world.add(tray.placed(Vec3::Y * BASE, Quat::IDENTITY));
        world.add_soft(sheet(0.03).placed(Vec3::new(0.03, 0.12, 0.0), Quat::IDENTITY));
        let mut water = Water::live();
        let came = water.fill(falls(Vec3::Y * 0.2, 0.018), Vec3::X * 0.8, &world, &none);
        let mut wets = Wets::new(water, lasting(soak));
        for at in 0..90_u8 {
            wets.pass(&mut world, &none, 1);
            let all = wets.all();
            assert!((all / came - 1.0).abs() < 2e-3, "{at}: {all} {came}");
        }
        assert!(wets.wetness.volume() > 0.0);
        if soak.holds > 0.0 {
            let lost = came - wets.water.volume();
            assert!(lost > 0.02 * came, "{lost}");
        }
    }
}

#[test]
fn a_small_puddle_soaks_away_into_what_holds_it() {
    let mut world = World::default();
    let mut water = Water::live();
    water.fill(falls(Vec3::Y * 0.009, 0.009), Vec3::ZERO, &world, &flat);
    let came = water.volume();
    let thirsty = Soak {
        holds: 0.02,
        soaks: 4e-3,
        ..Soak::default()
    };
    let mut wets = Wets::new(water, lasting(thirsty));
    wets.pass(&mut world, &flat, 600);
    assert!(wets.water.volume() < 0.3 * came, "{}", wets.water.volume());
    assert!((wets.all() / came - 1.0).abs() < 2e-3);
}

#[test]
fn a_thing_gets_wet_while_other_water_flies_off_or_is_gone() {
    for falls in [0.2, 5.0] {
        let mut world = World::default();
        let board = Piece::new(Kind::Fixed, [block(Vec3::new(0.02, 0.01, 0.02))]);
        let on = world.add(board.placed(Vec3::Y * 0.2, Quat::IDENTITY));
        let mut water = Water::live();
        water.falls = falls;
        let aside = Vec3::new(0.2, 0.5, 0.0);
        let tap = |at: Vec3, radius: f32| Tap::new(at, radius, Vec3::NEG_Y * 1.5);
        water.taps.push(tap(aside, 0.001));
        water.taps.push(tap(Vec3::Y * 0.26, 0.004));
        let mut wets = Wets::new(water, lasting(Soak::default()));
        wets.drops.falls = 0.2;
        wets.pass(&mut world, &none, 40);
        let mut grew = 0;
        for _ in 0..20 {
            let was = wets.wetness.volume();
            wets.pass(&mut world, &none, 1);
            grew += usize::from(wets.wetness.volume() > was);
        }
        assert!(grew > 14, "{falls}: {grew}");
        let stains = wets.wetness.stains();
        assert_ne!(stains.on(Some(on.into())), []);
    }
}

#[test]
fn drops_that_fall_into_water_become_part_of_it() {
    let mut world = World::default();
    world.add(cup(Kind::Fixed, 0.03, 0.1, THICK));
    let mut water = Water::live();
    water.fill(deep(0.03, 0.03), Vec3::ZERO, &world, &none);
    let was = water.volume();
    let mut wets = Wets::new(water, Wetness::default());
    for at in 0..40_u8 {
        let at = f32::from(at);
        let place = Vec3::new((at * 2.4).cos(), 0.0, (at * 2.4).sin()) * 0.015;
        wets.drops
            .add(place + Vec3::Y * (BASE + 0.08), 0.0025, Vec3::ZERO);
        pass((&mut world, &mut wets.water), &none, TICK, 1);
        wets.drops.step(TICK, &world, &none);
        wets.water.mix(&mut wets.drops);
    }
    for _ in 0..20 {
        pass((&mut world, &mut wets.water), &none, TICK, 1);
        wets.drops.step(TICK, &world, &none);
        wets.water.mix(&mut wets.drops);
    }
    assert_eq!(wets.drops.beads().count(), 0);
    let more = wets.water.volume() - was;
    let due = 40.0 * 4.18879 * 0.0025_f32.powi(3);
    assert!((more / due - 1.0).abs() < 0.01, "{more} {due}");
}

#[test]
fn what_is_thrown_far_off_becomes_drops() {
    let mut world = World::default();
    let mut water = Water::live();
    water.fill(
        falls(Vec3::Y * 0.5, 0.012),
        Vec3::NEG_Y * 4.0,
        &world,
        &flat,
    );
    let came = water.volume();
    let mut wets = Wets::new(water, Wetness::default());
    let mut most = 0;
    for _ in 0..40 {
        pass((&mut world, &mut wets.water), &flat, TICK, 1);
        wets.drops.step(TICK, &world, &flat);
        wets.water.mix(&mut wets.drops);
        most = most.max(wets.drops.beads().count());
        let all = wets.water.volume() + wet(&wets.drops);
        assert!((all / came - 1.0).abs() < 1e-3, "{all} {came}");
    }
    assert!(most > 3, "{most}");
}

#[test]
fn a_tap_over_a_cloth_wets_it_where_it_was_hit() {
    let mut world = World::default();
    let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
    let corners = corners.map(|(x, z)| Vec3::new(x * 0.05, 0.0, z * 0.05));
    let soft = corners.into_iter().fold(sheet(0.05), Soft::held);
    let id = world.add_soft(soft.placed(Vec3::Y * 0.3, Quat::IDENTITY));
    let on = Some(Thing::Soft(id));
    let mut water = Water::live();
    water.falls = 0.3;
    water
        .taps
        .push(Tap::new(Vec3::Y * 0.36, 0.006, Vec3::NEG_Y * 0.5));
    let mut wets = Wets::new(water, lasting(Soak::default()));
    for _ in 0..8 {
        wets.pass(&mut world, &none, 1);
    }
    let stains = wets.wetness.stains();
    assert_ne!(stains.on(on), []);
    for stain in stains.on(on) {
        assert!(stain.normal.is_none());
        assert!(stain.at.with_y(0.0).length() < 0.06, "{stain:?}");
    }
}
