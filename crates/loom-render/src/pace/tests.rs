use super::{Change, Cost, FULL, LEAST_BETWEEN_MS, Pace, Rate, SHARES, Verdict, WORTH_A_STEP};
use proptest::collection::vec;
use proptest::prelude::*;
use proptest::sample::select;

const SCREEN_MS: f32 = 1000.0 / 60.0;
const RATES: [Rate; 2] = [Rate::Thirty, Rate::Sixty];

type Work = (f32, [f32; 2], bool);

fn gpu(drawn: f32) -> Work {
    (2.0, [0.0, drawn], false)
}

fn at((cpu, [fixed, drawn], in_turn): Work, share: f32, times: f32) -> Cost {
    let [cpu, gpu] = [cpu, fixed + drawn * share * share].map(|ms| ms * times);
    let whole = super::whole(cpu, gpu, in_turn);
    Cost {
        lasted_ms: (whole / SCREEN_MS).ceil().max(1.0) * SCREEN_MS,
        cpu_ms: cpu,
        gpu_ms: Some(gpu),
        in_turn,
        share,
    }
}

fn run(pace: &mut Pace, seconds: f32, mut cost: impl FnMut(f32) -> Cost) -> Vec<(f32, f32)> {
    let (mut now, mut changes) = (0.0, Vec::new());
    while now < seconds * 1000.0 {
        let before = pace.share();
        let cost = cost(before);
        now += cost.lasted_ms;
        let share = pace.after(cost);
        if share.to_bits() != before.to_bits() {
            changes.push((share, now));
        }
    }
    changes
}

fn steady(pace: &mut Pace, seconds: f32, work: Work) -> Vec<f32> {
    let changes = run(pace, seconds, |share| at(work, share, 1.0));
    changes.into_iter().map(|(share, _)| share).collect()
}

fn noisy(pace: &mut Pace, seconds: f32, work: Work, noise: &[f32]) -> Vec<(f32, f32)> {
    let mut times = noise.iter().cycle();
    run(pace, seconds, |share| {
        at(work, share, *times.next().unwrap())
    })
}

fn sixty() -> Pace {
    Pace::new(Rate::Sixty, 0.7)
}

fn work() -> impl Strategy<Value = Work> {
    let fixed = prop_oneof![Just(0.0), 0.0..20.0_f32];
    (0.125..50.0_f32, (fixed, 0.125..80.0_f32), any::<bool>())
        .prop_map(|(cpu, (fixed, drawn), in_turn)| (cpu, [fixed, drawn], in_turn))
}

fn noise() -> impl Strategy<Value = Vec<f32>> {
    vec((-0.04..0.04_f32).prop_map(|off| 1.0 + off), 97)
}

fn load() -> impl Strategy<Value = (Rate, Work)> {
    (select(&RATES[..]), work())
}

fn load_at_a_limit() -> impl Strategy<Value = (Rate, Work)> {
    let part = (select(&SHARES[..]), 0.75..1.125_f32);
    (load(), part).prop_map(|((rate, (cpu, parts, in_turn)), (share, part))| {
        let cost = at((cpu, parts, in_turn), share, 1.0);
        let whole = super::whole(cpu, cost.gpu_ms.unwrap(), in_turn);
        let times = rate.budget_ms() * part / whole;
        (rate, (cpu * times, parts.map(|ms| ms * times), in_turn))
    })
}

fn load_at_a_saving_or_a_tie() -> impl Strategy<Value = (Rate, Work)> {
    let part = prop_oneof![Just(1.0), 0.0..1.0_f32];
    let off = prop_oneof![Just(0.0), -0.01..0.01_f32];
    let kind = (0..2_usize, any::<bool>(), any::<bool>());
    (select(&RATES[..]), kind, part, off, 0.9375..3.0_f32).prop_map(
        |(rate, (nth, saving, in_turn), part, off, over)| {
            let less = super::pixels(SHARES[nth], SHARES[nth + 1]);
            let rest = (WORTH_A_STEP - less) / (1.0 - WORTH_A_STEP);
            let (cpu, fixed) = match (saving, in_turn) {
                (false, _) => (part + 1.0, part),
                (true, false) => (WORTH_A_STEP * (rest * part + 1.0), rest * part),
                (true, true) => (part * (rest + 1.0) / 2.0, rest - part * (rest + 1.0) / 2.0),
            };
            let whole = super::whole(cpu, fixed + 1.0, in_turn);
            let times = rate.budget_ms() * over / whole;
            let drawn = (1.0 + off) / SHARES[nth].powi(2);
            (rate, (cpu * times, [fixed * times, drawn * times], in_turn))
        },
    )
}

