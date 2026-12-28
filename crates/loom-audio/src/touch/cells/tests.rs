use super::*;

const REACH: f32 = 3.0;

fn drawn(chances: &mut Chances, x: f64) -> u64 {
    chances.near([x, 0.0, 0.0], REACH).bits()
}

#[test]
fn a_cell_is_where_its_side_says_on_both_sides_of_nothing() {
    let nth = |ns: [f64; 3]| ns.map(ordered);
    assert_eq!(cell([0.0, 1.9, 2.0], 2.0), nth([0.0, 0.0, 1.0]));
    assert_eq!(cell([-0.1, -2.0, -2.1], 2.0), nth([-1.0, -1.0, -2.0]));
    assert_eq!(cell([-0.0, 1e-9, -1e9], 0.0), nth([0.0, 1e-9, -1e9]));
    assert!(cell([-2.0, -1.0, 1.0], 1.0).is_sorted_by(|one, next| one < next));
}

#[test]
fn two_places_farther_apart_than_reach_never_share_a_cell() {
    let corner = SIDE_TO_REACH * 3.0_f64.sqrt();
    assert!((0.95..1.0).contains(&corner), "{corner}");
}

#[test]
fn a_place_draws_its_own_numbers_whatever_others_draw() {
    let mut alone = Chances::new(Seed(1));
    let want = [0; 5].map(|_| drawn(&mut alone, 0.1));
    let mut all = Chances::new(Seed(1));
    let got = [500.0, 3.2, -3.2, 9.0, 500.0].map(|other| {
        let one = drawn(&mut all, 0.1);
        drawn(&mut all, other);
        one
    });
    assert_eq!(got, want);
    let firsts = [0.1, 3.2, -3.2, 500.0].map(|x| drawn(&mut Chances::new(Seed(1)), x));
    let other = drawn(&mut Chances::new(Seed(2)), 0.1);
    let mut each = [&firsts[..], &want[1..], &[other]].concat();
    each.sort_unstable();
    each.dedup();
    assert_eq!(each.len(), 9);
    let grid = (0..343).map(|n| [n % 7, n / 7 % 7, n / 49].map(|one| f64::from(3 - one) * 2.0));
    let firsts = grid.map(|at| Chances::new(Seed(1)).near(at, REACH).bits());
    let each: std::collections::BTreeSet<_> = firsts.collect();
    assert_eq!(each.len(), 343);
}

#[test]
fn a_place_goes_on_for_a_minute_and_is_then_forgotten_however_the_time_is_cut() {
    let after = |gaps: &[f32]| {
        let mut chances = Chances::new(Seed(1));
        chances.pass(30.0);
        let first = drawn(&mut chances, 0.0);
        for gap in gaps {
            chances.pass(*gap);
        }
        drawn(&mut chances, 0.0) == first
    };
    for (gaps, over) in [
        (&[29.0][..], false),
        (&[30.0], false),
        (&[89.0], false),
        (&[90.0], true),
        (&[45.0, 45.0], true),
        (&[600.0], true),
    ] {
        assert_eq!(after(gaps), over, "{gaps:?}");
    }
}
