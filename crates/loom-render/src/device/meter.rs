use super::Device;
use super::clock::{Stamps, Told};
use crate::clock::Instant;
use crate::coat::float;
use crate::recipe::{CAN_WAIT, failed};
use crate::{Cost, GpuError, Pace, milliseconds};
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;

pub(super) enum GpuTime {
    Known(Option<f32>),
    Asked {
        stamps: Stamps,
        finished: Told,
        copied: Option<Told>,
    },
}

pub(super) struct Spent {
    pub(super) begun: Instant,
    pub(super) lasted: Option<Duration>,
    pub(super) worked: Duration,
    pub(super) gpu: GpuTime,
    pub(super) in_turn: bool,
    pub(super) share: f32,
}

pub(super) struct Meter {
    pub(super) pace: Pace,
    pub(super) spent: VecDeque<Spent>,
    cost: Option<Cost>,
    turn: Option<Instant>,
    left: Option<Instant>,
    work: Instant,
    waited: Duration,
    stamps: Vec<Stamps>,
    done: u64,
}

impl GpuTime {
    pub(super) fn ask(stamps: Stamps, queue: &wgpu::Queue) -> Self {
        let finished = Told::default();
        let tell = Arc::clone(&finished);
        queue.on_submitted_work_done(move || {
            tell.get_or_init(|| true);
        });
        Self::Asked {
            stamps,
            finished,
            copied: None,
        }
    }

    fn fetch(&mut self, gpu: &wgpu::Device, queue: &wgpu::Queue) {
        if let Self::Asked {
            stamps,
            finished,
            copied: copied @ None,
        } = self
            && finished.get().is_some()
        {
            *copied = Some(stamps.fetch(gpu, queue));
        }
    }

    fn ready(&self) -> bool {
        match self {
            Self::Known(_) => true,
            Self::Asked { copied, .. } => copied.as_ref().is_some_and(|told| told.get().is_some()),
        }
    }
}

impl Spent {
    fn cost(&self, gpu_ms: Option<f32>) -> Option<Cost> {
        Some(Cost {
            lasted_ms: milliseconds(self.lasted?),
            cpu_ms: milliseconds(self.worked),
            gpu_ms,
            in_turn: self.in_turn,
            share: self.share,
        })
    }
}

impl Meter {
    fn new(pace: Pace) -> Self {
        Self {
            pace,
            spent: VecDeque::new(),
            cost: None,
            turn: None,
            left: None,
            work: Instant::now(),
            waited: Duration::ZERO,
            stamps: Vec::new(),
            done: 0,
        }
    }

    fn start_over(&mut self) {
        self.spent.clear();
        self.pace.start_over();
    }

    fn begins(&mut self, now: Instant) {
        if let Some(last) = self.spent.back_mut() {
            let lasted = || now.saturating_duration_since(last.begun);
            last.lasted = Some(last.lasted.unwrap_or_else(lasted));
        }
        self.work = self.turn.take().unwrap_or(now);
        (self.waited, self.left) = (Duration::ZERO, None);
    }

    fn take_in(&mut self) {
        while let Some(first) = self.spent.front() {
            if first.lasted.is_none() || !first.gpu.ready() {
                return;
            }
            let Some(mut first) = self.spent.pop_front() else {
                return;
            };
            let known = GpuTime::Known(None);
            let gpu_ms = match std::mem::replace(&mut first.gpu, known) {
                GpuTime::Known(ms) => ms,
                GpuTime::Asked {
                    mut stamps, copied, ..
                } => {
                    let can = copied.is_some_and(|told| told.get() == Some(&true));
                    let ms = can.then(|| stamps.read(&mut self.done)).flatten();
                    self.stamps.extend(can.then_some(stamps));
                    ms
                }
            };
            if let Some(cost) = first.cost(gpu_ms) {
                self.pace.after(cost);
                self.cost = Some(cost);
            }
        }
    }

    pub(super) fn waited(&mut self, by: Duration) {
        self.waited += by;
    }

    fn left(&mut self, mut spent: Spent, now: Instant) {
        let worked = now.saturating_duration_since(self.work);
        spent.worked = worked.saturating_sub(self.waited);
        self.spent.push_back(spent);
        self.left = Some(now);
    }

