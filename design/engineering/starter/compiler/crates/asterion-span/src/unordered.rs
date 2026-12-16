//! A hash map without iteration, so that its order can never leak into output (STD-10).

#![expect(clippy::disallowed_types, reason = "the only wrapper around FxHashMap")]

use std::borrow::Borrow;
use std::hash::Hash;

use rustc_hash::FxHashMap;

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

impl<K: Eq + Hash, V> UnorderedMap<K, V> {
    /// Stores `value` under `key` and returns the previous value.
    pub fn insert(&mut self, key: K, value: V) -> Option<V> {
        self.inner.insert(key, value)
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
    pub fn len(&self) -> usize {
        self.inner.len()
    }

    /// Whether the map has no entries.
    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::UnorderedMap;

    #[test]
    fn insert_then_get() {
        let mut map = UnorderedMap::default();
        assert!(map.is_empty());
        map.insert("a", 1);
        assert_eq!(map.get("a"), Some(&1));
        assert_eq!(map.len(), 1);
    }
}
