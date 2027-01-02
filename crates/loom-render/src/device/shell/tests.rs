use super::{grown, thick, twins};
use crate::{Coat, Root, Vertex};
use proptest::prelude::*;

fn corner(at: [f32; 3]) -> Vertex {
    Vertex {
        at,
        normal: [0.0, 1.0, 0.0],
        uv: [0.0; 2],
        colour: [255; 4],
    }
}

fn root(corners: [u32; 3], share: [f32; 2], length: f32) -> Root {
    Root {
        corners,
        share,
        colour: [255; 4],
        length,
        widest: 0.0,
        number: 0,
    }
}

#[test]
fn corners_at_one_place_go_round_in_a_ring_and_the_rest_name_themselves() {
    let places = [0.0, 1.0, 0.0, 2.0, -0.0].map(|x| corner([x, 0.0, 3.0]));
    assert_eq!(twins(&places), [2, 1, 4, 3, 0]);
    assert_eq!(twins(&[]), Vec::<u32>::new());
}

#[test]
fn a_corner_is_as_long_as_the_fibres_nearest_to_it() {
    let roots = [
        root([0, 1, 2], [0.0, 0.0], 1.0),
        root([0, 1, 2], [0.5, 0.0], 0.5),
        root([5, 1, 2], [1.0, 0.0], 0.2),
    ];
    let got = grown(&roots);
    let wanted = [2.5 / 3.0, 0.3, 0.0, 0.0, 0.0, 0.0];
    assert_eq!(got.len(), wanted.len());
    for (got, wanted) in got.iter().zip(wanted) {
        assert!((got - wanted).abs() < 1e-6, "{got} for {wanted}");
    }
    assert_eq!(grown(&[]), Vec::<f32>::new());
}

#[test]
fn twice_the_fibres_or_twice_their_width_stop_twice_the_light() {
    let coat = Coat::default();
    let own = thick(&coat);
    let more = Coat {
        density: coat.density * 2.0,
        ..coat
    };
    let wider = Coat {
        width: coat.width * 2.0,
        ..coat
    };
    assert!(own > 1.0, "{own}");
    assert!(
        [more, wider]
            .iter()
            .all(|coat| (thick(coat) - own * 2.0).abs() < 1e-3)
    );
    let none = Coat {
        length: 0.0,
        ..coat
    };
    assert_eq!(thick(&none), 0.0);
}

proptest! {
    #[test]
    fn prop_every_ring_holds_just_the_corners_of_one_place(sides in proptest::collection::vec(0_u8..4, 0..60)) {
        let places: Vec<_> = sides.iter().map(|side| corner([f32::from(*side), 0.0, 0.0])).collect();
        let next = twins(&places);
        for (own, side) in sides.iter().enumerate() {
            let mut ring = vec![own];
            loop {
                let at = usize::try_from(next[*ring.last().unwrap()]).unwrap();
                if at == own {
                    break;
                }
                ring.push(at);
                prop_assert!(ring.len() <= sides.len());
            }
            ring.sort_unstable();
            let same: Vec<_> = (0..sides.len()).filter(|at| sides[*at] == *side).collect();
            prop_assert_eq!(ring, same);
        }
    }

    #[test]
    fn prop_no_corner_is_longer_than_the_longest_fibre(
        all in proptest::collection::vec(((0_u32..9, 0_u32..9, 0_u32..9), 0.0_f32..0.5, 0.0_f32..0.5, 0.01_f32..1.0), 0..40),
    ) {
        let roots: Vec<_> = all.iter().map(|((a, b, c), u, v, long)| root([*a, *b, *c], [*u, *v], *long)).collect();
        let most = roots.iter().map(|root| root.length).fold(0.0, f32::max);
        for own in grown(&roots) {
            prop_assert!((0.0..=most + 1e-6).contains(&own));
        }
    }

    #[test]
    fn prop_a_coat_stops_light_by_a_finite_amount(
        length in 0.001_f32..0.3,
        width in 0.0_f32..0.02,
        density in 0.0_f32..200_000.0,
        lean in 0.0_f32..=1.0,
        curl in 0.0_f32..=1.0,
        wool in 0.0_f32..0.1,
    ) {
        let coat = Coat { length, width, density, lean, curl, wool, seed: 0 };
        let own = thick(&coat);
        prop_assert!(own.is_finite() && own >= 0.0, "{own}");
    }
}
