use super::head;

#[kani::proof]
fn the_head_of_a_block_tells_its_size_its_complement_and_whether_it_is_the_last() {
    let (size, last): (u16, bool) = (kani::any(), kani::any());
    let [first, a, b, c, d] = head(size, last);
    assert!(first == u8::from(last));
    assert!(u16::from_le_bytes([a, b]) == size);
    assert!(u16::from_le_bytes([a, b]) ^ u16::from_le_bytes([c, d]) == u16::MAX);
}
