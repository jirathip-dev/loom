use super::{channel, sample, slot, whole};

#[kani::proof]
fn a_colour_channel_keeps_its_order_and_its_ends() {
    let (one, other): (f32, f32) = (kani::any(), kani::any());
    kani::assume(one <= other);
    assert!(channel(one) <= channel(other));
    assert!(one > 0.0 || channel(one) == 0);
    assert!(other < 255.0 || channel(other) == u8::MAX);
    assert!(channel(f32::NAN) == 0);
}

#[kani::proof]
fn a_place_in_a_list_is_exact_or_the_last_there_is() {
    let index: usize = kani::any();
    let place = slot(index);
    assert!(u16::try_from(index).map_or(place == 65_535.0, |own| place == f32::from(own)));
}

#[kani::proof]
fn a_coordinate_loses_only_what_is_behind_its_point() {
    let coordinate: f32 = kani::any();
    let own = sample(coordinate);
    if coordinate.abs() < 8_388_608.0 {
        let off = f64::from(coordinate) - f64::from(own);
        assert!(off.abs() < 1.0 && (off == 0.0 || (off > 0.0) == (coordinate > 0.0)));
    }
    let count: u32 = kani::any();
    kani::assume(count <= 1 << 24);
    assert!(f64::from(whole(count)) == f64::from(count));
}
