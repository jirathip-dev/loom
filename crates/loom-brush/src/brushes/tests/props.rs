use super::*;
use crate::tests::props::place;
use proptest::collection::vec;
use proptest::prelude::*;

#[derive(Clone, Copy, Debug)]
enum Call {
    Put(Surface, Shape, Mat4, [f32; 3], u32),
    Grow(Shape, Mat4, [f32; 3], u32, f32),
    Shade(bool),
    Shallow(f32),
}

fn call() -> impl Strategy<Value = Call> {
    let stuff = prop_oneof![
        Just(Surface::Wood),
        Just(Surface::Water),
        Just(Surface::Leaf)
    ];
    let shape = prop_oneof![Just(Shape::Block), Just(Shape::Ball), Just(Shape::Grass)];
    let grown = prop_oneof![Just(Shape::Grass), Just(Shape::Flower), Just(Shape::Reed)];
    let size = || [0.05..4.0_f32, 0.05..4.0_f32, 0.05..4.0_f32];
    let rgb = || 0..0x0100_0000_u32;
    prop_oneof![
        3 => (stuff, shape, place(), size(), rgb())
            .prop_map(|(of, shape, at, size, rgb)| Call::Put(of, shape, at, size, rgb)),
        3 => (grown, place(), size(), rgb(), 0.0..0.3_f32)
            .prop_map(|(shape, at, size, rgb, sway)| Call::Grow(shape, at, size, rgb, sway)),
        1 => any::<bool>().prop_map(Call::Shade),
        1 => (0.0..=1.0_f32).prop_map(Call::Shallow),
    ]
}

fn draw(b: &mut Brushes, calls: &[Call]) {
    for &call in calls {
        match call {
            Call::Put(of, shape, at, size, rgb) => b.put(of, shape, at, size, rgb),
            Call::Grow(shape, at, size, rgb, sway) => b.grow(shape, at, size, rgb, sway),
            Call::Shade(throws) => b.shade(throws),
            Call::Shallow(share) => b.shallow(share),
        }
    }
}

type Drawn = Vec<(Surface, Shape, bool, Instance)>;

fn drawn(b: &Brushes) -> Drawn {
    let lists = [(&b.batches, true), (&b.light, false)].into_iter();
    let each = lists.flat_map(|(batches, casts)| {
        let own = batches.iter();
        own.flat_map(move |((of, shape), all)| {
            all.iter().map(move |one| (*of, *shape, casts, *one))
        })
    });
    each.collect()
}

fn is_near(one: &Instance, other: &Instance) -> bool {
    one.place == other.place
        && one.tint.map(f32::to_bits) == other.tint.map(f32::to_bits)
        && (one.sway == 0. || (one.wobble - other.wobble).abs() < 1e-3)
        && (one.sway - other.sway).abs() < 1e-5
}

proptest! {
    #[test]
    fn prop_a_stencil_lays_what_drawing_it_again_would_in_any_wind(
        calls in vec(call(), 0..12),
        made in [0.0..200.0_f32, 0.0..3.0_f32],
        now in [0.0..200.0_f32, 0.0..3.0_f32],
        (shade, east) in (0.0..80.0_f32, -40.0..40.0_f32),
    ) {
        let mut again = Brushes::dry();
        again.begin(now[0], now[1]);
        draw(&mut again, &calls);
        let flat = |shape| matches!(shape, Shape::Grass | Shape::Litter | Shape::Flower);
        let mut wanted = drawn(&again);
        wanted.retain(|(.., one)| one.place.w_axis.x <= east);
        for (_, shape, casts, one) in &mut wanted {
            let far = one.place.w_axis.truncate().length() > shade;
            *casts = *casts && !flat(*shape) && !far;
        }

        let mut b = Brushes::dry();
        b.begin(made[0], made[1]);
        let stencil = b.stencil(|b| draw(b, &calls));
        prop_assert!(drawn(&b).is_empty(), "a stencil draws nothing itself");
        b.begin(now[0], now[1]);
        b.stamp(&stencil, (Vec3::ZERO, shade), |at, _| at.x <= east);
        let stamped = drawn(&b);
        prop_assert_eq!(stamped.len(), wanted.len());
        for (of, shape, casts, one) in &wanted {
            let is_it = |(a, b, c, other): &&(_, _, _, _)| {
                (a, b, c) == (of, shape, casts) && is_near(one, other)
            };
            let [here, there] = [&stamped, &wanted].map(|all| all.iter().filter(is_it).count());
            prop_assert_eq!(here, there, "{:?} {:?} {:?}", shape, casts, one);
        }
    }

    #[test]
    fn prop_a_brush_goes_on_after_a_stencil_as_if_there_had_been_none(
        [before, held, after] in [vec(call(), 0..6), vec(call(), 0..6), vec(call(), 1..6)],
        wind in [0.0..200.0_f32, 0.0..3.0_f32],
    ) {
        let [one, other] = [true, false].map(|has_stencil| {
            let mut b = Brushes::dry();
            b.begin(wind[0], wind[1]);
            draw(&mut b, &before);
            if has_stencil {
                b.stencil(|b| draw(b, &held));
            }
            draw(&mut b, &after);
            format!("{:?}", drawn(&b))
        });
        prop_assert_eq!(one, other);
    }
}
