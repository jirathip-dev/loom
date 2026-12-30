use super::{Frame, LEAST, about, rounds};

#[kani::proof]
#[kani::unwind(7)]
fn the_rounds_of_a_frame_take_each_sample_once() {
    let samples: u32 = kani::any();
    kani::assume(samples <= 160);
    let ask = Frame {
        samples,
        grain: kani::any(),
        ..Frame::default()
    };
    let moments: u32 = kani::any();
    kani::assume(moments <= 4);
    let mut taken = 0;
    for round in rounds(&ask, moments) {
        assert!(round.start == taken && round.end > taken && round.end <= samples);
        let whole = round.end % (moments.max(1) * 2) == 0 && round.end >= LEAST;
        assert!(round.end == samples || whole);
        taken = round.end;
    }
    assert!(taken == samples);
}

#[kani::proof]
fn what_is_about_a_pixel_holds_it_and_stays_in_the_picture() {
    let (at, end, reach): (usize, usize, usize) = (kani::any(), kani::any(), kani::any());
    kani::assume(at < end && end <= 1 << 32 && reach <= 1 << 16);
    let near = about(at, end, reach);
    assert!(near.contains(&at) && near.end <= end);
    assert!(near.start == 0 || near.start + reach == at);
    assert!(near.end == end || near.end == at + reach + 1);
}
