use loom_audio::{
    Contact, Envelope, Layer, Listener, Material, MaterialId, Mixer, Play, Recipe, Says, Source,
    Touch, Touches, Wave, materials, rows,
};
use loom_streams::Seed;
use proptest::collection::vec;
use proptest::prelude::*;

const RATE: u32 = 48_000;
const FRAMES_A_TICK: usize = 800;
const TICK: f32 = 1.0 / 60.0;
const HERE: [f32; 3] = [0.0; 3];
const BRIEF: rows::Voice = rows::slide(Wave::Sine, [880.0; 2], 0.5, [0.0, 0.0, 4e-5, 0.0]);
const CONTACTS: [Contact; 4] = [
    Contact::Knocked,
    Contact::Pressed,
    Contact::Brushed,
    Contact::LetGo,
];
const STOCK: [(&str, Material); 7] = [
    ("plush", materials::PLUSH),
    ("wool", materials::WOOL),
    ("wood", materials::WOOD),
    ("stone", materials::STONE),
    ("leaf", materials::LEAF),
    ("cloth", materials::CLOTH),
    ("water", materials::WATER),
];

struct Room {
    mixer: Mixer,
    touches: Touches,
    ids: [MaterialId; 7],
}

fn room(seed: u64) -> Room {
    let mut mixer = Mixer::new(RATE, 64, Seed(seed));
    let mut touches = Touches::new(Seed(seed));
    let ids = STOCK.map(|(_, one)| touches.add(&mut mixer, &one).unwrap());
    Room {
        mixer,
        touches,
        ids,
    }
}

impl Room {
    fn hear(&mut self, ticks: &[Vec<Touch>]) -> (Vec<f32>, usize) {
        let (mut heard, mut started) = (Vec::new(), 0);
        for touches in ticks {
            for play in self.touches.heard(TICK, touches) {
                started += usize::from(self.mixer.play(play).is_some());
            }
            let mut more = vec![0.0; FRAMES_A_TICK * 2];
            self.mixer.fill(&mut more);
            heard.append(&mut more);
        }
        (heard, started)
    }
}

fn once(touch: Touch, ticks: usize) -> Vec<Vec<Touch>> {
    let mut all = vec![Vec::new(); ticks];
    all[0].push(touch);
    all
}

fn loud(heard: &[f32]) -> f32 {
    let count = u16::try_from(heard.len() / 100).unwrap();
    let sum: f32 = heard.iter().map(|one| one * one).sum();
    (sum / 100.0 / f32::from(count)).sqrt()
}

fn most(heard: &[f32]) -> f32 {
    heard.iter().fold(0.0, |most, one| most.max(one.abs()))
}

#[test]
fn every_stock_material_has_four_sounds_of_its_own_that_are_heard_and_end() {
    let mut all: Vec<(String, Vec<f32>)> = Vec::new();
    for (n, (name, _)) in STOCK.into_iter().enumerate() {
        for contact in CONTACTS {
            let mut room = room(1);
            let touch = Touch::new(contact, [room.ids[n]; 2], HERE, [2.0, 200.0]);
            let (heard, started) = room.hear(&once(touch, 90));
            let name = format!("{name} {contact:?}");
            assert_eq!(started, 1, "{name}");
            let peak = most(&heard);
            assert!((0.05..0.95).contains(&peak), "{name}: {peak}");
            assert_eq!(room.mixer.voices(), 0, "{name} goes on");
            for (other, before) in &all {
                assert!(*before != heard, "{name} is {other}");
            }
            all.push((name, heard));
        }
    }
}

#[test]
fn harder_and_faster_is_louder_and_a_soft_partner_muffles() {
    let peak = |between: [usize; 2], push| {
        let mut room = room(2);
        let between = between.map(|n| room.ids[n]);
        let knock = Touch::knock(between, HERE, push);
        most(&room.hear(&once(knock, 30)).0)
    };
    let (plush, wood, stone) = (0, 2, 3);
    let soft = peak([wood, stone], [1.0, 0.2]);
    let harder = peak([wood, stone], [1.0, 2.0]);
    let faster = peak([wood, stone], [4.0, 0.2]);
    assert!(harder > soft * 1.3, "{harder} {soft}");
    assert!(faster > soft * 1.3, "{faster} {soft}");
    let bright = |heard: &[f32]| {
        let steps = heard.iter().zip(&heard[2..]);
        let steps: f32 = steps.map(|(one, next)| (next - one).powi(2)).sum();
        steps / heard.iter().map(|one| one * one).sum::<f32>()
    };
    let tone = |between: [usize; 2], push| {
        let mut room = room(2);
        let between = between.map(|n| room.ids[n]);
        bright(&room.hear(&once(Touch::knock(between, HERE, push), 30)).0)
    };
    assert!(tone([wood, plush], [1.0, 1.0]) < tone([wood, stone], [1.0, 1.0]) * 0.5);
    assert!(tone([stone, stone], [1.0, 9.0]) < tone([stone, stone], [1.0, 0.1]));
}

