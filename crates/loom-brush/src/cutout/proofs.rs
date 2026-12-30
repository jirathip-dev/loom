use super::cut_out;

#[kani::proof]
#[kani::unwind(10)]
fn what_hides_the_ground_is_solid_in_its_own_colour() {
    let own: [u8; 4] = kani::any();
    let cut = cut_out(&own, &own);
    assert!(cut.len() == 4 && cut[..3] == own[..3] && cut[3] == u8::MAX);
}

#[kani::proof]
#[kani::unwind(10)]
fn what_cannot_be_seen_has_no_colour() {
    let (dark, bright): ([u8; 4], [u8; 4]) = (kani::any(), kani::any());
    let cut = cut_out(&dark, &bright);
    assert!(cut.len() == 4 && (cut[3] > 0 || cut == [0; 4]));
}
