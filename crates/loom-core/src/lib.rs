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
mod registry;
mod schedule;
mod search;
#[cfg(kani)]
mod small_map;
pub mod steer;
mod streams;
pub mod transport;

pub use body::{Around, Body, Footing, Gait, Solid, Wish};
pub use canonical::{CanonicalError, canonical};
pub use economy::{
    Inventory, Recipe, Reservation, ReservationId, ReservationKind, ReservationLedger, ResourceId,
    SiteId, Workstation,
};
pub use ids::{NextId, Seed, SimId, StateHash, Tick};
pub use log::{FORMAT, InputLog, LogHeader, MAGIC, Refused, SaveHeader, Stamped};
pub use nav::{
    Arc, ArcHit, AreaShape, CellPos, Explored, LayerCell, LayerId, LayeredNav, LinkId, NavGrid,
    NavLink, Reach, Seen, Struck, TileCost, Viewer,
};
pub use registry::{HashReport, Registry, RegistryError, SectionName, State};
pub use schedule::{Runner, in_order};
pub use steer::{Obstacle, SteerAgent, SteerParams, step_crowd};
pub use streams::{Stream, StreamName, Streams};
pub use transport::{
    DispatchQueue, HaulOrder, HaulOrderId, HaulState, LinkKind, NodeId, Route, TransportLink,
    TransportNetwork,
};