#[test]
fn a_touch_is_heard_from_its_place() {
    let sides = |at| {
        let mut room = room(3);
        let ears = Listener {
            at: [10.0, 0.0, 0.0],
            right: [1.0, 0.0, 0.0],
        };
        assert!(room.mixer.set_listener(ears));
        let knock = Touch::knock([room.ids[2]; 2], at, [2.0, 1.0]);
        let (heard, _) = room.hear(&once(knock, 30));
        [0, 1].map(|side| {
            let side: Vec<_> = heard.iter().skip(side).step_by(2).copied().collect();
            most(&side)
        })
    };
    let [left, right] = sides([5.0, 0.0, 0.0]);
    assert!(left > 0.05 && right < left * 0.01, "{left} {right}");
    let [left, right] = sides([15.0, 0.0, 0.0]);
    assert!(right > 0.05 && left < right * 0.01, "{left} {right}");
    assert_eq!(sides([60.0, 0.0, 0.0]), [0.0; 2]);
}

#[test]
fn a_spill_of_beads_is_one_soft_sound_and_not_a_rattle() {
    let beads = |room: &Room| -> Vec<Vec<Touch>> {
        let knock = |n: u8| {
            let at = [f32::from(n % 5) - 2.0, 0.0, 0.0];
            Touch::knock([room.ids[2], room.ids[3]], at, [1.5, 0.004])
        };
        (0..60_u8)
            .map(|tick| (0..8).map(|n| knock(n + tick)).collect())
            .collect()
    };
    let mut blended = room(4);
    let ticks = beads(&blended);
    let (soft, started) = blended.hear(&ticks);
    assert!(started <= 42, "{started} sounds for 480 touches");
    let mut one = room(4);
    let single = most(&one.hear(&once(ticks[0][0], 60)).0);
    let peak = most(&soft);
    assert!(peak < single * 4.0, "{peak} of all, {single} of one");
    let levels: Vec<_> = soft[FRAMES_A_TICK * 20..]
        .chunks(FRAMES_A_TICK * 6)
        .filter(|part| part.len() == FRAMES_A_TICK * 6)
        .map(loud)
        .collect();
    let low = levels.iter().copied().fold(f32::MAX, f32::min);
    let high = levels.iter().copied().fold(0.0, f32::max);
    assert!(low > 0.002 && high < low * 3.0, "{low} to {high}");
}

#[test]
fn a_brush_that_goes_on_is_one_sound_that_goes_on() {
    let mut room = room(5);
    let between = [room.ids[1], room.ids[4]];
    let brush = Touch::new(Contact::Brushed, between, HERE, [1.0, 10.0]);
    let (heard, _) = room.hear(&vec![vec![brush]; 90]);
    let levels: Vec<_> = heard[FRAMES_A_TICK * 40..]
        .chunks(FRAMES_A_TICK * 4)
        .map(loud)
        .collect();
    let low = levels.iter().copied().fold(f32::MAX, f32::min);
    let high = levels.iter().copied().fold(0.0, f32::max);
    assert!(low > 0.01 && high < low * 1.8, "{low} to {high}");
}

