use crate::cubes::{Cubes, block};
use loom_core::{
    Around, Body, Footing, Gait, HashReport, NextId, Registry, Runner, Seed, SimId, Solid, Streams,
    Tick, Wish, World,
};
use loom_play::{Failed, Game};
use loom_render::{Gpu, Scene, Vec2, Vec3};
use serde::{Deserialize, Serialize};

const TICK_SECS: f32 = 1.0 / 60.0;
const SPEED: f32 = 3.0;
const HALF: f32 = 4.0;
const FENCE: f32 = 2.0;
const WORN_FENCE: f32 = 0.3;
const BELOW: f32 = -20.0;
const PIECE: f32 = 0.5;
const WALKER: SimId = SimId(1);

/// A yard with a fence round it, and nothing beyond. `gap` plants the fault: one piece of the fence is no higher than a step.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Setup {
    pub gap: bool,
}

/// What the walker is told. It walks on in the direction it was given until it is told something else.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Command {
    Walk { x: f32, z: f32 },
    Stand,
    Jump,
}

/// The running game: a world with one walking body in it.
pub struct Yard {
    world: World,
    runner: Runner,
}

fn registry() -> Registry {
    Registry::default()
        .resource::<Setup>("setup")
        .component::<Body>("body")
        .component::<Wish>("wish")
}

fn fence(setup: Setup) -> Vec<Solid> {
    let mut all = Vec::new();
    for piece in 0_u8..8 {
        let along = f32::from(piece) - HALF + PIECE;
        for side in [-HALF, HALF] {
            let worn = setup.gap && piece == 6 && side > 0.0;
            let high = [0.0, if worn { WORN_FENCE } else { FENCE }];
            let east = Vec2::new(0.1, PIECE);
            all.push(Solid::block(Vec2::new(side, along), east, Vec2::X, high));
            let north = Vec2::new(PIECE, 0.1);
            let high = [0.0, FENCE];
            all.push(Solid::block(Vec2::new(along, side), north, Vec2::X, high));
        }
    }
    all
}

fn walk(world: &mut World) {
    let solids = fence(*world.resource::<Setup>());
    let ground = |at: Vec2| {
        if at.abs().max_element() > HALF {
            BELOW
        } else {
            0.0
        }
    };
    let around = Around {
        ground: &ground,
        water: &|_| None,
        solids: &solids,
    };
    for (_, (body, wish)) in world.query_mut::<(&mut Body, &mut Wish)>() {
        body.step(*wish, &Gait::default(), &around, TICK_SECS);
        wish.jump = false;
    }
}

impl Yard {
    fn body(&self) -> Body {
        self.world.get(WALKER).copied().unwrap_or_default()
    }

    fn is_out(&self) -> bool {
        let at = self.body().at;
        at.x.abs().max(at.z.abs()) > HALF + 0.2
    }
}

impl Game for Yard {
    const SIM: u32 = 1;
    type Setup = Setup;
    type Command = Command;
    type Props = Option<Cubes>;

    fn start(setup: &Setup, save: Option<&[u8]>) -> Result<Self, Failed> {
        let runner = Runner::new(&[walk]);
        if let Some(save) = save {
            let world = registry().restore(&serde_json::from_slice(save)?)?;
            return Ok(Self { world, runner });
        }
        let mut world = World::new();
        world.insert_resource(Tick(0));
        world.insert_resource(NextId(SimId(2)));
        world.insert_resource(Streams::new(Seed(0)));
        world.insert_resource(*setup);
        let walker = (Body::new(Vec3::ZERO), Wish::default());
        if !world.spawn(WALKER, walker) {
            return Err("the walker is there twice".into());
        }
        Ok(Self { world, runner })
    }

    fn take(&mut self, command: &Command) {
        let Some(wish) = self.world.get_mut::<Wish>(WALKER) else {
            return;
        };
        match *command {
            Command::Walk { x, z } => {
                wish.velocity = Vec2::new(x, z).normalize_or_zero() * SPEED;
            }
            Command::Stand => wish.velocity = Vec2::ZERO,
            Command::Jump => wish.jump = true,
        }
    }

    fn tick(&mut self) {
        self.runner.step(&mut self.world);
    }

    fn offer(&self) -> Vec<Command> {
        let ways = [
            (1, 0),
            (1, 1),
            (0, 1),
            (-1, 1),
            (-1, 0),
            (-1, -1),
            (0, -1),
            (1, -1),
        ];
        let ways = ways.map(|(x, z): (i8, i8)| Command::Walk {
            x: x.into(),
            z: z.into(),
        });
        let jump = (self.body().footing == Footing::Ground).then_some(Command::Jump);
        ways.into_iter()
            .chain([Command::Stand])
            .chain(jump)
            .collect()
    }

    fn tell(&self) -> Vec<String> {
        let Body { at, footing, .. } = self.body();
        let how = match footing {
            Footing::Ground => "stands on the ground",
            Footing::Air => "is in the air",
            Footing::Water => "swims",
        };
        vec![
            format!(
                "The walker is at x {:.1}, z {:.1}, {:.1} m up, and {how}.",
                at.x, at.z, at.y
            ),
            format!("The fence stands {HALF} m from the middle on every side."),
        ]
    }

    fn judge(&self) -> Vec<String> {
        let out = self
            .is_out()
            .then(|| "The walker is out of the yard.".into());
        out.into_iter().collect()
    }

    fn state(&self) -> Result<HashReport, Failed> {
        Ok(registry().capture(&self.world)?.hash()?)
    }

    fn show(&self, gpu: &mut Gpu, props: &mut Option<Cubes>) -> Option<Scene> {
        let cubes = *props.get_or_insert_with(|| Cubes::new(gpu));
        let floor = Vec3::new(HALF * 2.0, 0.2, HALF * 2.0);
        let mut boxes = vec![block(Vec3::NEG_Y * 0.1, floor, [0.35, 0.5, 0.25])];
        let fence = fence(*self.world.resource::<Setup>());
        boxes.extend(fence.iter().map(|it| {
            let at = Vec3::new(it.centre.x, it.high / 2.0, it.centre.y);
            let size = Vec3::new(it.half.x * 2.0, it.high, it.half.y * 2.0);
            block(at, size, [0.5, 0.35, 0.2])
        }));
        let (at, size) = (self.body().at, Gait::default());
        let size = Vec3::new(size.radius * 2.0, size.height, size.radius * 2.0);
        boxes.push(block(at + Vec3::Y * size.y / 2.0, size, [0.8, 0.12, 0.1]));
        Some(cubes.scene(gpu, (Vec3::new(-3.0, 11.0, 9.0), Vec3::ZERO), &boxes))
    }
}
