use crate::drops::Before;
use crate::thick::Matter;
use crate::thick::flow::{CROSSED, Crumb, Flow, LEAST, Sizes, found, is_second};
use crate::thick::strain::Bearing;
use crate::water::Goers;
use crate::{Cloth, Kind, Panel, Part, Piece, Shape, Soft, Thing, World};
use glam::{DVec3, Vec2, Vec3};
use std::collections::BTreeSet;

const H: f32 = 1.0 / 64.0;
const GRAIN: f32 = 0.1;
const HEAVY: f32 = 2.0;

struct Stage {
    world: World,
    crumbs: Vec<Crumb>,
    flow: Flow,
    goers: Goers,
}

fn floor() -> World {
    let mut world = World::default();
    let half = Vec3::new(5.0, 1.0, 5.0);
    let at = Vec3::NEG_Y;
    let slab = Part {
        at,
        ..Part::from(Shape::Block { half })
    };
    world.add(Piece::new(Kind::Fixed, [slab]));
    world
}

fn ball() -> World {
    let mut world = World::default();
    let ball = Part {
        at: Vec3::Y * -0.5,
        density: 1.0,
        ..Part::from(Shape::Ball { radius: 0.5 })
    };
    world.add(Piece::new(Kind::Free, [ball]));
    world
}

fn sheet() -> World {
    let mut world = World::default();
    let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
    let corners = corners.map(|(x, z)| Vec3::new(x, 0.0, z));
    let of = Cloth {
        grain: 0.5,
        ..Cloth::default()
    };
    world.add_soft(Soft::cloth([Panel::Four(corners)], of));
    world
}

fn none(_: Vec2) -> f32 {
    f32::NAN
}

impl Stage {
    fn new(world: World, crumbs: Vec<Crumb>) -> Self {
        let matter = Matter {
            density: HEAVY / (GRAIN * GRAIN * GRAIN),
            ..Matter::default()
        };
        let of = Sizes {
            from: DVec3::ZERO,
            grain: GRAIN,
            h: H,
            gravity: Vec3::ZERO,
            bearing: Bearing::new(matter, [GRAIN, H]),
            fast: 0.0,
        };
        let known = (&Before::default(), &Vec::new());
        let goers = Goers::new(&world, known, [H, HEAVY, GRAIN, H, H], &|_| true);
        let flow = Flow::new(of, crumbs.len());
        let mut own = Self {
            world,
            crumbs,
            flow,
            goers,
        };
        own.look();
        own
    }

    fn look(&mut self) {
        let hard = self.world.pieces().map(|own| Thing::Piece(own.0));
        let soft = self.world.softs().map(|own| Thing::Soft(own.0));
        let near: BTreeSet<Thing> = hard.chain(soft).collect();
        let mut before = Before::default();
        let around = found(&self.world, &none, (&mut before, H), &near);
        self.flow
            .look(&mut self.crumbs, &around, &self.world, &mut self.goers);
    }

    fn come(&mut self) {
        self.flow.come(&self.crumbs, &mut self.goers);
        self.flow.grid.even(Vec3::ZERO);
    }
}

fn at(grains: f32, goes: Vec3) -> Crumb {
    Crumb::new(Vec3::Y * grains * GRAIN, goes)
}

fn is_about(own: f32, due: f32) {
    assert!((own - due).abs() < 1e-5, "{own} for {due}");
}

#[test]
fn a_place_goes_as_far_before_it_is_looked_at_again_as_what_is_near_it_has_it() {
    let each = [4.0, 2.0, 20.0].map(|own| at(own, Vec3::ZERO));
    let mut stage = Stage::new(floor(), each.to_vec());
    for (own, due) in stage.flow.beside.iter().zip([0.0875, 0.05, 0.1]) {
        assert_eq!(own.left, 1.0);
        is_about(own.far, due);
    }
    for (own, left) in stage.flow.beside.iter_mut().zip([0.5, 0.75, 1.0]) {
        own.planes.clear();
        own.left = left;
    }
    stage.look();
    let each = stage.flow.beside.iter();
    let each: Vec<_> = each.map(|own| (own.left, own.planes.len())).collect();
    assert_eq!(each, [(1.0, 1), (0.75, 0), (1.0, 0)]);
}

#[test]
fn what_is_found_just_across_a_sheet_is_put_back_to_its_side() {
    for side in [1.0, -1.0] {
        let mut stage = Stage::new(sheet(), vec![at(0.6 * side, Vec3::ZERO)]);
        stage.crumbs[0].at.y = -0.02 * side;
        stage.flow.beside[0].left = 0.0;
        stage.look();
        let high = stage.crumbs[0].at.y * side;
        assert!((0.029..0.034).contains(&high), "{high}");
    }
}

#[test]
fn what_is_found_two_grains_past_a_sheet_went_around_it() {
    let far = CROSSED * GRAIN;
    let found_at = |high: f32| {
        let mut stage = Stage::new(sheet(), vec![at(0.6, Vec3::ZERO)]);
        stage.crumbs[0].at.y = high;
        stage.flow.beside[0].left = 0.0;
        stage.look();
        (stage.crumbs[0].at, stage.flow.beside[0].planes[0])
    };
    let (_, past) = found_at(-far * 1.2);
    let edge = (past.foot.y - far).to_bits();
    let stays = (edge - 32..edge + 32).map(f32::from_bits).any(|high| {
        let (at, plane) = found_at(high);
        at.y.to_bits() == high.to_bits() && plane.off(at).to_bits() == far.to_bits()
    });
    assert!(stays);
}

