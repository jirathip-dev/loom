mod query;

use std::any::{Any, TypeId, type_name};
use std::collections::BTreeMap;
use std::mem;

use crate::SimId;
use query::Lent;
pub use query::{Fetch, Or, With, Without};

/// What a world can hold, as a shared value or as a part of an entity: any type of its own.
pub trait Held: Send + Sync + 'static {}

impl<T: Send + Sync + 'static> Held for T {}

/// The simulation's shared values, one of each type, and its entities, each a `SimId` with parts.
#[derive(Default)]
pub struct World {
    shared: BTreeMap<TypeId, Box<dyn Any + Send + Sync>>,
    entities: Vec<SimId>,
    tables: BTreeMap<TypeId, Table>,
}

struct Table {
    ids: Vec<SimId>,
    column: Box<dyn Column>,
}

trait Column: Any + Send + Sync {
    fn delete(&mut self, at: usize);
}

impl<T: Held> Column for Vec<T> {
    fn delete(&mut self, at: usize) {
        self.remove(at);
    }
}

fn parts<T: Held>(column: &dyn Column) -> Option<&Vec<T>> {
    let column: &dyn Any = column;
    column.downcast_ref()
}

fn parts_mut<T: Held>(column: &mut dyn Column) -> Option<&mut Vec<T>> {
    let column: &mut dyn Any = column;
    column.downcast_mut()
}

#[inline]
fn place(ascending: &[SimId], id: SimId) -> Result<usize, usize> {
    let above_first = ascending
        .first()
        .and_then(|first| id.0.checked_sub(first.0));
    let furthest = above_first.map_or(0, |above| usize::try_from(above).unwrap_or(usize::MAX));
    if ascending.get(furthest) == Some(&id) {
        return Ok(furthest);
    }
    let within = ascending.get(..furthest).unwrap_or(ascending);
    within.binary_search(&id)
}

/// The key of the table of `T`; it stops if `T` is `SimId`, which names an entity and is no part of one.
#[track_caller]
pub fn table_of<T: Held>() -> TypeId {
    let part = TypeId::of::<T>();
    assert!(
        part != TypeId::of::<SimId>(),
        "SimId is no part of an entity: each search gives it as the first of its pair, and spawn and insert take it as their first argument"
    );
    part
}

/// An entity that is in the world. Only `World` makes one, so parts reach no id that is not there.
pub struct Living<'w> {
    world: &'w mut World,
    id: SimId,
}

/// What `Parts` can do. No other crate can name it, so none can write parts of its own.
pub trait Put {
    #[track_caller]
    fn check();
    fn put(self, entity: Living<'_>);
}

/// A tuple of parts given to one entity at once; of two parts of one type the later stays.
pub trait Parts: Put {}

impl<P: Put> Parts for P {}

macro_rules! parts_of_a_tuple {
    ($($part:ident)*) => {
        impl<$($part: Held),*> Put for ($($part,)*) {
            fn check() {
                $(table_of::<$part>();)*
            }

            #[allow(non_snake_case, reason = "each part is named as its type")]
            #[allow(unused_variables, reason = "no part needs no entity")]
            fn put(self, entity: Living<'_>) {
                let ($($part,)*) = self;
                $(entity.world.put(entity.id, $part);)*
            }
        }
    };
}
query::for_each_tuple!(parts_of_a_tuple);

struct Loan<'w> {
    world: &'w mut World,
    of: TypeId,
    value: Box<dyn Any + Send + Sync>,
}

impl Drop for Loan<'_> {
    fn drop(&mut self) {
        let value = mem::replace(&mut self.value, Box::new(()));
        self.world.shared.insert(self.of, value);
    }
}

impl World {
    /// A world with no shared value and no entity.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Keeps `value` as the one shared value of its type, in place of any before it.
    pub fn insert_resource<T: Held>(&mut self, value: T) {
        self.shared.insert(TypeId::of::<T>(), Box::new(value));
    }

    /// The shared value of type `T`; without one it stops and names the type.
    #[must_use]
    #[track_caller]
    pub fn resource<T: Held>(&self) -> &T {
        let Some(value) = self.get_resource() else {
            no_such_value::<T>()
        };
        value
    }

    /// The shared value of type `T`, to change; without one it stops and names the type.
    #[must_use]
    #[track_caller]
    pub fn resource_mut<T: Held>(&mut self) -> &mut T {
        let Some(value) = self.get_resource_mut() else {
            no_such_value::<T>()
        };
        value
    }

    /// The shared value of type `T`, if there is one.
    #[must_use]
    pub fn get_resource<T: Held>(&self) -> Option<&T> {
        self.shared.get(&TypeId::of::<T>())?.downcast_ref()
    }

    /// The shared value of type `T`, to change, if there is one.
    #[must_use]
    pub fn get_resource_mut<T: Held>(&mut self) -> Option<&mut T> {
        self.shared.get_mut(&TypeId::of::<T>())?.downcast_mut()
    }

    /// Lends the shared value of type `T` to `work`, and has it back when `work` ends or panics; if `work` leaves a second `T`, it stops.
    #[track_caller]
    pub fn resource_scope<T: Held, R>(&mut self, work: impl FnOnce(&mut Self, &mut T) -> R) -> R {
        let of = TypeId::of::<T>();
        let Some(value) = self.shared.remove(&of) else {
            no_such_value::<T>()
        };
        let world = self;
        let mut loan = Loan { world, of, value };
        let Some(value) = loan.value.downcast_mut() else {
            no_such_value::<T>()
        };
        let result = work(loan.world, value);
        no_second_value::<T>(loan.world);
        result
    }

