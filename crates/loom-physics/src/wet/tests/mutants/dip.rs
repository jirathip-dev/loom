use crate::wet::{COAT, Soak, Wetness};
use crate::{Drops, Part, Shape, Water, World};
use glam::{Vec2, Vec3};

const TICK: f32 = 1.0 / 60.0;
const GRAIN: f32 = 0.004;
const SOAK: Soak = Soak {
    grain: 0.001,
    holds: 0.0,
    soaks: 0.0,
    spreads: 0.0,
    runs: 0.0,
    dries: 0.0,
};

struct Wets {
    water: Water,
    wetness: Wetness,
    world: World,
}

impl Wets {
    fn new(places: &[Vec3], other: Soak) -> Self {
        let world = World::default();
        let mut water = Water::new(GRAIN);
        let half = Vec3::splat(0.5 * GRAIN);
        let one = GRAIN * GRAIN * GRAIN;
        water.most = 0.5 * one;
        for at in places {
            water.most += one;
            let part = Part {
                at: *at + half,
                ..Shape::Block { half }.into()
            };
            let came = water.fill(part, Vec3::ZERO, &world, &|_| f32::NAN);
            assert!((came / one - 1.0).abs() < 1e-3, "{came}");
        }
        Self {
            water,
            wetness: Wetness {
                other,
                ..Wetness::default()
            },
            world,
        }
    }

    fn pass(&mut self, ground: &dyn Fn(Vec2) -> f32) {
        self.water.step(TICK, &mut self.world, ground);
        self.wetness
            .step(TICK, &mut Drops::default(), &self.world, ground);
        self.wetness.dip(&mut self.water, &self.world, ground);
    }
}

#[test]
fn a_touch_is_wet_as_wide_as_it_is_and_no_deeper_than_that() {
    for deep in [0.0, 1.0] {
        let cliff = |at: Vec2| if at.x > 0.001 { -deep } else { 0.0 };
        let mut wets = Wets::new(&[Vec3::Y * 0.5 * GRAIN], SOAK);
        wets.pass(&cliff);
        let touches = wets.water.touches();
        assert_eq!(touches.len(), 1, "{deep}");
        let at = touches[0].at;
        let share = wets.wetness.volume() / (COAT * GRAIN * GRAIN);
        let least = if deep > 0.0 { 0.4 } else { 0.7 };
        assert!(share > least && share < 1.001, "{deep}: {share}");
        for stain in wets.wetness.stains().each() {
            assert!(stain.at.distance(at) < GRAIN, "{deep}: {stain:?} {at}");
        }
    }
}

#[test]
fn a_touch_takes_no_more_than_there_is() {
    let thirsty = Soak {
        holds: 0.02,
        soaks: 1.0,
        ..SOAK
    };
    let mut wets = Wets::new(&[Vec3::Y * 0.5 * GRAIN], thirsty);
    let came = wets.water.volume();
    let mut ticks = 0;
    while wets.water.volume() > 0.0 {
        wets.pass(&|_| 0.0);
        let all = wets.water.volume() + wets.wetness.volume();
        assert!((all / came - 1.0).abs() < 1e-5, "{ticks}: {all} {came}");
        ticks += 1;
        assert!(ticks < 2000, "{all}");
    }
}

#[test]
fn all_that_is_touched_gets_wet_however_few_places_there_may_be() {
    let places = [0.0, 1.0, 2.0, 3.0].map(|x| Vec3::new(x, 0.5 * GRAIN, 0.0));
    let mut wets = Wets::new(&places, SOAK);
    wets.wetness.most = 12;
    wets.pass(&|_| 0.0);
    let stains = wets.wetness.stains();
    for place in places {
        let near = stains.each().iter().any(|own| own.at.distance(place) < 0.1);
        assert!(near, "{place} {stains:?}");
    }
    assert!(stains.each().len() <= 12);
}
