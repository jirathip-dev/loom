#[cfg(kani)]
mod proofs;

use crate::Input;
use glam::Vec2;
use std::collections::VecDeque;
use std::time::Duration;
use winit::event::TouchPhase;

const SLOP: f32 = 8.0;
const PATIENCE: Duration = Duration::from_millis(100);

/// What the fingers amount to: the cursor of a mouse, its left button going down or up at a place, or an input of two fingers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Felt {
    At(Vec2),
    Left(bool, Vec2),
    Both(Input),
}

#[derive(Clone, Copy, Debug, Default)]
enum State {
    #[default]
    Idle,
    Waiting {
        from: Vec2,
        since: Duration,
    },
    Held(Vec2),
}

#[derive(Debug, Default)]
pub struct Touches {
    fingers: Vec<(u64, Vec2)>,
    state: State,
    due: VecDeque<Felt>,
}

impl Touches {
    pub fn feed(&mut self, id: u64, phase: TouchPhase, at: Vec2, scale: f32, now: Duration) {
        self.wait(now);
        match phase {
            TouchPhase::Started => self.land(id, at, now),
            TouchPhase::Moved => self.slide(id, at, scale),
            TouchPhase::Ended => {
                self.slide(id, at, scale);
                self.lift(id, false);
            }
            TouchPhase::Cancelled => self.lift(id, true),
        }
    }

    /// Hands over what is due by `now`, up to the button's second change: a frame sees one, so the rest waits for the next.
    pub fn step(&mut self, now: Duration) -> Vec<Felt> {
        self.wait(now);
        let mut changes = (0..).zip(&self.due).filter(|(_, felt)| button(felt));
        let end = changes.nth(1).map_or(self.due.len(), |(at, _)| at);
        self.due.drain(..end).collect()
    }

    /// Forgets every finger and all that is due; what is left to tell is the release of a button that `step` told is down.
    pub fn let_go(&mut self) -> Option<Felt> {
        self.release();
        let was = std::mem::take(self);
        let next = was.due.into_iter().find(button);
        next.filter(|felt| matches!(felt, Felt::Left(false, _)))
    }

    fn wait(&mut self, now: Duration) {
        if let State::Waiting { from, since } = self.state
            && now.saturating_sub(since) >= PATIENCE
        {
            let at = self.fingers.first().map_or(from, |(_, at)| *at);
            self.grip(from, at);
        }
    }

    fn land(&mut self, id: u64, at: Vec2, now: Duration) {
        self.lift(id, true);
        self.release();
        if self.fingers.is_empty() {
            self.state = State::Waiting {
                from: at,
                since: now,
            };
            self.due.push_back(Felt::At(at));
        }
        self.fingers.push((id, at));
    }

    fn slide(&mut self, id: u64, at: Vec2, scale: f32) {
        let before = self.pair();
        let Some(own) = self.fingers.iter_mut().find(|(own, _)| *own == id) else {
            return;
        };
        if own.1 == at {
            return;
        }
        own.1 = at;
        if let Some(pairs) = before.zip(self.pair()) {
            return self.due.extend(both(pairs));
        }
        match self.state {
            State::Waiting { from, .. } if from.distance(at) > SLOP * scale => self.grip(from, at),
            State::Held(_) => self.drag(at),
            _ => {}
        }
    }

    fn grip(&mut self, from: Vec2, at: Vec2) {
        self.due.push_back(Felt::Left(true, from));
        self.state = State::Held(from);
        if at != from {
            self.drag(at);
        }
    }

    fn drag(&mut self, at: Vec2) {
        self.due.push_back(Felt::At(at));
        self.state = State::Held(at);
    }

    fn lift(&mut self, id: u64, cancelled: bool) {
        let Some(at) = self.fingers.iter().position(|(own, _)| *own == id) else {
            return;
        };
        self.fingers.remove(at);
        if let State::Waiting { from, .. } = self.state
            && !cancelled
        {
            self.grip(from, from);
        }
        self.release();
    }

