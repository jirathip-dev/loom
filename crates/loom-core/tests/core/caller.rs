use bevy_ecs::resource::Resource;
use bevy_ecs::system::ResMut;
use bevy_ecs::world::World;
use glam::Vec2;
use loom_core::{
    CellPos, DispatchQueue, HaulOrderId, HaulState, Inventory, NavGrid, NextId, Recipe, Registry,
    ReservationId, ReservationLedger, ResourceId, Runner, Seed, SimId, SiteId, StateHash,
    SteerAgent, SteerParams, Streams, Tick, TileCost, Workstation, step_crowd,
};
use serde::{Deserialize, Serialize};

const RAW: ResourceId = ResourceId(1);
const MADE: ResourceId = ResourceId(2);
const STORE: SiteId = SiteId(1);
const STATION: SiteId = SiteId(2);
const LOAD: u32 = 1;
const START_STOCK: u32 = 6;
const DT: f32 = 0.1;
const REACH: f32 = 1.0;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Job {
    order: HaulOrderId,
    take: ReservationId,
    put: ReservationId,
    loaded: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Carrier {
    agent: SteerAgent,
    path: Vec<Vec2>,
    job: Option<Job>,
}

#[derive(Resource, Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Yard {
    grid: NavGrid,
    ledger: ReservationLedger,
    queue: DispatchQueue,
    store: Inventory,
    station: Workstation,
    recipe: Recipe,
    carriers: Vec<Carrier>,
}

impl Yard {
    fn new() -> Self {
        let mut grid = NavGrid::new(CellPos::new(0, 0), 12, 12, 1.0, TileCost(10));
        grid.fill_rect(CellPos::new(5, 0), CellPos::new(5, 8), TileCost::IMPASSABLE);
        let mut store = Inventory::with_capacity(20);
        let _ = store.add(RAW, START_STOCK);
        let mut queue = DispatchQueue::default();
        for _ in 0..START_STOCK {
            let _ = queue.enqueue(STORE, STATION, RAW, LOAD, 1);
        }
        let carriers = [(1, Vec2::new(1.5, 4.0)), (2, Vec2::new(2.5, 6.0))]
            .map(|(id, pos)| Carrier {
                agent: SteerAgent {
                    id,
                    pos,
                    vel: Vec2::ZERO,
                    goal: pos,
                    radius: 0.3,
                    max_speed: 2.0,
                },
                path: Vec::new(),
                job: None,
            })
            .to_vec();
        Self {
            grid,
            ledger: ReservationLedger::default(),
            queue,
            store,
            station: Workstation::new(4, 10),
            recipe: Recipe {
                inputs: vec![(RAW, 2)],
                outputs: vec![(MADE, 1)],
                work_ticks: 5,
            },
            carriers,
        }
    }

    fn raw_accounted(&self) -> u32 {
        let carried: u32 = self
            .carriers
            .iter()
            .filter(|c| c.job.as_ref().is_some_and(|j| j.loaded))
            .map(|_| LOAD)
            .sum();
        let batches = self.station.completed + u64::from(self.station.working);
        let consumed = u32::try_from(batches).unwrap_or(u32::MAX) * 2;
        self.store.count(RAW) + carried + self.station.input.count(RAW) + consumed
    }
}

fn site_pos(site: SiteId) -> Vec2 {
    if site == STORE {
        Vec2::new(1.5, 1.5)
    } else {
        Vec2::new(9.5, 1.5)
    }
}

fn dispatch(mut yard: ResMut<Yard>) {
    let yard = &mut *yard;
    for c in yard.carriers.iter_mut().filter(|c| c.job.is_none()) {
        let holder = c.agent.id;
        let Some(order) = yard.queue.claim_next(holder) else {
            return;
        };
        let take = yard
            .ledger
            .reserve_take(holder, STORE, &yard.store, RAW, LOAD);
        let put = yard
            .ledger
            .reserve_put(holder, STATION, &yard.station.input, RAW, LOAD);
        let (Some(take), Some(put)) = (take, put) else {
            let _ = yard.ledger.release_holder(holder);
            let _ = yard.queue.release_carrier(holder);
            return;
        };
        c.path = yard
            .grid
            .find_world_path(c.agent.pos, site_pos(STORE))
            .unwrap_or_default();
        c.job = Some(Job {
            order,
            take,
            put,
            loaded: false,
        });
    }
}

