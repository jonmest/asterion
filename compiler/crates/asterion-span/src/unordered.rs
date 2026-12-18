//! Hash collections without iteration, so that their order can never leak into output (STD-10).

#![expect(
    clippy::disallowed_types,
    reason = "the only wrapper around the hash collections"
)]

use std::borrow::Borrow;
use std::hash::Hash;

use rustc_hash::{FxHashMap, FxHashSet};

/// A fast map that cannot be iterated.
#[derive(Debug, Clone)]
pub struct UnorderedMap<K, V> {
    inner: FxHashMap<K, V>,
}

impl<K, V> Default for UnorderedMap<K, V> {
    fn default() -> Self {
        Self {
            inner: FxHashMap::default(),
        }
    }
}

impl<K: Eq + Hash, V: PartialEq> PartialEq for UnorderedMap<K, V> {
    fn eq(&self, other: &Self) -> bool {
        self.inner == other.inner
    }
}

impl<K: Eq + Hash, V: Eq> Eq for UnorderedMap<K, V> {}

impl<K: Eq + Hash, V> UnorderedMap<K, V> {
    /// Stores `value` under `key` and returns the previous value.
    pub fn insert(&mut self, key: K, value: V) -> Option<V> {
        self.inner.insert(key, value)
    }

    /// The value of `key`, which is the default value if there was none.
    pub fn or_default(&mut self, key: K) -> &mut V
    where
        V: Default,
    {
        self.inner.entry(key).or_default()
    }

    /// Looks up `key`.
    pub fn get<Q>(&self, key: &Q) -> Option<&V>
    where
        K: Borrow<Q>,
        Q: Eq + Hash + ?Sized,
    {
        self.inner.get(key)
    }

    /// The number of entries.
    #[must_use]
    pub fn len(&self) -> usize {
        self.inner.len()
    }

    /// Whether the map has no entries.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }
}

/// A fast set that cannot be iterated.
#[derive(Debug, Clone)]
pub struct UnorderedSet<T> {
    inner: FxHashSet<T>,
}

impl<T> Default for UnorderedSet<T> {
    fn default() -> Self {
        Self {
            inner: FxHashSet::default(),
        }
    }
}

impl<T: Eq + Hash> UnorderedSet<T> {
    /// Adds `value` and returns whether it is new.
    pub fn insert(&mut self, value: T) -> bool {
        self.inner.insert(value)
    }

    /// Takes `value` out, and returns whether it was there.
    pub fn remove(&mut self, value: &T) -> bool {
        self.inner.remove(value)
    }

    /// Whether the set contains `value`.
    pub fn contains<Q>(&self, value: &Q) -> bool
    where
        T: Borrow<Q>,
        Q: Eq + Hash + ?Sized,
    {
        self.inner.contains(value)
    }

    /// The number of values.
    #[must_use]
    pub fn len(&self) -> usize {
        self.inner.len()
    }

    /// Whether the set has no values.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::{UnorderedMap, UnorderedSet};

    #[test]
    fn map_returns_what_was_stored() {
        let mut map = UnorderedMap::default();
        assert!(map.is_empty());
        assert_eq!(map.insert("a", 1), None);
        assert_eq!(map.insert("a", 2), Some(1));
        assert_eq!(map.get("a"), Some(&2));
        assert_eq!(map.len(), 1);
    }

    #[test]
    fn set_reports_new_values() {
        let mut set = UnorderedSet::default();
        assert!(set.is_empty());
        assert!(set.insert("a"));
        assert!(!set.insert("a"));
        assert!(set.contains("a") && !set.contains("b"));
        assert_eq!(set.len(), 1);
    }
}
