use super::*;
use crate::Listener;
use crate::materials::{PLUSH, STONE, WOOD};

const TICK: f32 = 1.0 / 60.0;
const HERE: [f32; 3] = [1.0, 2.0, 3.0];
const NONE: [f32; 0] = [];

fn ready() -> (Mixer, Touches, [MaterialId; 3]) {
    let mut mixer = Mixer::new(8_000, 64, Seed(297));
    let mut touches = Touches::new(Seed(297));
    let ids = [PLUSH, WOOD, STONE].map(|one| touches.add(&mut mixer, &one).unwrap());
    (mixer, touches, ids)
}

fn near(one: f32, other: f32) -> bool {
    (one - other).abs() <= other.abs() * 1e-4
}

fn part(at: [f32; 3], power: f32, [pitch, length]: [f32; 2]) -> Part {
    Part {
        at: at.map(f64::from),
        spread: 0.0,
        power,
        most: power,
        pitch,
        length,
        seed: Seed(9),
    }
}

#[test]
fn power_sets_loudness_and_size_sets_tone_and_length() {
    let known = [
        ([1.0, 60.0], [0.675_48, 1.0, 1.0]),
        ([1.0, 600.0], [0.940_2, 0.681_29, 1.467_8]),
        ([2.0, 60.0], [0.784_7, 1.289_37, 0.890_9]),
        ([0.5, 6.0], [0.243_06, 1.138_34, 0.764_72]),
        ([5.0, 1.0], [0.295_88, 2.0, 0.5]),
        ([0.02, 1_000.0], [0.488_36, 0.5, 2.0]),
    ];
    for ([speed, force], [loud, pitch, length]) in known {
        let touch = Touch::new(Contact::Knocked, [MaterialId(0); 2], HERE, [speed, force]);
        let part = touch.felt().unwrap();
        let got = [loudness(part.power), part.pitch, part.length];
        assert!(near(got[0], loud), "{speed} {force}: {got:?}");
        assert!(near(got[1], pitch), "{speed} {force}: {got:?}");
        assert!(near(got[2], length), "{speed} {force}: {got:?}");
    }
}

#[test]
fn a_knock_of_an_impulse_is_the_push_of_a_sixtieth_of_a_second() {
    let ids = [MaterialId(3), MaterialId(4)];
    let touch = Touch::knock(ids, HERE, [2.0, 0.5]);
    let same = Touch::new(Contact::Knocked, ids, HERE, [2.0, 30.0]);
    assert_eq!(touch, same);
    assert_eq!((touch.says, touch.contact), (Says::Own, Contact::Knocked));
}

#[test]
fn a_joined_part_is_the_mean_by_power_and_as_wide_as_they_lie() {
    let parts = [
        part([0.0, 0.0, 0.0], 1.0, [1.0, 0.5]),
        part([4.0, 0.0, 0.0], 1.0, [2.0, 1.5]),
        part([2.0, 6.0, 3.0], 2.0, [0.5, 1.0]),
    ];
    let [one, two, three] = parts;
    for joined in [one.join(two).join(three), three.join(one.join(two))] {
        for (got, want) in joined.at.into_iter().zip([2.0, 3.0, 1.5]) {
            assert!((got - want).abs() < 1e-6, "{joined:?}");
        }
        let numbers = [joined.power, joined.most, joined.pitch, joined.length];
        for (got, want) in numbers.into_iter().zip([4.0, 2.0, 1.0, 1.0]) {
            assert!(near(got, want), "{joined:?}");
        }
        assert!((joined.spread - 13.25).abs() < 1e-6, "{joined:?}");
    }
}

#[test]
fn the_harder_of_two_is_muffled_by_the_softer() {
    let (_, touches, [plush, wood, stone]) = ready();
    let felt = part(HERE, 1_000.0, [1.0, 1.0]);
    let heard = |between: [MaterialId; 2]| {
        let touch = Touch::new(Contact::Knocked, between, HERE, [1.0, 1_000.0]);
        let each = touches.each(&touch, felt);
        each.map(|(id, part)| (id, part.power, part.length))
            .collect::<Vec<_>>()
    };
    assert_eq!(heard([wood, wood]), [(wood, 1_000.0, 1.0)], "one voice");
    for between in [[wood, stone], [stone, wood]] {
        let all = heard(between);
        assert_eq!(all.len(), 2);
        for (id, power, length) in all {
            let share = if id == wood { 1.0_f32 } else { 0.6 };
            assert!(near(power, 1_000.0 * share * share), "{id:?}: {power}");
            assert!(near(length, share.sqrt()), "{id:?}: {length}");
        }
    }
    let on_plush = heard([wood, plush]);
    assert!(near(on_plush[0].1, 1_000.0 / 144.0), "{on_plush:?}");
    assert!(near(on_plush[1].1, 1_000.0), "{on_plush:?}");
    assert_eq!(heard([wood, MaterialId(3)]), [], "nobody added it");
    let most = part(HERE, 8.0, [1.0; 2]).muffled(0.5).most;
    assert!(near(most, 2.0));
}