fn any_load() -> impl Strategy<Value = (Rate, Work)> {
    prop_oneof![load(), load_at_a_limit(), load_at_a_saving_or_a_tie()]
}

fn clear_of_every_limit((rate, work): (Rate, Work)) -> bool {
    let limit = rate.budget_ms() * FULL;
    let clear = |ms: f32, edge: f32, by: f32| (ms / edge - 1.0).abs() > by;
    SHARES.iter().enumerate().all(|(nth, share)| {
        let cost = at(work, *share, 1.0);
        let gpu = cost.gpu_ms.unwrap();
        let whole = |lower: &f32| {
            let gpu = gpu * super::pixels(*share, *lower);
            super::whole(cost.cpu_ms, gpu, work.2)
        };
        let worth = whole(share) * WORTH_A_STEP;
        let next = SHARES.get(nth + 1);
        SHARES[nth..]
            .iter()
            .all(|own| clear(whole(own), limit, 0.05))
            && next.is_none_or(|own| clear(whole(own), worth, 0.001))
            && clear(gpu, cost.cpu_ms, 0.001)
    })
}

fn ms() -> impl Strategy<Value = f32> {
    let odd = [f32::NAN, f32::INFINITY, -1.0, 0.0, f32::MAX];
    prop_oneof![20 => 0.0..60.0_f32, 2 => 0.0..5000.0_f32, 1 => select(odd.to_vec())]
}

proptest! {
    #[test]
    fn prop_the_share_is_one_of_the_steps_and_two_changes_are_never_closer_than_the_limit(
        rate in select(&RATES[..]),
        lowest in prop_oneof![0.0..1.2_f32, Just(f32::NAN)],
        costs in vec((ms(), ms(), prop::option::weighted(0.9, ms()), any::<bool>(), 1..900_u16), 1..60),
    ) {
        let mut pace = Pace::new(rate, lowest);
        let mut since = f64::INFINITY;
        let nth = |share: f32| SHARES.iter().position(|step| step.to_bits() == share.to_bits());
        for (lasted_ms, cpu_ms, gpu_ms, in_turn, times) in costs {
            for _ in 0..times {
                let share = pace.share();
                let after = pace.after(Cost { lasted_ms, cpu_ms, gpu_ms, in_turn, share });
                prop_assert!(nth(after) == Some(0) || after >= lowest);
                if lasted_ms.is_finite() {
                    since += f64::from(lasted_ms.max(0.0));
                }
                let steps = nth(after).unwrap().abs_diff(nth(share).unwrap());
                if steps > 0 {
                    prop_assert!(since >= f64::from(LEAST_BETWEEN_MS) - 1.0, "{} ms", since);
                    prop_assert_eq!(steps, 1);
                    since = 0.0;
                }
            }
        }
    }

    #[test]
    fn prop_a_load_with_noise_only_ever_goes_down_a_step_at_a_time(
        (rate, work) in any_load(),
        lowest in 0.5..1.0_f32,
        noise in noise(),
    ) {
        let changes = noisy(&mut Pace::new(rate, lowest), 430.0, work, &noise);
        let shares: Vec<f32> = changes.iter().map(|(share, _)| *share).collect();
        prop_assert!(SHARES[1..].starts_with(&shares), "{:?}", changes);
    }

    #[test]
    fn prop_a_load_clear_of_the_limit_settles_within_seconds_and_stays(
        (rate, work) in any_load().prop_filter("at a limit", |own| clear_of_every_limit(*own)),
        lowest in 0.5..1.0_f32,
        noise in noise(),
    ) {
        let changes = noisy(&mut Pace::new(rate, lowest), 430.0, work, &noise);
        prop_assert!(changes.len() < SHARES.len(), "{:?}", changes);
        prop_assert!(changes.iter().all(|(_, when)| *when <= 30_000.0), "{:?}", changes);
    }

    #[test]
    fn prop_one_long_frame_changes_nothing(
        rate in select(&RATES[..]),
        work in work(),
        (cpu, gpu, idle) in (0.0..20_000.0_f32, 0.0..20_000.0_f32, 0.0..20_000.0_f32),
        when in 30.0..40.0_f32,
    ) {
        let mut pace = Pace::new(rate, 0.7);
        steady(&mut pace, when, work);
        let share = pace.share();
        let mut long = at((cpu, [gpu, 0.0], work.2), share, 1.0);
        long.lasted_ms += idle;
        pace.after(long);
        prop_assert_eq!(steady(&mut pace, 60.0, work), Vec::<f32>::new());
    }

    #[test]
    fn prop_a_run_bound_by_the_processor_never_goes_down_and_says_so(
        rate in select(&RATES[..]),
        over in 1.0..6.0_f32,
        parts in vec(0.0..1.0_f32, 3..200),
        in_turn in any::<bool>(),
    ) {
        let cpu = rate.budget_ms() * over;
        let mut pace = Pace::new(rate, 0.7);
        for part in parts.iter().cycle().take(parts.len() * 40) {
            pace.after(at((cpu, [0.0, cpu * part], in_turn), 1.0, 1.0));
        }
        let told = (pace.share(), pace.last_change(), pace.verdict());
        prop_assert_eq!(told, (1.0, Change::None, Verdict::Processor));
    }
}