fn steer(mut yard: ResMut<Yard>) {
    for c in &mut yard.carriers {
        c.agent.goal = c.path.first().copied().unwrap_or(c.agent.pos);
    }
    let agents: Vec<SteerAgent> = yard.carriers.iter().map(|c| c.agent).collect();
    let next = step_crowd(&agents, &[], SteerParams::default(), DT);
    for (c, (pos, vel)) in yard.carriers.iter_mut().zip(next) {
        c.agent.pos = pos;
        c.agent.vel = vel;
        if c.path.first().is_some_and(|w| w.distance(pos) < REACH) {
            let _ = c.path.remove(0);
        }
    }
}

fn arrive(mut yard: ResMut<Yard>) {
    let yard = &mut *yard;
    for c in yard.carriers.iter_mut().filter(|c| c.path.is_empty()) {
        let Some(job) = c.job.as_mut() else { continue };
        if job.loaded {
            let _ = yard.ledger.commit(job.put, &mut yard.station.input);
            let _ = yard.queue.complete(job.order);
            c.job = None;
        } else {
            let _ = yard.ledger.commit(job.take, &mut yard.store);
            job.loaded = true;
            c.path = yard
                .grid
                .find_world_path(c.agent.pos, site_pos(STATION))
                .unwrap_or_default();
        }
    }
}

fn produce(mut yard: ResMut<Yard>) {
    let yard = &mut *yard;
    let _ = yard.station.step(&yard.recipe, 1);
}

fn registry() -> Registry {
    Registry::default().resource::<Yard>("Yard")
}

fn world() -> World {
    let mut world = World::new();
    world.insert_resource(Tick(0));
    world.insert_resource(NextId(SimId(0)));
    world.insert_resource(Streams::new(Seed(1)));
    world.insert_resource(Yard::new());
    world
}

fn runner() -> Runner {
    Runner::new((dispatch, steer, arrive, produce))
}

fn hash(world: &mut World) -> Result<StateHash, Box<dyn std::error::Error>> {
    Ok(registry().capture(world)?.hash()?.total)
}

#[test]
fn a_caller_stepped_yard_hauls_every_unit_and_conserves_it() {
    let mut world = world();
    let mut stepper = runner();
    for _ in 0..1200 {
        stepper.step(&mut world);
        let yard = world.resource::<Yard>();
        assert_eq!(
            yard.raw_accounted(),
            START_STOCK,
            "tick {:?}",
            world.resource::<Tick>()
        );
    }
    let yard = world.resource::<Yard>();
    for n in 1..=u64::from(START_STOCK) {
        let state = yard.queue.get(HaulOrderId(n)).map(|o| o.state);
        assert_eq!(state, Some(HaulState::Delivered), "order {n}");
    }
    assert_eq!(yard.ledger.active_count(), 0);
    assert_eq!(yard.store.count(RAW), 0);
    assert_eq!(yard.station.completed, 3);
    assert_eq!(yard.station.output.count(MADE), 3);
}

#[test]
fn the_same_setup_and_steps_give_the_same_hash_straight_or_resumed()
-> Result<(), Box<dyn std::error::Error>> {
    let mut straight = world();
    let mut stepper = runner();
    for _ in 0..300 {
        stepper.step(&mut straight);
    }

    let mut again = world();
    let mut first = runner();
    for _ in 0..120 {
        first.step(&mut again);
    }
    let saved = serde_json::to_string(&registry().capture(&mut again)?)?;
    let mut resumed = registry().restore(&serde_json::from_str(&saved)?)?;
    let mut second = runner();
    for _ in 120..300 {
        second.step(&mut resumed);
    }

    let a = hash(&mut straight)?;
    assert_eq!(a, hash(&mut resumed)?);
    Ok(())
}