#[test]
fn what_is_too_faint_or_nowhere_is_not_heard() {
    let touch = |at, push| Touch::new(Contact::Pressed, [MaterialId(0); 2], at, push);
    let felt = |at, push| touch(at, push).felt().is_some();
    assert!(felt(HERE, [0.1, 0.001]) && !felt(HERE, [0.1, 0.000_1]));
    for bad in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        assert!(!felt(HERE, [bad, 1.0]) && !felt(HERE, [1.0, bad]), "{bad}");
        let at = [0.0, bad, 0.0];
        assert_eq!(felt(at, [1.0, 1.0]), bad.is_finite());
    }
    let far = touch([f32::MAX, -f32::MAX, 5.0], [f32::MAX; 2]).felt();
    let far = far.unwrap();
    assert_eq!((far.at, far.power), ([1e9, -1e9, 5.0], 1e12));
}

#[test]
fn many_small_ones_are_one_soft_play_a_material_and_few_are_their_own() {
    let (mut mixer, mut touches, [_, wood, stone]) = ready();
    (touches.near, touches.far) = (2.0, 90.0);
    (touches.bus, touches.priority) = (mixer.add_bus(1.0).unwrap(), 5);
    touches.volume = 0.5;
    let small = |x| Touch::new(Contact::Knocked, [wood, stone], [x, 0.0, 0.0], [1.0, 1.0]);
    let few = touches.heard(TICK, &[small(-3.0), small(3.0), small(3.0)]);
    assert_eq!(few.len(), 6);
    let xs = |plays: &[Play]| plays.iter().map(|play| play.place.unwrap().at[0]).collect();
    let few_at: Vec<_> = xs(&few);
    assert_eq!(few_at, [-3.0, -3.0, 3.0, 3.0, 3.0, 3.0]);
    assert!(few.iter().all(|play| play.fade_in == 0.0));

    let mut touches = Touches {
        crowds: Crowds::default(),
        ..touches
    };
    let many: Vec<_> = (0..200).map(|n| small([-3.0, 3.0][n % 2])).collect();
    let plays = touches.heard(TICK, &many);
    assert_eq!(plays.len(), 2, "{plays:?}");
    for (play, few) in plays.iter().zip(&few) {
        assert_eq!(play.sound, few.sound);
        assert_eq!((play.bus, play.priority), (touches.bus, 5));
        assert_eq!(play.fade_in, MURMUR_RISE_SECS);
        assert!(near(play.length, 2.0), "a short one is stretched too");
        assert!(near(play.volume, 0.5 * SMALL), "{play:?}");
        let place = play.place.unwrap();
        assert!(place.at[0].abs() < 1e-3, "{place:?}");
        let far = (90.0_f32 * 90.0 - 9.0).sqrt();
        assert!(near(place.near, 2.0) && near(place.far, far), "{place:?}");
    }
}

#[test]
fn four_at_once_are_many_and_so_are_enough_soon_after_each_other() {
    let count = |at_once: usize, gap: f32, ticks: usize| {
        let (_, mut touches, [_, wood, _]) = ready();
        let small = Touch::new(Contact::LetGo, [wood; 2], HERE, [1.0, 1.0]);
        let mut soft = false;
        for _ in 0..ticks {
            let plays = touches.heard(gap, &vec![small; at_once]);
            soft |= plays.iter().any(|play| play.fade_in > 0.0);
        }
        soft
    };
    assert!(!count(3, TICK, 1) && count(4, TICK, 1));
    assert!(count(1, 0.03, 60) && !count(1, 0.06, 60));
    let (_, mut touches, [_, wood, _]) = ready();
    let small = |contact| Touch::new(contact, [wood; 2], HERE, [1.0, 1.0]);
    let mixed = [Contact::Knocked, Contact::LetGo].map(small);
    let plays = touches.heard(TICK, &mixed.repeat(3));
    assert_eq!(plays.len(), 6, "three of each kind are few");
}

