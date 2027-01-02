#![forbid(unsafe_code)]

mod scenes;

use loom_rays::{Live, Rays};
use loom_render::{GpuError, Module};
use scenes::{SIZE, Stage, stages};
use std::fmt::{Display, Formatter};
use std::io::{self, Write};
use std::process::ExitCode;
use std::time::Instant;

const WARM: u16 = 30;
const FRAMES: u16 = 300;
const BUDGET_MS: f32 = 16.6;
const TRACING: [&str; 2] = ["sun", "sun cleaned"];

type Told<T> = Result<T, Box<dyn std::error::Error>>;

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
    let Some(shadows) = &live.shadows else {
        return Ok(None);
    };
    let (searched, (_, lost)) = (shadows.searched(), shadows.lost());
    let mut passes = live.recorded().iter().map(|one| one.pass);
    Ok(if lost > 0 || searched + 3 < u64::from(WARM + FRAMES) {
        Some(format!("{lost} shapes lost in {searched} frames"))
    } else if passes.any(|pass| pass == "no shadow map") {
        None
    } else {
        Some("the shadow map was read too".into())
    })
}

fn whole(live: &mut Live, stage: &dyn Stage) -> Told<Share> {
    let mut times = Vec::new();
    for n in 0..WARM + FRAMES {
        let scene = stage.frame(n);
        let start = Instant::now();
        live.render(&scene)?;
        if n >= WARM {
            times.push(milliseconds(start));
        }
    }
    match fault(live, stage, WARM + FRAMES - 1)? {
        None => Ok(Share::of(times)),
        Some(why) => Err(why.into()),
    }
}

fn steps(live: &mut Live, stage: &dyn Stage, traced: bool) -> Told<[Share; 3]> {
    let mut times = [Vec::new(), Vec::new(), Vec::new()];
    for n in 0..WARM + FRAMES {
        let scene = stage.frame(n);
        let Some(mut frame) = live.device.frame(&scene)? else {
            continue;
        };
        let start = Instant::now();
        live.modules.prepass.record(&mut frame);
        if let Some(shadows) = live.shadows.as_mut().filter(|_| traced) {
            shadows.record(&mut frame);
        }
        frame.submit()?;
        let all = milliseconds(start);
        let passes = live.pass_times();
        let [sun, clean] = TRACING.map(|name| {
            let own = passes.iter().filter(|own| own.pass == name);
            own.map(|own| own.ms).sum::<f32>()
        });
        if n >= WARM {
            for (times, took) in times.iter_mut().zip([all - sun - clean, sun, clean]) {
                times.push(took);
            }
        }
    }
    Ok(times.map(Share::of))
}

fn told_steps(out: &mut impl Write, live: &mut Live, stage: &dyn Stage) -> Told<()> {
    if !live.time_passes() {
        writeln!(out, "  this GPU times no pass")?;
        return Ok(());
    }
    let [bare, ..] = steps(live, stage, false)?;
    let most = |live: &mut Live, most| {
        let cast = live.shadows.as_mut().map(|own| &mut own.cast);
        cast.map(|cast| std::mem::replace(&mut cast.most, most))
    };
    let usual = most(live, 0);
    let [scene, ..] = steps(live, stage, true)?;
    usual.and_then(|usual| most(live, usual));
    let [all, sun, clean] = steps(live, stage, true)?;
    let shapes = all.less(scene.p50);
    writeln!(out, "  shapes that bend  {shapes}")?;
    writeln!(out, "  scene and search  {}", scene.less(bare.p50))?;
    writeln!(
        out,
        "  tracing           {sun}\n  cleanup           {clean}"
    )?;
    Ok(())
}

fn run(out: &mut impl Write) -> Told<bool> {
    let mut off = open(Rays::Off)?;
    for (name, stage) in stages(&mut off)? {
        writeln!(out, "{name}, rays off: {}", whole(&mut off, &*stage)?)?;
    }
    let mut fits = true;
    for at in 0..2 {
        for fibres in [false, true] {
            let mut live = open(Rays::Wanted)?;
            let Some((name, stage)) = stages(&mut live)?.into_iter().nth(at) else {
                continue;
            };
            let Some(shadows) = &mut live.shadows else {
                return Err("this GPU has no ray hardware we know".into());
            };
            shadows.cast.fibres = fibres;
            let own = whole(&mut live, &*stage)?;
            let what = if fibres { "with" } else { "without" };
            writeln!(out, "{name}, rays on {what} fibres: {own}")?;
            told_steps(out, &mut live, &*stage)?;
            fits &= own.p99 <= BUDGET_MS;
        }
    }
    Ok(fits)
}

fn main() -> ExitCode {
    let mut out = io::stdout().lock();
    let (last, code) = match run(&mut out) {
        Ok(true) => ("it fits 60 frames a second".into(), ExitCode::SUCCESS),
        Ok(false) => ("it does not fit".into(), ExitCode::FAILURE),
        Err(why) => (why.to_string(), ExitCode::FAILURE),
    };
    drop(writeln!(out, "{last}"));
    code
}