#[test]
fn a_caller_silences_or_swaps_one_touch_and_no_other() {
    let mut room = room(6);
    let layers = vec![Layer::new(Source::tone(Wave::Triangle, 900.0))];
    let squeak = room.mixer.add_recipe(&Recipe { layers }).unwrap();
    let knock = |x: f32| Touch::knock([room.ids[2]; 2], [x, 0.0, 0.0], [2.0, 1.0]);
    let says = |x, says| Touch { says, ..knock(x) };
    let mut ask = |all: &[Touch]| room.touches.heard(TICK, all);
    let own = ask(&[knock(1.0)])[0];
    let plays = ask(&[
        knock(1.0),
        says(2.0, Says::Silent),
        says(3.0, Says::Instead(squeak)),
        knock(4.0),
    ]);
    let got: Vec<_> = plays
        .iter()
        .map(|play| (play.sound, play.place.unwrap().at[0], play.volume))
        .collect();
    let loud = own.volume;
    let want = [
        (own.sound, 1.0, loud),
        (squeak, 3.0, loud),
        (own.sound, 4.0, loud),
    ];
    assert_eq!(got, want);
    let small = |says| Touch {
        says,
        ..Touch::knock([room.ids[2]; 2], HERE, [1.0, 0.01])
    };
    let mut crowd = vec![small(Says::Own); 20];
    crowd.push(small(Says::Instead(squeak)));
    crowd.push(small(Says::Silent));
    let plays = room.touches.heard(TICK, &crowd);
    let sounds: Vec<_> = plays.iter().map(|play| play.sound).collect();
    assert_eq!(sounds, [squeak, own.sound], "it is not lost among the many");
}

#[test]
fn a_recipe_lasts_as_many_times_as_long_as_it_is_asked_to_and_a_clip_does_not() {
    let source = |glide| Source::Tone {
        wave: Wave::Saw,
        hz: 300.0,
        to_hz: 500.0,
        glide,
    };
    let layer = |times: f32| Layer {
        envelope: Envelope {
            delay: 0.01 * times,
            attack: 0.02 * times,
            hold: 0.03 * times,
            decay: 0.04 * times,
        },
        ..Layer::new(source(0.05 * times))
    };
    let heard = |layer, length| {
        let mut mixer = Mixer::new(8_000, 1, Seed(7));
        let layers = vec![layer];
        let sound = mixer.add_recipe(&Recipe { layers }).unwrap();
        let play = Play::new(sound);
        mixer.play(Play { length, ..play }).unwrap();
        let mut out = vec![0.0; 40_000];
        mixer.fill(&mut out);
        out
    };
    for (length, times) in [(2.0, 2.0), (99.0, 10.0), (0.0, 0.1), (f32::NAN, 0.1)] {
        assert!(
            heard(layer(1.0), length) == heard(layer(times), 1.0),
            "{length}"
        );
    }
    let clip = |length| {
        let mut mixer = Mixer::new(8_000, 1, Seed(7));
        let sound = mixer.add_clip(&[0.5; 100], 8_000).unwrap();
        let play = Play::new(sound);
        mixer.play(Play { length, ..play }).unwrap();
        let mut out = [0.0; 600];
        mixer.fill(&mut out);
        out
    };
    assert_eq!(clip(3.0), clip(1.0));
}

fn small(id: MaterialId, x: f32) -> Touch {
    Touch::knock([id; 2], [x, 0.0, 0.0], [1.0, 0.01])
}

#[test]
fn small_knocks_just_out_of_hearing_stay_so_when_they_are_blended() {
    for near in [1.0_f32, 15.0, 29.0, 29.9, 30.0, 40.0] {
        let far = near.max(30.0);
        let (past, under) = (far + 0.1, far - 0.05);
        for at in [
            [[past, 1.5], [past, -1.5], [past, -1.5], [past, 1.5]],
            [[past, 0.0], [under, 2.9], [under, -2.9], [past, 0.0]],
            [[past, 0.0], [past + 2.9, 0.0], [past, 0.0], [past, 0.0]],
            [[far, 1e-3], [far, -1e-3], [far, 1e-3], [far, -1e-3]],
        ] {
            let mut room = room(9);
            room.touches.near = near;
            let touch = |[x, y]: [f32; 2]| Touch::knock([room.ids[2]; 2], [x, y, 0.0], [1.0, 0.01]);
            let now = at.map(touch);
            let plays = room.touches.clone().heard(TICK, &now);
            assert_eq!(plays.len(), 1, "they are blended");
            let (heard, _) = room.hear(&[now.to_vec(), vec![], vec![], vec![]]);
            assert_eq!(most(&heard), 0.0, "{near} {at:?}");
        }
    }
}

#[test]
fn a_blend_that_waited_is_silent_once_its_knocks_are_past_a_nearer_far() {
    let heard = |far: f32| {
        let mut room = room(9);
        let wood = room.ids[2];
        room.touches.heard(TICK, &[small(wood, 0.0); 4]);
        let two = [-1.5, 1.5].map(|x| small(wood, x));
        assert_eq!(room.touches.heard(TICK, &two), [], "it waits its turn");
        room.touches.far = far;
        most(&room.hear(&[vec![], vec![], vec![], vec![]]).0)
    };
    assert_eq!([0.0, 1.0, 1.5].map(heard), [0.0; 3]);
    assert!(heard(30.0) > 0.01);
}