#[test]
fn soft_things_are_looked_at_again_in_every_second_step() {
    assert_eq!(
        [1.0, 2.0, 3.0, 4.0].map(is_second),
        [false, true, false, true]
    );
}

#[test]
fn it_sticks_to_a_wall_that_is_a_quarter_of_a_grain_further_than_it_rests() {
    for (high, sticks) in [(0.7, true), (0.8, false)] {
        let mut stage = Stage::new(floor(), vec![at(high, Vec3::X)]);
        stage.come();
        stage.flow.wall(&mut stage.goers);
        let sides = &stage.flow.sides.each;
        assert!(!sides.is_empty());
        for own in sides {
            assert_eq!(own.push.x < 0.0, sticks, "{high}: {}", own.push);
        }
    }
}

#[test]
fn next_to_nothing_is_stopped_as_by_what_cannot_move() {
    let mut stage = Stage::new(ball(), vec![at(0.3, Vec3::NEG_Y)]);
    stage.come();
    let mut due = Vec::new();
    for side in &stage.flow.sides.each {
        let own = stage.flow.grid.one(side.corner).unwrap();
        own.w = LEAST * HEAVY;
        let plane = &stage.flow.beside[0].planes[0];
        let comes = (side.off - 0.5 * GRAIN) / H;
        let clings = stage.flow.of.clings();
        due.push(plane.stops(own.truncate(), comes.max(0.0), clings));
    }
    stage.flow.wall(&mut stage.goers);
    let push = stage.flow.sides.each.iter().map(|own| own.push);
    assert_eq!(push.collect::<Vec<_>>(), due);
}

#[test]
fn a_place_is_looked_at_again_the_sooner_the_nearer_a_wall_it_goes_past() {
    let mut stage = Stage::new(floor(), vec![at(4.0, Vec3::NEG_Y * 2.0)]);
    stage.flow.go(&mut stage.crumbs, &mut stage.goers);
    is_about(stage.crumbs[0].velocity.y, -2.0);
    is_about(stage.flow.beside[0].left, 1.0 - 2.0 / 0.0875 * H);
}

#[test]
fn what_lies_close_is_told_and_so_is_what_was_pushed() {
    let each = [(0.7, 0.0), (0.8, 1.0), (0.9, 2.0)];
    let each = each.map(|(high, x)| Crumb::new(Vec3::new(x, high * GRAIN, 0.0), Vec3::ZERO));
    let mut stage = Stage::new(floor(), each.to_vec());
    stage.flow.beside[2].planes[0].push = Vec3::NEG_Y;
    let told = stage
        .flow
        .told(&stage.crumbs, &stage.goers, (&stage.world, 0.5));
    let told = told.iter().map(|own| (own.at.x, own.push.y));
    let mut told: Vec<_> = told.collect();
    told.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert_eq!(told, [(0.0, 0.0), (2.0, -2.0)]);
}

#[test]
fn what_a_wall_holds_off_it_pushes_that_as_hard() {
    let mut speeds = Vec::new();
    for held in [true, false] {
        let mut stage = Stage::new(ball(), vec![at(0.2, Vec3::NEG_Y)]);
        let mut planes = std::mem::take(&mut stage.flow.beside[0].planes);
        let grip = planes[0].grip.unwrap();
        if held {
            let (crumb, goers) = (&mut stage.crumbs[0], &mut stage.goers);
            stage.flow.of.hold(crumb, &mut planes, goers);
            is_about(crumb.velocity.y, 0.0);
            is_about(crumb.at.y, 0.03);
            is_about(planes[0].push.y, -HEAVY);
        } else {
            let push = Vec3::Y * (H / GRAIN);
            stage.goers.hits_with(&grip, push, (1.0, None));
        }
        stage.goers.settle();
        speeds.push(stage.goers.speed(&grip).y);
    }
    assert!(speeds[0] < -0.1);
    is_about(speeds[0], speeds[1]);
}

#[test]
fn a_plane_on_something_soft_stays_where_it_was_tied_to_that() {
    let mut stage = Stage::new(sheet(), vec![at(0.6, Vec3::ZERO)]);
    stage.goers.goes_on([0.0, 1.0]);
    let from = DVec3::new(1.0, 2.0, 4.0);
    let mut plane = stage.flow.beside[0].planes[0];
    plane.foot = Vec3::new(0.5, 0.25, -0.5);
    let mut plane = plane.tied(plane.grip, &stage.goers, from);
    plane.follow(&stage.goers, from);
    let off = plane.foot.distance(Vec3::new(0.5, 0.25, -0.5));
    assert!(off < 1e-5, "{}", plane.foot);
}

#[test]
fn only_what_is_pulled_down_onto_the_matter_is_let_down_into_it() {
    let stage = Stage::new(ball(), vec![at(0.3, Vec3::ZERO)]);
    let plane = &stage.flow.beside[0].planes[0];
    let backs = [1.0, 0.0, -1.0].map(|up| plane.back(Vec3::Y * up));
    assert_eq!(backs, [0.1, 0.0, 0.0]);
}
