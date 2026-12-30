use super::Raw;

fn is_read<const N: usize>() {
    let bytes: [u8; N] = kani::any();
    let (width, height): (u8, u8) = (kani::any(), kani::any());
    let raw = Raw::from_bytes((width.into(), height.into()), &bytes);
    let cells = usize::from(width) * usize::from(height);
    assert!(raw.is_some() == (cells > 0 && cells * 12 == N));
}

#[kani::proof]
#[kani::unwind(4)]
fn only_as_many_bytes_as_its_pixels_need_are_a_raw_frame() {
    match kani::any::<u8>() {
        0 => is_read::<0>(),
        1 => is_read::<12>(),
        2 => is_read::<13>(),
        _ => is_read::<24>(),
    }
}

#[kani::proof]
#[kani::unwind(26)]
fn a_raw_frame_is_the_very_bytes_it_was_read_from() {
    let bytes: [u8; 24] = kani::any();
    let raw = Raw::from_bytes((2, 1), &bytes);
    assert!(raw.is_some_and(|raw| raw.bytes() == bytes));
}
