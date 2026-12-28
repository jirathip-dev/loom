use super::things::{ball, block, moved, placed, sides, some, still, turned, vertex};
use super::{FAR, sound};
use crate::cases::Cases;
use crate::touch::near::Open;
use crate::touch::{Level, Posed, Touchable, touch};
use glam::{Mat4, Vec2, Vec3};

const LEVELS: [Level; 2] = [Level::Exact, Level::LIVE];

fn ground(points: &[Vec3], triangles: &[[u32; 3]]) -> Touchable {
    let vertices: Vec<_> = points.iter().map(|at| vertex(*at, Vec3::Y)).collect();
    Touchable::ground(&vertices, triangles.as_flattened())
}

fn wedge() -> Touchable {
    let top = [Vec3::ZERO, Vec3::Z, Vec3::X];
    let points = [top, top.map(|at| at - Vec3::Y * 0.2)].concat();
    let sides = [
        [0, 3, 4],
        [0, 4, 1],
        [1, 4, 5],
        [1, 5, 2],
        [2, 5, 3],
        [2, 3, 0],
    ];
    ground(&points, &[&[[0, 1, 2], [3, 5, 4]][..], &sides].concat())
}

fn sheet(both: bool) -> Touchable {
    let points = [Vec3::ZERO, Vec3::Z, Vec3::X, Vec3::new(1.0, 0.0, 1.0)];
    let up = [[0, 1, 2], [2, 1, 3]];
    let down = up.map(|[a, b, c]| [a, c, b]);
    let count = if both { 2 } else { 0 };
    ground(&points, &[&up[..], &down[..count]].concat())
}

fn deep_at_any_reach(thing: &Posed, ground: &Posed, want: f32, name: &str) {
    for level in LEVELS {
        for reach in [0.0, 5.0, FAR] {
            let name = format!("{name}, {level:?}, {reach}");
            let gap = touch(thing, ground, reach, level).expect(&name).skin;
            assert!((gap.gap + want).abs() < 5e-3, "{name}: {gap:?}, not {want}");
            sound(&gap, [thing, ground], &name);
            let back = touch(ground, thing, reach, level).expect(&name).skin;
            assert!((back.gap + want).abs() < 5e-3, "{name}: {back:?}");
        }
    }
}

#[test]
fn what_is_under_a_closed_slab_of_ground_is_inside_it() {
    let slab = still(&wedge());
    let bead = |y: f32| moved(&ball(0.1), Vec3::new(0.25, y, 0.25));
    deep_at_any_reach(&bead(-1.0), &slab, 0.9, "a ball under a slab");
    deep_at_any_reach(&bead(-0.05), &slab, 0.15, "a ball in a slab");
    let crate_ = moved(&block(Vec3::splat(0.05)), Vec3::new(0.25, -1.0, 0.25));
    deep_at_any_reach(&crate_, &slab, 0.85, "a block under a slab");
    let above = touch(&bead(0.5), &slab, FAR, Level::Exact).unwrap().skin;
    assert!((above.gap - 0.4).abs() < 1e-6, "{above:?}");
}

#[test]
fn what_is_under_ground_with_two_sides_is_inside_it() {
    let bead = moved(&ball(0.1), Vec3::new(0.25, -1.0, 0.25));
    for both in [false, true] {
        let ground = still(&sheet(both));
        deep_at_any_reach(&bead, &ground, 1.1, &format!("two sides: {both}"));
    }
}

#[test]
fn ground_has_what_is_under_each_of_its_edges_and_nothing_beside_them() {
    let places = [0.0, 0.5, 1.0].map(|x| [0.0, 0.5, 1.0].map(|z| Vec3::new(x, -1.0, z)));
    let flat = [false, true].map(|both| still(&sheet(both)));
    let hall = {
        let (points, triangles) = sides(Vec3::new(0.5, 0.1, 0.5));
        let up = Vec3::new(0.5, -0.1, 0.5);
        let points: Vec<Vec3> = points.iter().map(|at| *at + up).collect();
        still(&ground(&points, &triangles))
    };
    for (own, want) in flat.iter().map(|flat| (flat, 1.1)).chain([(&hall, 0.9)]) {
        for at in places.concat() {
            deep_at_any_reach(&moved(&ball(0.1), at), own, want, &format!("under {at}"));
            let out = (at - Vec3::new(0.5, -1.0, 0.5)) * 2e-3;
            let beside = moved(&ball(0.1), at + out);
            let gap = touch(&beside, own, FAR, Level::Exact).unwrap().skin.gap;
            let is_out = out != Vec3::ZERO;
            assert_eq!(gap > 0.0, is_out, "beside {at}: {gap}");
        }
    }
    let hole = |at: Vec2| (at.length() > 0.1).then_some(0.0);
    let torn = still(&Touchable::heights(
        hole,
        Vec2::splat(-2.0),
        Vec2::splat(2.0),
        1.0,
    ));
    for x in [-1.0, 1.0] {
        let at = Vec3::new(x, -1.0, 0.0);
        deep_at_any_reach(
            &moved(&ball(0.1), at),
            &torn,
            1.1,
            "under the edge of a hole",
        );
    }
    let middle = moved(&ball(0.1), Vec3::Y * -1.0);
    assert!(touch(&middle, &torn, FAR, Level::Exact).unwrap().skin.gap > 0.0);
}