#[test]
fn a_knock_past_far_changes_nothing_here_when_far_changes() {
    for (before, now) in [(30.0, 3.0), (3.0, 30.0), (30.0, 1e-4), (1e-6, 1e-7)] {
        let plays = |others: usize| {
            let mut room = room(14);
            let wood = room.ids[2];
            room.touches.far = before;
            let past = vec![small(wood, before * 4.0 / 3.0); others];
            room.touches.heard(TICK, &past);
            room.touches.far = now;
            room.touches.heard(TICK, &[small(wood, now * 4.0 / 3.0)])
        };
        let alone = plays(0);
        assert_eq!(alone.len(), 1);
        assert_eq!(plays(1), alone, "{before} to {now}");
    }
}

#[test]
fn a_knock_long_ago_does_not_gather_the_next_ones_however_the_wait_is_cut() {
    let after = |gaps: &[f32]| {
        let mut room = room(13);
        let wood = room.ids[2];
        room.touches.heard(TICK, &[small(wood, 0.0)]);
        let (last, waits) = gaps.split_last().unwrap();
        for wait in waits {
            assert_eq!(room.touches.heard(*wait, &[]), []);
        }
        let now = [-2.9, 2.9, -2.9, 2.9].map(|x| small(wood, x));
        room.touches.heard(*last, &now)
    };
    let plays = after(&[2.0]);
    assert_eq!(plays.len(), 4);
    assert!(plays.iter().all(|play| play.fade_in == 0.0));
    assert_eq!(after(&[1.0, 1.0]), plays);
}

#[test]
fn small_knocks_here_sound_the_same_whatever_knocks_far_away() {
    let heard = |here: usize, others: usize, first: bool| {
        let mut room = room(297);
        let local = vec![small(room.ids[2], 0.0); here];
        let far = vec![small(room.ids[2], 500.0); others];
        let loud = vec![Touch::knock([room.ids[3]; 2], [500.0, 0.0, 0.0], [3.0, 3.0]); others];
        let far = [far, loud].concat();
        let both = if first {
            [far, local].concat()
        } else {
            [local, far].concat()
        };
        let mut ticks = vec![vec![]; 60];
        for tick in [0, 1, 2, 20, 45] {
            ticks[tick].clone_from(&both);
        }
        room.hear(&ticks).0
    };
    for here in [1, 4] {
        let alone = heard(here, 0, false);
        assert!(most(&alone) > 0.01);
        for others in [1, 3, 9] {
            for first in [false, true] {
                let same = heard(here, others, first) == alone;
                assert!(same, "{here} here, {others} far away, first: {first}");
            }
        }
    }
}

#[test]
fn a_play_with_a_seed_neither_draws_from_the_mixer_nor_minds_what_did() {
    let heard = |before: &[Option<Seed>], seed: Option<Seed>, mixers: u64| {
        let mut mixer = Mixer::new(8_000, 8, Seed(mixers));
        let layers = vec![Layer::new(Source::Noise); 2];
        let sound = mixer.add_recipe(&Recipe { layers }).unwrap();
        for seed in before {
            let volume = 0.0;
            let play = Play::new(sound);
            mixer
                .play(Play {
                    seed: *seed,
                    volume,
                    ..play
                })
                .unwrap();
        }
        let play = Play::new(sound);
        mixer.play(Play { seed, ..play }).unwrap();
        let mut out = [0.0; 400];
        mixer.fill(&mut out);
        out.map(f32::to_bits)
    };
    let [one, two] = [1, 2].map(|seed| Some(Seed(seed)));
    let first = heard(&[], None, 5);
    assert_eq!(heard(&[one, two], None, 5), first);
    assert_ne!(heard(&[None], None, 5), first);
    let own = heard(&[], one, 5);
    assert_eq!(heard(&[None, two, None], one, 5), own);
    let others = [2, 3, 4].map(|seed| heard(&[], Some(Seed(seed)), 5));
    assert!(others.iter().all(|other| *other != own));
    assert!(heard(&[], one, 6) != own && first != own);
}

