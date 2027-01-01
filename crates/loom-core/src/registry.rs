use std::any::TypeId;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use xxhash_rust::xxh3::Xxh3;

use crate::canonical::stream;
use crate::world::table_of;
use crate::{CanonicalError, Held, NextId, SimId, StateHash, Streams, Tick, World};

/// The name a component or resource is saved and hashed under.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct SectionName(pub String);

type Sections = BTreeMap<SectionName, Value>;

/// The whole saved state of a world: what save, dump and the hash all read.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct State {
    pub tick: Tick,
    pub next_id: SimId,
    pub streams: Streams,
    pub resources: Sections,
    pub entities: BTreeMap<SimId, Sections>,
}

/// The state hash at a tick: the total and one hash per section.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HashReport {
    pub tick: Tick,
    pub total: StateHash,
    pub sections: BTreeMap<SectionName, StateHash>,
}

/// Why a world and a `State` could not be turned into each other.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RegistryError {
    Missing(&'static str),
    Unknown(SectionName),
    Value {
        section: SectionName,
        message: String,
    },
}

impl fmt::Display for RegistryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing(name) => write!(f, "the world has no {name} resource"),
            Self::Unknown(name) => write!(f, "no registered section is named {}", name.0),
            Self::Value { section, message } => write!(f, "section {}: {message}", section.0),
        }
    }
}

impl std::error::Error for RegistryError {}

type Read<K> = fn(&World, K) -> Option<serde_json::Result<Value>>;
type Write<K> = fn(&mut World, K, Value) -> serde_json::Result<()>;

type Entries<K> = BTreeMap<&'static str, Entry<K>>;

struct Entry<K> {
    type_id: TypeId,
    read: Read<K>,
    write: Write<K>,
}

/// Every component and resource that is sim state, each by name with typed read and write.
#[derive(Default)]
pub struct Registry {
    components: Entries<SimId>,
    resources: Entries<()>,
    derived: BTreeMap<&'static str, TypeId>,
}

impl Registry {
    /// Registers component `T` under `name`.
    #[must_use]
    #[track_caller]
    pub fn component<T: Held + Serialize + DeserializeOwned>(mut self, name: &'static str) -> Self {
        self.components.insert(
            name,
            Entry {
                type_id: table_of::<T>(),
                read: |world, id| world.get::<T>(id).map(serde_json::to_value),
                write: |world, id, value| {
                    world.put(id, serde_json::from_value::<T>(value)?);
                    Ok(())
                },
            },
        );
        self
    }

    /// Registers resource `T` under `name`.
    #[must_use]
    pub fn resource<T: Held + Serialize + DeserializeOwned>(mut self, name: &'static str) -> Self {
        self.resources.insert(
            name,
            Entry {
                type_id: TypeId::of::<T>(),
                read: |world, ()| world.get_resource::<T>().map(serde_json::to_value),
                write: |world, (), value| {
                    world.insert_resource(serde_json::from_value::<T>(value)?);
                    Ok(())
                },
            },
        );
        self
    }

    /// Registers resource `T` under `name` as derived: made again from the state, never saved or hashed.
    #[must_use]
    pub fn derived<T: Held>(mut self, name: &'static str) -> Self {
        self.derived.insert(name, TypeId::of::<T>());
        self
    }

    /// Whether `name` is registered as derived.
    #[must_use]
    pub fn is_derived(&self, name: &str) -> bool {
        self.derived.contains_key(name)
    }

    /// How many component and resource types in the world's sim state are neither registered as what they are nor core.
    #[must_use]
    pub fn unregistered(&self, world: &World) -> usize {
        let core = [
            TypeId::of::<Tick>(),
            TypeId::of::<NextId>(),
            TypeId::of::<Streams>(),
        ];
        let resources = types(&self.resources).chain(self.derived.values().copied());
        let resources = resources.chain(core).collect();
        let components = types(&self.components).collect();
        hidden(world.shared_types(), &resources) + hidden(world.part_types_ever_held(), &components)
    }

