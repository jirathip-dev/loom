use crate::drops::push::{felt, stirs};

#[test]
fn what_sets_off_easily_feels_less_of_a_hit_and_what_is_too_heavy_none() {
    assert_eq!(felt(3.0, 2.0, 0.25), 2.0);
    assert_eq!(felt(3.0, 0.0, 0.25), 3.0);
    assert_eq!(felt(-3.0, 1.0, 0.5), -2.0);
    assert!(stirs(0.01, 0.0, 1.0));
    assert!(stirs(0.02, 0.0, 0.5));
    assert!(!stirs(0.02, 0.0, 0.25));
    assert!(!stirs(0.02, 4.0, 0.5));
}
