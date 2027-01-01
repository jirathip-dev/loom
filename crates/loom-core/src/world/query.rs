use std::any::{TypeId, type_name};
use std::marker::PhantomData;
use std::slice::{Iter, IterMut};

use super::{Column, Held, World, parts, parts_mut, place, table_of};
use crate::SimId;

/// Where a search finds its tables: a world to read, or the parts of one lent out to change.
pub trait Source<'w> {
    fn entities(&self) -> &'w [SimId];
    #[track_caller]
    fn ids<T: Held>(&self) -> &'w [SimId];
    #[track_caller]
    fn read<T: Held>(&mut self) -> Cursor<'w, Iter<'w, T>>;
}

#[diagnostic::on_unimplemented(
    message = "a search cannot ask for `{Self}` here",
    note = "it asks for `&T`, `Option<&T>`, a filter or a tuple of these; `&mut T` needs `query_mut`"
)]
/// How a search asks. No other crate can name this trait, so none can write a search of its own.
pub trait Search<'w, S> {
    type Item;
    type Cursor;
    #[track_caller]
    fn candidates(source: &S) -> &'w [SimId];
    #[track_caller]
    fn open(source: &mut S) -> Self::Cursor;
    fn at(cursor: &mut Self::Cursor, next: SimId) -> Option<Self::Item>;
}

/// What a search asks of each entity: `&T`, `&mut T`, an `Option` of one, a filter, or a tuple of these.
pub trait Fetch<'w, S>: Search<'w, S> {}

impl<'w, S, D: Search<'w, S>> Fetch<'w, S> for D {}

/// The filter that an entity has a part `T`.
pub struct With<T>(PhantomData<T>);

/// The filter that an entity has no part `T`.
pub struct Without<T>(PhantomData<T>);

/// The filter that an entity passes one of two filters, or both: `Or<(With<A>, With<B>)>`.
pub struct Or<T>(PhantomData<T>);

/// One table read from its start to its end, and never back.
pub struct Cursor<'w, P> {
    ids: &'w [SimId],
    parts: P,
}

impl<P: Iterator> Cursor<'_, P> {
    fn at(&mut self, id: SimId) -> Option<P::Item> {
        let at = place(self.ids, id).ok()?;
        self.ids = self.ids.get(at + 1..)?;
        self.parts.nth(at)
    }
}

/// The tables of a world whose parts a search may change, each handed out once.
pub struct Lent<'w> {
    entities: &'w [SimId],
    tables: Vec<LentTable<'w>>,
    taken: Vec<TypeId>,
}

struct LentTable<'w> {
    part: TypeId,
    ids: &'w [SimId],
    column: Option<&'w mut dyn Column>,
}

impl World {
    pub(super) fn lend(&mut self) -> Lent<'_> {
        let tables = self.tables.iter_mut().map(|(part, table)| LentTable {
            part: *part,
            ids: &table.ids,
            column: Some(&mut *table.column),
        });
        Lent {
            entities: &self.entities,
            tables: tables.collect(),
            taken: Vec::new(),
        }
    }
}

impl<'w> Lent<'w> {
    #[track_caller]
    fn take<T: Held>(&mut self) -> Option<&'w mut Vec<T>> {
        let part = table_of::<T>();
        assert!(
            !self.taken.contains(&part),
            "one search that changes parts names {} twice",
            type_name::<T>()
        );
        self.taken.push(part);
        let table = self.tables.iter_mut().find(|table| table.part == part)?;
        parts_mut(table.column.take()?)
    }

    #[track_caller]
    fn write<T: Held>(&mut self) -> Cursor<'w, IterMut<'w, T>> {
        let parts = self.take().map(|parts| parts.iter_mut());
        Cursor {
            ids: self.ids::<T>(),
            parts: parts.unwrap_or_default(),
        }
    }
}

impl<'w> Source<'w> for Lent<'w> {
    fn entities(&self) -> &'w [SimId] {
        self.entities
    }

    fn ids<T: Held>(&self) -> &'w [SimId] {
        let part = table_of::<T>();
        let table = self.tables.iter().find(|table| table.part == part);
        table.map_or(&[], |table| table.ids)
    }

    fn read<T: Held>(&mut self) -> Cursor<'w, Iter<'w, T>> {
        let parts = self.take().map(|parts| parts.iter());
        Cursor {
            ids: self.ids::<T>(),
            parts: parts.unwrap_or_default(),
        }
    }
}

impl<'w> Source<'w> for &'w World {
    fn entities(&self) -> &'w [SimId] {
        &self.entities
    }

    fn ids<T: Held>(&self) -> &'w [SimId] {
        let table = self.tables.get(&table_of::<T>());
        table.map_or(&[], |table| &table.ids)
    }

    fn read<T: Held>(&mut self) -> Cursor<'w, Iter<'w, T>> {
        let table = self.tables.get(&table_of::<T>());
        let parts = table.and_then(|table| parts(&*table.column));
        Cursor {
            ids: self.ids::<T>(),
            parts: parts.map_or_default(|parts| parts.iter()),
        }
    }
}

impl<'w, T: Held, S: Source<'w>> Search<'w, S> for &'w T {
    type Item = &'w T;
    type Cursor = Cursor<'w, Iter<'w, T>>;

