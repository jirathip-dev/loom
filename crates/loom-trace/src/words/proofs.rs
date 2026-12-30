use super::packed;

fn is_a_byte(own: f32, side: f32) {
    assert!((1.0..=255.0).contains(&own) && own.trunc() == own);
    let side = if side.is_nan() {
        -1.0
    } else {
        side.clamp(-1.0, 1.0)
    };
    assert!((own - 128.0 - side * 127.0).abs() < 0.501);
}

#[kani::proof]
#[kani::unwind(5)]
fn each_side_of_a_packed_direction_is_a_whole_byte_of_its_own() {
    let side: f32 = kani::any();
    is_a_byte(packed([side, 0.0, 0.0]) - 8_421_376.0, side);
    is_a_byte((packed([0.0, side, 0.0]) - 8_388_736.0) / 256.0, side);
    is_a_byte((packed([0.0, 0.0, side]) - 32_896.0) / 65_536.0, side);
}
