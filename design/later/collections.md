# Hash Collections

**What:** Faster maps and sets, and the trait `Hash` that they need.

**Why later:** `Map` and `Set` are enough for now.

**Come back when:** A program is too slow because of `Map`.

## Rules
- **[TYP-52]** **The trait `Hash`:** `Hash` feeds a value into a hasher that the caller provides, so it gives the same result for the same hasher. It is in the prelude, and types can derive it.
- **[TYP-51]** **Hash collections:** `HashMap` in `std/hash_map` and `HashSet` in `std/hash_set` are for large collections where finding a value has to be fast. Their internal order could differ between runs, so nothing SHALL reveal it: they do not implement `Iter`, `Encode`, or `Debug`, and have no `fold` or `first`. When the keys implement `Ord`, `to_map()` and `to_set()` give a sorted copy. The hash function MAY use a random start value, to protect servers from chosen keys that collide.
