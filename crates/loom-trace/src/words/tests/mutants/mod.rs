use crate::PaintError;
use crate::tests::Chance;
use crate::words::{count, dot, floats, four, ints, packed, real, unit};

#[test]
fn numbers_become_their_own_bytes_in_order() {
    let ne = |bytes: [u8; 4]| u32::from_ne_bytes(bytes);
    let two = [ne([1, 2, 3, 4]), ne([250, 0, 7, 9])];
    assert_eq!(ints(&two), [1, 2, 3, 4, 250, 0, 7, 9]);
    let rows = [
        two.map(f32::from_bits),
        [f32::from_bits(ne([5, 6, 7, 8])); 2],
    ];
    let wanted = [1, 2, 3, 4, 250, 0, 7, 9, 5, 6, 7, 8, 5, 6, 7, 8];
    assert_eq!(floats(&rows), wanted);
    assert_eq!(four([1.0, 2.0, 3.0], 4.0), [1.0, 2.0, 3.0, 4.0]);
}

#[test]
fn a_way_is_packed_as_three_bytes_the_first_lowest() {
    let bytes = |way| {
        let [low, middle, high, top] = u32_of(packed(way)).to_le_bytes();
        assert_eq!(top, 0);
        [low, middle, high]
    };
    assert_eq!(bytes([0.0, 1.0, -1.0]), [128, 255, 1]);
    assert_eq!(bytes([0.5, -0.5, 0.25]), [192, 64, 160]);
    assert_eq!(bytes([9.0, -9.0, f32::NAN]), [255, 1, 1]);
}

fn u32_of(whole: f32) -> u32 {
    (0..32)
        .filter(|bit| (f64::from(whole) / f64::from(1_u32 << bit)).floor() % 2.0 > 0.0)
        .map(|bit| 1 << bit)
        .sum()
}

#[test]
fn a_unit_way_is_as_long_as_one_and_points_the_same() {
    let mut chance = Chance(5);
    for _ in 0..500 {
        let [a, b] = [(); 2].map(|()| chance.three(-9.0, 9.0));
        let [x, y] = [a, b].map(|own| own.map(f64::from));
        let wanted = x[0] * y[0] + x[1] * y[1] + x[2] * y[2];
        assert!((f64::from(dot(a, b)) - wanted).abs() < 1e-4, "{a:?} {b:?}");
        let long = (x[0] * x[0] + x[1] * x[1] + x[2] * x[2]).sqrt();
        let off = unit(a)
            .into_iter()
            .zip(x)
            .map(|(got, x)| (f64::from(got) - x / long).abs());
        assert!(off.fold(0.0, f64::max) < 1e-6, "{a:?}");
    }
    assert_eq!(unit([0.0; 3]), [0.0; 3], "no way at all stays none");
}

#[test]
fn a_count_is_a_whole_number_a_gpu_can_hold() {
    assert_eq!(count(70_000), Ok(70_000));
    let most = usize::try_from(u32::MAX).unwrap();
    assert_eq!(count(most), Ok(u32::MAX));
    let told = PaintError::TooBig("4294967296 of one thing are too many".into());
    assert_eq!(count(most + 1), Err(told));
    assert_eq!([0, 7, 70_000].map(real), [0.0, 7.0, 70_000.0]);
}