#[test]
fn a_loud_knock_is_its_own_but_what_lasts_blends_however_loud() {
    for (contact, own) in [
        (Contact::Knocked, true),
        (Contact::LetGo, true),
        (Contact::Pressed, false),
        (Contact::Brushed, false),
    ] {
        let (_, mut touches, [_, wood, _]) = ready();
        let loud = Touch::new(contact, [wood; 2], HERE, [2.0, 100.0]);
        let plays = touches.heard(TICK, &[loud; 10]);
        assert_eq!(plays.len(), if own { 10 } else { 1 }, "{contact:?}");
        let most = loudness(200.0);
        assert!(near(plays[0].volume, most), "{contact:?}: {plays:?}");
    }
}

#[test]
fn a_murmur_waits_its_turn_and_is_then_the_strongest_since_the_last() {
    let (_, mut touches, [_, wood, _]) = ready();
    let brush = |x, force| Touch::new(Contact::Brushed, [wood; 2], [x, 0.0, 0.0], [1.0, force]);
    let mut tick = |all: &[Touch]| {
        let plays = touches.heard(0.02, all);
        let places = plays.iter().map(|play| play.place.unwrap().at[0]);
        places.collect::<Vec<_>>()
    };
    assert_eq!(tick(&[brush(1.0, 9.0); 9]), [1.0], "the first is at once");
    assert_eq!(tick(&[brush(2.0, 5.0); 4]), NONE);
    assert_eq!(tick(&[brush(3.0, 7.0); 4]), NONE);
    assert_eq!(tick(&[brush(4.0, 6.0); 4]), [3.0]);
    assert_eq!(tick(&[brush(5.0, 6.0); 4]), NONE);
    assert_eq!(tick(&[]), NONE);
    assert_eq!(tick(&[]), [5.0], "it is due though nothing touches");
    assert_eq!(tick(&[]), NONE);
}

#[test]
fn each_touch_is_a_little_off_and_the_next_ones_do_not_mind_a_silent_one() {
    let pitches = |says| {
        let (_, mut touches, [_, wood, _]) = ready();
        let mut knocks = [Touch::knock([wood; 2], HERE, [1.0, 1.0]); 50];
        knocks[0].says = says;
        let plays = touches.heard(TICK, &knocks);
        plays.iter().map(|play| play.pitch).collect::<Vec<_>>()
    };
    let all = pitches(Says::Own);
    assert_eq!(all[1..], pitches(Says::Silent));
    assert!(all.iter().all(|pitch| (0.96..1.04).contains(pitch)));
    assert!(all.iter().any(|one| *one < 0.97) && all.iter().any(|one| *one > 1.03));
}

#[test]
fn touches_that_are_each_silent_are_silent_when_they_are_blended() {
    let (_, mut touches, [_, wood, _]) = ready();
    let mut chance = stream(Seed(312), "test");
    let mut blends = 0;
    for n in 0..4_000 {
        let mut one = |size: f32| (chance.unit() * 2.0 - 1.0) * size;
        let mut ears = Listener::default();
        ears.at = ears.at.map(|_| one([0.0, 1.0, 1e3, 1e6][n % 4]));
        let far = 40.0 + one(39.0);
        let near = [far, far.next_down(), 1.0][n % 3].min(far);
        let wide = far * [1e-6, 1e-4, 0.01, 0.05][n / 4 % 4];
        let way = ears.at.map(|_| one(1.0));
        let long = way.iter().map(|one| one * one).sum::<f32>().sqrt();
        let silent = |at| ears.hears(Some(&Place { at, near, far })).falloff == 0.0;
        let mut all = Vec::new();
        for _ in 0..16 {
            let [x, y, z] = [0, 1, 2].map(|n| ears.at[n] + way[n] / long * far + one(wide));
            all.push(Touch::knock([wood; 2], [x, y, z], [1.0, 0.01 + one(0.009)]));
        }
        all.retain(|touch| silent(touch.at));
        (touches.near, touches.far) = (near, far);
        for play in touches.heard(LONGEST_SECS, &all) {
            blends += usize::from(play.fade_in > 0.0);
            let falloff = ears.hears(play.place.as_ref()).falloff;
            assert_eq!(falloff, 0.0, "{ears:?} {near} {far} {play:?}");
        }
    }
    assert!(blends > 2_000, "{blends}");
}

