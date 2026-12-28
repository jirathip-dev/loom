#![forbid(unsafe_code)]

use std::io::{self, Write};
use std::time::Instant;

use loom_audio::{Mixer, Touch, Touches, materials};
use loom_streams::Seed;

const TICK: f32 = 1.0 / 60.0;
const FEW: u16 = 2_000;
const MANY: u16 = 8_000;
const LIMIT_MS: f32 = 8.0;
const LIMIT_TIMES: f32 = 8.0;

type Case = fn(u16) -> Option<(Touches, Vec<Touch>)>;

const CASES: [(&str, Case); 4] = [
    ("each in its own place", spread),
    ("each of its own material, all in one place", heaped),
    (
        "in places 2 cm apart as far grows from 0.1 to 30 m",
        |count| widened(count, 30.0),
    ),
    (
        "in places 2 cm apart as far grows from 0.1 to 0.105 m",
        |count| widened(count, 0.105),
    ),
];

fn ready() -> (Mixer, Touches) {
    let mixer = Mixer::new(48_000, 64, Seed(297));
    (mixer, Touches::new(Seed(297)))
}

fn heaped(count: u16) -> Option<(Touches, Vec<Touch>)> {
    let (mut mixer, mut touches) = ready();
    let all = (0..count).map(|_| {
        let own = touches.add(&mut mixer, &materials::WOOD)?;
        Some(Touch::knock([own; 2], [0.0; 3], [1.0, 0.01]))
    });
    let all = all.collect::<Option<_>>()?;
    Some((touches, all))
}

fn spread(count: u16) -> Option<(Touches, Vec<Touch>)> {
    let (mut mixer, mut touches) = ready();
    let wood = touches.add(&mut mixer, &materials::WOOD)?;
    let knock = |n: u16| {
        let at = [f32::from(n % 90) * 10.0, 0.0, f32::from(n / 90) * 10.0];
        Touch::knock([wood; 2], at, [1.0, 0.01])
    };
    let all = (0..count).map(knock).collect();
    Some((touches, all))
}

fn widened(count: u16, far: f32) -> Option<(Touches, Vec<Touch>)> {
    let (mut mixer, mut touches) = ready();
    let wood = touches.add(&mut mixer, &materials::WOOD)?;
    let knock = |n: u16| {
        let at = [f32::from(n % 90) * 0.02, 0.0, f32::from(n / 90) * 0.02];
        Touch::knock([wood; 2], at, [1.0, 0.01])
    };
    let all: Vec<_> = (0..count).map(knock).collect();
    touches.far = 0.1;
    touches.heard(TICK, &all);
    touches.far = far;
    Some((touches, all))
}

fn fastest(case: Case, count: u16) -> Option<f32> {
    let (first, all) = case(count)?;
    let times = (0..40).map(|_| {
        let mut touches = first.clone();
        let start = Instant::now();
        let plays = touches.heard(TICK, &all);
        let took = start.elapsed().as_secs_f32() * 1e3;
        if plays.is_empty() { f32::MAX } else { took }
    });
    Some(times.fold(f32::MAX, f32::min))
}

fn main() -> io::Result<()> {
    let mut out = io::stdout().lock();
    CASES
        .into_iter()
        .try_for_each(|(name, case)| measure(&mut out, name, case))
}

fn measure(out: &mut impl Write, name: &str, case: Case) -> io::Result<()> {
    let none = || io::Error::other("no room for a material");
    let mut took = [0.0; 3];
    for (took, count) in took.iter_mut().zip([FEW, 4_000, MANY]) {
        *took = fastest(case, count).ok_or_else(none)?;
        writeln!(out, "{count} touches, {name}: {took:.2} ms a tick at best")?;
    }
    let [few, _, many] = took;
    let times = many / few;
    writeln!(
        out,
        "{MANY} take {times:.1} times as long as {FEW}; limits: {LIMIT_TIMES} times and {LIMIT_MS} ms"
    )?;
    if times > LIMIT_TIMES || many > LIMIT_MS {
        return Err(io::Error::other("touches cost more than their budget"));
    }
    Ok(())
}