#[test]
fn a_post_along_under_an_edge_of_the_ground_is_under_it_at_every_side() {
    let mut cases = Cases::new(311);
    for _ in 0..60 {
        let [wide, near, far] = some(&mut cases, 1.0).abs().to_array();
        let wide = wide + 0.1;
        let flat = Touchable::heights(|_| Some(0.0), Vec2::splat(-wide), Vec2::splat(wide), wide);
        let flat = still(&flat);
        for (off, turned) in [-wide, 0.0, wide]
            .map(|off| [(off, false), (off, true)])
            .concat()
        {
            let ends = [-wide - near - 0.1, wide * 3.5 + far].map(|far| {
                let [x, z] = if turned { [far, off] } else { [off, far] };
                Vec3::new(x, -1.0, z)
            });
            let post = still(&Touchable::hull(&ends, &[[0, 1, 1]], 0.1));
            deep_at_any_reach(&post, &flat, 1.1, &format!("{ends:?}"));
        }
    }
}

#[test]
fn an_upright_triangle_of_ground_has_nothing_under_it() {
    let points = [Vec3::ZERO, Vec3::X, Vec3::new(0.3, 1.0, 0.0)];
    let wall = still(&ground(&points, &[[0, 1, 2]]));
    let bead = moved(&ball(0.1), Vec3::new(0.3, -1.0, 0.0));
    let gap = touch(&bead, &wall, FAR, Level::Exact).unwrap().skin.gap;
    assert!((gap - 0.9).abs() < 1e-6, "{gap}");
}

fn over(roof: [Vec3; 3], at: Vec3) -> Option<bool> {
    let [a, b, c] = roof.map(Vec3::as_dvec3);
    let p = at.as_dvec3();
    let up = (b - a).cross(c - a);
    let side = |from: glam::DVec3, to: glam::DVec3| {
        let way = (to - from).cross(p - from);
        way.y * up.y.signum()
    };
    let least = side(a, b).min(side(b, c)).min(side(c, a));
    let drop = up.dot(a - p) / up.y;
    let sure = least.abs() > 1e-9 && drop.abs() > 1e-9 && up.y.abs() > 1e-9;
    sure.then_some(least > 0.0 && drop > 0.0)
}

#[test]
fn a_place_is_in_the_ground_when_any_triangle_is_over_it() {
    let mut cases = Cases::new(292);
    let (mut under, mut out) = (0, 0);
    for case in 0..400_u32 {
        let count = 1 + case % 7;
        let points: Vec<Vec3> = (0..count * 3).map(|_| some(&mut cases, 1.0)).collect();
        let faces: Vec<[u32; 3]> = (0..count).map(|i| [0, 1, 2].map(|j| i * 3 + j)).collect();
        let soup = still(&ground(&points, &faces));
        for _ in 0..20 {
            let at = some(&mut cases, 1.0) - Vec3::Y * 0.3;
            let (roofs, _) = points.as_chunks::<3>();
            let seen: Option<Vec<bool>> = roofs.iter().map(|roof| over(*roof, at)).collect();
            let Some(seen) = seen else { continue };
            let want = seen.contains(&true);
            let body = soup.skin().body();
            let found = body.around(at.as_dvec3(), &mut Open::new());
            assert_eq!(found, want, "case {case}: {at}");
            under += u32::from(want);
            out += u32::from(!want);
        }
    }
    assert!(under > 1_000 && out > 1_000, "{under} {out}");
}

