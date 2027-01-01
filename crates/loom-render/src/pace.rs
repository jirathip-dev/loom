/// The shares of each side of the output that a `Pace` draws at, the largest first.
pub const SHARES: [f32; 3] = [1.0, 0.85, 0.7];

/// The least time between two changes of a `Pace`'s share, in milliseconds: how long frames must have run long before it goes down.
pub const LEAST_BETWEEN_MS: f32 = SECOND_MS * 3.0;

const SECOND_MS: f32 = 1000.0;
const MOST_A_FRAME_MS: f32 = 100.0;
const PAUSE_MS: f32 = 250.0;
const LATE_SECONDS: u32 = 3;
const ROOMY_SECONDS: u32 = 10;
const MOST_ROOMY_SECONDS: u32 = 160;
const FULL: f32 = 0.95;
const ROOMY: f32 = 0.85;
const WORTH_A_STEP: f32 = 0.9;
const EVEN: f32 = 0.05;

/// The frame rate a `Pace` holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rate {
    Thirty,
    Sixty,
}

impl Rate {
    fn hertz(self) -> f32 {
        match self {
            Self::Thirty => 30.0,
            Self::Sixty => 60.0,
        }
    }

    /// The time one frame has, in milliseconds.
    #[must_use]
    pub fn budget_ms(self) -> f32 {
        1000.0 / self.hertz()
    }

    /// How many refreshes of a screen of `hertz` each picture stands for: as many as hold this rate within a twentieth, or one where no whole number does.
    #[must_use]
    pub fn refreshes(self, hertz: f32) -> u32 {
        let near = |count: &u8| {
            let rate = hertz / f32::from(*count);
            (rate - self.hertz()).abs() <= self.hertz() * EVEN
        };
        (1..=16_u8).find(near).map_or(1, u32::from)
    }
}

/// What one frame drawn at `share` cost: how long it lasted until the next began, the processor's own work and the GPU's own, `None` when nobody can tell, neither with the time it waited for the other or for the screen; `in_turn` when the two did not work side by side, as `Gpu::render` has it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cost {
    pub lasted_ms: f32,
    pub cpu_ms: f32,
    pub gpu_ms: Option<f32>,
    pub in_turn: bool,
    pub share: f32,
}

/// Why a `Pace` last changed its share: not yet, since frames ran long, or since there was room to spare.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Change {
    #[default]
    None,
    Long,
    Room,
}

/// What the last whole second of frames was like: not known, in time, or too long, and then whether fewer `Pixels` help or the `Processor` is what takes long.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Verdict {
    #[default]
    Unknown,
    InTime,
    Pixels,
    Processor,
}

#[derive(Clone, Copy, Debug, Default)]
struct Second {
    ms: f32,
    frames: u32,
    unknown: u32,
    pixels: u32,
    processor: u32,
    tight: u32,
}

/// Holds a frame rate by the share the scene is drawn at. It is told what each frame cost and has no clock, so the same costs always give the same shares.
#[derive(Clone, Debug)]
pub struct Pace {
    rate: Rate,
    shares: &'static [f32],
    at: usize,
    second: Second,
    late: u32,
    roomy: u32,
    patience: u32,
    change: Change,
    verdict: Verdict,
}

fn pixels(from: f32, to: f32) -> f32 {
    (to / from) * (to / from)
}

fn whole(cpu: f32, gpu: f32, in_turn: bool) -> f32 {
    if in_turn { cpu + gpu } else { cpu.max(gpu) }
}

impl Pace {
    /// Starts at the whole size and never goes below `lowest`, a share of each side: of `SHARES`, those under it are left out.
    #[must_use]
    pub fn new(rate: Rate, lowest: f32) -> Self {
        let allowed = SHARES.iter().skip(1).take_while(|share| **share >= lowest);
        let shares = SHARES.split_at(1 + allowed.count()).0;
        Self {
            rate,
            shares,
            at: 0,
            second: Second::default(),
            late: 0,
            roomy: 0,
            patience: ROOMY_SECONDS,
            change: Change::None,
            verdict: Verdict::Unknown,
        }
    }

    #[must_use]
    pub fn rate(&self) -> Rate {
        self.rate
    }

