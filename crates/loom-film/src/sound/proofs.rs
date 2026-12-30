use super::end;

fn only_gets_softer(fade: u64) {
    let before: [f32; 5] = kani::any();
    kani::assume(before.iter().all(|sample| sample.abs() <= 1.0));
    let mut heard = before;
    end(&mut heard, fade);
    for (now, before) in heard.iter().zip(before) {
        assert!(now.abs() <= before.abs());
    }
    if fade > 0 {
        assert!(heard[2] == 0.0 && heard[3] == 0.0);
    } else {
        assert!(heard == before);
    }
}

#[kani::proof]
#[kani::unwind(6)]
fn the_end_of_a_film_only_gets_softer_down_to_silence() {
    match kani::any::<u8>() {
        0 => only_gets_softer(0),
        1 => only_gets_softer(1),
        2 => only_gets_softer(2),
        _ => only_gets_softer(48_000),
    }
}