    fn candidates(source: &S) -> &'w [SimId] {
        source.ids::<T>()
    }

    fn open(source: &mut S) -> Self::Cursor {
        source.read()
    }

    fn at(cursor: &mut Self::Cursor, id: SimId) -> Option<Self::Item> {
        cursor.at(id)
    }
}

impl<'w, T: Held> Search<'w, Lent<'w>> for &'w mut T {
    type Item = &'w mut T;
    type Cursor = Cursor<'w, IterMut<'w, T>>;

    fn candidates(source: &Lent<'w>) -> &'w [SimId] {
        source.ids::<T>()
    }

    fn open(source: &mut Lent<'w>) -> Self::Cursor {
        source.write()
    }

    fn at(cursor: &mut Self::Cursor, id: SimId) -> Option<Self::Item> {
        cursor.at(id)
    }
}

impl<'w, S: Source<'w>, D: Search<'w, S>> Search<'w, S> for Option<D> {
    type Item = Option<D::Item>;
    type Cursor = D::Cursor;

    fn candidates(source: &S) -> &'w [SimId] {
        source.entities()
    }

    fn open(source: &mut S) -> Self::Cursor {
        D::open(source)
    }

    fn at(cursor: &mut Self::Cursor, id: SimId) -> Option<Self::Item> {
        Some(D::at(cursor, id))
    }
}

impl<'w, T: Held, S: Source<'w>> Search<'w, S> for With<T> {
    type Item = ();
    type Cursor = Cursor<'w, Iter<'w, SimId>>;

    fn candidates(source: &S) -> &'w [SimId] {
        source.ids::<T>()
    }

    fn open(source: &mut S) -> Self::Cursor {
        let ids = source.ids::<T>();
        let parts = ids.iter();
        Cursor { ids, parts }
    }

    fn at(cursor: &mut Self::Cursor, id: SimId) -> Option<()> {
        cursor.at(id).map(|_| ())
    }
}

impl<'w, T: Held, S: Source<'w>> Search<'w, S> for Without<T> {
    type Item = ();
    type Cursor = Cursor<'w, Iter<'w, SimId>>;

    fn candidates(source: &S) -> &'w [SimId] {
        source.entities()
    }

    fn open(source: &mut S) -> Self::Cursor {
        With::<T>::open(source)
    }

    fn at(cursor: &mut Self::Cursor, id: SimId) -> Option<()> {
        cursor.at(id).is_none().then_some(())
    }
}

impl<'w, S: Source<'w>, A: Search<'w, S>, B: Search<'w, S>> Search<'w, S> for Or<(A, B)> {
    type Item = ();
    type Cursor = (A::Cursor, B::Cursor);

    fn candidates(source: &S) -> &'w [SimId] {
        source.entities()
    }

    fn open(source: &mut S) -> Self::Cursor {
        (A::open(source), B::open(source))
    }

    fn at((a, b): &mut Self::Cursor, id: SimId) -> Option<()> {
        (A::at(a, id).is_some() || B::at(b, id).is_some()).then_some(())
    }
}

macro_rules! for_each_tuple {
    ($make:ident) => {
        $make!();
        $make!(A);
        $make!(A B);
        $make!(A B C);
        $make!(A B C D);
        $make!(A B C D E);
        $make!(A B C D E F);
        $make!(A B C D E F G);
        $make!(A B C D E F G H);
        $make!(A B C D E F G H I);
        $make!(A B C D E F G H I J);
        $make!(A B C D E F G H I J K);
        $make!(A B C D E F G H I J K L);
    };
}
pub(super) use for_each_tuple;

macro_rules! fetch_a_tuple {
    ($($part:ident)*) => {
        impl<'w, Z: Source<'w>, $($part: Search<'w, Z>),*> Search<'w, Z> for ($($part,)*) {
            type Item = ($($part::Item,)*);
            type Cursor = ($($part::Cursor,)*);

            fn candidates(source: &Z) -> &'w [SimId] {
                let each = [source.entities(), $($part::candidates(source)),*];
                each.into_iter().min_by_key(|ids| ids.len()).unwrap_or_default()
            }

            #[allow(clippy::unused_unit, reason = "no part is the empty tuple")]
            #[allow(unused_variables, reason = "no part needs no source")]
            fn open(source: &mut Z) -> Self::Cursor {
                ($($part::open(source),)*)
            }

            #[allow(non_snake_case, reason = "each cursor is named as its part")]
            #[allow(unused_variables, reason = "no part needs no id")]
            fn at(cursor: &mut Self::Cursor, id: SimId) -> Option<Self::Item> {
                let ($($part,)*) = cursor;
                Some(($($part::at($part, id)?,)*))
            }
        }
    };
}
for_each_tuple!(fetch_a_tuple);

#[track_caller]
pub(super) fn search<'w, D, F, S>(
    mut source: S,
) -> impl Iterator<Item = (SimId, D::Item)> + use<'w, D, F, S>
where
    S: Source<'w>,
    D: Search<'w, S>,
    F: Search<'w, S>,
{
    let candidates = <(D, F)>::candidates(&source);
    let (mut wanted, mut filter) = <(D, F)>::open(&mut source);
    candidates.iter().filter_map(move |&id| {
        F::at(&mut filter, id)?;
        Some((id, D::at(&mut wanted, id)?))
    })
}