#[test]
fn a_rough_look_at_ground_with_a_thickness_is_as_right_as_it_says() {
    let slab = still(&wedge());
    let mut cases = Cases::new(310);
    let mut deep = 0;
    for case in 0..80 {
        let half = some(&mut cases, 0.2).abs() + 0.05;
        let at = some(&mut cases, 0.6) + Vec3::new(0.3, -0.4, 0.3);
        let thing = placed(&block(half), turned(&mut cases), at);
        let gap = |level| touch(&thing, &slab, FAR, level).unwrap().skin.gap;
        let (exact, rough) = (gap(Level::Exact), gap(Level::LIVE));
        assert!(
            (exact - rough).abs() < 5.3e-3,
            "case {case}: {exact} {rough}"
        );
        deep += u32::from(exact < 0.0);
    }
    assert!(deep > 30 && deep < 80, "{deep}");
}

#[test]
fn a_mask_and_a_bent_hull_go_by_the_corners_of_its_triangles() {
    let (points, triangles) = sides(Vec3::splat(0.5));
    let hull = Touchable::hull(&points, &triangles, 0.0);
    let corners = || triangles.as_flattened().iter();
    let at = |i: &u32| points[usize::try_from(*i).unwrap()];
    let bent = |up: Vec3| {
        corners()
            .map(|i| vertex(at(i) + up, up))
            .collect::<Vec<_>>()
    };
    let raised = hull.bent(Mat4::IDENTITY, &bent(Vec3::Y)).unwrap();
    let bead = moved(&ball(0.1), Vec3::Y * 2.0);
    let gap = touch(&bead, &raised, FAR, Level::Exact).unwrap().skin.gap;
    assert!((gap - 0.4).abs() < 1e-6, "{gap}");
    let shared: Vec<_> = points.iter().map(|at| vertex(*at, Vec3::Y)).collect();
    assert!(hull.bent(Mat4::IDENTITY, &shared).is_none());

    let top = |face: &[u32; 3]| face.iter().all(|i| at(i).y > 0.0);
    let mask: Vec<f32> = triangles
        .iter()
        .flat_map(|face| [f32::from(u8::from(top(face))); 3])
        .collect();
    let mossy = still(&hull.with_coat(&super::things::upright(0.05), &mask));
    for (way, tall) in [(Vec3::Y, 0.05), (Vec3::NEG_Y, 0.0)] {
        let bead = moved(&ball(0.1), way);
        let met = touch(&bead, &mossy, FAR, Level::Exact).unwrap();
        let grown = met.skin.gap - met.tips.unwrap().gap;
        assert!((grown - tall).abs() < 1e-5, "{way}: {grown}");
    }
}

#[test]
fn a_post_along_under_a_slanting_edge_is_as_deep_at_any_reach() {
    let one = still(&ground(
        &[Vec3::ZERO, Vec3::Z * 3.0, Vec3::X * 2.0],
        &[[0, 1, 2]],
    ));
    let ends = [Vec3::new(-2.0, -1.0, 6.0), Vec3::new(10.0, -1.0, -12.0)];
    let post = still(&Touchable::hull(&ends, &[[0, 1, 1]], 0.1));
    deep_at_any_reach(&post, &one, 1.1, "a slanting edge");
    let mut cases = Cases::new(3101);
    for case in 0..150 {
        let mut whole = |most: u16| f32::from(cases.below(most)) + 1.0;
        let way = Vec3::new(whole(9), 0.0, -whole(9));
        let from = Vec3::new(whole(40) - 20.0, 0.0, whole(40) - 20.0);
        let side = Vec3::new(whole(5), 0.0, whole(5));
        let edge = still(&ground(&[from, from + side, from + way], &[[0, 1, 2]]));
        let ends = [from - way * whole(7), from + way * (whole(7) + 1.0)];
        let ends = ends.map(|at| at - Vec3::Y);
        let post = still(&Touchable::hull(&ends, &[[0, 1, 1]], 0.1));
        deep_at_any_reach(&post, &edge, 1.1, &format!("case {case}: {ends:?}"));
        let out = side.normalize() * -1e-3;
        let beside = moved(&Touchable::hull(&ends, &[[0, 1, 1]], 0.1), out);
        let gap = touch(&beside, &edge, FAR, Level::Exact).unwrap().skin.gap;
        assert!((gap - 0.9).abs() < 1e-3, "beside, case {case}: {gap}");
    }
}
