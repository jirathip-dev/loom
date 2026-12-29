use super::*;

#[test]
fn what_grows_swings_by_the_time_and_by_where_it_stands() {
    let mut b = brushes([2.5, 1.5]);
    b.grow(Shape::Fern, tr(3., 9., -4.), [2.; 3], 0, 0.2);
    let all = told(&b);
    let [(true, (Surface::Leaf, Shape::Fern), at, [wobble, sway])] = all.as_slice() else {
        unreachable!("one fern: {all:?}")
    };
    assert_eq!(*at, Vec3::new(3., 9., -4.));
    let wanted = 2.5 * 1.7 + 3. * 0.7 - 4. * 0.45;
    assert!(
        (wobble - wanted).abs() < 1e-6 && (sway - 0.3).abs() < 1e-6,
        "{wobble} {sway}"
    );
    let place = Mat4::from_scale_rotation_translation(Vec3::splat(2.), glam::Quat::IDENTITY, *at);
    assert_eq!(b.placed(), [place]);
}