    fn release(&mut self) {
        if let State::Held(at) = std::mem::take(&mut self.state) {
            self.due.push_back(Felt::Left(false, at));
        }
    }

    fn pair(&self) -> Option<[Vec2; 2]> {
        match self.fingers.as_slice() {
            [(_, one), (_, other), ..] => Some([*one, *other]),
            _ => None,
        }
    }
}

const fn button(felt: &Felt) -> bool {
    matches!(felt, Felt::Left(..))
}

fn both(([a, b], [c, d]): ([Vec2; 2], [Vec2; 2])) -> Vec<Felt> {
    let slid = (c + d - a - b) * 0.5;
    let (before, after) = (b - a, d - c);
    let mut felt = vec![Input::Slide(slid.x, slid.y)];
    if before.length() > 1.0 && after.length() > 1.0 {
        felt.push(Input::Pinch((after.length() / before.length()).ln()));
        felt.push(Input::Twist(
            before.perp_dot(after).atan2(before.dot(after)),
        ));
    }
    felt.into_iter().map(Felt::Both).collect()
}

#[cfg(test)]
mod tests {
    use super::{Felt, Touches, both};
    use crate::Input;
    use glam::Vec2;
    use std::time::Duration;
    use winit::event::TouchPhase::{self, Cancelled, Ended, Moved, Started};

    const FRAME: u64 = 16;
    const A: Vec2 = Vec2::new(100.0, 100.0);
    const B: Vec2 = Vec2::new(200.0, 100.0);
    const C: Vec2 = Vec2::new(300.0, 300.0);

    struct Hand {
        touches: Touches,
        now: Duration,
        scale: f32,
    }

    impl Hand {
        fn new(scale: f32) -> Self {
            Self {
                touches: Touches::default(),
                now: Duration::from_secs(5),
                scale,
            }
        }

        fn does(&mut self, id: u64, phase: TouchPhase, at: Vec2) {
            self.touches.feed(id, phase, at, self.scale, self.now);
        }

        fn after(&mut self, millis: u64) -> Vec<Felt> {
            self.now += Duration::from_millis(millis);
            self.touches.step(self.now)
        }

        fn felt(&mut self, id: u64, phase: TouchPhase, at: Vec2) -> Vec<Felt> {
            self.does(id, phase, at);
            self.after(0)
        }
    }

    fn slid(x: f32, y: f32) -> Felt {
        Felt::Both(Input::Slide(x, y))
    }

    #[test]
    fn a_tap_is_a_click_a_frame_long() {
        let mut hand = Hand::new(1.0);
        assert_eq!(hand.felt(1, Started, A), [Felt::At(A)]);
        hand.does(1, Ended, A);
        assert_eq!(hand.after(FRAME), [Felt::Left(true, A)]);
        assert_eq!(hand.after(FRAME), [Felt::Left(false, A)]);
        assert_eq!(hand.after(FRAME), []);
    }

    #[test]
    fn taps_faster_than_the_frames_are_a_click_each_where_it_landed() {
        let mut hand = Hand::new(1.0);
        for (id, at) in [(1, A), (2, B), (1, C)] {
            hand.does(id, Started, at);
            hand.does(id, Ended, at);
        }
        assert_eq!(hand.after(FRAME), [Felt::At(A), Felt::Left(true, A)]);
        for (at, next) in [(A, B), (B, C)] {
            assert_eq!(hand.after(FRAME), [Felt::Left(false, at), Felt::At(next)]);
            assert_eq!(hand.after(FRAME), [Felt::Left(true, next)]);
        }
        assert_eq!(hand.after(FRAME), [Felt::Left(false, C)]);
        assert_eq!(hand.after(FRAME), []);
    }