#[test]
fn a_load_the_gpu_cannot_bear_goes_down_a_step_at_a_time_to_the_lowest_allowed() {
    let all = [0.85, 0.7];
    for (lowest, steps) in [(0.5, 2), (0.7, 2), (0.8, 1), (0.9, 0), (f32::NAN, 0)] {
        for rate in RATES {
            let mut pace = Pace::new(rate, lowest);
            assert_eq!(steady(&mut pace, 60.0, gpu(90.0)), all[..steps], "{lowest}");
            assert_eq!(pace.verdict(), Verdict::Pixels);
            assert_eq!(pace.last_change() == Change::Long, steps > 0);
        }
    }
}

#[test]
fn a_load_at_the_limit_may_go_down_late_and_then_stays_there() {
    let told = "0.96 0.96 0.96 0.96 0.96 0.96 0.96 0.96 1.0283202 0.96 0.96 0.99941385 1.0339597 \
        1.026636 0.96 1.0388484 1.018221 1.0213151 1.0355204 1.0399936 1.0062485 1.0206016 \
        0.96 0.96 0.96 0.96 0.96 1.031543 1.0062321 0.96 1.0271736 1.0045283 0.96 0.96 0.96 \
        0.96 0.96 0.96 0.96 0.96 0.96 0.96 0.96 0.96 0.96 0.96 0.96 0.96 0.96 0.96 0.96 0.96 \
        0.96 0.96 0.96 0.96 0.96 0.96 0.96 0.96 0.96 0.96 0.96 0.96 0.96 0.96 0.96 0.96 0.96 \
        0.96 0.99726385 1.0155313 0.96 0.9899475 0.99267715 1.0269171 1.0159701 1.0048144 \
        0.9795195 1.0166149 1.0222201 1.0162675 0.96 0.96 0.96 0.96 0.96 0.96 0.96 0.96 \
        0.9955432 0.97209513 0.96 1.0078663 1.0193199 0.96 0.96";
    let noise: Vec<f32> = told
        .split(' ')
        .map(|times| times.parse().unwrap())
        .collect();
    assert_eq!(noise.len(), 97);
    let work = (27.820_803, [4.088_903_4, 4.126_690_4], true);
    goes_down_late_and_stays((Rate::Thirty, work), &noise, 2);
}

#[test]
fn a_load_where_a_step_is_just_worth_it_may_go_down_late_and_then_stays_there() {
    for (rate, work, stride, steps) in [
        (Rate::Sixty, (17.1, [0.0, 19.0], false), 1, 1),
        (Rate::Thirty, (34.2, [0.0, 38.0], false), 31, 1),
        (
            Rate::Thirty,
            (8.736, [13.416_001, 12.480_000_5], true),
            5,
            2,
        ),
    ] {
        goes_down_late_and_stays((rate, work), &spread(1.0, 0.0008, stride), steps);
    }
}

#[test]
fn a_load_the_same_for_both_in_turn_may_go_down_late_and_then_stays_there() {
    for (rate, work) in [
        (Rate::Sixty, (15.9952, [0.0, 15.995_201], true)),
        (Rate::Thirty, (31.9904, [0.0, 31.990_402], true)),
    ] {
        goes_down_late_and_stays((rate, work), &spread(1.02, 0.0002, 30), 1);
    }
}