    fn turn_ended(&mut self, now: Instant) {
        self.turn = None;
        if let (Some(left), Some(last)) = (self.left.take(), self.spent.back_mut()) {
            last.worked += now.saturating_duration_since(left);
        }
    }
}

impl Device {
    /// Holds a frame rate from the next frame on: each frame is measured, `pace` is told what it cost, and the scene is drawn at the share it says, in place of `render_scale`'s. `None` ends that and draws at the whole size again. Off until a game asks for it. On a window each picture then stands for as many refreshes as `Rate::refreshes` says of the screen's `refresh_rate`.
    pub fn keep_pace(&mut self, pace: Option<Pace>) {
        let share = pace.as_ref().map_or(1.0, Pace::share);
        if pace.is_some() || self.meter.is_some() {
            self.render_scale(share);
        }
        self.meter = pace.map(Meter::new);
    }

    /// What `keep_pace` was given, as it stands now: its share, why that last changed and what holds the frames up.
    #[must_use]
    pub fn pace(&self) -> Option<&Pace> {
        self.meter.as_ref().map(|meter| &meter.pace)
    }

    /// What the last frame cost of which that is known, a few behind the one just drawn; `None` without a `Pace`.
    #[must_use]
    pub fn cost(&self) -> Option<Cost> {
        self.meter.as_ref()?.cost
    }

    /// Tells how often the window's screen shows a picture, in thousandths of a hertz; `None` when nobody knows. `loom-app` does this.
    pub fn refresh_rate(&mut self, millihertz: Option<u32>) {
        self.refresh = millihertz;
    }

    /// Says that the processor's work for the next frame begins now, so that a `Pace` counts a game's own work before it draws as well. `loom-app` does this around each `App::frame`.
    pub fn turn_begins(&mut self) {
        if let Some(meter) = &mut self.meter {
            meter.turn = Some(Instant::now());
        }
    }

    /// Ends what `turn_begins` began: the work since the frame was submitted counts too.
    pub fn turn_ends(&mut self) {
        if let Some(meter) = &mut self.meter {
            meter.turn_ended(Instant::now());
        }
    }

    pub(super) fn measured(&mut self) -> Result<Instant, GpuError> {
        let now = Instant::now();
        let Some(meter) = &mut self.meter else {
            return Ok(now);
        };
        meter.begins(now);
        let polled = self.wgpu.poll(wgpu::PollType::Poll);
        polled.map_err(failed)?;
        for spent in &mut meter.spent {
            spent.gpu.fetch(&self.wgpu, &self.queue);
        }
        meter.take_in();
        let share = meter.pace.share();
        self.render_scale(share);
        Ok(now)
    }

    pub(super) fn spend(&mut self, begun: Instant, waited: Duration, gpu: GpuTime, in_turn: bool) {
        let share = self.targets.scale;
        if let Some(meter) = &mut self.meter {
            meter.waited(waited);
            let spent = Spent {
                begun,
                lasted: None,
                worked: Duration::ZERO,
                gpu,
                in_turn,
                share,
            };
            meter.left(spent, Instant::now());
        }
    }

    pub(super) fn measure_anew(&mut self) {
        if let Some(meter) = &mut self.meter {
            meter.start_over();
        }
    }

    pub(super) fn stamps(&mut self) -> Option<Stamps> {
        let meter = self.meter.as_mut().filter(|_| self.clock.is_none())?;
        let able = self.wgpu.features();
        let able = able.contains(wgpu::Features::TIMESTAMP_QUERY) && !self.recording;
        let new = || able.then(|| Stamps::new(&self.wgpu, &self.queue));
        meter.stamps.pop().or_else(new)
    }

    pub(super) fn refreshes(&self) -> u32 {
        let held = self.meter.as_ref().filter(|_| CAN_WAIT).zip(self.refresh);
        held.map_or(1, |(meter, millihertz)| {
            meter.pace.rate().refreshes(float(millihertz) / 1000.0)
        })
    }
}

#[cfg(test)]
mod tests;
