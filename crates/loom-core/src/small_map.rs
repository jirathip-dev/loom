use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SmallMap<K, V> {
    slots: [Option<(K, V)>; 2],
}

pub struct Entry<'a, K, V> {
    map: &'a mut SmallMap<K, V>,
    key: K,
}

impl<K, V> Default for SmallMap<K, V> {
    fn default() -> Self {
        Self::new()
    }
}

impl<K, V> SmallMap<K, V> {
    pub const fn new() -> Self {
        Self {
            slots: [None, None],
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = (&K, &V)> {
        self.slots.iter().flatten().map(|(k, v)| (k, v))
    }

    pub fn values(&self) -> impl Iterator<Item = &V> {
        self.iter().map(|(_, v)| v)
    }

    pub fn len(&self) -> usize {
        self.iter().count()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn retain(&mut self, mut keep: impl FnMut(&K, &mut V) -> bool) {
        for slot in &mut self.slots {
            if slot.as_mut().is_some_and(|(k, v)| !keep(k, v)) {
                *slot = None;
            }
        }
    }
}

impl<K: Copy + Eq, V> SmallMap<K, V> {
    fn slot(&self, key: K) -> Option<usize> {
        self.slots
            .iter()
            .position(|slot| slot.as_ref().is_some_and(|(k, _)| *k == key))
    }

    pub fn get(&self, key: &K) -> Option<&V> {
        self.iter().find(|(k, _)| *k == key).map(|(_, v)| v)
    }

    pub fn insert(&mut self, key: K, value: V) -> Option<V> {
        let free = || self.slots.iter().position(Option::is_none);
        let at = self.slot(key).or_else(free).expect("two entries at most");
        self.slots[at].replace((key, value)).map(|(_, v)| v)
    }

    pub fn remove(&mut self, key: &K) -> Option<V> {
        let at = self.slot(*key)?;
        self.slots[at].take().map(|(_, v)| v)
    }

    pub fn entry(&mut self, key: K) -> Entry<'_, K, V> {
        Entry { map: self, key }
    }
}

impl<'a, K: Copy + Eq, V> Entry<'a, K, V> {
    pub fn or_insert(self, value: V) -> &'a mut V {
        if self.map.slot(self.key).is_none() {
            self.map.insert(self.key, value);
        }
        let at = self.map.slot(self.key).expect("just inserted");
        self.map.slots[at].as_mut().map(|(_, v)| v).expect("filled")
    }
}