    #[test]
    fn a_flick_within_a_frame_still_drags() {
        let mut hand = Hand::new(1.0);
        hand.does(1, Started, A);
        hand.does(1, Moved, B);
        hand.does(1, Ended, B);
        let dragged = [Felt::At(A), Felt::Left(true, A), Felt::At(B)];
        assert_eq!(hand.after(FRAME), dragged);
        assert_eq!(hand.after(FRAME), [Felt::Left(false, B)]);
    }

    #[test]
    fn a_finger_lets_go_where_it_lifts() {
        let mut hand = Hand::new(1.0);
        hand.felt(1, Started, A);
        hand.felt(1, Moved, B);
        let lifted = [Felt::At(C), Felt::Left(false, C)];
        assert_eq!(hand.felt(1, Ended, C), lifted, "a drag");
        hand.felt(1, Started, A);
        let flicked = [Felt::Left(true, A), Felt::At(B)];
        assert_eq!(hand.felt(1, Ended, B), flicked, "never told as moved");
        assert_eq!(hand.after(FRAME), [Felt::Left(false, B)]);
        hand.felt(1, Started, A);
        let near = A + Vec2::X * 8.0;
        assert_eq!(hand.felt(1, Ended, near), [Felt::Left(true, A)], "a tap");
        assert_eq!(hand.after(FRAME), [Felt::Left(false, A)]);
    }

    #[test]
    fn two_fingers_slide_to_where_one_lifts_and_a_cancelled_one_moves_nothing() {
        for (phase, want) in [(Ended, Some(slid(100.0, 0.0))), (Cancelled, None)] {
            let mut hand = Hand::new(1.0);
            hand.felt(1, Started, A);
            hand.felt(2, Started, B);
            let felt = hand.felt(2, phase, B + Vec2::X * 200.0);
            assert_eq!(felt.first().copied(), want, "{phase:?}");
        }
    }

    #[test]
    fn a_finger_drags_from_where_it_landed_once_it_is_past_eight_points() {
        for scale in [1.0, 2.0, 3.0] {
            let mut hand = Hand::new(scale);
            hand.felt(1, Started, A);
            let edge = A + Vec2::X * 8.0 * scale;
            assert_eq!(hand.felt(1, Moved, edge), [], "at the slop");
            let far = edge + Vec2::X * 0.5;
            let dragged = hand.felt(1, Moved, far);
            assert_eq!(dragged, [Felt::Left(true, A), Felt::At(far)]);
            assert_eq!(hand.felt(1, Moved, A), [Felt::At(A)]);
            assert_eq!(hand.felt(1, Ended, A), [Felt::Left(false, A)]);
        }
    }

    #[test]
    fn a_finger_holds_the_button_a_tenth_of_a_second_after_it_landed() {
        let mut hand = Hand::new(1.0);
        hand.felt(1, Started, A);
        assert_eq!(hand.after(99), []);
        assert_eq!(hand.after(1), [Felt::Left(true, A)]);
        assert_eq!(hand.after(500), []);
        assert_eq!(hand.felt(1, Cancelled, A), [Felt::Left(false, A)]);
    }

    #[test]
    fn a_finger_that_moved_a_little_before_it_holds_the_button_drags_that_far() {
        let near = A + Vec2::X * 7.0;
        for (phase, lifted) in [(Ended, near), (Ended, B), (Cancelled, B)] {
            let mut hand = Hand::new(1.0);
            hand.felt(1, Started, A);
            assert_eq!(hand.felt(1, Moved, near), []);
            assert_eq!(hand.after(100), [Felt::Left(true, A), Felt::At(near)]);
            assert_eq!(hand.after(FRAME), []);
            let want = if (phase, lifted) == (Ended, B) {
                vec![Felt::At(B), Felt::Left(false, B)]
            } else {
                vec![Felt::Left(false, near)]
            };
            assert_eq!(hand.felt(1, phase, lifted), want, "{phase:?} {lifted}");
        }
    }