    /// The share of each side to draw the next frame at, for `Device::render_scale`.
    #[must_use]
    pub fn share(&self) -> f32 {
        self.shares.get(self.at).copied().unwrap_or(1.0)
    }

    #[must_use]
    pub fn last_change(&self) -> Change {
        self.change
    }

    #[must_use]
    pub fn verdict(&self) -> Verdict {
        self.verdict
    }

    /// Takes in one frame and returns the share for the next. A frame drawn at another share is left out, and so is one with a cost that is no time.
    pub fn after(&mut self, cost: Cost) -> f32 {
        let gpu = cost.gpu_ms.unwrap_or(0.0);
        let sound = [cost.lasted_ms, cost.cpu_ms, gpu]
            .iter()
            .all(|ms| ms.is_finite() && *ms >= 0.0);
        if !sound || cost.share.to_bits() != self.share().to_bits() {
            return self.share();
        }
        if cost.lasted_ms - whole(cost.cpu_ms, gpu, true) > PAUSE_MS {
            self.start_over();
            return self.share();
        }
        self.count(cost, gpu);
        if self.second.ms >= SECOND_MS {
            self.judge();
        }
        self.share()
    }

    /// Forgets what the frames before cost, and keeps the share: for a cut to another scene, a new window size or a pause.
    pub fn start_over(&mut self) {
        (self.late, self.roomy) = (0, 0);
        self.second = Second::default();
    }

    fn beside(&self, at: usize) -> Option<f32> {
        let share = self.shares.get(at)?;
        Some(pixels(self.share(), *share))
    }

    fn count(&mut self, cost: Cost, gpu: f32) {
        let took = |more: f32| whole(cost.cpu_ms, gpu * more, cost.in_turn);
        let budget = self.rate.budget_ms();
        let up = self.at.checked_sub(1).and_then(|at| self.beside(at));
        let tight = took(up.unwrap_or(1.0)) > budget * ROOMY;
        let long = took(1.0) > budget * FULL;
        let helps = self.helps(cost.cpu_ms, gpu, took);
        let second = &mut self.second;
        second.ms += cost.lasted_ms.min(MOST_A_FRAME_MS);
        second.frames += 1;
        second.unknown += u32::from(cost.gpu_ms.is_none());
        second.tight += u32::from(tight);
        match (long, helps) {
            (false, _) => {}
            (true, true) => second.pixels += 1,
            (true, false) => second.processor += 1,
        }
    }

    fn helps(&self, cpu: f32, gpu: f32, took: impl Fn(f32) -> f32) -> bool {
        let least = self.beside(self.shares.len() - 1).unwrap_or(1.0);
        let fits = took(least) <= self.rate.budget_ms() * FULL;
        let [.., upper, lower] = SHARES;
        let step = self.beside(self.at + 1).unwrap_or(pixels(upper, lower));
        fits || (gpu > cpu && took(step) <= took(1.0) * WORTH_A_STEP)
    }

    fn judge(&mut self) {
        let second = std::mem::take(&mut self.second);
        let frames = second.frames;
        self.verdict = if second.unknown * 2 > frames {
            Verdict::Unknown
        } else if (second.pixels + second.processor) * 4 < frames {
            Verdict::InTime
        } else if second.pixels >= second.processor {
            Verdict::Pixels
        } else {
            Verdict::Processor
        };
        let roomy = self.verdict == Verdict::InTime && second.tight * 20 <= frames;
        let next = |run: u32, goes_on: bool| if goes_on { run.saturating_add(1) } else { 0 };
        self.late = next(self.late, self.verdict == Verdict::Pixels);
        self.roomy = next(self.roomy, roomy);
        if self.late >= LATE_SECONDS && self.at + 1 < self.shares.len() {
            if self.change == Change::Room {
                self.patience = (self.patience * 2).min(MOST_ROOMY_SECONDS);
            }
            self.step(self.at + 1, Change::Long);
        } else if self.roomy >= self.patience && self.at > 0 {
            self.step(self.at - 1, Change::Room);
        }
    }

    fn step(&mut self, at: usize, change: Change) {
        (self.at, self.change) = (at, change);
        self.start_over();
    }
}

#[cfg(test)]
mod tests;
