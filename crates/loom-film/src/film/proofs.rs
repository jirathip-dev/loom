use super::{Film, counted, rated, sized};

fn any_film() -> Film<()> {
    let film = Film {
        size: (kani::any(), kani::any()),
        rate: kani::any(),
        shots: Vec::new(),
        cues: Vec::new(),
        titles: Vec::new(),
        ending: 0.5,
        settle: 1,
    };
    kani::assume(sized(film.size).is_ok() && rated(film.rate).is_ok());
    film
}

#[kani::proof]
#[kani::unwind(2)]
fn a_draft_is_a_film_at_most_as_large() {
    let film = any_film();
    let (size, rate) = (film.size(), film.rate());
    let draft = film.draft();
    assert!(sized(draft.size()).is_ok() && draft.rate() == rate);
    assert!(draft.size().0 <= size.0 && draft.size().1 <= size.1);
    assert!(size.0 < 4 || draft.size().0 * 2 <= size.0);
}

#[kani::proof]
fn a_film_has_even_sides_and_a_number_of_frames_an_f32_holds() {
    let size: (u32, u32) = (kani::any(), kani::any());
    let fits = |side: u32| (2..=8_192).contains(&side) && side % 2 == 0;
    assert!(sized(size).is_ok() == (fits(size.0) && fits(size.1)));
    let rate: u32 = kani::any();
    assert!(rated(rate).is_ok() == (1..=120).contains(&rate));
    let frames: u64 = kani::any();
    assert!(counted(frames).is_ok() == (frames > 0 && frames <= 1 << 24));
}