#[test]
fn a_touch_swapped_for_another_sound_leaves_the_next_ones_as_they_were() {
    let (mut mixer, mut touches, [_, wood, stone]) = ready();
    let pressed = &[];
    let bell = touches.add(&mut mixer, &Material { pressed, ..WOOD });
    let bell = bell.unwrap();
    let after = |between, says| {
        let first = Touch::new(Contact::Pressed, between, [1.01, 2.0, 3.0], [1.0, 40.0]);
        let first = Touch { says, ..first };
        let next = Touch::knock([wood, stone], HERE, [2.0, 1.0]);
        let swap = Touch {
            says: Says::Instead(SoundId(0)),
            ..Touch::new(Contact::Pressed, [bell; 2], HERE, [1.0, 40.0])
        };
        let all = [first, next, swap, first, next, swap];
        let mut plays = touches.clone().heard(TICK, &all);
        plays.retain(|play| play.place.unwrap().at == HERE);
        plays
    };
    for between in [[wood, stone], [wood; 2], [bell, wood], [bell; 2]] {
        let own = after(between, Says::Own);
        assert_eq!(own.len(), 6, "{between:?}");
        for says in [Says::Instead(SoundId(0)), Says::Silent] {
            assert_eq!(after(between, says), own, "{between:?} {says:?}");
        }
    }
}

#[test]
fn a_knock_blends_by_what_is_left_of_it_to_hear() {
    let (mut mixer, mut touches, [plush, wood, _]) = ready();
    let knocked = &[];
    let hush = touches.add(&mut mixer, &Material { knocked, ..PLUSH });
    let hush = hush.unwrap();
    for (between, force, count) in [
        ([wood, hush], 6.0, 1),
        ([wood; 2], 6.0, 400),
        ([wood, plush], 6.0, 800),
        ([wood, hush], 2_000.0, 400),
    ] {
        let knock = Touch::new(Contact::Knocked, between, HERE, [1.0, force]);
        let plays = touches.clone().heard(TICK, &[knock; 400]);
        assert_eq!(plays.len(), count, "{between:?} {force}");
    }
}

#[test]
fn small_ones_are_many_only_where_they_are() {
    let (_, mut touches, [_, wood, _]) = ready();
    let small = |x| Touch::new(Contact::Knocked, [wood; 2], [x, 0.0, 0.0], [1.0, 1.0]);
    let mut ask = |xs: &[f32]| {
        let all: Vec<_> = xs.iter().map(|x| small(*x)).collect();
        let plays = touches.heard(1.0, &all);
        let told = |play: &Play| (play.place.unwrap().at[0].round(), play.fade_in > 0.0);
        plays.iter().map(told).collect::<Vec<_>>()
    };
    assert_eq!(ask(&[0.0, 3.0, 0.0, 3.0]), [(2.0, true)]);
    let four = [0.0, 3.5, 7.0, 10.5];
    assert_eq!(ask(&four), four.map(|x| (x.round(), false)));
    let two = [0.0, 0.0, 500.0, 0.0, 500.0, 500.0, 0.0, 500.0];
    assert_eq!(ask(&two), [(0.0, true), (500.0, true)]);
    touches.far = 100.0;
    let plays = touches.heard(1.0, &four.map(small));
    assert_eq!(plays.len(), 4, "10.5 is past a tenth of 100");
    let plays = touches.heard(1.0, &[0.0, 3.5, 7.0, 10.0].map(small));
    assert_eq!(plays.len(), 1);
}

#[test]
fn a_touch_is_a_sound_from_faint_on_and_its_own_from_small_on() {
    let push = |loud: f32| {
        let (mut low, mut high) = (0.0_f32.to_bits(), 100.0_f32.to_bits());
        while high - low > 1 {
            let mid = u32::midpoint(low, high);
            if loudness(f32::from_bits(mid)) < loud {
                low = mid;
            } else {
                high = mid;
            }
        }
        let [under, at] = [low, high].map(f32::from_bits);
        assert_eq!(loudness(at).to_bits(), loud.to_bits());
        [under, at]
            .map(|speed| Touch::new(Contact::Knocked, [MaterialId(0); 2], HERE, [speed, 1.0]))
    };
    assert_eq!(push(FAINT).map(|one| one.felt().is_some()), [false, true]);
    let blends = |one: Touch| one.blends(&[(SoundId(0), one.felt().unwrap())]);
    assert_eq!(push(SMALL).map(blends), [true, false]);
}

#[test]
fn a_sound_of_its_own_is_as_long_as_its_touch_and_as_far_off_as_was_drawn() {
    let (_, mut touches, [_, wood, _]) = ready();
    let at = HERE.map(f64::from);
    let drawn = touches.chances.clone().near(at, 3.0).unit();
    let play = touches.heard(TICK, &[Touch::knock([wood; 2], HERE, [1.0, 8.0])])[0];
    let size = 2.0_f32.sqrt();
    assert!(near(play.length, size), "{play:?}");
    let off = 1.0 + 0.08 * (drawn - 0.5);
    assert!(near(play.pitch, off / size), "{play:?} for {drawn}");
}
