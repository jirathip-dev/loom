use super::{Day, DayKey, MIDNIGHT};

fn any_hour() -> f32 {
    let eighths: u8 = kani::any();
    kani::assume(eighths < 192);
    f32::from(eighths) * 0.125
}

fn any_wave(_turn: f32) -> f32 {
    let quarters: i8 = kani::any();
    kani::assume((-4..=4).contains(&quarters));
    f32::from(quarters) * 0.25
}

fn wrapped(hour: f32, day: f32) -> f32 {
    assert!(-day <= hour && hour < 2.0 * day);
    if hour < 0.0 {
        hour + day
    } else if hour < day {
        hour
    } else {
        hour - day
    }
}

fn any_day(keys: Vec<DayKey>) -> Day {
    Day {
        keys,
        rises: any_hour(),
        sets: any_hour(),
    }
}

#[kani::proof]
#[kani::unwind(3)]
#[kani::stub(libm::sinf, any_wave)]
#[kani::stub(libm::cosf, any_wave)]
#[kani::stub(f32::rem_euclid, wrapped)]
fn no_light_comes_through_as_sun_and_moon_change_places() {
    let day = any_day(Vec::new());
    kani::assume(day.rises != day.sets);
    let (_, risen, _) = day.lamp(day.rises);
    let (_, set, moon) = day.lamp(day.sets);
    assert!(risen == 0.0 && set == 0.0 && moon);
}

#[kani::proof]
#[kani::unwind(3)]
#[kani::stub(libm::sinf, any_wave)]
#[kani::stub(libm::cosf, any_wave)]
#[kani::stub(f32::rem_euclid, wrapped)]
fn a_lamp_is_never_brighter_than_its_own_light() {
    let (_, shown, _) = any_day(Vec::new()).lamp(any_hour());
    assert!((0.0..=1.0).contains(&shown));
}

#[kani::proof]
#[kani::unwind(3)]
#[kani::stub(libm::sinf, any_wave)]
#[kani::stub(libm::cosf, any_wave)]
#[kani::stub(f32::rem_euclid, wrapped)]
fn the_moon_lights_just_the_hours_from_sunset_to_sunrise() {
    let day = any_day(Vec::new());
    kani::assume(day.rises < day.sets);
    let hour = any_hour();
    let (_, _, moon) = day.lamp(hour);
    assert!(moon == (hour < day.rises || hour >= day.sets));
}

#[kani::proof]
#[kani::unwind(3)]
#[kani::stub(libm::sinf, any_wave)]
#[kani::stub(libm::cosf, any_wave)]
#[kani::stub(f32::rem_euclid, wrapped)]
fn a_day_of_one_key_is_as_dark_and_misty_at_every_hour() {
    let now = any_day(vec![MIDNIGHT]).at(any_hour());
    assert!(now.fog == MIDNIGHT.fog && now.night == MIDNIGHT.night);
}