#[test]
fn what_cannot_sound_changes_nothing_of_what_does() {
    let mute = Material {
        hard: 0.6,
        knocked: &[],
        pressed: &[],
        brushed: &[],
        let_go: &[],
    };
    let hushed = Material {
        knocked: &[rows::ring(880.0, 0.0, [0.0, 0.5])],
        ..mute
    };
    let cut = Material {
        knocked: &[
            rows::ring(880.0, 0.0, [0.0, 0.5]).again(16, 0.0),
            rows::ring(880.0, 0.5, [0.0, 0.5]),
        ],
        ..mute
    };
    let idle = Material {
        knocked: &[rows::crackle(0.0, [900.0, 2.0], 0.5, [0.0, 0.1, 0.2, 0.3])],
        ..mute
    };
    let brief = Material {
        knocked: &[BRIEF],
        ..mute
    };
    let plays = |which: Option<usize>, count: usize| {
        let mut room = room(11);
        let ids = [mute, hushed, cut, idle, brief]
            .map(|one| room.touches.add(&mut room.mixer, &one).unwrap());
        let extra = which.map(|n| small(ids.get(n).copied().unwrap_or(MaterialId(99)), 0.0));
        let mut all = Vec::new();
        for _ in 0..3 {
            let mut now: Vec<_> = extra.into_iter().cycle().take(count).collect();
            now.push(small(room.ids[2], 0.0));
            all.extend(room.touches.heard(0.1, &now));
        }
        all
    };
    let alone = plays(None, 0);
    assert_eq!(alone.len(), 3);
    assert!(alone.iter().all(|play| play.fade_in == 0.0));
    for which in 0..6 {
        for count in [3, 30] {
            assert_eq!(plays(Some(which), count), alone, "{which}");
        }
    }
}

#[test]
fn the_same_knocks_sound_as_often_at_any_tick_rate() {
    let starts = |ticks_a_batch: u16| {
        let mut room = room(12);
        let four = vec![small(room.ids[2], 0.0); 4];
        let secs = 1.0 / f32::from(ticks_a_batch * 60);
        let mut starts = Vec::new();
        for tick in 0..ticks_a_batch * 60 {
            let first = tick.is_multiple_of(ticks_a_batch);
            let now: &[Touch] = if first { &four } else { &[] };
            for play in room.touches.heard(secs, now) {
                starts.push((tick / ticks_a_batch, tick % ticks_a_batch, play));
            }
        }
        starts
    };
    let at_60 = starts(1);
    let batches: Vec<_> = at_60.iter().map(|(batch, _, _)| *batch).collect();
    assert_eq!(batches, (0..60).step_by(3).collect::<Vec<_>>());
    for ticks_a_batch in [2, 4, 8, 16] {
        assert_eq!(starts(ticks_a_batch), at_60, "{ticks_a_batch}");
    }
}

fn number() -> impl Strategy<Value = f32> {
    prop_oneof![4 => 0.0..20.0_f32, 1 => proptest::num::f32::ANY]
}

fn touch() -> impl Strategy<Value = Touch> {
    let at = [number(), number(), number()];
    let says = prop_oneof![
        6 => Just(Says::Own),
        1 => Just(Says::Silent),
        1 => Just(Says::Instead(loom_audio::SoundId(3))),
    ];
    let which = (0..4_usize, [0..9_u32, 0..9_u32]);
    (which, at, [number(), number()], says).prop_map(|((contact, between), at, push, says)| Touch {
        says,
        ..Touch::new(CONTACTS[contact], between.map(MaterialId), at, push)
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]
    #[test]
    fn prop_any_touches_give_sounds_in_range_and_the_same_ones_again(
        ticks in vec(vec(touch(), 0..12), 1..12),
        seed in any::<u64>(),
    ) {
        let (heard, started) = room(seed).hear(&ticks);
        prop_assert!(heard.iter().all(|one| (-1.0..=1.0).contains(one)));
        let again = room(seed).hear(&ticks);
        prop_assert!((heard, started) == again);
    }

    #[test]
    fn prop_what_is_played_is_finite_and_no_louder_than_asked(
        ticks in vec(vec(touch(), 0..40), 1..12),
        secs in number(),
    ) {
        let mut room = room(1);
        for touches in &ticks {
            for play in room.touches.heard(secs, touches) {
                let place = play.place.unwrap();
                let all = [play.volume, play.pitch, play.length, place.near, place.far];
                prop_assert!(all.iter().chain(&place.at).all(|one| one.is_finite()), "{:?}", play);
                prop_assert!((0.0..=1.0).contains(&play.volume), "{:?}", play);
                prop_assert!((0.48..=2.08).contains(&play.pitch), "{:?}", play);
            }
        }
    }
}
