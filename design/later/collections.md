# Hash Collections

**What:** Faster maps and sets.

**Why later:** `Map` and `Set` are enough for now.

**Come back when:** A program is too slow because of `Map`.

## Rules
- **[TYP-51]** **Hash collections:** `HashMap` and `HashSet`, in `std/hash`, are for large collections where finding a value has to be fast. Their internal order could differ between runs, so nothing SHALL reveal it: they do not implement `Iter`, `Encode`, or `Debug`, and have no `fold` or `first`. When the keys implement `Ord`, `to_map()` and `to_set()` give a sorted copy. The hash function MAY use a random start value, to protect servers from chosen keys that collide.
