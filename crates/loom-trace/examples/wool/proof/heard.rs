use loom_audio::Play;

use super::feel::Thing::{self, Ground, Hard, Leaf, Sheet, Toy};
use super::feel::{Told, Voices, Wets};
use super::run::Run;
use super::script::{RAIN, SECS};
use super::show::Show;
use super::stage::Detail;
use crate::number::real;

pub(crate) const MOVES: [(Thing, Thing); 5] = [
    (Toy(0), Toy(1)),
    (Toy(1), Hard),
    (Toy(0), Leaf),
    (Toy(1), Sheet),
    (Hard, Ground),
];
pub(crate) const SITS: [(Thing, Thing); 2] = [(Toy(0), Ground), (Toy(1), Ground)];

type Plays = Vec<(f32, Play)>;

#[derive(Default)]
pub(crate) struct Steps(Vec<(f32, Vec<Told>, Wets)>);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Source {
    Touch(Thing, Thing),
    Rain,
    Splash,
}

impl Steps {
    pub(crate) fn of(show: Show) -> (Self, Run) {
        let mut steps = Self::default();
        let long = (SECS, super::show::RATE);
        let run = Run::listened(show.cast(), Detail::LIVE, long, |at, told, wet| {
            steps.0.push((at, told, wet));
        });
        (steps, run.unwrap())
    }

    fn heard(&self, run: &Run, wanted: impl Fn(Source) -> bool) -> Plays {
        let mut voices = Voices::new(&run.cast, None).unwrap();
        let dt = 1.0 / real(Detail::LIVE.rate);
        let mut plays = Plays::new();
        for (at, told, wet) in &self.0 {
            let (mut told, mut wet) = (told.clone(), wet.clone());
            told.retain(|own| wanted(Source::Touch(own.between[0], own.between[1])));
            wet.drops.retain(|_| wanted(Source::Rain));
            wet.splashes.retain(|_| wanted(Source::Splash));
            let heard = voices.heard(dt, &told, &wet);
            plays.extend(heard.into_iter().map(|own| (*at, own)));
        }
        plays
    }

    pub(crate) fn each_touch_and_the_splash_are_heard_among_all_others(&self, run: &Run) {
        let filmed = |mut own: Plays| {
            own.retain(|(at, _)| *at >= -0.5 / real(Detail::LIVE.rate));
            for (at, _) in &mut own {
                *at = at.max(0.0);
            }
            own
        };
        assert_eq!(filmed(self.heard(run, |_| true)), run.plays);
        let touches = MOVES.map(|(one, other)| Source::Touch(one, other));
        for source in touches.into_iter().chain([Source::Rain, Source::Splash]) {
            let alone = filmed(self.heard(run, |own| own == source));
            let others = filmed(self.heard(run, |own| own != source));
            let among = |all: &[(f32, Play)], [from, to]: [f32; 2]| {
                let own = alone.iter().filter(|own| (from..to).contains(&own.0));
                own.filter(|own| all.iter().any(|other| same(own, other)))
                    .count()
            };
            let whole = [0.0, SECS];
            assert!(among(&run.plays, whole) > 1, "{source:?} is drowned");
            assert_eq!(among(&others, whole), 0, "{source:?} is not left out");
            if !matches!(source, Source::Touch(_, Hard) | Source::Touch(Hard, _)) {
                assert!(
                    among(&run.plays, RAIN) > 1,
                    "{source:?} is lost in the rain"
                );
            }
        }
    }
}

fn same((at, one): &(f32, Play), (when, other): &(f32, Play)) -> bool {
    at.total_cmp(when).is_eq() && one.sound == other.sound && one.place == other.place
}
