use super::touch;

#[kani::proof]
fn a_note_is_struck_by_a_share_of_its_softness() {
    let by = touch(kani::any(), kani::any());
    assert!((0.0..=1.0).contains(&by));
    let share = 0.85 + 0.15 * by;
    assert!((0.85..=1.0).contains(&share));
}
