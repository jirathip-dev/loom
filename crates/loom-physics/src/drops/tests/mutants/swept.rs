use crate::drops::path::Path;
use crate::drops::swept::{Look, swept};
use glam::{DVec3, Vec3};

fn way(first: f32, bend: f32) -> Path {
    Path {
        from: DVec3::ZERO,
        first: Vec3::Y * first,
        bend: Vec3::Y * bend,
    }
}

fn floor(path: &Path, gap: f32, first: f32, bend: f32) -> impl Fn(f32) -> Look {
    let path = *path;
    move |share| Look {
        gap: gap + path.by(share).y - (first + bend * share) * share,
        out: Vec3::Y,
        speed: Vec3::Y * (first + 2.0 * bend * share),
        comes: [first + 2.0 * bend * share, bend],
    }
}

#[test]
fn it_touches_just_when_the_two_come_together() {
    for ([first, bend], gap, [up, more], right) in [
        ([-1.0, 0.0], 1.0, [1.0, 0.0], Some(0.5)),
        ([-1.0, 0.0], 1.0, [0.0, 0.0], Some(1.0)),
        ([0.0, 0.0], 1.0, [0.0, 1.0], Some(1.0)),
        ([0.0, -1.0], 1.0, [0.0, 0.0], Some(1.0)),
        ([-1.0, 0.0], 1.5, [0.0, 0.0], None),
        ([1.0, 0.0], 1.0, [3.0, 0.0], Some(0.5)),
        ([3.0, 0.0], 1.0, [1.0, 0.0], None),
        ([1.0, -1.0], 0.0, [0.0, 0.0], Some(1.0)),
        ([1.0, 0.0], 0.0, [0.0, 0.0], None),
        ([-1.0, 0.0], 0.0, [0.0, 0.0], Some(0.0)),
    ] {
        let path = way(first, bend);
        let told = swept(&path, [0.0, 9.0], floor(&path, gap, up, more));
        assert_eq!(told, right, "{first} {bend} {gap} {up} {more}");
    }
}

#[test]
fn one_further_in_it_than_deep_touches_it_though_it_leaves() {
    let path = way(1.0, 0.0);
    for (gap, right) in [(-0.625, Some(0.0)), (-0.5, None), (-0.125, None)] {
        let told = swept(&path, [0.0, 0.5], floor(&path, gap, 0.0, 0.0));
        assert_eq!(told, right, "{gap}");
    }
    let near = |gap: f32| {
        let path = way(-0.0625, 0.0);
        swept(&path, [0.25, 9.0], floor(&path, gap, 0.0, 0.0))
    };
    assert_eq!([near(0.25), near(0.5)], [Some(0.0), None]);
}

#[test]
fn what_leaves_and_is_there_again_at_once_is_looked_at_a_little_later() {
    let path = way(0.001, -1.0);
    let told = swept(&path, [0.0, 9.0], floor(&path, 0.0, 0.0, 0.0));
    assert_eq!(told, Some(1.0 / 128.0));
}

fn turning(gap: f32, far: f32) -> (Path, impl Fn(f32) -> Look) {
    let path = way(0.0, 0.0);
    let look = move |share: f32| Look {
        gap: gap - far * share,
        out: Vec3::Y,
        speed: Vec3::Y * far,
        comes: [1.0, 0.0],
    };
    (path, look)
}

#[test]
fn what_comes_much_slower_than_it_may_touches_only_if_it_gets_there() {
    const SMALL: f32 = 1.0 / 4096.0;
    for (gap, far, right) in [
        (0.0005, 0.001, Some(0.5)),
        (0.0005, 0.0006, Some(0.0005 / 0.0006)),
        (0.0005, 0.000_501, Some(0.0005 / 0.000_501)),
        (0.0005, 0.000_499, None),
        (0.0005, 0.0, None),
        (0.00001, 0.0, None),
        (0.0001, 0.000_099, None),
    ] {
        let (path, look) = turning(gap, far);
        let told = swept(&path, [0.0, 9.0], look);
        let off = told.zip(right).map(|(told, right)| (told - right).abs());
        assert_eq!(told.is_some(), right.is_some(), "{gap} {far} {told:?}");
        assert!(
            off.is_none_or(|off| off < SMALL * 0.01),
            "{told:?} {right:?}"
        );
        if let Some(told) = told {
            let there = [told.next_down(), told].map(|share| gap - far * share <= 0.0);
            assert_eq!(there, [false, true], "the very first: {told}");
        }
    }
}

#[test]
fn it_looks_no_more_often_than_it_has_to_and_never_for_ever() {
    let count = std::cell::Cell::new(0);
    let (path, look) = turning(1e-6, 0.0);
    let told = swept(&path, [0.0, 9.0], |share| {
        count.set(count.get() + 1);
        look(share)
    });
    assert_eq!((told, count.get()), (None, 256 + 4095));
    let path = way(-1.0, 0.0);
    let look = floor(&path, 1.0, 0.0, 0.0);
    count.set(0);
    let told = swept(&path, [0.25, 9.0], |share| {
        count.set(count.get() + 1);
        look(share)
    });
    assert_eq!(
        (told, count.get()),
        (Some(1.0), 2),
        "just where it meets the plane"
    );
}
