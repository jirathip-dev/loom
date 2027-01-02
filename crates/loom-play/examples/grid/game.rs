use crate::cubes::{Cubes, block};
use loom_core::{
    CellPos, HashReport, NavGrid, NextId, Registry, Runner, Seed, SimId, Streams, Tick, TileCost,
    World,
};
use loom_play::{Failed, Game};
use loom_render::{Gpu, Scene, Vec3};
use serde::{Deserialize, Serialize};

const MAP: [&str; 5] = [
    "#########",
    "#@..#...#",
    "#...+..x#",
    "#.k.#...#",
    "#########",
];
const WAYS: [(Way, i32, i32); 4] = [
    (Way::North, 0, -1),
    (Way::East, 1, 0),
    (Way::South, 0, 1),
    (Way::West, -1, 0),
];

/// Two rooms with a locked door between them. `worn` plants the fault: the key breaks in the lock.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Setup {
    pub worn: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Way {
    North,
    East,
    South,
    West,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Command {
    Go(Way),
    Shut,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Key {
    Lies,
    Held,
    Broken,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Now {
    worn: bool,
    at: CellPos,
    key: Key,
    open: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Asked(Vec<Command>);

/// The running game: a world, and the one system that moves it.
pub struct Room {
    world: World,
    runner: Runner,
}

fn cells() -> impl Iterator<Item = (CellPos, char)> {
    (0..).zip(MAP).flat_map(|(z, row)| {
        let row = (0..).zip(row.chars());
        row.map(move |(x, what)| (CellPos::new(x, z), what))
    })
}

fn place(what: char) -> CellPos {
    let found = cells().find(|(_, it)| *it == what);
    found.map_or(CellPos::new(0, 0), |(cell, _)| cell)
}

fn is_wall(cell: CellPos) -> bool {
    !cells().any(|(it, what)| it == cell && what != '#')
}

fn beside(at: CellPos, way: Way) -> CellPos {
    let step = WAYS.iter().find(|(it, _, _)| *it == way);
    step.map_or(at, |(_, x, z)| CellPos::new(at.x + x, at.z + z))
}

fn registry() -> Registry {
    Registry::default()
        .resource::<Now>("now")
        .resource::<Asked>("asked")
}

fn obey(world: &mut World) {
    let asked = std::mem::take(world.resource_mut::<Asked>());
    let now = world.resource_mut::<Now>();
    for command in asked.0 {
        if now.allows(command) {
            now.does(command);
        }
    }
}

impl Now {
    fn is_out(&self) -> bool {
        self.at == place('x')
    }

    fn allows(&self, command: Command) -> bool {
        let door = place('+');
        !self.is_out()
            && match command {
                Command::Go(way) => {
                    let to = beside(self.at, way);
                    !is_wall(to) && (to != door || self.open || self.key == Key::Held)
                }
                Command::Shut => {
                    self.open && WAYS.iter().any(|(way, _, _)| beside(self.at, *way) == door)
                }
            }
    }

    fn does(&mut self, command: Command) {
        match command {
            Command::Shut => self.open = false,
            Command::Go(way) => {
                self.at = beside(self.at, way);
                if self.at == place('+') && !self.open {
                    self.open = true;
                    self.key = if self.worn { Key::Broken } else { self.key };
                }
                if self.at == place('k') && self.key == Key::Lies {
                    self.key = Key::Held;
                }
            }
        }
    }

    fn can_reach(&self, goal: CellPos, through_door: bool) -> bool {
        let mut grid = NavGrid::new(CellPos::new(0, 0), 9, 5, 1.0, TileCost::IMPASSABLE);
        for (cell, what) in cells() {
            if what != '#' && (what != '+' || through_door) {
                grid.set_cost(cell, TileCost(1));
            }
        }
        grid.find_path(self.at, goal).is_some()
    }
}

#[cfg(test)]
impl Room {
    /// The bytes that `start` goes on from.
    pub fn save(&self) -> Result<Vec<u8>, Failed> {
        Ok(serde_json::to_vec(&registry().capture(&self.world)?)?)
    }
}

impl Game for Room {
    const SIM: u32 = 1;
    type Setup = Setup;
    type Command = Command;
    type Props = Option<Cubes>;

    fn start(setup: &Setup, save: Option<&[u8]>) -> Result<Self, Failed> {
        let world = if let Some(save) = save {
            registry().restore(&serde_json::from_slice(save)?)?
        } else {
            let mut world = World::new();
            world.insert_resource(Tick(0));
            world.insert_resource(NextId(SimId(1)));
            world.insert_resource(Streams::new(Seed(0)));
            world.insert_resource(Asked::default());
            world.insert_resource(Now {
                worn: setup.worn,
                at: place('@'),
                key: Key::Lies,
                open: false,
            });
            world
        };
        let runner = Runner::new(&[obey]);
        Ok(Self { world, runner })
    }

    fn take(&mut self, command: &Command) {
        self.world.resource_mut::<Asked>().0.push(*command);
    }

    fn tick(&mut self) {
        self.runner.step(&mut self.world);
    }

    fn offer(&self) -> Vec<Command> {
        let now = self.world.resource::<Now>();
        let all = WAYS.iter().map(|(way, _, _)| Command::Go(*way));
        let all = all.chain([Command::Shut]);
        all.filter(|command| now.allows(*command)).collect()
    }

    fn tell(&self) -> Vec<String> {
        let now = self.world.resource::<Now>();
        if now.is_out() {
            return vec!["You are out.".into()];
        }
        let (x, z, door, out) = (now.at.x, now.at.z, place('+'), place('x'));
        let key = match now.key {
            Key::Lies => format!("The key lies at {}, {}.", place('k').x, place('k').z),
            Key::Held => "You hold the key.".into(),
            Key::Broken => "The key is broken.".into(),
        };
        let state = if now.open { "open" } else { "shut" };
        vec![
            format!("You stand at {x}, {z}: cells from the west, then from the north."),
            format!("The door at {}, {} is {state}.", door.x, door.z),
            key,
            format!("The way out is at {}, {}.", out.x, out.z),
        ]
    }

    fn judge(&self) -> Vec<String> {
        let now = self.world.resource::<Now>();
        let key =
            now.key == Key::Held || (now.key == Key::Lies && now.can_reach(place('k'), false));
        if now.can_reach(place('x'), now.open || key) {
            return Vec::new();
        }
        vec!["The way out cannot be reached: the door is shut and the key is gone.".into()]
    }

    fn state(&self) -> Result<HashReport, Failed> {
        Ok(registry().capture(&self.world)?.hash()?)
    }

    fn show(&self, gpu: &mut Gpu, props: &mut Option<Cubes>) -> Option<Scene> {
        let cubes = *props.get_or_insert_with(|| Cubes::new(gpu));
        let now = self.world.resource::<Now>();
        let spot = |cell: CellPos, up: f32| {
            let [x, z] = [cell.x, cell.z].map(|it| f32::from(i16::try_from(it).unwrap_or(0)));
            Vec3::new(x - 4.0, up, z - 2.0)
        };
        let mut boxes = vec![block(
            Vec3::NEG_Y * 0.1,
            Vec3::new(9.0, 0.2, 5.0),
            [0.5, 0.5, 0.45],
        )];
        let walls = cells().filter(|(_, what)| *what == '#');
        boxes.extend(
            walls.map(|(cell, _)| {
                block(spot(cell, 0.4), Vec3::new(1.0, 0.8, 1.0), [0.3, 0.32, 0.4])
            }),
        );
        if !now.open {
            boxes.push(block(
                spot(place('+'), 0.35),
                Vec3::new(0.3, 0.7, 1.0),
                [0.5, 0.25, 0.08],
            ));
        }
        if now.key == Key::Lies {
            boxes.push(block(
                spot(place('k'), 0.1),
                Vec3::new(0.4, 0.15, 0.15),
                [0.95, 0.7, 0.1],
            ));
        }
        boxes.push(block(
            spot(place('x'), 0.01),
            Vec3::new(0.9, 0.04, 0.9),
            [0.1, 0.6, 0.2],
        ));
        boxes.push(block(
            spot(now.at, 0.35),
            Vec3::new(0.45, 0.7, 0.45),
            [0.8, 0.12, 0.1],
        ));
        Some(cubes.scene(gpu, (Vec3::new(0.0, 7.5, 5.0), Vec3::ZERO), &boxes))
    }
}
