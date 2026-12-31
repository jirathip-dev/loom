use crate::thick::grid::{Grid, Shares};
use crate::thick::plane::{Plane, Sides};
use crate::{Kind, Part, Piece, Shape, Thing, World};
use glam::Vec3;
use std::collections::BTreeMap;

const WIDE: f32 = 0.5;
const NEAR: f32 = 0.25;

fn things() -> [Option<Thing>; 2] {
    let mut world = World::default();
    let ball = Part::from(Shape::Ball { radius: 1.0 });
    let id = world.add(Piece::new(Kind::Free, [ball]));
    [None, Some(id.into())]
}

fn wall(on: Option<Thing>, out: Vec3, foot: Vec3) -> Plane {
    Plane::new(on, [out.normalize(), foot], 0.5)
}

#[test]
fn it_is_as_far_as_the_way_straight_out_of_it() {
    let own = wall(None, Vec3::new(3.0, 4.0, 0.0), Vec3::new(1.0, 0.0, 0.0));
    let at = Vec3::new(2.0, 1.0, 5.0);
    assert!((own.off(at) - 1.4).abs() < 1e-6);
    let foot = own.foot_of(at);
    assert!(foot.distance(at - own.out * 1.4) < 1e-6);
    assert!(own.off(foot).abs() < 1e-6);
}

#[test]
fn a_thing_is_touched_where_it_was_found_and_the_ground_straight_under() {
    let at = Vec3::new(2.0, 1.0, 5.0);
    let due = [Vec3::new(2.0, 0.5, 5.0), Vec3::Y * 0.5];
    for (on, due) in things().into_iter().zip(due) {
        assert_eq!(wall(on, Vec3::Y, Vec3::Y * 0.5).met(at), due);
    }
}

#[test]
fn what_comes_at_it_is_stopped_and_rubs_and_what_sticks_is_slowed() {
    let mut own = wall(None, Vec3::Y, Vec3::ZERO);
    own.goes = Vec3::new(1.0, 0.5, 0.0);
    let near = |by: Vec3, due: [f32; 3]| {
        let due = Vec3::from_array(due);
        assert!(by.distance(due) < 1e-6, "{by} for {due}");
    };
    let falls = |x: f32| Vec3::new(x, -1.5, 0.0);
    near(own.stops(falls(1.0), 0.0, 0.0), [0.0, 2.0, 0.0]);
    near(own.stops(falls(1.0), 0.5, 0.0), [0.0, 1.5, 0.0]);
    near(own.stops(falls(4.0), 0.0, 0.0), [-1.0, 2.0, 0.0]);
    near(own.stops(falls(1.6), 0.0, 0.0), [-0.6, 2.0, 0.0]);
    near(own.stops(falls(4.0), 0.0, 0.3), [-1.3, 2.0, 0.0]);
    let leaves = Vec3::new(1.0, 2.5, 3.0);
    near(own.stops(leaves, 0.0, 0.0), [0.0, 0.0, 0.0]);
    near(own.stops(leaves, 0.0, 0.3), [0.0, -0.3, -0.3]);
    near(own.stops(leaves, 0.0, 9.0), [0.0, -2.0, -3.0]);
}

#[test]
fn a_sheet_is_crossed_only_from_plainly_one_side_to_plainly_the_other() {
    let [_, on] = things();
    let mut own = wall(on, Vec3::Y, Vec3::ZERO);
    let known = |front: f32| on.map(|on| (on, front));
    assert!(!own.is_behind(known(1.0)));
    own.front = Some(-0.9);
    assert!(own.is_behind(known(1.0)) && own.is_behind(known(0.6)));
    assert!(!own.is_behind(known(-1.0)) && !own.is_behind(known(0.5)));
    assert!(!own.is_behind(None));
    own.front = Some(-0.5);
    assert!(!own.is_behind(known(1.0)));
    own.front = Some(-0.9);
    own.on = None;
    assert!(!own.is_behind(known(1.0)));
    own.turn();
    assert_eq!((own.front, own.out), (Some(0.9), Vec3::NEG_Y));
}

fn part_of(all: &[(Vec3, Vec<Plane>)]) {
    let mut grid = Grid::default();
    let mut sides = Sides::default();
    let each: Vec<_> = all
        .iter()
        .map(|(at, _)| {
            let shares = Shares::new(*at, WIDE);
            let cell = grid.cell(&shares);
            (shares, grid.corners(cell))
        })
        .collect();
    let mut known = BTreeMap::new();
    for (number, ((at, walls), (shares, corners))) in all.iter().zip(&each).enumerate() {
        let mut own = *corners;
        sides.part((walls, NEAR), (number, *at, shares), (&mut own, &mut grid));
        for (corner, (was, now)) in corners.iter().zip(own).enumerate() {
            let side = [corner / 9, corner / 3 % 3, corner % 3];
            let place = Vec3::from_array([0, 1, 2].map(|way| at[way] + shares.off[side[way]][way]));
            let gaps = walls.iter().map(|wall| wall.off(place)).enumerate();
            let deepest = gaps.min_by(|a, b| a.1.total_cmp(&b.1));
            let deepest = deepest.filter(|own| (own.1 - NEAR).abs() > 1e-5);
            match deepest.filter(|own| own.1 < NEAR) {
                None => assert_eq!(*was, now, "{at} {place}"),
                Some((wall, _)) => {
                    assert_ne!(*was, now, "{at} {place}");
                    let own = &walls[wall];
                    let key = (*was, own.on, own.out.y > 0.0);
                    let off = own.off(*at);
                    let nearest = known.entry(key).or_insert((now, off, [number, wall]));
                    assert_eq!(nearest.0, now, "{at}");
                    if off < nearest.1 {
                        *nearest = (now, off, [number, wall]);
                    }
                }
            }
        }
    }
    assert_eq!(sides.each.len(), known.len());
    for (corner, off, by) in known.values() {
        let own = sides.each.iter().find(|own| own.corner == *corner);
        let own = own.unwrap();
        assert_eq!((own.off, own.by, own.push), (*off, *by, Vec3::ZERO));
    }
    let walled = sides.each.len();
    assert!(walled > 9, "{walled}");
    sides.clear();
    assert_eq!(sides.each.len(), 0);
}

#[test]
fn a_corner_behind_walls_is_that_of_the_matter_on_the_side_of_the_deepest() {
    let [none, on] = things();
    let floor = wall(none, Vec3::new(0.1, 1.0, 0.2), Vec3::Y * -0.13);
    let roof = wall(on, Vec3::new(-0.2, -1.0, 0.1), Vec3::Y * 0.41);
    let slope = wall(on, Vec3::new(0.8, 0.5, -0.3), Vec3::X * -0.2);
    let spots = (0_u8..24).map(|own| {
        let own = f32::from(own);
        let at = Vec3::new(own * 0.618, own * 0.414, own * 0.271);
        (at - at.floor()) * Vec3::new(0.7, 0.35, 0.7) - Vec3::Y * 0.05
    });
    let spots: Vec<Vec3> = spots.collect();
    for walls in [vec![floor], vec![floor, roof], vec![slope, roof, floor]] {
        let all: Vec<_> = spots.iter().map(|at| (*at, walls.clone())).collect();
        part_of(&all);
    }
    let level = wall(none, Vec3::Y, Vec3::ZERO);
    let tied = [0.1, 0.15].map(|x| (Vec3::new(x, 0.1, 0.1), vec![level]));
    part_of(&tied);
    let edge = [Vec3::X, Vec3::Y].map(|out| (Vec3::splat(0.1), vec![wall(on, out, Vec3::ZERO)]));
    part_of(&edge);
}
