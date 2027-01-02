use crate::scenes::{Named, stages};
use loom_app::{App, Bind, Binds, Gpu, KeyCode, Next, Source, Turn, WindowSpec};
use loom_rays::{Quality, Rays, Traced, on_window};
use std::io::Write;
use std::process::ExitCode;

const STEPS: [KeyCode; 4] = [
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
];
const TOLD_EVERY: u16 = 120;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Does {
    Set(Quality),
    Next,
    Leave,
}

struct Shown {
    rays: Traced,
    stages: Vec<Named>,
    frame: u16,
}

impl Shown {
    fn new(gpu: &mut Gpu) -> Self {
        Self {
            rays: Traced::new(gpu),
            stages: stages(gpu).into_iter().flatten().collect(),
            frame: 0,
        }
    }

    fn told(&mut self, name: &str) {
        let (quality, times) = (self.rays.quality(), self.rays.times());
        let all = times.map_or(0.0, |own| own.all());
        let kept = times.map_or(0.0, |own| own.kept());
        let mut out = std::io::stdout().lock();
        drop(writeln!(
            out,
            "{name}, {quality:?}: {all:.2} ms of traced light, {kept:.2} of them for its scene"
        ));
    }
}

impl App for Shown {
    type Action = Does;

    fn frame(&mut self, turn: &Turn<'_, Does>, gpu: &mut Gpu) -> Next {
        for quality in Quality::ALL {
            if turn.actions.pressed(Does::Set(quality)) {
                self.rays.set_quality(quality);
            }
        }
        if turn.actions.pressed(Does::Next) {
            self.stages.rotate_left(1);
        }
        let Some((name, stage)) = self.stages.first() else {
            return Next::Quit;
        };
        let (name, scene) = (*name, stage.frame(self.frame));
        self.frame = self.frame.wrapping_add(1);
        if self.frame.is_multiple_of(TOLD_EVERY) {
            self.told(name);
        }
        let drawn = self.rays.render_ahead(gpu, &scene);
        if drawn.is_err() || turn.actions.pressed(Does::Leave) {
            Next::Quit
        } else {
            Next::Go
        }
    }
}

/// Both scenes in a window of `loom-app`, on the device that this crate opens for it: 1 to 4 set the quality, the space bar shows the other scene and Escape leaves.
pub fn run() -> ExitCode {
    let bind = |key| Bind {
        from: Source::Key(key),
        scale: 1.0,
    };
    let steps = Quality::ALL.map(Does::Set).into_iter().zip(STEPS);
    let all = steps.chain([(Does::Next, KeyCode::Space), (Does::Leave, KeyCode::Escape)]);
    loom_app::run_on(
        WindowSpec {
            title: "traced light".into(),
            size: (1280, 720),
        },
        Binds(all.map(|(does, key)| (does, bind(key))).collect()),
        |window, size| on_window(window, size, Rays::Wanted),
        Shown::new,
    )
}
