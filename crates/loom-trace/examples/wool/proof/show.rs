use std::sync::Arc;

use loom_film::{Camera, Cue, Film, FilmError, Moment, Shot, soft};
use loom_render::{Gpu, Vec3};

use super::cast::{Cast, long_limbed, round};
use super::dress::{Finery, Seen, Wardrobe};
use super::run::Run;
use super::script::SECS;
use super::stage::Detail;

pub(crate) const RATE: u32 = 24;
pub(crate) const SIZE: (u32, u32) = (1920, 1080);
const VIEW: f32 = 28.0;
const MOVES: f32 = 2.5;
const STILL: f32 = 0.9;
const TURNS: f32 = 1.3;

pub(crate) struct Props {
    run: Arc<Run>,
    wardrobe: Wardrobe,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Show {
    pub name: &'static str,
    own: fn() -> Cast,
    moving: bool,
}

pub(crate) const SHOWS: [Show; 4] = [
    Show {
        name: "round",
        own: round,
        moving: false,
    },
    Show {
        name: "long",
        own: long_limbed,
        moving: false,
    },
    Show {
        name: "round-moving",
        own: round,
        moving: true,
    },
    Show {
        name: "long-moving",
        own: long_limbed,
        moving: true,
    },
];

fn camera(at: [f32; 3], target: [f32; 3]) -> Camera {
    Camera {
        view: VIEW.to_radians(),
        ..Camera::new(Vec3::from_array(at), Vec3::from_array(target))
    }
}

pub(crate) fn eye(tall: f32, secs: f32) -> Camera {
    let near = |at: [f32; 3], target: [f32; 3]| {
        camera(at.map(|own| own * tall), target.map(|own| own * tall))
    };
    let from = near([0.2, 0.75, 2.75], [0.06, 0.4, 0.0]);
    let to = near([-0.08, 0.64, 2.3], [0.01, 0.41, 0.0]);
    from.towards(to, soft((secs / SECS).clamp(0.0, 1.0)))
}

fn seen(
    id: &'static str,
    secs: f32,
    from: f32,
    look: impl Fn(Moment) -> (f32, Camera) + 'static,
) -> impl Fn(&Run) -> Shot<Props> {
    let look = Arc::new(look);
    move |run| {
        let look = Arc::clone(&look);
        let mut shot = Shot::new(id, secs, move |gpu: &mut Gpu, props: &mut Props, now| {
            let (at, camera) = look(now);
            let tick = props.run.at(at);
            let seen = Seen {
                camera,
                aspect: now.aspect,
                clock: now.clock(),
            };
            props.wardrobe.scene(gpu, &tick, seen)
        });
        let heard = run
            .plays
            .iter()
            .filter(|own| (from..from + secs).contains(&own.0));
        let cues = heard.map(|(at, play)| Cue::sound(f64::from(at - from), *play));
        shot.cues = cues.collect();
        shot
    }
}

impl Show {
    pub(crate) fn named(name: &str) -> Option<Self> {
        SHOWS.into_iter().find(|own| own.name == name)
    }

    pub(crate) fn cast(&self) -> Cast {
        (self.own)()
    }

    pub(crate) fn run(&self, detail: Detail) -> Option<Run> {
        let secs = if self.moving {
            TURNS + MOVES + 0.1
        } else {
            SECS
        };
        Run::new(self.cast(), detail, (secs, RATE))
    }

    pub(crate) fn film(
        &self,
        run: &Run,
        size: (u32, u32),
        still: f32,
    ) -> Result<Film<Props>, FilmError> {
        let mut shots = if self.moving {
            let past = seen("past", MOVES, SECS, |now| {
                let from = camera([-0.16, 0.24, 0.62], [-0.06, 0.17, 0.02]);
                let to = camera([0.12, 0.27, 0.6], [0.02, 0.175, 0.02]);
                (STILL, from.towards(to, now.at / now.secs))
            });
            let turns = seen("turns", MOVES, TURNS, |now| {
                (
                    TURNS + now.at,
                    camera([-0.1, 0.24, 0.66], [-0.07, 0.175, 0.02]),
                )
            });
            vec![past(run), turns(run)]
        } else {
            let tall = run.cast.tall;
            vec![seen("scene", SECS, 0.0, move |now| {
                (now.at, eye(tall, now.at))
            })(run)]
        };
        for shot in &mut shots {
            shot.still = still;
        }
        Film::new(size, RATE, shots)
    }

    pub(crate) fn props(gpu: &mut Gpu, run: &Arc<Run>, finery: Finery) -> Props {
        Props {
            wardrobe: Wardrobe::new(gpu, &run.cast, &run.forms, finery),
            run: Arc::clone(run),
        }
    }
}
