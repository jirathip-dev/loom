use super::{AGAIN, Search, Status};

fn any_status() -> Status {
    match kani::any::<u8>() % 6 {
        0 => Status::Playing,
        1 => Status::Silent,
        2 => Status::NoDevice,
        3 => Status::Unsupported(String::new()),
        4 => Status::Refused(String::new()),
        _ => Status::Lost,
    }
}

#[kani::proof]
#[kani::unwind(2)]
fn a_device_is_looked_for_only_when_there_is_none_and_not_at_once() {
    let mut search = Search {
        opening: None,
        waited: kani::any(),
    };
    kani::assume((0.0..AGAIN).contains(&search.waited));
    let (status, dt, before) = (any_status(), kani::any::<f32>(), search.waited);
    let heard = matches!(status, Status::Playing | Status::Silent);
    kani::assume(heard || !dt.is_finite() || before + dt < AGAIN);
    let failed = search.look(&status, dt, || unreachable!("it is too soon to look"));
    assert!(failed.is_none() && search.opening.is_none());
    assert!((before..AGAIN).contains(&search.waited));
    assert!(!heard || search.waited == before);
}
