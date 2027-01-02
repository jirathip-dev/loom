#![forbid(unsafe_code)]

mod scenes;
mod window;

use loom_rays::{Live, Quality, Rays, Times};
use loom_render::{GpuError, Module};
use scenes::{SIZE, Stage, stages};
use std::fmt::{Display, Formatter};
use std::io::{self, Write};
use std::process::ExitCode;
use std::time::Instant;

const WARM: u16 = 30;
const FRAMES: u16 = 300;
const BUDGET_MS: f32 = 16.6;
const KEPT_MS: f32 = 2.0;
const TRACING: [&str; 2] = ["sun", "sun cleaned"];

type Told<T> = Result<T, Box<dyn std::error::Error>>;
type Stamped = (&'static str, fn(&Times) -> f32);

struct Share {
    p50: f32,
    p99: f32,
}

impl Share {
    fn of(mut times: Vec<f32>) -> Self {
        times.sort_by(f32::total_cmp);
        let at = |n: usize| times.get(n).copied().unwrap_or(f32::NAN);
        Self {
            p50: at(times.len() / 2),
            p99: at(times.len() * 99 / 100),
        }
    }

    fn less(self, by: f32) -> Self {
        Self {
            p50: self.p50 - by,
            p99: self.p99 - by,
        }
    }
}

impl Display for Share {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "median {:5.2} ms, p99 {:5.2} ms", self.p50, self.p99)
    }
}

fn milliseconds(since: Instant) -> f32 {
    since.elapsed().as_secs_f32() * 1000.0
}

fn open(rays: Rays) -> Result<Live, GpuError> {
    let mut live = Live::offscreen(SIZE, rays)?;
    let exposure = &mut live.modules.exposure;
    (exposure.min, exposure.max) = (1.0, 1.0);
    Ok(live)
}

fn fault(live: &mut Live, stage: &dyn Stage, n: u16) -> Told<Option<String>> {
    let image = live.pixels()?;
    let [dark, light] = stage.places(n).map(|at| stage.light(&image, at));
    if dark * 3 >= light * 2 {
        return Ok(Some(format!("{dark} in the shadow, {light} in the sun")));
    }
    if live.rays.quality() == Quality::Off {
        return Ok(None);
    }
    let (searched, (_, lost)) = (live.rays.searched(), live.rays.lost());
    let mut passes = live.recorded().iter().map(|one| one.pass);
    Ok(if lost > 0 || searched + 3 < u64::from(WARM + FRAMES) {
        Some(format!("{lost} shapes lost in {searched} frames"))
    } else if passes.any(|pass| pass == "no shadow map") {
        None
    } else {
        Some("the shadow map was read too".into())
    })
}

fn whole(live: &mut Live, stage: &dyn Stage) -> Told<(Share, Vec<Times>)> {
    let (mut frames, mut stages) = (Vec::new(), Vec::new());
    for n in 0..WARM + FRAMES {
        let scene = stage.frame(n);
        let start = Instant::now();
        live.render(&scene)?;
        if n >= WARM {
            frames.push(milliseconds(start));
            stages.extend(live.rays.times());
        }
    }
    match fault(live, stage, WARM + FRAMES - 1)? {
        None => Ok((Share::of(frames), stages)),
        Some(why) => Err(why.into()),
    }
}

fn clocked(live: &mut Live, stage: &dyn Stage, traced: bool) -> Told<Share> {
    let mut times = Vec::new();
    for n in 0..WARM + FRAMES {
        let scene = stage.frame(n);
        live.rays.ready(&mut live.gpu.device);
        let Some(mut frame) = live.gpu.device.frame(&scene)? else {
            continue;
        };
        let start = Instant::now();
        live.gpu.modules.prepass.record(&mut frame);
        if traced {
            live.rays.record(&mut frame);
        }
        frame.submit()?;
        let all = milliseconds(start);
        let passes = live.pass_times().iter();
        let effects = passes.filter(|own| TRACING.contains(&own.pass));
        if n >= WARM {
            times.push(all - effects.map(|own| own.ms).sum::<f32>());
        }
    }
    Ok(Share::of(times))
}

fn told_stages(out: &mut impl Write, all: &[Times]) -> Told<Option<Share>> {
    let share = |of: fn(&Times) -> f32| Share::of(all.iter().map(of).collect());
    let stages: [Stamped; 5] = [
        ("scene", |own| own.scene),
        ("search", |own| own.search),
        ("rays", |own| own.rays),
        ("cleanup", |own| own.cleanup),
        ("shapes", |own| own.shapes),
    ];
    if all.is_empty() {
        writeln!(out, "  this GPU stamps no stage")?;
        return Ok(None);
    }
    for (name, of) in stages {
        writeln!(out, "  {name:8} {}", share(of))?;
    }
    Ok(Some(share(Times::kept)))
}

fn step(out: &mut impl Write, at: usize, quality: Quality) -> Told<bool> {
    let mut live = open(Rays::Wanted)?;
    if !live.rays.able() {
        return Err("this GPU has no ray hardware we know".into());
    }
    live.rays.set_quality(quality);
    let Some((name, stage)) = stages(&mut live)?.into_iter().nth(at) else {
        return Ok(true);
    };
    let (frame, times) = whole(&mut live, &*stage)?;
    writeln!(out, "{name}, {quality:?}: {frame}")?;
    let mut fits = frame.p99 <= BUDGET_MS;
    if quality == Quality::Off {
        return Ok(fits);
    }
    if let Some(kept) = told_stages(out, &times)? {
        writeln!(out, "  kept     {kept}, of the {KEPT_MS} ms it may take")?;
        fits &= kept.p50 <= KEPT_MS;
    }
    if quality == Quality::Medium && live.time_passes() {
        let bare = clocked(&mut live, &*stage, false)?;
        let kept = clocked(&mut live, &*stage, true)?.less(bare.p50);
        writeln!(out, "  kept     {kept}, by the clock")?;
    }
    Ok(fits)
}

fn run(out: &mut impl Write) -> Told<bool> {
    let mut off = open(Rays::Off)?;
    for (name, stage) in stages(&mut off)? {
        let (frame, _) = whole(&mut off, &*stage)?;
        writeln!(out, "{name}, without rays: {frame}")?;
    }
    let mut fits = true;
    for at in 0..2 {
        for quality in Quality::ALL {
            fits &= step(out, at, quality)?;
        }
    }
    Ok(fits)
}

fn main() -> ExitCode {
    if std::env::args().any(|own| own == "window") {
        return window::run();
    }
    let mut out = io::stdout().lock();
    let (last, code) = match run(&mut out) {
        Ok(true) => ("it fits 60 frames a second".into(), ExitCode::SUCCESS),
        Ok(false) => ("it does not fit".into(), ExitCode::FAILURE),
        Err(why) => (why.to_string(), ExitCode::FAILURE),
    };
    drop(writeln!(out, "{last}"));
    code
}
