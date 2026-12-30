use super::head;

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

#[kani::proof]
#[kani::unwind(6)]
fn a_wave_file_states_a_rate_its_bytes_a_second_can_hold() {
    let bytes = head(1, kani::any());
    let rate = word(&bytes, 24);
    assert!(rate > 0 && rate.checked_mul(8) == Some(word(&bytes, 28)));
}