fn spread(middle: f32, by: f32, stride: u16) -> Vec<f32> {
    let off = |nth: u16| f32::from(nth * stride % 97) - 48.0;
    (0..97).map(|nth| middle + off(nth) * by).collect()
}

fn goes_down_late_and_stays((rate, work): (Rate, Work), noise: &[f32], steps: usize) {
    assert!(!clear_of_every_limit((rate, work)), "{work:?}");
    let changes = noisy(&mut Pace::new(rate, 0.5), 3600.0, work, noise);
    let shares: Vec<f32> = changes.iter().map(|(share, _)| *share).collect();
    assert_eq!(shares, SHARES[1..=steps], "{work:?}");
    assert!(changes[steps - 1].1 > 30_000.0, "{changes:?}");
}

#[test]
fn it_goes_down_after_three_seconds_of_long_frames_and_not_after_two() {
    let mut pace = sixty();
    assert_eq!(steady(&mut pace, 2.0, gpu(20.0)), []);
    assert_eq!(steady(&mut pace, 20.0, gpu(8.0)), []);
    let changes = run(&mut pace, 4.1, |share| at(gpu(20.0), share, 1.0));
    assert_eq!(changes.len(), 1, "{changes:?}");
    let late = changes[0].1 - LEAST_BETWEEN_MS;
    assert!((0.0..1100.0).contains(&late), "{changes:?}");
}

#[test]
fn frames_that_are_just_in_time_stay_at_the_whole_size() {
    for (rate, in_turn) in RATES.into_iter().zip([false, true]) {
        let cpu = f32::from(u8::from(in_turn));
        let work = |part: f32| (cpu, [0.0, rate.budget_ms() * part - cpu], in_turn);
        let mut pace = Pace::new(rate, 0.7);
        assert_eq!(steady(&mut pace, 60.0, work(0.94)), []);
        assert_eq!(pace.verdict(), Verdict::InTime);
        assert_eq!(steady(&mut pace, 60.0, work(0.96)), [0.85]);
    }
}

#[test]
fn it_goes_up_after_ten_seconds_and_only_when_the_next_step_still_fits() {
    for (part, want) in [(0.84, 1), (0.86, 0)] {
        let mut pace = Pace::new(Rate::Sixty, 0.85);
        assert_eq!(steady(&mut pace, 10.0, gpu(20.0)), [0.85]);
        pace.start_over();
        let work = gpu(Rate::Sixty.budget_ms() * part);
        let changes = run(&mut pace, 300.0, |share| at(work, share, 1.0));
        assert_eq!(changes.len(), want, "{changes:?}");
        for (_, after) in changes {
            assert!((9_999.0..10_300.0).contains(&after), "{after}");
            assert_eq!(pace.last_change(), Change::Room);
        }
    }
}

#[test]
fn fewer_pixels_are_tried_only_where_they_help() {
    let steps_down = [0.85, 0.7];
    for (cpu, drawn, in_turn, steps, verdict) in [
        (11.0, 9.0, true, 2, Verdict::InTime),
        (11.0, 9.0, false, 0, Verdict::InTime),
        (14.0, 9.0, true, 0, Verdict::Processor),
        (20.0, 21.0, false, 0, Verdict::Processor),
        (20.0, 40.0, false, 2, Verdict::Processor),
        (20.0, 60.0, false, 2, Verdict::Pixels),
    ] {
        let work = (cpu, [0.0, drawn], in_turn);
        let mut pace = sixty();
        let changes = steady(&mut pace, 60.0, work);
        assert_eq!(changes, steps_down[..steps], "{work:?}");
        assert_eq!(pace.verdict(), verdict, "{work:?}");
    }
}