    /// Adds the entity `id` with a tuple of parts; `false`, and nothing changes, if there already is one.
    #[must_use = "`false` means that the id is taken and the parts are dropped"]
    #[track_caller]
    pub fn spawn<P: Parts>(&mut self, id: SimId, parts: P) -> bool {
        P::check();
        let Err(at) = place(&self.entities, id) else {
            return false;
        };
        self.entities.insert(at, id);
        parts.put(Living { world: self, id });
        true
    }

    /// Removes the entity `id` with every part; `false` if there is none.
    pub fn despawn(&mut self, id: SimId) -> bool {
        let Ok(at) = place(&self.entities, id) else {
            return false;
        };
        self.entities.remove(at);
        for table in self.tables.values_mut() {
            if let Ok(at) = place(&table.ids, id) {
                table.ids.remove(at);
                table.column.delete(at);
            }
        }
        true
    }

    /// Gives the entity `id` a tuple of parts, each in place of its old one; `false` if there is no such entity.
    #[must_use = "`false` means that there is no such entity and the parts are dropped"]
    #[track_caller]
    pub fn insert<P: Parts>(&mut self, id: SimId, parts: P) -> bool {
        P::check();
        let lives = place(&self.entities, id).is_ok();
        if lives {
            parts.put(Living { world: self, id });
        }
        lives
    }

    /// Takes the part `T` from the entity `id`, if it has one.
    #[track_caller]
    pub fn remove<T: Held>(&mut self, id: SimId) -> Option<T> {
        let table = self.tables.get_mut(&table_of::<T>())?;
        let at = place(&table.ids, id).ok()?;
        table.ids.remove(at);
        Some(parts_mut(&mut *table.column)?.remove(at))
    }

    /// The part `T` of the entity `id`, if it has one.
    #[must_use]
    #[track_caller]
    pub fn get<T: Held>(&self, id: SimId) -> Option<&T> {
        let table = self.tables.get(&table_of::<T>())?;
        parts(&*table.column)?.get(place(&table.ids, id).ok()?)
    }

    /// The part `T` of the entity `id`, to change, if it has one.
    #[must_use]
    #[track_caller]
    pub fn get_mut<T: Held>(&mut self, id: SimId) -> Option<&mut T> {
        let table = self.tables.get_mut(&table_of::<T>())?;
        parts_mut(&mut *table.column)?.get_mut(place(&table.ids, id).ok()?)
    }

    /// Whether the entity `id` has a part `T`.
    #[must_use]
    #[track_caller]
    pub fn has<T: Held>(&self, id: SimId) -> bool {
        self.get::<T>(id).is_some()
    }

    /// Every entity that has the parts `D` names, with them, in `SimId` order.
    #[track_caller]
    pub fn query<'w, D: Fetch<'w, &'w Self>>(
        &'w self,
    ) -> impl Iterator<Item = (SimId, D::Item)> + use<'w, D> {
        query::search::<D, (), _>(self)
    }

    /// Every entity that has the parts `D` names and passes the filter `F`, in `SimId` order.
    #[track_caller]
    pub fn query_filtered<'w, D: Fetch<'w, &'w Self>, F: Fetch<'w, &'w Self>>(
        &'w self,
    ) -> impl Iterator<Item = (SimId, D::Item)> + use<'w, D, F> {
        query::search::<D, F, _>(self)
    }

    /// As `query`, where `D` may name parts to change; it stops if `D` names one type twice.
    #[track_caller]
    pub fn query_mut<'w, D: Fetch<'w, Lent<'w>>>(
        &'w mut self,
    ) -> impl Iterator<Item = (SimId, D::Item)> + use<'w, D> {
        query::search::<D, (), _>(self.lend())
    }

    /// As `query_filtered`, where `D` may name parts to change; it stops if `D` names one type twice.
    #[track_caller]
    pub fn query_filtered_mut<'w, D: Fetch<'w, Lent<'w>>, F: Fetch<'w, Lent<'w>>>(
        &'w mut self,
    ) -> impl Iterator<Item = (SimId, D::Item)> + use<'w, D, F> {
        query::search::<D, F, _>(self.lend())
    }

    pub(crate) fn shared_types(&self) -> impl Iterator<Item = &TypeId> {
        self.shared.keys()
    }

    pub(crate) fn part_types_ever_held(&self) -> impl Iterator<Item = &TypeId> {
        self.tables.keys()
    }

    pub(crate) fn put<T: Held>(&mut self, id: SimId, part: T) {
        let table = self.tables.entry(table_of::<T>());
        let table = table.or_insert_with(|| Table {
            ids: Vec::new(),
            column: Box::new(Vec::<T>::new()),
        });
        let Some(parts) = parts_mut(&mut *table.column) else {
            return;
        };
        match place(&table.ids, id) {
            Ok(at) => parts.splice(at..=at, [part]).for_each(drop),
            Err(at) => {
                table.ids.insert(at, id);
                parts.insert(at, part);
            }
        }
    }
}

#[track_caller]
fn no_second_value<T: Held>(lender: &World) {
    assert!(
        !lender.shared.contains_key(&TypeId::of::<T>()),
        "a second {} was put into the world while its own was lent out",
        type_name::<T>()
    );
}

#[track_caller]
#[expect(
    clippy::panic,
    reason = "to read a shared value that nobody put there is a mistake of the caller, and no value can stand in for it"
)]
fn no_such_value<T>() -> ! {
    panic!("the world has no shared value {}", type_name::<T>())
}