    /// Reads the world's state through the registry, entities in `SimId` order.
    pub fn capture(&self, world: &World) -> Result<State, RegistryError> {
        let tick = core::<Tick>(world, "Tick")?;
        let next_id = core::<NextId>(world, "NextId")?.0;
        let streams = core::<Streams>(world, "Streams")?;
        let resources = read_map(&self.resources, world, ())?;
        let entities = world
            .query::<()>()
            .map(|(id, ())| Ok((id, read_map(&self.components, world, id)?)))
            .collect::<Result<_, _>>()?;
        Ok(State {
            tick,
            next_id,
            streams,
            resources,
            entities,
        })
    }

    /// Builds a new world holding exactly `state`.
    pub fn restore(&self, state: &State) -> Result<World, RegistryError> {
        let mut world = World::new();
        world.insert_resource(state.tick);
        world.insert_resource(NextId(state.next_id));
        world.insert_resource(state.streams.clone());
        write_map(&self.resources, &mut world, (), &state.resources)?;
        for (id, parts) in &state.entities {
            if world.spawn(*id, ()) {
                write_map(&self.components, &mut world, *id, parts)?;
            }
        }
        Ok(world)
    }
}

impl State {
    /// XXH3-128 over the canonical bytes of the whole state, and per section.
    pub fn hash(&self) -> Result<HashReport, CanonicalError> {
        let mut sections: BTreeMap<SectionName, Xxh3> = BTreeMap::new();
        let streams = sections.entry(section("Streams")).or_default();
        digest(&self.streams, streams)?;
        for (name, value) in &self.resources {
            digest(value, sections.entry(name.clone()).or_default())?;
        }
        for (id, parts) in &self.entities {
            for (name, value) in parts {
                digest(&(id, value), sections.entry(name.clone()).or_default())?;
            }
        }
        let mut total = Xxh3::default();
        digest(self, &mut total)?;
        Ok(HashReport {
            tick: self.tick,
            total: StateHash(total.digest128()),
            sections: sections
                .into_iter()
                .map(|(name, hasher)| (name, StateHash(hasher.digest128())))
                .collect(),
        })
    }
}

fn types<K>(entries: &Entries<K>) -> impl Iterator<Item = TypeId> {
    entries.values().map(|entry| entry.type_id)
}

fn hidden<'w>(held: impl Iterator<Item = &'w TypeId>, known: &BTreeSet<TypeId>) -> usize {
    held.filter(|held| !known.contains(held)).count()
}

fn digest<T: Serialize>(value: &T, hasher: &mut Xxh3) -> Result<(), CanonicalError> {
    stream(value, &mut |bytes| hasher.update(bytes))
}

fn core<T: Held + Clone>(world: &World, name: &'static str) -> Result<T, RegistryError> {
    let part = world.get_resource::<T>().cloned();
    part.ok_or(RegistryError::Missing(name))
}

fn read_map<K: Copy>(
    entries: &Entries<K>,
    world: &World,
    key: K,
) -> Result<Sections, RegistryError> {
    entries
        .iter()
        .filter_map(|(name, entry)| Some((name, (entry.read)(world, key)?)))
        .map(|(name, value)| Ok((section(name), value.map_err(|e| invalid(name, &e))?)))
        .collect()
}

fn write_map<K: Copy>(
    entries: &Entries<K>,
    world: &mut World,
    key: K,
    sections: &Sections,
) -> Result<(), RegistryError> {
    for (name, value) in sections {
        let entry = entries
            .get(name.0.as_str())
            .ok_or_else(|| RegistryError::Unknown(name.clone()))?;
        (entry.write)(world, key, value.clone()).map_err(|e| invalid(&name.0, &e))?;
    }
    Ok(())
}

fn section(name: &str) -> SectionName {
    SectionName(name.to_owned())
}

fn invalid(name: &str, error: &serde_json::Error) -> RegistryError {
    RegistryError::Value {
        section: section(name),
        message: error.to_string(),
    }
}