    #[test]
    fn a_slow_frame_before_a_finger_lands_is_no_part_of_its_wait() {
        let mut hand = Hand::new(1.0);
        hand.after(120);
        assert_eq!(hand.felt(1, Started, A), [Felt::At(A)]);
        assert_eq!(hand.after(FRAME), []);
        hand.does(2, Started, B);
        assert_eq!(hand.after(500), [], "two fingers never click");
    }

    #[test]
    fn a_second_finger_soon_after_the_first_is_no_click() {
        let mut hand = Hand::new(1.0);
        hand.felt(1, Started, A);
        assert_eq!(hand.felt(2, Started, B), []);
        assert_eq!(hand.felt(1, Ended, A), []);
        assert_eq!(hand.felt(2, Moved, A), [], "the one left is spent");
        assert_eq!(hand.after(500), []);
        assert_eq!(hand.felt(2, Ended, B), []);
        assert_eq!(hand.after(500), []);
        assert_eq!(hand.felt(1, Started, A), [Felt::At(A)]);
    }

    #[test]
    fn a_finger_that_waited_long_enough_presses_though_no_frame_came_before_the_next_event() {
        let near = A + Vec2::X * 7.0;
        for (id, phase, at) in [(2, Started, B), (1, Ended, near), (1, Cancelled, near)] {
            for (millis, held) in [(99, false), (100, true), (150, true)] {
                let mut hand = Hand::new(1.0);
                hand.felt(1, Started, A);
                hand.does(1, Moved, near);
                hand.now += Duration::from_millis(millis);
                hand.does(id, phase, at);
                let (told, then) = if held {
                    let dragged = vec![Felt::Left(true, A), Felt::At(near)];
                    (dragged, vec![Felt::Left(false, near)])
                } else if phase == Ended {
                    (vec![Felt::Left(true, A)], vec![Felt::Left(false, A)])
                } else {
                    (vec![], vec![])
                };
                assert_eq!(hand.after(0), told, "{phase:?} {millis}");
                assert_eq!(hand.after(FRAME), then, "{phase:?} {millis}");
                assert_eq!(hand.after(500), [], "{phase:?} {millis}");
            }
        }
    }

    #[test]
    fn a_second_finger_ends_a_drag() {
        let mut hand = Hand::new(1.0);
        hand.felt(1, Started, A);
        hand.felt(1, Moved, C);
        assert_eq!(hand.felt(2, Started, B), [Felt::Left(false, C)]);
        assert_eq!(hand.felt(1, Ended, C), []);
    }

    #[test]
    fn a_finger_that_lands_twice_lets_go_of_its_first_drag() {
        let mut hand = Hand::new(1.0);
        hand.felt(1, Started, A);
        hand.felt(1, Moved, B);
        let again = [Felt::Left(false, B), Felt::At(C)];
        assert_eq!(hand.felt(1, Started, C), again);
        assert_eq!(hand.after(100), [Felt::Left(true, C)]);
    }

    #[test]
    fn two_fingers_slide_pinch_and_twist() {
        let mut hand = Hand::new(1.0);
        hand.felt(1, Started, A);
        hand.felt(2, Started, B);
        let spread = hand.felt(2, Moved, A + Vec2::X * 200.0);
        let [slide, Felt::Both(Input::Pinch(pinch)), twist] = spread[..] else {
            panic!("{spread:?}");
        };
        assert_eq!(slide, slid(50.0, 0.0));
        assert_eq!(twist, Felt::Both(Input::Twist(0.0)));
        assert!((pinch.exp() - 2.0).abs() < 1e-5, "{pinch}");
        let turned = hand.felt(2, Moved, A + Vec2::Y * 200.0);
        let Some(Felt::Both(Input::Twist(twist))) = turned.last() else {
            panic!("{turned:?}");
        };
        assert!((twist - std::f32::consts::FRAC_PI_2).abs() < 1e-5);
    }

