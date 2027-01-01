use super::bent::Part;
use super::hold::{FIRM, Hold, Pull, Speeds};
use super::side::Tip;
use super::six::Both;
use glam::{DMat3, DVec3};
use std::collections::BTreeSet;

const STIFF: f64 = 0.5;
const SINKS: f64 = 4e-4;

struct Rest<'a> {
    own: &'a Tip,
    next: &'a Tip,
    posed: &'a Pull,
    goal: DVec3,
    way: DVec3,
    pushed: bool,
}

fn gives(tip: &Tip, way: DVec3) -> f64 {
    way.dot(tip.own * way)
}

fn by_held(tip: &Tip) -> bool {
    let held = |place: usize| {
        let gives = tip.gives.get(place);
        gives.is_some_and(|gives| gives.goes == DMat3::ZERO)
    };
    let mut each = tip.parts.iter();
    each.any(|part| part.share > 0.0 && held(part.place))
}

impl<'a> Rest<'a> {
    fn of(hold: &'a Hold, side: usize) -> Option<Self> {
        let [one, other] = &hold.tips;
        let normal = hold.cross.normal;
        let (own, next, way) = if side == 0 {
            (one, other, -normal)
        } else {
            (other, one, normal)
        };
        let [_, posed @ ..] = &hold.pulls;
        let posed = posed.get(side)?;
        let goal = posed.line.as_ref()?.posed.get(side).copied().flatten();
        Some(Self {
            own,
            next,
            posed,
            goal: goal.unwrap_or_default(),
            way,
            pushed: hold.pulls.iter().any(|pull| pull.now.out > 0.0),
        })
    }

    fn is_on_firm(&self) -> bool {
        gives(self.next, self.way) <= FIRM
    }

    fn is_short(&self) -> bool {
        let less = gives(self.next, self.way) <= STIFF * gives(self.own, self.way);
        self.pushed && less && by_held(self.own)
    }

    fn parts(&self) -> impl Iterator<Item = &'a Part> {
        self.own.parts.iter().filter(|part| part.share > 0.0)
    }

    fn felt(&self) -> Vec<usize> {
        let felt = self.posed.now.out > 0.0;
        let each = self.parts().filter(|_| felt);
        each.map(|part| part.place).collect()
    }

    fn sinking(&self, speeds: &[Both<DVec3>], h: f64) -> Vec<usize> {
        let short = self.is_short();
        let sinks = |place: usize| {
            let goes = speeds.get(place).map(|own| own.goes);
            goes.is_some_and(|goes| (self.goal - goes).dot(self.way) * h > SINKS)
        };
        let each = self.parts().map(|part| part.place);
        each.filter(|place| short && sinks(*place)).collect()
    }
}

/// Which of the two lean on their pose, and which places of them are to turn no more for a push, besides those that it has stopped, in a part of a step of `h`.
pub fn leaning(holds: &[Hold], speeds: &Speeds, h: f64) -> [Option<BTreeSet<usize>>; 2] {
    [0, 1].map(|side| {
        let each = holds.iter().filter_map(|hold| Rest::of(hold, side));
        let each: Vec<Rest> = each.collect();
        let firm = || each.iter().filter(|own| own.is_on_firm());
        let lies = firm().any(|own| own.pushed);
        let stopped = firm().any(|own| own.own.ends.is_some());
        let speeds = speeds.get(side).map_or(&[][..], Vec::as_slice);
        let felt = each.iter().filter(|_| lies).flat_map(Rest::felt);
        let sinking = each.iter().flat_map(|own| own.sinking(speeds, h));
        let places: BTreeSet<usize> = felt.chain(sinking).collect();
        (stopped || !places.is_empty()).then_some(places)
    })
}

#[cfg(test)]
mod tests {
    use super::super::hold::{FIRM, Hold, Line, Pull, Pushed};
    use super::super::side::Tip;
    use super::leaning;
    use crate::soft::{Cross, On};
    use crate::solve::bent::Part;
    use crate::solve::six::Both;
    use glam::{DMat3, DVec3};

    const H: f64 = 0.002;

    fn even(of: f64) -> DMat3 {
        DMat3::from_diagonal(DVec3::splat(of))
    }

    fn tip(gives: f64, shares: [f64; 2], held: bool) -> Tip {
        let part = |place: usize| Part {
            place,
            share: shares[place],
            ..Part::NONE
        };
        let place = |own: f64| Both {
            goes: even(own),
            turns: DMat3::ZERO,
        };
        Tip {
            on: On::default(),
            parts: [part(0), part(1)],
            roll: DVec3::ZERO,
            gives: vec![place(if held { 0.0 } else { 1.0 }), place(1.0)],
            own: even(gives),
            miss: DVec3::ZERO,
            ends: None,
        }
    }

