#![forbid(unsafe_code)]
#![allow(
    clippy::missing_errors_doc,
    reason = "one doc line a public item; each error type names its failures"
)]

pub mod body;
mod canonical;
pub mod economy;
mod ids;
#[cfg(kani)]
mod invariant_proofs;
#[cfg(kani)]
mod kani_proofs;
mod log;
pub mod nav;
#[cfg(kani)]
mod number_proofs;
mod registry;
mod schedule;
pub mod search;
#[cfg(kani)]
mod small_map;
pub mod steer;
pub mod transport;
mod world;

pub use body::{Around, Body, Footing, Gait, Solid, Wish};
pub use canonical::{CanonicalError, canonical};
pub use economy::{
    Inventory, Recipe, Reservation, ReservationId, ReservationKind, ReservationLedger, ResourceId,
    SiteId, Workstation,
};
pub use ids::{NextId, SimId, StateHash, Tick};
pub use log::{FORMAT, InputLog, LogHeader, MAGIC, Refused, SaveHeader, Stamped};
pub use loom_streams::{Seed, Stream, StreamName, Streams};
pub use nav::{
    Arc, ArcHit, AreaShape, CellPos, Explored, LayerCell, LayerId, LayeredNav, LinkId, NavGrid,
    NavLink, Reach, Seen, Struck, TileCost, Viewer,
};
pub use registry::{HashReport, Registry, RegistryError, SectionName, State};
pub use schedule::Runner;
pub use search::{LimitReached, cheapest_route, reach_within};
pub use steer::{Obstacle, SteerAgent, SteerParams, step_crowd};
pub use transport::{
    DispatchQueue, HaulOrder, HaulOrderId, HaulState, LinkKind, NodeId, Route, TransportLink,
    TransportNetwork,
};
pub use world::{Fetch, Held, Or, Parts, With, Without, World};

fn positive_or(value: f32, other: f32) -> f32 {
    if value.is_finite() && value > 0.0 {
        value
    } else {
        other
    }
}