    #[test]
    fn a_pinch_along_a_line_never_twists_and_a_turn_does_by_its_angle() {
        for way in [Vec2::X, Vec2::Y, Vec2::ONE, Vec2::new(-3.0, 4.0)] {
            for (from, to) in [(101.5, 101.6), (101.6, 101.5), (40.25, 900.7)] {
                let told = both(([Vec2::ZERO, way * from], [Vec2::ZERO, way * to]));
                let Some(Felt::Both(Input::Twist(twist))) = told.last() else {
                    panic!("{told:?}");
                };
                assert!(twist.abs() < 1e-6, "{way} {from} {to} {twist}");
                if way.min_element() == 0.0 {
                    assert_eq!(*twist, 0.0, "{way} {from} {to}");
                }
            }
        }
        for angle in [-3.0_f32, -0.5, -0.0001, 0.0001, 0.5, 3.0] {
            let turned = Vec2::from_angle(angle) * 150.0;
            let told = both(([Vec2::ZERO, Vec2::X * 100.0], [Vec2::ZERO, turned]));
            let Some(Felt::Both(Input::Twist(twist))) = told.last() else {
                panic!("{told:?}");
            };
            assert!((twist - angle).abs() < 1e-6, "{angle} {twist}");
        }
    }

    #[test]
    fn of_three_fingers_the_two_that_landed_first_count_and_then_the_two_left() {
        let mut hand = Hand::new(1.0);
        for (id, at) in [(1, A), (2, B), (3, C)] {
            hand.felt(id, Started, at);
        }
        let still = hand.felt(3, Moved, C + Vec2::X * 40.0);
        assert_eq!(still.first(), Some(&slid(0.0, 0.0)));
        assert_eq!(hand.felt(1, Ended, A), []);
        let two = hand.felt(3, Moved, C + Vec2::X * 60.0);
        assert_eq!(two.first(), Some(&slid(10.0, 0.0)), "no jump to the new");
        assert_eq!(hand.felt(2, Ended, B), []);
        assert_eq!(hand.felt(3, Moved, A), []);
        assert_eq!(hand.after(500), []);
    }

    #[test]
    fn fingers_within_a_pixel_of_each_other_only_slide() {
        for near in [Vec2::ZERO, Vec2::X] {
            let mut hand = Hand::new(1.0);
            hand.felt(1, Started, A);
            hand.felt(2, Started, A + near);
            let apart = hand.felt(2, Moved, A + near + Vec2::X * 50.0);
            assert_eq!(apart, [slid(25.0, 0.0)]);
            let together = hand.felt(2, Moved, A + near);
            assert_eq!(together, [slid(-25.0, 0.0)]);
        }
    }

    #[test]
    fn a_cancelled_touch_or_an_unknown_finger_does_nothing() {
        let mut hand = Hand::new(1.0);
        assert_eq!(hand.felt(7, Moved, A), []);
        assert_eq!(hand.felt(7, Ended, A), []);
        hand.felt(1, Started, A);
        assert_eq!(hand.felt(1, Cancelled, A), []);
        assert_eq!(hand.after(500), []);
    }

    #[test]
    fn letting_go_tells_the_release_of_a_press_that_was_told_and_no_more() {
        let up = Some(Felt::Left(false, A));
        for (frames, ended, want) in [
            (0, false, None),
            (1, false, up),
            (0, true, None),
            (1, true, up),
            (2, true, None),
        ] {
            let mut hand = Hand::new(1.0);
            hand.felt(1, Started, A);
            if ended {
                hand.does(1, Ended, A);
            }
            for _ in 0..frames {
                hand.after(100);
            }
            assert_eq!(hand.touches.let_go(), want, "{frames} {ended}");
            assert_eq!(hand.after(500), []);
            assert_eq!(hand.felt(2, Started, B), [Felt::At(B)], "the first again");
        }
    }
}
