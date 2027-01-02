use crate::{DefaultModules, FRAMES_IN_FLIGHT, Module};

#[test]
fn bug_364_a_frame_ahead_leaves_the_whole_bound_unwaited_and_a_waited_one_leaves_none() {
    let mut stage = super::stage();
    let mut modules = DefaultModules::new(&mut stage.device);
    let scene = stage.scene();
    let mut left = |ahead: bool| {
        let mut frame = stage.device.frame(&scene).unwrap().unwrap();
        modules.record(&mut frame);
        let sent = if ahead {
            frame.submit_ahead()
        } else {
            frame.submit()
        };
        sent.unwrap();
        stage.device.in_flight.len()
    };
    for _ in 0..2 {
        assert_eq!(left(false), 0, "after a frame that is waited for");
        for sent in 1..=FRAMES_IN_FLIGHT + 3 {
            assert_eq!(left(true), sent.min(FRAMES_IN_FLIGHT), "{sent} ahead");
        }
    }
}
