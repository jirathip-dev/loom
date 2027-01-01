use super::FullscreenPass;
use crate::{Attach, Device, Features, Frame, Target};

/// A target a step reads, or one texel of zeros in its place while what it waits for does not hold.
#[derive(Clone, Copy)]
pub struct Read(Target, fn(Target, &Frame<'_>) -> bool);

impl Read {
    /// Read only once this frame has written it.
    #[must_use]
    pub fn wrote(target: Target) -> Self {
        Self(target, |target, frame| frame.wrote(target))
    }

    /// Read only when the last submitted frame wrote it.
    #[must_use]
    pub fn last_wrote(target: Target) -> Self {
        Self(target, |target, frame| frame.last_wrote(target))
    }
}

impl From<Target> for Read {
    fn from(target: Target) -> Self {
        Self(target, |_, _| true)
    }
}

/// A target a step draws into, the image it then takes the place of with no copy, what holds that image for the next frame, and the target this frame must have written for any of it to happen.
#[derive(Clone, Copy)]
pub struct Write {
    pub to: Attach,
    pub over: Option<Target>,
    pub kept: Option<Target>,
    pub after: Option<Target>,
}

impl From<Attach> for Write {
    fn from(to: Attach) -> Self {
        Self {
            to,
            over: None,
            kept: None,
            after: None,
        }
    }
}

/// One step of a fullscreen effect as data: its pass, the features it is on for, and what each of its draws reads and writes.
pub struct Step {
    pub on: fn(&Features) -> bool,
    pass: FullscreenPass,
    draws: Vec<(Vec<Read>, Vec<Write>)>,
}

impl Step {
    /// A step that draws nothing before it is given `draws`.
    #[must_use]
    pub fn new(pass: FullscreenPass, on: fn(&Features) -> bool) -> Self {
        let draws = Vec::new();
        Self { on, pass, draws }
    }

    /// Replaces the step's draws, each what it reads, in the order of the pass's texture bindings, and what it writes.
    #[must_use]
    pub fn draws<R, W>(mut self, draws: impl IntoIterator<Item = (R, W)>) -> Self
    where
        R: IntoIterator<Item: Into<Read>>,
        W: IntoIterator<Item: Into<Write>>,
    {
        let draw = |(reads, writes): (R, W)| {
            let reads = reads.into_iter().map(Into::into).collect();
            (reads, writes.into_iter().map(Into::into).collect())
        };
        self.draws = draws.into_iter().map(draw).collect();
        self
    }

    /// Makes the step's pipelines now, so that the first frame that needs them is no longer than the others.
    pub fn ready(&mut self, device: &Device) {
        for (_, writes) in &self.draws {
            self.pass.ready(device, writes.len());
        }
    }

    pub fn record(&mut self, frame: &mut Frame<'_>) {
        self.record_with(frame, [0.0; 4], 1.0);
    }

    /// `record` with the value of the pass's `Uniform` binding and the blend's constant.
    pub fn record_with(&mut self, frame: &mut Frame<'_>, settings: [f32; 4], weight: f32) {
        if !(self.on)(&frame.features()) {
            return;
        }
        let blank = frame.blank();
        for (reads, writes) in &self.draws {
            let now = |&Read(from, holds): &Read| if holds(from, frame) { from } else { blank };
            let reads: Vec<Target> = reads.iter().map(now).collect();
            let mut writes = writes.clone();
            writes.retain(|write| write.after.is_none_or(|target| frame.wrote(target)));
            let to: Vec<Attach> = writes.iter().map(|write| write.to).collect();
            if !to.is_empty() {
                self.pass.draw(frame, &to, &reads, settings, weight);
            }
            for write in writes {
                let to = write.to.target;
                if let Some(image) = write.over {
                    frame.swap(to, image);
                }
                if let Some(history) = write.kept {
                    frame.keep(write.over.unwrap_or(to), history);
                }
            }
        }
    }
}
