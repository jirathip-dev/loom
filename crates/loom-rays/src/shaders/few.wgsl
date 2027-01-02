// Every pixel casts its rays in every frame, or every other one of a row by turns. What is cast lies side by side, in as few columns as it fills.
fn first_of(y: i32, turn: u32) -> i32 {
    return i32((u32(y) + turn) & 1u);
}

// The pixel whose rays are drawn at `at`.
fn casts_at(at: vec2<i32>, turn: u32, part: u32) -> vec2<i32> {
    return select(vec2<i32>(at.x * 2 + first_of(at.y, turn), at.y), at, part < 2u);
}

// Whether `pixel` casts rays in the frame `turn`.
fn casts(pixel: vec2<i32>, turn: u32, part: u32) -> bool {
    return part < 2u || (pixel.x & 1) == first_of(pixel.y, turn);
}

// Where the rays of a pixel that casts some are drawn.
fn cast_to(pixel: vec2<i32>, part: u32) -> vec2<i32> {
    return select(vec2<i32>(pixel.x / 2, pixel.y), pixel, part < 2u);
}