#[test]
fn a_hitch_a_loading_pause_and_a_hidden_window_change_nothing() {
    let pause = |lasted_ms, cpu_ms| Cost {
        lasted_ms,
        cpu_ms,
        ..at(gpu(8.0), 1.0, 1.0)
    };
    for (lasted_ms, cpu_ms) in [(120.0, 110.0), (4000.0, 3990.0), (60_000.0, 2.0)] {
        let cost = pause(lasted_ms, cpu_ms);
        let mut pace = sixty();
        for _ in 0..30 {
            assert_eq!(steady(&mut pace, 2.0, gpu(8.0)), [], "{cost:?}");
            assert_eq!(pace.after(cost).to_bits(), 1.0_f32.to_bits());
        }
    }
    let mut pace = sixty();
    for _ in 0..10 {
        assert_eq!(steady(&mut pace, 2.5, gpu(20.0)), [], "what came before");
        pace.after(pause(400.0, 2.0));
    }
    let loading = (400.0, [0.0, 8.0], false);
    assert_eq!(steady(&mut pace, 60.0, loading), [], "many long frames");
}

#[test]
fn a_laptop_that_warms_up_and_cools_by_its_share_does_not_swing() {
    let (mut pace, mut heat) = (sixty(), 0.0_f32);
    let changes = run(&mut pace, 3600.0, |share| {
        let cost = at(gpu(12.0), share, 1.0 + 0.6 * heat);
        let towards = (cost.gpu_ms.unwrap() / 16.0 - 0.3).clamp(0.0, 1.0);
        heat += (towards - heat) * cost.lasted_ms / 60_000.0;
        cost
    });
    assert!(changes.len() <= 24, "{changes:?}");
}

#[test]
fn a_step_up_that_was_taken_back_waits_twice_as_long_each_time() {
    let mut pace = Pace::new(Rate::Sixty, 0.85);
    steady(&mut pace, 10.0, gpu(20.0));
    for wait in [10.0, 20.0, 40.0, 80.0, 160.0, 160.0] {
        pace.start_over();
        assert_eq!(steady(&mut pace, wait * 0.98, gpu(8.0)), [], "{wait} s");
        assert_eq!(steady(&mut pace, wait * 0.04, gpu(8.0)), [1.0], "{wait} s");
        assert_eq!(steady(&mut pace, 5.0, gpu(20.0)), [0.85]);
    }
}

fn mixed(pace: &mut Pace, every: u32, odd: Cost, usual: f32) -> usize {
    let mut nth = 0;
    let cost = |share| {
        nth += 1;
        let own = (nth % every == 0).then_some(Cost { share, ..odd });
        own.unwrap_or_else(|| at(gpu(usual), share, 1.0))
    };
    run(pace, 60.0, cost).len()
}

#[test]
fn a_quarter_of_long_frames_goes_down_and_more_than_a_few_without_room_stay() {
    let [long, tight] = [18.0, 15.0].map(|ms| at(gpu(ms), 1.0, 1.0));
    for (every, changes) in [(5, 0), (3, 2)] {
        assert_eq!(mixed(&mut sixty(), every, long, 10.0), changes, "{every}");
    }
    for (every, changes) in [(8, 0), (60, 1)] {
        let mut pace = Pace::new(Rate::Sixty, 0.85);
        steady(&mut pace, 3.5, gpu(20.0));
        assert_eq!(mixed(&mut pace, every, tight, 8.0), changes, "{every}");
    }
}

#[test]
fn a_frame_of_unknown_cost_or_of_another_share_changes_nothing() {
    let mut pace = sixty();
    let late = at(gpu(90.0), 1.0, 1.0);
    let unknown = [(2.0, None), (f32::INFINITY, Some(90.0)), (-1.0, Some(90.0))];
    for (cpu_ms, gpu_ms) in unknown {
        let odd = Cost {
            cpu_ms,
            gpu_ms,
            ..late
        };
        assert_eq!(mixed(&mut pace, 1, odd, 0.0), 0, "{odd:?}");
        assert_eq!(pace.verdict(), Verdict::Unknown);
    }
    assert_eq!(run(&mut pace, 60.0, |_| at(gpu(90.0), 0.85, 1.0)), []);
    steady(&mut pace, 2.0, gpu(8.0));
    assert_eq!(pace.verdict(), Verdict::InTime);
}

#[test]
fn a_picture_stands_for_as_many_refreshes_as_hold_the_rate() {
    let screens = [60.0, 59.94, 30.0, 120.0, 144.0, 75.0, 50.0, 0.0, f32::NAN];
    let told = RATES.map(|rate| screens.map(|hertz| rate.refreshes(hertz)));
    assert_eq!(told[0], [2, 2, 1, 4, 5, 1, 1, 1, 1]);
    assert_eq!(told[1], [1, 1, 1, 2, 1, 1, 1, 1, 1]);
}
