use loom_solid::{Axis, Solid, SolidError, circle};

fn flat(outline: &[[f64; 2]]) -> Option<SolidError> {
    Solid::pulled(outline, Axis::Z, 0.0, 1.0).err()
}

#[test]
fn an_outline_that_is_no_single_flat_shape_is_refused() {
    let star: Vec<[f64; 2]> = (0..5)
        .map(|k| circle([0.0; 2], 5.0, 5)[k * 2 % 5])
        .collect();
    let eight = [[0.0, 0.0], [4.0, 4.0], [4.0, 0.0], [0.0, 4.0]];
    let uneven_eight = [[0.0, 0.0], [6.0, 4.0], [6.0, 0.0], [0.0, 2.0]];
    let pinched = [
        [0.0, 0.0],
        [4.0, 0.0],
        [2.0, 2.0],
        [4.0, 4.0],
        [0.0, 4.0],
        [2.0, 2.0],
    ];
    let on_its_edge = [[0.0, 0.0], [4.0, 0.0], [4.0, 4.0], [2.0, 0.0], [0.0, 4.0]];
    let twice_round = [
        [0.0, 0.0],
        [4.0, 0.0],
        [0.0, 4.0],
        [0.0, 0.0],
        [4.0, 0.0],
        [0.0, 4.0],
    ];
    for outline in [
        &star[..],
        &eight,
        &uneven_eight,
        &pinched,
        &on_its_edge,
        &twice_round,
    ] {
        assert_eq!(flat(outline), Some(SolidError::Outline), "{outline:?}");
        let moved: Vec<[f64; 2]> = outline.iter().map(|[x, y]| [*x, y + 6.0]).collect();
        assert_eq!(
            Solid::spun(&moved, Axis::X, [0.0; 2], 8).err(),
            Some(SolidError::Outline)
        );
    }
}

#[test]
fn an_outline_without_an_inside_is_refused() {
    let line = [[0.0, 0.0], [1.0, 1.0], [2.0, 2.0]];
    for outline in [
        &[][..],
        &[[1.0, 1.0]],
        &[[0.0, 0.0], [1.0, 0.0]],
        &line,
        &[[3.0, 3.0]; 4],
    ] {
        assert_eq!(flat(outline), Some(SolidError::Outline), "{outline:?}");
    }
    assert_eq!(
        Solid::block([0.0; 3], [1.0, 1.0, 0.0]).err(),
        Some(SolidError::Outline)
    );
    assert_eq!(
        Solid::block([0.0; 3], [0.0, 1.0, 1.0]).err(),
        Some(SolidError::Outline)
    );
}

#[test]
fn a_place_that_is_no_number_or_too_far_away_is_refused() {
    let most = 1024.0;
    assert!(Solid::block([-most; 3], [most; 3]).is_ok());
    for far in [
        most + 1e-4,
        -most - 1e-4,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NAN,
    ] {
        let error = Some(SolidError::TooFar);
        assert_eq!(Solid::block([0.0; 3], [1.0, far, 1.0]).err(), error);
        assert_eq!(Solid::block([0.0, 0.0, far], [1.0; 3]).err(), error);
        assert_eq!(
            Solid::bar([0.0; 3], [0.0, far, 0.0], [1.0; 2], 8).err(),
            error
        );
        assert_eq!(
            Solid::spun(
                &[[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]],
                Axis::X,
                [far, 0.0],
                8
            )
            .err(),
            error
        );
        assert_eq!(
            Solid::block([0.0; 3], [1.0; 3])
                .unwrap()
                .moved([0.0, 0.0, far])
                .err(),
            error
        );
    }
    let block = Solid::block([1000.0; 3], [1010.0; 3]).unwrap();
    assert!(block.moved([14.0; 3]).is_ok());
    assert_eq!(
        block.moved([0.0, 14.1, 0.0]).err(),
        Some(SolidError::TooFar)
    );
}

#[test]
fn something_round_that_cannot_be_laid_in_its_parts_is_refused() {
    let error = Some(SolidError::Round);
    let outline = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]];
    for parts in [0, 1, 2] {
        assert_eq!(Solid::spun(&outline, Axis::X, [0.0; 2], parts).err(), error);
        assert_eq!(Solid::bar([0.0; 3], [1.0; 3], [1.0; 2], parts).err(), error);
    }
    let (start, end) = ([0.0; 3], [1.0; 3]);
    for radii in [
        [0.0, 0.0],
        [-1.0, 1.0],
        [1.0, -1.0],
        [1e-4, 1e-4],
        [1.0, 1e-4],
        [f64::NAN, 1.0],
    ] {
        assert!(Solid::bar(start, end, radii, 64).is_err(), "{radii:?}");
    }
    assert_eq!(Solid::bar(start, start, [1.0; 2], 8).err(), error);
    assert_eq!(
        Solid::spun(
            &[[0.0, 1e-4], [1.0, 1e-4], [1.0, 1.0]],
            Axis::X,
            [0.0; 2],
            64
        )
        .err(),
        error
    );
}

#[test]
fn an_outline_behind_the_line_it_is_spun_round_is_refused() {
    let outline = [[0.0, -0.1], [1.0, 2.0], [0.0, 2.0]];
    assert_eq!(
        Solid::spun(&outline, Axis::X, [0.0; 2], 8).err(),
        Some(SolidError::Outline)
    );
}

#[test]
fn an_outline_that_turns_back_along_itself_is_refused() {
    let (low, high) = ([[0.0, 1.0], [10.0, 1.0]], [[10.0, 5.0], [0.0, 5.0]]);
    let spike = |tip: f64| {
        vec![
            low[0],
            low[1],
            high[0],
            [5.0, 5.0],
            [5.0, tip],
            [5.0, 5.0],
            high[1],
        ]
    };
    let below = |more: &[[f64; 2]]| [&low[..1], more, &low[1..], &high].concat();
    for outline in [
        spike(-3.0),
        spike(3.0),
        spike(9.0),
        vec![low[0], low[1], high[0], [12.0, 5.0], high[1]],
        below(&[low[1], low[0]]),
        below(&[low[1], [5.0, 1.0]]),
        below(&[[6.0, 1.0], [3.0, 1.0]]),
    ] {
        for start in 0..outline.len() {
            let mut onward = outline.clone();
            onward.rotate_left(start);
            let back: Vec<[f64; 2]> = onward.iter().rev().copied().collect();
            for outline in [onward, back] {
                let spun = Solid::spun(&outline, Axis::X, [0.0; 2], 8).err();
                let both = [flat(&outline), spun];
                assert_eq!(both, [Some(SolidError::Outline); 2], "{outline:?}");
            }
        }
    }
}

#[test]
fn a_place_that_is_given_twice_in_a_row_is_no_fault() {
    let plain = [[0.0, 1.0], [10.0, 1.0], [10.0, 5.0], [0.0, 5.0]];
    for at in 0..plain.len() {
        let mut outline = plain.to_vec();
        outline.insert(at, plain[at]);
        outline.insert(at, plain[at]);
        assert_eq!(flat(&outline), None);
        outline.rotate_left(at + 1);
        assert_eq!(flat(&outline), None);
    }
}