    fn hold(tips: [Tip; 2], out: [f64; 2]) -> Hold {
        let pull = |posed: [Option<DVec3>; 2], out: f64| Pull {
            line: Some(Line { gap: 0.0, posed }),
            now: Pushed {
                out,
                aside: DVec3::ZERO,
            },
            before: Pushed::default(),
        };
        Hold {
            cross: Cross {
                names: [0, 0],
                on: [On::default(); 2],
                normal: DVec3::Y,
                gap: 0.0,
            },
            tips,
            pulls: [
                pull([None; 2], out[0]),
                Pull::default(),
                pull([None, Some(DVec3::ZERO)], out[1]),
            ],
            slides: DVec3::ZERO,
            coming: 0.0,
        }
    }

    fn led(holds: &[Hold], sinks: [f64; 2]) -> Option<Vec<usize>> {
        let goes = sinks.map(|sinks| Both {
            goes: DVec3::NEG_Y * sinks,
            turns: DVec3::ZERO,
        });
        let [other, own] = leaning(holds, &[goes.to_vec(), goes.to_vec()], H);
        assert_eq!(other, None, "what is not led has no pose to lean on");
        own.map(Vec::from_iter)
    }

    #[test]
    fn what_a_push_in_its_first_link_only_sinks_turns_no_more_there() {
        let (fast, up) = ([0.3; 2], [-0.3; 2]);
        for (share, held, beside, out, sinks, wanted) in [
            (0.6, true, 1.0, [1.0, 0.0], fast, Some(vec![0, 1])),
            (0.6, true, 1.0, [0.0, 1.0], fast, Some(vec![0, 1])),
            (0.1, true, 1.0, [1.0, 0.0], fast, Some(vec![0, 1])),
            (0.6, true, 1.0, [1.0, 0.0], [0.0, 0.3], Some(vec![1])),
            (0.6, true, 1.0, [1.0, 0.0], [0.1, 0.1], None),
            (0.6, true, 1.0, [1.0, 0.0], up, None),
            (0.0, true, 1.0, [1.0, 0.0], fast, None),
            (0.6, false, 1.0, [1.0, 0.0], fast, None),
            (0.6, true, 1.1, [1.0, 0.0], fast, None),
            (0.6, true, 1.0, [0.0, 0.0], fast, None),
        ] {
            let own = tip(2.0, [share, 1.0 - share], held);
            let next = tip(beside, [0.0, 1.0], false);
            let told = led(&[hold([next, own], out)], sinks);
            assert_eq!(told, wanted, "{share} {held} {beside} {out:?} {sinks:?}");
        }
    }

    #[test]
    fn either_of_the_two_sinks_against_the_push_on_it_and_as_its_pose_goes() {
        for (pose, goes, wanted) in [
            (0.0, 0.3, true),
            (0.0, -0.3, false),
            (0.3, 0.3, false),
            (-0.3, 0.0, true),
        ] {
            let own = tip(2.0, [0.6, 0.4], true);
            let mut hold = hold([own, tip(1.0, [0.0, 1.0], false)], [1.0, 0.0]);
            let posed = Line {
                gap: 0.0,
                posed: [Some(DVec3::Y * pose), None],
            };
            let [_, one, other] = &mut hold.pulls;
            (one.line, other.line) = (Some(posed), None);
            let both = Both {
                goes: DVec3::Y * goes,
                turns: DVec3::ZERO,
            };
            let [own, _] = leaning(&[hold], &[vec![both; 2], vec![both; 2]], H);
            assert_eq!(own.is_some(), wanted, "{pose} {goes}");
        }
    }

    #[test]
    fn what_lies_on_what_no_push_moves_turns_no_more_where_its_pose_is_felt() {
        let far = |out: [f64; 2]| {
            let own = tip(1.0, [0.0, 1.0], false);
            hold([tip(9.0, [0.0, 1.0], false), own], out)
        };
        let near = |gives: f64, out: f64| {
            let own = tip(1.0, [1.0, 0.0], false);
            hold([tip(gives, [0.0, 1.0], false), own], [out, 0.0])
        };
        for (gives, lies, felt, wanted) in [
            (FIRM, 1.0, 1.0, Some(vec![1])),
            (FIRM * 2.0, 1.0, 1.0, None),
            (FIRM, 0.0, 1.0, None),
            (FIRM, 1.0, 0.0, None),
        ] {
            let told = led(&[near(gives, lies), far([1.0, felt])], [0.0; 2]);
            assert_eq!(told, wanted, "{gives} {lies} {felt}");
        }
    }

    #[test]
    fn one_leans_where_its_pose_stops_it_on_what_no_push_moves() {
        let stop = Some([DVec3::ZERO; 2]);
        for (ends, gives, wanted) in [
            (stop, FIRM, Some(vec![])),
            (stop, FIRM * 2.0, None),
            (None, 0.0, None),
        ] {
            let own = tip(1.0, [0.0, 1.0], false);
            let mut hold = hold([tip(gives, [0.0, 1.0], false), own], [0.0; 2]);
            hold.tips[1].ends = ends;
            assert_eq!(led(&[hold], [0.0; 2]), wanted, "{ends:?} {gives}");
        }
        assert_eq!(led(&[], [0.0; 2]), None);
    }
}
