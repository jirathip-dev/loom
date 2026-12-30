use super::{Point, Vec3, joined};

fn flooded(cells: u8) -> u8 {
    let mut held = cells & cells.wrapping_neg();
    for _ in 0..7 {
        for at in 0..8_u8 {
            let beside = [at ^ 1, at ^ 2, at ^ 4].map(|next| held >> next & 1);
            if cells >> at & 1 == 1 && beside != [0; 3] {
                held |= 1 << at;
            }
        }
    }
    held
}

#[kani::proof]
#[kani::unwind(9)]
fn blocks_are_one_piece_just_when_a_walk_through_faces_reaches_all() {
    let cells: u8 = kani::any();
    assert!(joined(cells) == (flooded(cells) == cells));
}

#[kani::proof]
fn a_point_deep_in_a_block_is_as_solid_as_that_block() {
    let point = Point {
        cells: kani::any(),
        soft: 0.25,
    };
    let sides: [bool; 3] = kani::any();
    let [x, y, z] = sides.map(|over| if over { 1.0 } else { -1.0 });
    let (value, slope) = point.slope(Vec3::new(x, y, z));
    let [x, y, z] = sides.map(u8::from);
    let solid = point.cells >> (x | y << 1 | z << 2) & 1;
    assert!(value == f32::from(solid) && slope == Vec3::ZERO);
}

fn any_fade(_t: f32) -> f32 {
    let sixteenths: u8 = kani::any();
    kani::assume(sixteenths <= 16);
    f32::from(sixteenths) * 0.0625
}

#[kani::proof]
#[kani::stub(crate::noise::fade, any_fade)]
fn a_point_is_never_more_than_solid_nor_less_than_empty() {
    let point = Point {
        cells: kani::any(),
        soft: 0.25,
    };
    let (value, _) = point.slope(Vec3::ZERO);
    assert!((0.0..=1.0).contains(&value));
}
