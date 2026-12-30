use super::{number, window, word};

#[kani::proof]
#[kani::unwind(6)]
fn a_window_has_sides_only_from_the_top_left() {
    let value: [u8; 17] = kani::any();
    let long: usize = kani::any();
    kani::assume(long <= value.len());
    let mut rest = value.get(..long).unwrap_or_default();
    let own = window(rest);
    let sides = [(); 4].map(|()| number(&mut rest));
    let [Some(left), Some(top), Some(right), Some(bottom)] = sides else {
        assert!(own.is_none() && long < 16);
        return;
    };
    let most = i32::MAX.unsigned_abs();
    let fits = left == 0 && top == 0 && right < most && bottom < most;
    assert!(own == fits.then(|| (right + 1, bottom + 1)));
}

#[kani::proof]
#[kani::unwind(10)]
fn a_word_ends_at_its_first_zero_and_what_follows_is_left() {
    let bytes: [u8; 8] = kani::any();
    let mut rest = &bytes[..];
    match word(&mut rest) {
        Some(own) => {
            assert!(own.iter().all(|byte| *byte != 0));
            assert!(own.len() + 1 + rest.len() == bytes.len());
        }
        None => assert!(bytes.iter().all(|byte| *byte != 0) && rest.len() == bytes.len()),
    }
}
