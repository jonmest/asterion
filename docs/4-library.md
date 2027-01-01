# The standard library

What every program can use, module by module: each public type, effect, trait, and function with the comment above it. Under each type, `Traits:` lists the public traits that it implements, derived or written anywhere in the library. A function of the module of a type is called on a value, so `text.trim()` is `trim` of `std/core/string` (`[EXP-39]`). `std/web/page` and what is below it have [a page of their own](6-pages.md). `asterion doc` shows the same in a terminal and as a website.

This page is generated from `stdlib/src/` by `cargo xtask codegen`. Do not edit it.

## The prelude: what needs no import
What every module can use without importing it. It also has the effect `Console` and the
functions `print` and `print_line` of `std/system/console`.

### Functions of `Array`

Values in a row, whose places are counted from zero.

```ml
let words = ["tea", "bread", "toast", "tea"]
assert(words.len() == 4 && words[1] == "bread")
assert(words.filter(fn(word) word.starts_with("t")).distinct() == ["tea", "toast"])
assert(words.sort_by(fn(word) word.char_len(), descending: true).first() == Some("bread"))
assert(words.count_by(fn(word) word).get("tea") == Some(2))
```

An array has also what `Iter` gives, such as `map` and `find`. Nothing here changes the array that
it gets. `items = items.push(item)` still copies nothing if only this variable has the array, and
the same holds for `set`, `insert`, `remove`, `concat`, `take`, and `skip_last`.

Traits give `Array` more functions, which need no import either:
- `Debug`: `debug_parts`
- `Ord`: `max`, `min`, `clamp`, `try_clamp`
- `Iter`: `to_array`, `map`, `filter`, `filter_map`, `flat_map`, `fold`, `find`, `find_map`, `any`, `all`, `count`, `sum`, `product`, `min`, `max`

```ml
/// An array with `item` in each of `count` places.
///
/// Also known as `fill`, `filled`, `replicate`.
fn repeat[T](item: T, count: usize) -> Array[T]

/// How many elements there are.
///
/// Also known as `length`, `size`, `count`.
fn len[T](items: local Array[T]) -> usize

/// Whether there are no elements.
fn is_empty[T](items: local Array[T]) -> Bool

/// The element at a position, or `None` if there is none. `items[position]` panics instead.
///
/// ```ml
/// let items = ["a", "b"]
/// assert(items.get(1) == Some("b"))
/// assert(items.get(2) == None)
/// ```
///
/// Also known as `at`, `nth`.
fn get[T](items: local Array[T], position: usize) -> Option[T]

/// The first element, or `None` if there is none.
///
/// Also known as `head`, `front`.
fn first[T](items: local Array[T]) -> Option[T]

/// The last element, or `None` if there is none.
///
/// Also known as `back`, `peek`.
fn last[T](items: local Array[T]) -> Option[T]

/// Whether one of the elements is `item`.
///
/// Also known as `includes`, `has`.
fn contains[T: Eq](items: local Array[T], item: local T) -> Bool

/// The position of the first element for which `condition` is true, or `None`.
///
/// Also known as `index_of`, `find_index`.
fn position[T, E](
  items: local Array[T],
  condition: fn(T) -> Bool does E,
) -> Option[usize] does E

/// The elements, and `item` after them.
///
/// Also known as `append`, `add`, `push_back`.
fn push[T](items: local Array[T], item: T) -> Array[T]

/// The elements with another one at `position`. Panics if there is none at this position.
/// `items[position] = item` does the same to a variable.
///
/// Also known as `update`, `replace_at`.
fn set[T](items: local Array[T], position: usize, item: T) -> Array[T]

/// The elements with `item` before the one at `position`, or at the end if `position` is the length.
/// Panics if `position` is larger than the length. All elements after it move, which takes time.
///
/// ```ml
/// assert(["a", "c"].insert(1, "b") == ["a", "b", "c"])
/// ```
///
/// Also known as `insert_at`, `add_at`, `splice`.
fn insert[T](items: local Array[T], position: usize, item: T) -> Array[T]

/// The elements without the one at `position`. Panics if there is none. All elements after it move,
/// which takes time: `Queue` of `std/core/queue` takes elements from the front.
///
/// ```ml
/// assert(["a", "b", "c"].remove(1) == ["a", "c"])
/// ```
///
/// Also known as `remove_at`, `delete`, `delete_at`, `splice`.
fn remove[T](items: local Array[T], position: usize) -> Array[T]

/// The elements, and those of `others` after them.
///
/// Also known as `extend`, `append_all`, `plus`, `add`.
fn concat[T](items: local Array[T], others: local Array[T]) -> Array[T]

/// The elements of all inner arrays, one array after the other.
///
/// Also known as `flat`.
fn flatten[T](items: local Array[Array[T]]) -> Array[T]

/// The elements from the last one to the first.
///
/// Also known as `reversed`.
fn reverse[T](items: local Array[T]) -> Array[T]

/// The first `count` elements, or all if there are fewer.
///
/// Also known as `truncate`, `limit`.
fn take[T](items: local Array[T], count: usize) -> Array[T]

/// The elements without the first `count`, or none if there are fewer. A native program copies them only if they are less
/// than about a quarter of the array, so a loop can go on with `rest = rest.skip(1)`.
///
/// Also known as `drop`, `offset`, `slice_from`, `tail`.
fn skip[T](items: local Array[T], count: usize) -> Array[T]

/// The last `count` elements, or all if there are fewer.
///
/// Also known as `tail`, `take_right`.
fn take_last[T](items: local Array[T], count: usize) -> Array[T]

/// The elements without the last `count`, or none if there are fewer.
///
/// Also known as `drop_last`, `drop_right`, `but_last`.
fn skip_last[T](items: local Array[T], count: usize) -> Array[T]

/// The elements before the first one for which `condition` is false.
fn take_while[T, E](items: local Array[T], condition: fn(T) -> Bool does E) -> Array[T] does E

/// The elements from the first one for which `condition` is false.
///
/// Also known as `drop_while`.
fn skip_while[T, E](items: local Array[T], condition: fn(T) -> Bool does E) -> Array[T] does E

/// The elements from the position `from` up to the one before `to`. Panics if `from` is larger than
/// `to`, or `to` larger than the length.
///
/// Also known as `sublist`, `subarray`.
fn slice[T](items: local Array[T], from: usize, to: usize) -> Array[T]

/// Pairs of the elements at the same position, up to the end of the shorter array.
///
/// ```ml
/// assert(["a", "b"].zip([1, 2, 3]) == [("a", 1), ("b", 2)])
/// ```
fn zip[A, B](items: local Array[A], others: local Array[B]) -> Array[(A, B)]

/// Pairs of each position and its element.
///
/// Also known as `with_index`, `indexed`, `each_with_index`.
fn enumerate[T](items: local Array[T]) -> Array[(usize, T)]

/// The elements for which `condition` is true, and the others.
///
/// ```ml
/// assert([1, 9, 2].partition(fn(number) number < 5) == ([1, 2], [9]))
/// ```
///
/// Also known as `split_by`.
fn partition[T, E](
  items: local Array[T],
  condition: fn(T) -> Bool does E,
) -> (Array[T], Array[T]) does E

/// The texts, with `separator` between them.
///
/// Also known as `implode`, `intercalate`.
fn join(items: local Array[String], separator: local String) -> String

/// The elements from the smallest to the largest, or the other way round with `descending: true`.
/// Equal ones keep their order.
///
/// ```ml
/// assert([3, 1, 2].sort() == [1, 2, 3])
/// assert([3, 1, 2].sort(descending: true) == [3, 2, 1])
/// ```
///
/// Also known as `sorted`.
fn sort[T: Ord](items: local Array[T], descending: Bool = false) -> Array[T]

/// The elements in the order of what `key` gives for them, or the other way round with
/// `descending: true`. Those with equal keys keep their order. `key` is called once for each element.
///
/// ```ml
/// assert(["ccc", "a", "bb"].sort_by(fn(word) word.byte_len()) == ["a", "bb", "ccc"])
/// ```
///
/// Also known as `sorted_by`, `order_by`, `sort_by_key`.
fn sort_by[T, K: Ord, E](
  items: local Array[T],
  key: fn(T) -> K does E,
  descending: Bool = false,
) -> Array[T] does E

/// The elements in the order that `compare` says, for an order that has no key. Equal ones keep their
/// order.
///
/// ```ml
/// let players = [("ada", 3), ("bo", 5), ("cy", 5)]
/// let best = players.sort_with(fn(a, b) b.1.compare(a.1).then(a.0.compare(b.0)))
/// assert(best.map(fn((name, _)) name) == ["bo", "cy", "ada"])
/// ```
///
/// Also known as `sort_by`, `sorted_with`.
fn sort_with[T](items: local Array[T], compare: fn(T, T) -> Ordering) -> Array[T]

/// The smallest element, as `Iter` finds it. `Ord.min(one, other)` is the smaller one of two arrays.
fn min[T: Ord](items: local Array[T]) -> Option[T]

/// The largest element, as `Iter` finds it. `Ord.max(one, other)` is the larger one of two arrays.
fn max[T: Ord](items: local Array[T]) -> Option[T]

/// The element for which `key` gives the least, the first one of several, or `None` if there is none.
fn min_by[T, K: Ord, E](items: local Array[T], key: fn(T) -> K does E) -> Option[T] does E

/// The element for which `key` gives the most, the first one of several, or `None` if there is none.
fn max_by[T, K: Ord, E](items: local Array[T], key: fn(T) -> K does E) -> Option[T] does E

/// The elements in groups with the same key, each in the order of the array.
///
/// ```ml
/// let words = ["tea", "bread", "toast"]
/// assert(words.group_by(fn(word) word.take(1)).get("t") == Some(["tea", "toast"]))
/// ```
fn group_by[T, K: Ord, E](
  items: local Array[T],
  key: fn(T) -> K does E,
) -> Map[K, Array[T]] does E

/// How many elements have each key.
///
/// ```ml
/// assert("hello".chars().count_by(fn(letter) letter).get('l') == Some(2))
/// ```
///
/// Also known as `frequencies`, `tally`, `value_counts`, `counter`.
fn count_by[T, K: Ord, E](
  items: local Array[T],
  key: fn(T) -> K does E,
) -> Map[K, usize] does E

/// The elements by their key, for finding one of them. Of several with the same key, the last one
/// stays; `group_by` keeps all.
///
/// ```ml
/// let users = [(7, "ada"), (9, "bo")].index_by(fn((id, _)) id)
/// assert(users.get(9) == Some((9, "bo")))
/// ```
///
/// Also known as `key_by`, `associate_by`.
fn index_by[T, K: Ord, E](items: local Array[T], key: fn(T) -> K does E) -> Map[K, T] does E

/// The elements without those that are equal to an earlier one, also if they are not next to each
/// other.
///
/// ```ml
/// assert([3, 1, 3, 2, 1].distinct() == [3, 1, 2])
/// ```
///
/// Also known as `unique`, `uniq`, `dedup`, `nub`.
fn distinct[T: Ord](items: local Array[T]) -> Array[T]

/// The elements without those whose key an earlier one has.
///
/// ```ml
/// assert(["tea", "bread", "toast"].distinct_by(fn(word) word.take(1)) == ["tea", "bread"])
/// ```
///
/// Also known as `unique_by`, `uniq_by`.
fn distinct_by[T, K: Ord, E](items: local Array[T], key: fn(T) -> K does E) -> Array[T] does E

/// The elements in arrays of `size`, of which the last one can have fewer. Panics if `size` is 0.
///
/// ```ml
/// assert([1, 2, 3].chunks(2) == [[1, 2], [3]])
/// ```
///
/// Also known as `batches`, `batched`, `chunked`, `each_slice`, `in_groups_of`.
fn chunks[T](items: local Array[T], size: usize) -> Array[Array[T]]

/// Each `size` elements that are next to each other. Panics if `size` is 0.
///
/// ```ml
/// assert([1, 2, 3].windows(2) == [[1, 2], [2, 3]])
/// ```
///
/// Also known as `windowed`, `sliding`, `pairwise`, `each_cons`.
fn windows[T](items: local Array[T], size: usize) -> Array[Array[T]]
```

### Functions of `Char`

Single characters: letters, digits, signs, and their numbers in Unicode.

```ml
assert('é'.is_letter() && !'é'.is_ascii_letter())
assert('f'.to_digit(base: 16) == Some(15))
assert('a'.code() == 97 && Char.from_code(97) == Some('a'))
```

A `Char` is a scalar value of Unicode: a number with a letter, a sign, an emoji, or a mark that
changes the character before it. What people see as one character can be several of them.

Traits give `Char` more functions, which need no import either:
- `Debug`: `debug_parts`
- `Ord`: `max`, `min`, `clamp`, `try_clamp`

```ml
/// The character with a number in Unicode. There is none for numbers above `0x10FFFF`, and for
/// those from `0xD800` to `0xDFFF`, which are halves of a character in UTF-16.
///
/// Also known as `chr`, `from_code_point`, `from_u32`.
fn from_code(code: u32) -> Option[Char]

/// The number of the character in Unicode.
///
/// Also known as `ord`, `code_point`, `to_code`.
fn code(character: Char) -> u32

/// Whether the character is one of `0` to `9`. Digits of other scripts are not.
///
/// Also known as `is_numeric`, `is_number`, `is_ascii_digit`.
fn is_digit(character: Char) -> Bool

/// Whether the character is a letter of any language, such as `é` or `日`.
///
/// Also known as `is_alpha`, `is_alphabetic`.
fn is_letter(character: Char) -> Bool

/// Whether the character is one of `a` to `z` or `A` to `Z`.
///
/// Also known as `is_ascii_alpha`, `is_ascii_alphabetic`.
fn is_ascii_letter(character: Char) -> Bool

/// Whether the character is white space in Unicode, which `String.trim` removes: a space of any kind,
/// a tab, or a line end.
///
/// Also known as `is_space`, `is_blank`.
fn is_whitespace(character: Char) -> Bool

/// The value of the character as a digit, or `None` if it is none. A `base` above 10 has the letters
/// from `a` on as digits, large or small. Panics if `base` is not from 2 to 36.
///
/// ```ml
/// assert('7'.to_digit() == Some(7))
/// assert('F'.to_digit(base: 16) == Some(15))
/// assert('8'.to_digit(base: 8) == None)
/// ```
fn to_digit(character: Char, base: u32 = 10) -> Option[u32]

/// The capital letter, by the rules of Unicode that do not depend on a language. A character
/// without one, or with several, stays as it is; `String.to_upper` gives all of them.
///
/// ```ml
/// assert('é'.to_upper() == 'É')
/// assert('ß'.to_upper() == 'ß')
/// ```
fn to_upper(character: Char) -> Char

/// The small letter, by the rules of Unicode that do not depend on a language. A character without
/// one, or with several, stays as it is.
fn to_lower(character: Char) -> Char
```

### Functions of `Ordering`

How values compare: `Eq`, `Ord`, and `Ordering`, for numbers, texts, arrays, lists, options, and
tuples.

```ml
type Size = Small | Large deriving (Eq, Ord, Debug)

let (tea, cake) = (Small, Large)
assert(tea < cake && cake.compare(tea) == Greater)
assert([1, 2] < [1, 3] && None < Some(1))
```

Traits give `Ordering` more functions, which need no import either:
- `Debug`: `debug_parts`
- `Ord`: `max`, `min`, `clamp`, `try_clamp`

```ml
/// This order, or `next` if the two values are equal. So a comparison goes by one thing first, and
/// then by another.
///
/// ```ml
/// let people = [("Bo", 30), ("Al", 30), ("Cy", 25)]
/// let sorted = people.sort_with(fn(a, b) b.1.compare(a.1).then(a.0.compare(b.0)))
/// assert(sorted == [("Al", 30), ("Bo", 30), ("Cy", 25)])
/// ```
fn then(order: Ordering, next: Ordering) -> Ordering

/// The other order: `Greater` for `Less`, and `Less` for `Greater`.
fn reverse(order: Ordering) -> Ordering
```

### Functions of `Map`

Values that are found by their keys.

```ml
let mut prices = Map.from_array([("tea", 3), ("bread", 2)])
prices = prices.insert("milk", 1).update("tea", fn(old) old.unwrap_or(0) + 1)
assert(prices.get("tea") == Some(4))
assert(prices.keys() == ["bread", "milk", "tea"])
assert(prices.map(fn((name, price)) "${name}: ${price}") == ["bread: 2", "milk: 1", "tea: 4"])
```

Finding, adding, and removing a key takes about the same time in a large map as in a small one. A
changed map is a new one, and whoever has the old one keeps it as it was. `map = map.insert(key, value)`
still changes the map in place if only this variable has it.

Everything that goes through a map does it in the order of the keys. The map sorts them for that the first
time, and knows their order until a key comes or goes. `SortedMap` of `std/core/sorted_map` always has them in
their order: take it to ask for the first or the last key, or to go through a map after each change.

A key is found that fast if its order was not written by hand anywhere inside it. A key with an
`impl Ord` by hand is found in the time of a `SortedMap`.

A map has also what `Iter` gives, such as `map` and `any`, where an element is a pair of a key and
its value.

Traits give `Map` more functions, which need no import either:
- `Debug`: `debug_parts`
- `Ord`: `max`, `min`, `clamp`, `try_clamp`
- `Iter`: `to_array`, `map`, `filter`, `filter_map`, `flat_map`, `fold`, `find`, `find_map`, `any`, `all`, `count`, `sum`, `product`, `min`, `max`

```ml
/// A map without entries.
///
/// Also known as `empty`.
fn new[K, V]() -> Map[K, V]

/// The map with these pairs of a key and its value. Of several pairs with the same key, the last one
/// counts.
///
/// Also known as `from`, `from_entries`, `from_list`, `of`.
fn from_array[K: Ord, V](pairs: local Array[(K, V)]) -> Map[K, V]

/// How many entries there are.
///
/// Also known as `length`, `size`, `count`.
fn len[K, V](map: local Map[K, V]) -> usize

/// Whether there are no entries.
fn is_empty[K, V](map: local Map[K, V]) -> Bool

/// The value of a key, or `None` if the key is not there.
///
/// Also known as `lookup`, `find`.
fn get[K: Ord, V](map: local Map[K, V], key: local K) -> Option[V]

/// The value of a key, or `default` if the key is not there.
///
/// ```ml
/// assert(Map.from_array([("a", 2)]).get_or("b", 0) == 0)
/// ```
///
/// Also known as `get_or_default`, `get_default`, `unwrap_or`.
fn get_or[K: Ord, V](map: local Map[K, V], key: local K, default: V) -> V

/// Whether there is a value for a key.
///
/// Also known as `contains_key`, `has`, `has_key`, `includes`.
fn contains[K: Ord, V](map: local Map[K, V], key: local K) -> Bool

/// The map with `value` for `key`, in place of the one that it had.
///
/// ```ml
/// assert(Map.new().insert("tea", 3).insert("tea", 4).to_array() == [("tea", 4)])
/// ```
///
/// Also known as `set`, `put`, `add`.
fn insert[K: Ord, V](map: local Map[K, V], key: K, value: V) -> Map[K, V]

/// The map with `value` for `key`, or with `combine(old, value)` if the key has a value already. An array
/// that is a value is copied when `combine` adds to it, or not, as with `update`.
///
/// ```ml
/// let mut latest = Map.from_array([("ada", 3)])
/// latest = latest.insert_with("ada", 2, Ord.max).insert_with("bo", 5, Ord.max)
/// assert(latest.to_array() == [("ada", 3), ("bo", 5)])
/// ```
///
/// Also known as `merge_value`, `accumulate`, `upsert`.
fn insert_with[K: Ord, V, E](
  map: local Map[K, V],
  key: K,
  value: V,
  combine: fn(V, V) -> V does E,
) -> Map[K, V] does E

/// The map with what `change` gives for the value of `key`, which is `None` if the key is not there.
/// In `map = map.update(key, fn(old) old.unwrap_or([]).push(item))`, the array grows in place in a
/// native program if nobody else has the map, also if it is a field, as in `state.groups`. In a browser, it is copied each
/// time, and so it is if a closure shares the variable and the function calls others: `group_by` makes groups at once.
///
/// ```ml
/// let counts = Map.from_array([("a", 2)])
/// assert(counts.update("a", fn(old) old.unwrap_or(0) + 1).get("a") == Some(3))
/// ```
///
/// Also known as `upsert`, `modify`, `alter`, `entry`.
fn update[K: Ord, V, E](
  map: local Map[K, V],
  key: K,
  change: fn(Option[V]) -> V does E,
) -> Map[K, V] does E

/// The map without `key`, or the same map if the key is not there.
///
/// Also known as `delete`, `pop`, `erase`, `without`.
fn remove[K: Ord, V](map: local Map[K, V], key: local K) -> Map[K, V]

/// The keys, in their order.
fn keys[K, V](map: local Map[K, V]) -> Array[K]

/// The values, in the order of their keys.
fn values[K, V](map: local Map[K, V]) -> Array[V]

/// The entry with the smallest key. `Ord.min(one, other)` is the smaller one of two maps.
fn min[K: Ord, V: Ord](map: local Map[K, V]) -> Option[(K, V)]

/// The entry with the largest key. `Ord.max(one, other)` is the larger one of two maps.
fn max[K: Ord, V: Ord](map: local Map[K, V]) -> Option[(K, V)]

/// The entries for which `condition` is true.
///
/// ```ml
/// let prices = Map.from_array([("tea", 3), ("bread", 2)])
/// assert(prices.filter(fn((_, price)) price > 2).keys() == ["tea"])
/// ```
fn filter[K, V, E](
  map: local Map[K, V],
  condition: fn((K, V)) -> Bool does E,
) -> Map[K, V] does E

/// The same keys with what `change` gives for their values. `map` gives an array.
///
/// ```ml
/// let groups = ["tea", "bread", "toast"].group_by(fn(word) word.take(1))
/// assert(groups.map_values(fn(words) words.len()).to_array() == [("b", 1), ("t", 2)])
/// ```
///
/// Also known as `map`, `transform_values`.
fn map_values[K, V, B, E](map: local Map[K, V], change: fn(V) -> B does E) -> Map[K, B] does E

/// The entries of both maps. If both have a key, the value of `other` counts.
///
/// Also known as `union`, `extend`, `concat`, `plus`, `put_all`.
fn merge[K: Ord, V](map: Map[K, V], other: Map[K, V]) -> Map[K, V]

/// The entries of both maps, with `combine(mine, theirs)` for a key that both have.
///
/// ```ml
/// let mine = Map.from_array([("a", 1), ("b", 1)])
/// let both = mine.merge_with(Map.from_array([("b", 2)]), fn(one, two) one + two)
/// assert(both.to_array() == [("a", 1), ("b", 3)])
/// ```
///
/// Also known as `union_with`.
fn merge_with[K: Ord, V, E](
  map: Map[K, V],
  other: Map[K, V],
  combine: fn(V, V) -> V does E,
) -> Map[K, V] does E
```

### Functions of `Option`

A value that may be missing.

```ml
let ports = [("web", 80), ("mail", 25)]
let port = ports.find(fn((name, _)) name == "web").map(fn((_, port)) port)
assert(port == Some(80))
assert(port.unwrap_or(8080) == 80)
```

Traits give `Option` more functions, which need no import either:
- `Debug`: `debug_parts`
- `Ord`: `max`, `min`, `clamp`, `try_clamp`

```ml
/// Whether there is a value.
///
/// Also known as `is_present`, `has_value`.
fn is_some[T](option: local Option[T]) -> Bool

/// Whether there is no value.
///
/// Also known as `is_empty`, `is_null`.
fn is_none[T](option: local Option[T]) -> Bool

/// Changes the value, if there is one.
///
/// ```ml
/// assert(Some(2).map(fn(number) number + 1) == Some(3))
/// ```
fn map[A, B, E](option: local Option[A], change: fn(A) -> B does E) -> Option[B] does E

/// What `next` gives for the value, if there is one. For a step that may give nothing itself.
///
/// ```ml
/// assert(Some("7").and_then(fn(text) i32.parse(text).ok()) == Some(7))
/// ```
///
/// Also known as `flat_map`, `bind`, `chain`.
fn and_then[A, B, E](
  option: local Option[A],
  next: fn(A) -> Option[B] does E,
) -> Option[B] does E

/// Keeps the value only if `condition` is true for it.
///
/// ```ml
/// assert(Some("").filter(fn(name) !name.is_empty()) == None)
/// ```
fn filter[T, E](option: local Option[T], condition: fn(T) -> Bool does E) -> Option[T] does E

/// The option inside of an option.
///
/// ```ml
/// assert(["a"].first().map(fn(name) name.chars().get(1)).flatten() == None)
/// ```
fn flatten[T](option: local Option[Option[T]]) -> Option[T]

/// This option, or `other` if this one is `None`.
fn or[T](option: local Option[T], other: Option[T]) -> Option[T]

/// This option, or what `make` gives if this one is `None`.
fn or_else[T, E](option: local Option[T], make: fn() -> Option[T] does E) -> Option[T] does E

/// The value, or `default` if there is none.
///
/// ```ml
/// assert(["a"].get(4).unwrap_or("none") == "none")
/// ```
///
/// Also known as `get_or`, `with_default`, `value_or`.
fn unwrap_or[T](option: local Option[T], default: T) -> T

/// The value, or what `make` gives if there is none.
///
/// Also known as `get_or_else`.
fn unwrap_or_else[T, E](option: local Option[T], make: fn() -> T does E) -> T does E

/// The value as `Ok`, or `error` as `Err` if there is none. A `?` after it passes the error on.
///
/// ```ml
/// assert(["a"].get(4).ok_or("too few") == Err("too few"))
/// ```
///
/// Also known as `to_result`, `ok_or_else`.
fn ok_or[T, X](option: local Option[T], error: X) -> Result[T, X]

/// The value. Panics with `message` if there is none.
///
/// Only for a value that can be missing because of a bug. For a value that input can make missing,
/// `unwrap_or` gives a default, and `ok_or` an error.
///
/// Also known as `unwrap`, `get`.
fn expect[T](option: local Option[T], message: local String) -> T
```

### Functions of `Range`

Ranges, such as `0..10`: the numbers from one to another. A loop over a range makes no array, also
not when the range goes backwards or leaves numbers out.

```ml
let mut countdown: Array[i32] = []
for seconds in (0..=10).reverse().step_by(5) { countdown = countdown.push(seconds) }
assert(countdown == [10, 5, 0])
assert((1..=100).sum() == 5050 && (0u8..200).contains(199) && (3..10).len() == 7)
```

Traits give `Range` more functions, which need no import either:
- `Debug`: `debug_parts`
- `Iter`: `to_array`, `map`, `filter`, `filter_map`, `flat_map`, `fold`, `find`, `find_map`, `any`, `all`, `count`, `sum`, `product`, `min`, `max`

```ml
/// How many numbers there are. Panics if they are more than a `usize` can say.
///
/// ```ml
/// assert((0..10).step_by(4).len() == 3)
/// ```
///
/// Also known as `length`, `size`, `count`.
fn len[T: Step](range: local Range[T]) -> usize

/// Whether there is no number, as in `5..5` and `5..1`.
fn is_empty[T](range: local Range[T]) -> Bool

/// The number that a loop begins with, or `None` if there is none.
fn first[T](range: local Range[T]) -> Option[T]

/// The number that a loop ends with, or `None` if there is none.
///
/// ```ml
/// assert((0..10).last() == Some(9) && (0..10).step_by(4).last() == Some(8))
/// ```
fn last[T](range: local Range[T]) -> Option[T]

/// The number at a position, which counts from 0, or `None` if there are fewer.
///
/// ```ml
/// assert((10..=20).step_by(5).get(2) == Some(20) && (0..3).get(3) == None)
/// ```
///
/// Also known as `at`, `nth`.
fn get[T: Step](range: local Range[T], position: usize) -> Option[T]

/// The same numbers from the last one to the first.
///
/// ```ml
/// assert((0..3).reverse().to_array() == [2, 1, 0])
/// ```
///
/// Also known as `rev`, `reversed`, `backwards`.
fn reverse[T](range: Range[T]) -> Range[T]

/// The first number, and every `count`th one after it. Panics if `count` is 0.
///
/// ```ml
/// assert((0..10).step_by(4).to_array() == [0, 4, 8])
/// assert((0..10).reverse().step_by(4).to_array() == [9, 5, 1])
/// ```
///
/// Also known as `step`, `by`, `every`.
fn step_by[T: Step](range: Range[T], count: usize) -> Range[T]

/// Whether `number` is one of the numbers.
///
/// ```ml
/// assert((1..=6).contains(6))
/// assert(!(0..10).step_by(2).contains(3))
/// ```
fn contains[T: Step](range: local Range[T], number: T) -> Bool
```

### Functions of `Result`

What a call gives that can fail.

```ml
let price = i32.parse("12").map(fn(number) number * 2)
assert(price == Ok(24))
assert(i32.parse("x").unwrap_or(0) == 0)
assert(i32.parse("x").is_err())
```

Traits give `Result` more functions, which need no import either:
- `Debug`: `debug_parts`

```ml
/// Whether there is a value.
///
/// Also known as `is_success`.
fn is_ok[T, X](result: local Result[T, X]) -> Bool

/// Whether there is an error.
///
/// Also known as `is_error`, `is_failure`.
fn is_err[T, X](result: local Result[T, X]) -> Bool

/// Changes the value, if there is one.
///
/// ```ml
/// let price: Result[i32, String] = Ok(3)
/// assert(price.map(fn(number) number * 2) == Ok(6))
/// ```
fn map[A, B, X, E](
  result: local Result[A, X],
  change: fn(A) -> B does E,
) -> Result[B, X] does E

/// Changes the error, if there is one.
///
/// Also known as `map_error`.
fn map_err[T, X, Y, E](
  result: local Result[T, X],
  change: fn(X) -> Y does E,
) -> Result[T, Y] does E

/// What `next` gives for the value, if there is one. For a step that can fail itself.
///
/// Also known as `flat_map`, `bind`, `chain`.
fn and_then[A, B, X, E](
  result: local Result[A, X],
  next: fn(A) -> Result[B, X] does E,
) -> Result[B, X] does E

/// The value, or `default` in place of an error.
///
/// Also known as `get_or`, `with_default`, `value_or`.
fn unwrap_or[T, X](result: local Result[T, X], default: T) -> T

/// The value, or what `make` gives for the error.
///
/// Also known as `get_or_else`.
fn unwrap_or_else[T, X, E](result: local Result[T, X], make: fn(X) -> T does E) -> T does E

/// The value, or `error` in place of the error that is there. `map_err` makes one from the old one.
///
/// ```ml
/// assert(i32.parse("x").ok_or("write a number") == Err("write a number"))
/// ```
///
/// Also known as `or_error`, `with_error`.
fn ok_or[T, X, Y](result: local Result[T, X], error: Y) -> Result[T, Y]

/// The value without the reason why there is none.
///
/// ```ml
/// assert(i32.parse("12").ok() == Some(12))
/// assert(i32.parse("x").ok() == None)
/// ```
///
/// Also known as `to_option`.
fn ok[T, X](result: local Result[T, X]) -> Option[T]

/// The error, or `None` if there is a value.
///
/// Also known as `error`.
fn err[T, X](result: local Result[T, X]) -> Option[X]

/// The value. Panics with `message` and the error if there is none. A `Secret` in the error is shown
/// as `***`.
///
/// Only for what can fail because of a bug. For what input can make fail, `unwrap_or` gives a default,
/// and `?` passes the failure on.
///
/// Also known as `unwrap`, `get`.
fn expect[T, X: Debug](result: local Result[T, X], message: local String) -> T
```

### Functions of `Set`

Different values, for asking whether one of them is there.

```ml
let mut seen = Set.from_array(["tea", "bread", "tea"])
assert(seen.len() == 2)
seen = seen.insert("milk")
assert(seen.contains("milk") && !seen.contains("coffee"))
assert(seen.to_array() == ["bread", "milk", "tea"])
assert(seen.difference(Set.from_array(["tea"])).len() == 2)
```

A set is a `Map` whose keys are its elements, and all that holds for one holds for the other:
everything that goes through a set does it in the order of the elements, `contains` is fast, also in
a large set, unless the order of the elements is written by hand, and `set = set.insert(item)`
changes the set in place if only this variable has it. `SortedSet` of `std/core/sorted_set` always
has its elements in their order, for programs that take the first or the last one again and again.

A set has also what `Iter` gives. `map` gives an array, so nothing is lost if two results are equal.

Traits give `Set` more functions, which need no import either:
- `Debug`: `debug_parts`
- `Ord`: `max`, `min`, `clamp`, `try_clamp`
- `Iter`: `to_array`, `map`, `filter`, `filter_map`, `flat_map`, `fold`, `find`, `find_map`, `any`, `all`, `count`, `sum`, `product`, `min`, `max`

```ml
/// A set without elements.
///
/// Also known as `empty`.
fn new[T]() -> Set[T]

/// The set of these elements. Of several equal ones, the first one stays.
///
/// Also known as `from`, `from_list`, `of`.
fn from_array[T: Ord](items: local Array[T]) -> Set[T]

/// How many elements there are.
///
/// Also known as `length`, `size`, `count`.
fn len[T](set: local Set[T]) -> usize

/// Whether there are no elements.
fn is_empty[T](set: local Set[T]) -> Bool

/// Whether `item` is in the set.
///
/// Also known as `has`, `includes`.
fn contains[T: Ord](set: local Set[T], item: local T) -> Bool

/// The set with `item`. If it is there already, the set is the same.
///
/// Also known as `add`, `push`, `put`.
fn insert[T: Ord](set: local Set[T], item: T) -> Set[T]

/// The set without `item`, or the same set if the item is not there.
///
/// Also known as `delete`, `discard`, `erase`.
fn remove[T: Ord](set: local Set[T], item: local T) -> Set[T]

/// The elements, in their order.
///
/// Also known as `values`, `to_list`.
fn to_array[T](set: local Set[T]) -> Array[T]

/// The smallest element. `Ord.min(one, other)` is the smaller one of two sets.
fn min[T: Ord](set: local Set[T]) -> Option[T]

/// The largest element. `Ord.max(one, other)` is the larger one of two sets.
fn max[T: Ord](set: local Set[T]) -> Option[T]

/// The elements for which `condition` is true.
fn filter[T, E](set: local Set[T], condition: fn(T) -> Bool does E) -> Set[T] does E

/// The elements that are in one of the sets or in both.
///
/// Also known as `merge`, `plus`, `add`, `extend`, `bit_or`.
fn union[T: Ord](set: Set[T], other: Set[T]) -> Set[T]

/// The elements that are in both sets.
///
/// Also known as `intersect`, `bit_and`.
fn intersection[T: Ord](set: local Set[T], other: local Set[T]) -> Set[T]

/// The elements that are not in `other`.
///
/// Also known as `minus`, `sub`, `subtract`, `except`.
fn difference[T: Ord](set: Set[T], other: local Set[T]) -> Set[T]

/// Whether all elements are in `other` too.
///
/// Also known as `is_subset_of`.
fn is_subset[T: Ord](set: local Set[T], other: local Set[T]) -> Bool

/// Whether no element is in both sets.
fn is_disjoint[T: Ord](set: local Set[T], other: local Set[T]) -> Bool
```

### Functions of `String`

Text: taking it apart, putting it together, and looking for something in it.

```ml
let line = "  Ada Lovelace, 1815 "
let (name, year) = line.trim().split_once(", ").unwrap_or(("", ""))
assert(name.to_upper() == "ADA LOVELACE")
assert(i32.parse(year) == Ok(1815))
assert(name.words() == ["Ada", "Lovelace"])
```

A text is a row of `Char`, which are the characters that Unicode counts. That is not always what
people see as one: `é` can be one `Char`, or an `e` and an accent after it, and a flag is two. So
there is no `len`: `char_len` counts the characters of Unicode, as `take`, `skip`, `pad_start`, and
`pad_end` do, and `byte_len` the bytes in UTF-8. Two texts are equal if they have the same
characters, so the two forms of `é` are not.

A text has no `text[position]`: `split_once`, `strip_prefix`, and `std/text/regex` give the pieces, and
`chars` gives an array for what needs positions. Each function takes a time that fits the length of
its texts, and `text = "${text}${more}"` in a loop only that of what comes after.

Traits give `String` more functions, which need no import either:
- `Debug`: `debug_parts`
- `Ord`: `max`, `min`, `clamp`, `try_clamp`

```ml
/// The text with these characters.
fn from_chars(characters: local Array[Char]) -> String

/// The text that the bytes are in UTF-8, or `None` if they are not UTF-8. `from_bytes_lossy` reads those that are
/// broken as well, and `std/text/encodings` those of old programs.
///
/// Also known as `from_utf8`, `decode`.
fn from_bytes(bytes: local Array[u8]) -> Option[String]

/// The text that the bytes are in UTF-8, with `U+FFFD` for each group of them that is no character, as the web does
/// it. It is for people to read: two different rows of bytes can give the same text.
///
/// ```ml
/// assert(String.from_bytes_lossy([116, 101, 255, 97]) == "te\u{fffd}a")
/// ```
///
/// Also known as `from_utf8_lossy`, `decode_lossy`.
fn from_bytes_lossy(bytes: Array[u8]) -> String

/// The characters.
///
/// ```ml
/// assert("déjà".chars() == ['d', 'é', 'j', 'à'])
/// ```
///
/// Also known as `characters`, `to_array`, `to_list`.
fn chars(text: local String) -> Array[Char]

/// The bytes in UTF-8.
///
/// Also known as `bytes`, `as_bytes`, `encode`.
fn to_bytes(text: local String) -> Array[u8]

/// How many bytes the text has in UTF-8. For the number of characters there is `char_len`.
///
/// ```ml
/// assert("déjà".byte_len() == 6)
/// assert("déjà".char_len() == 4)
/// ```
///
/// Also known as `len`, `length`, `size`, `byte_length`, `byte_count`.
fn byte_len(text: local String) -> usize

/// How many characters the text has. It counts them each time.
///
/// Also known as `len`, `length`, `size`, `char_count`.
fn char_len(text: local String) -> usize

/// Whether the text has no characters.
fn is_empty(text: local String) -> Bool

/// Whether the text has nothing but white space, or nothing at all.
///
/// ```ml
/// assert(" \n".is_blank())
/// ```
///
/// Also known as `is_whitespace`, `is_space`.
fn is_blank(text: local String) -> Bool

/// Whether `part` is somewhere in the text. An empty part is.
///
/// Also known as `includes`, `has`.
fn contains(text: local String, part: local String) -> Bool

/// Whether the text begins with `start`.
///
/// Also known as `has_prefix`.
fn starts_with(text: local String, start: local String) -> Bool

/// Whether the text ends with `end`.
///
/// Also known as `has_suffix`.
fn ends_with(text: local String, end: local String) -> Bool

/// The text after `start`, or `None` if it does not begin with it.
///
/// ```ml
/// assert("v1.2".strip_prefix("v") == Some("1.2"))
/// assert("1.2".strip_prefix("v") == None)
/// ```
///
/// Also known as `remove_prefix`, `trim_prefix`.
fn strip_prefix(text: local String, start: local String) -> Option[String]

/// The text before `end`, or `None` if it does not end with it.
///
/// Also known as `remove_suffix`, `trim_suffix`.
fn strip_suffix(text: local String, end: local String) -> Option[String]

/// The pieces between the separators, also empty ones. Panics if the separator is empty: `chars`
/// gives the characters.
///
/// ```ml
/// assert("a, b,,c".split(",") == ["a", " b", "", "c"])
/// ```
///
/// Also known as `explode`.
fn split(text: local String, separator: local String) -> Array[String]

/// What is before the first separator and what is after it, or `None` if there is none. Panics if the
/// separator is empty.
///
/// ```ml
/// assert("name=Ada=1".split_once("=") == Some(("name", "Ada=1")))
/// assert("name".split_once("=") == None)
/// ```
///
/// Also known as `cut`, `partition`, `split_first`.
fn split_once(text: local String, separator: local String) -> Option[(String, String)]

/// What is before the last separator and what is after it, or `None` if there is none. Panics if the
/// separator is empty.
///
/// ```ml
/// assert("photo.old.png".split_last(".") == Some(("photo.old", "png")))
/// ```
///
/// Also known as `rsplit_once`, `rpartition`, `rsplit`.
fn split_last(text: local String, separator: local String) -> Option[(String, String)]

/// The lines, without the `\n` or `\r\n` at their ends.
///
/// ```ml
/// assert("one\ntwo\n".lines() == ["one", "two"])
/// ```
///
/// Also known as `split_lines`, `splitlines`.
fn lines(text: local String) -> Array[String]

/// What is between white space, however much of it there is.
///
/// ```ml
/// assert("  to be\n or  not ".words() == ["to", "be", "or", "not"])
/// ```
///
/// Also known as `split_whitespace`, `fields`, `tokenize`.
fn words(text: local String) -> Array[String]

/// The text without white space at both ends. White space is what Unicode calls so: spaces of all
/// kinds, tabs, and line ends.
///
/// ```ml
/// assert("  tea \n".trim() == "tea")
/// ```
///
/// Also known as `strip`, `chomp`.
fn trim(text: local String) -> String

/// The text without white space at its start.
///
/// Also known as `trim_left`, `lstrip`.
fn trim_start(text: local String) -> String

/// The text without white space at its end.
///
/// Also known as `trim_right`, `rstrip`.
fn trim_end(text: local String) -> String

/// The first `count` characters, or the whole text if it has fewer. A substring from the middle is
/// `text.skip(from).take(count)`.
///
/// ```ml
/// assert("Asterion".take(3) == "Ast")
/// ```
///
/// Also known as `left`, `truncate`.
fn take(text: local String, count: usize) -> String

/// The text without its first `count` characters, or an empty one if it has fewer.
///
/// Also known as `drop`.
fn skip(text: local String, count: usize) -> String

/// The text with `new` in place of each `part`, from the left. Panics if `part` is empty.
///
/// ```ml
/// assert("1.000.000".replace(".", " ") == "1 000 000")
/// ```
///
/// Also known as `replace_all`, `gsub`.
fn replace(text: local String, part: local String, new: local String) -> String

/// The text `count` times, one after the other.
///
/// Also known as `times`, `mul`.
fn repeat(text: local String, count: usize) -> String

/// The text with `fill` before it, so that it has at least `count` characters.
///
/// ```ml
/// assert("7".pad_start(3, fill: '0') == "007")
/// ```
///
/// Also known as `pad_left`, `rjust`, `zfill`.
fn pad_start(text: local String, count: usize, fill: Char = ' ') -> String

/// The text with `fill` after it, so that it has at least `count` characters. It lines up in a
/// terminal only if each character is as wide as a letter.
///
/// ```ml
/// assert("tea".pad_end(6, fill: '.') == "tea...")
/// ```
///
/// Also known as `pad_right`, `ljust`.
fn pad_end(text: local String, count: usize, fill: Char = ' ') -> String

/// The text in capital letters, by the rules of Unicode that do not depend on a language. It can get
/// longer: `ß` becomes `SS`.
///
/// Also known as `to_uppercase`, `to_upper_case`, `uppercase`, `upper`, `upcase`.
fn to_upper(text: local String) -> String

/// The text in small letters, by the rules of Unicode that do not depend on a language.
///
/// Also known as `to_lowercase`, `to_lower_case`, `lowercase`, `lower`, `downcase`.
fn to_lower(text: local String) -> String
```

### More

- `Array[T]`, a built-in type. Values in a row, whose places are counted from zero.
- `Bool`, a built-in type. `true` or `false`.
- `Never`, a built-in type. What a function gives that never ends normally, such as `panic`.
- `Unit`, a built-in type. What a function gives that has nothing to say: `()`.
- `Char`, a built-in type. A character of Unicode.
- `f32`, a built-in type. A number with a fraction, in 32 bits. It has the functions of `Float` and of `Numeric`.
- `f64`, a built-in type. A number with a fraction, in 64 bits. It has the functions of `Float` and of `Numeric`.
- `i8`, a built-in type. A whole number from -128 to 127. It has the functions of `Integer` and of `Numeric`.
- `i16`, a built-in type. A whole number from -32768 to 32767. It has the functions of `Integer` and of `Numeric`.
- `i32`, a built-in type. A whole number from -2147483648 to 2147483647. It has the functions of `Integer` and of `Numeric`.
- `i64`, a built-in type. A whole number from -2^63 to 2^63 - 1. It has the functions of `Integer` and of `Numeric`.
- `u8`, a built-in type. A whole number from 0 to 255. It has the functions of `Integer` and of `Numeric`.
- `u16`, a built-in type. A whole number from 0 to 65535. It has the functions of `Integer` and of `Numeric`.
- `u32`, a built-in type. A whole number from 0 to 4294967295. It has the functions of `Integer` and of `Numeric`.
- `u64`, a built-in type. A whole number from 0 to 2^64 - 1. It has the functions of `Integer` and of `Numeric`.
- `usize`, a built-in type. A whole number for a length or a position, from 0 to 2^53 - 1. It has the functions of `Integer` and of `Numeric`.
- `Map[K, V]`, an opaque type. Values by their keys. Also known as `HashMap`, `Dict`, `Dictionary`, `Hash`, `Object`. Traits: `Eq`, `Ord`, `Iter`, `Debug`, `FromReply`, `Encode`, `Decode`, `Shaped`, `Arbitrary`.
- `Range[T]`, an opaque type. The values from one to another, or every so many of them. `a..b` is from `a` up to, but not including, `b`, and `a..=b` is with `b`. Neither has a value if `b` is smaller than `a`; `(1..5).reverse()` goes down. Also known as `Interval`. Traits: `Eq`, `Iter`, `Debug`, `Choosable`.
- `Set[T]`, an opaque type. Values of which no two are equal. Also known as `HashSet`. Traits: `Eq`, `Ord`, `Iter`, `Debug`, `Encode`, `Decode`, `Shaped`, `Arbitrary`.
- `String`, a built-in type. A text: a row of `Char`.
- `ExitCode`, an opaque type. The code a program ends with, from 0 to 255. `main` may return it. Traits: `Eq`, `Debug`, `ToExitCode`.

```ml
/// Types whose values can be equal. `==` and `!=` call it.
///
/// Also known as `Equatable`, `PartialEq`.
pub trait Eq {
  fn eq(local self, other: local Self) -> Bool
}

/// Types whose values have an order. `<`, `<=`, `>`, and `>=` call it. Only `compare` has to be
/// written for a type, and `deriving (Ord)` does that. A `Map` or a `Set` finds keys whose `compare`
/// is written by hand in the time of a `SortedMap`, and all others faster.
///
/// Also known as `Comparable`, `PartialOrd`.
pub trait Ord: Eq {
  fn compare(local self, other: local Self) -> Ordering

  /// The larger one of the two, or `other` if they are equal.
  ///
  /// ```ml
  /// assert(3.max(4) == 4)
  /// ```
  fn max(self, other: Self) -> Self

  /// The smaller one of the two, or `other` if they are equal.
  fn min(self, other: Self) -> Self

  /// The value itself if it is between `low` and `high`, and otherwise the one that it is beyond.
  /// Panics if `low` is larger than `high`; `try_clamp` gives `None` instead.
  /// also: limit, coerce_in
  ///
  /// ```ml
  /// assert(12.clamp(0, 10) == 10)
  /// ```
  fn clamp(self, low: Self, high: Self) -> Self

  /// `clamp`, or `None` if `low` is larger than `high`.
  fn try_clamp(self, low: Self, high: Self) -> Option[Self]
}

/// How two values compare.
pub type Ordering =
  | Less
  | Equal
  | Greater
  deriving (Eq, Ord, Debug)
// Traits: Eq, Ord, Debug

/// Types for numbers with fractions. Angles are in radians: `degrees * F.pi() / 180.0`.
///
/// Also known as `FloatingPoint`, `Double`, `Real`.
pub trait Float: Numeric + Neg {
  /// The type for whole numbers with as many bits.
  type Bits

  /// The nearest number to `number`. A `0.5` in generic code calls it.
  fn from_f64(number: f64) -> Self

  /// The number above all others. A result that is too large is infinite.
  /// also: INFINITY, inf
  fn infinity() -> Self

  /// Not a number: the result of what has none, such as the square root of `-1.0`.
  /// also: NAN
  fn nan() -> Self

  /// The circumference of a circle divided by its diameter, 3.141592653589793.
  /// also: PI
  fn pi() -> Self

  /// Whether it is `NaN`.
  fn is_nan(self) -> Bool

  /// Whether it is finite, which is neither infinite nor `NaN`.
  fn is_finite(self) -> Bool

  /// The bits as IEEE 754 has them: the sign, the exponent, and the fraction.
  fn to_bits(self) -> Self.Bits

  /// The number with these bits.
  fn from_bits(bits: Self.Bits) -> Self

  /// The number without its sign.
  fn abs(self) -> Self

  /// The largest whole number that is not above it.
  fn floor(self) -> Self

  /// The smallest whole number that is not below it.
  /// also: ceiling
  fn ceil(self) -> Self

  /// The number without its fraction.
  /// also: truncate
  fn trunc(self) -> Self

  /// The number as text with exactly `places` digits after the `.`. It rounds the digits that
  /// `"${number}"` shows, and in the middle between two, it takes the one that is further from 0:
  /// `1.005` with two places is `1.01`. `NaN` and the infinite numbers have no digits and stay as
  /// they are.
  /// also: toFixed, format
  ///
  /// ```ml
  /// assert(2.5.to_fixed(2) == "2.50")
  /// assert((2.0 / 3.0).to_fixed(1) == "0.7")
  /// ```
  fn to_fixed(self, places: usize) -> String

  /// The square root. A number below 0 gives `NaN`.
  /// also: square_root
  fn sqrt(self) -> Self

  /// The number raised to `exponent`.
  fn pow(self, exponent: Self) -> Self

  /// `e` raised to the number.
  fn exp(self) -> Self

  /// The natural logarithm.
  /// also: log
  fn ln(self) -> Self

  /// The logarithm to the base 2.
  fn log2(self) -> Self

  /// The logarithm to the base 10.
  fn log10(self) -> Self

  /// The length of the longest side of a triangle with a right angle, whose other sides are the two
  /// numbers. No step on the way is too large.
  fn hypot(self, other: Self) -> Self

  /// The sine.
  fn sin(self) -> Self

  /// The cosine.
  fn cos(self) -> Self

  /// The tangent.
  fn tan(self) -> Self

  /// The angle with this sine, from `-pi / 2` to `pi / 2`.
  /// also: arcsin
  fn asin(self) -> Self

  /// The angle with this cosine, from 0 to `pi`.
  /// also: arccos
  fn acos(self) -> Self

  /// The angle with this tangent, from `-pi / 2` to `pi / 2`.
  /// also: arctan
  fn atan(self) -> Self

  /// The direction of the point `(x, y)`, called on `y`: the angle from the x axis, from `-pi` to
  /// `pi`.
  fn atan2(self, x: Self) -> Self

  /// The nearest whole number, or the nearest one with at most `places` digits after the `.`, as
  /// `to_fixed` finds it. In the middle between two, it is the one that is further from 0.
  ///
  /// ```ml
  /// assert(2.5.round() == 3.0 && (-2.5).round() == -3.0)
  /// assert(1.005.round(places: 2) == 1.01)
  /// ```
  fn round(self, places: usize = 0) -> Self

  /// Reads a number such as `12`, `-1.5`, or `2.5e-3`. Nothing else can be in the text, not even
  /// spaces. The result is the nearest number of the type.
  /// also: from_string, from_str, value_of
  ///
  /// ```ml
  /// assert(f64.parse("2.5e-3") == Ok(0.0025))
  /// assert(f64.parse("1e999") == Err(OutOfRange) && f64.parse("1,5") == Err(NotANumber))
  /// ```
  fn parse(text: local String) -> Self does Fail[NumberError]
}

/// Types for whole numbers.
///
/// Also known as `Int`, `BinaryInteger`.
pub trait Integer: Numeric + Step {
  /// The number without its sign. Panics for the smallest number of a type with a sign, because the
  /// type has no such number above 0.
  /// also: absolute, magnitude
  fn abs(self) -> Self

  /// 1 for a number above 0, 0 for 0, and `-1` for one below 0.
  /// also: sign, sgn
  fn signum(self) -> Self

  /// The number raised to `exponent`. Panics if a result does not fit; `try_pow` gives `None`
  /// instead.
  ///
  /// ```ml
  /// assert(2.pow(10) == 1024)
  /// ```
  fn pow(self, exponent: u32) -> Self

  /// The sum, or `None` if it does not fit.
  /// also: checked_add
  fn try_add(self, other: Self) -> Option[Self]

  /// The difference, or `None` if it does not fit.
  /// also: checked_sub
  fn try_sub(self, other: Self) -> Option[Self]

  /// The product, or `None` if it does not fit.
  /// also: checked_mul
  fn try_mul(self, other: Self) -> Option[Self]

  /// The quotient, or `None` if `other` is 0, or if the result does not fit.
  /// also: checked_div
  fn try_div(self, other: Self) -> Option[Self]

  /// The remainder, or `None` if `other` is 0.
  /// also: checked_rem
  fn try_rem(self, other: Self) -> Option[Self]

  /// The number raised to `exponent`, or `None` if a result does not fit.
  /// also: checked_pow
  fn try_pow(self, exponent: u32) -> Option[Self]

  /// The sum, or the end of the type that it is beyond.
  fn saturating_add(self, other: Self) -> Self

  /// The difference, or the end of the type that it is beyond.
  fn saturating_sub(self, other: Self) -> Self

  /// The product, or the end of the type that it is beyond.
  fn saturating_mul(self, other: Self) -> Self

  /// The sum without the bits that do not fit the type.
  fn wrapping_add(self, other: Self) -> Self

  /// The difference without the bits that do not fit the type.
  fn wrapping_sub(self, other: Self) -> Self

  /// The product without the bits that do not fit the type.
  fn wrapping_mul(self, other: Self) -> Self

  /// The bits that both numbers have.
  fn bit_and(self, other: Self) -> Self

  /// The bits that at least one of the numbers has.
  fn bit_or(self, other: Self) -> Self

  /// The bits that only one of the numbers has.
  fn bit_xor(self, other: Self) -> Self

  /// The bits that the number does not have.
  fn bit_not(self) -> Self

  /// The bits moved `count` places to the left. Those that leave the type are lost. Panics if `count`
  /// is the width of the type or more, such as 32 for `i32`; `try_shift_left` gives `None` instead.
  /// also: shl
  fn shift_left(self, count: usize) -> Self

  /// The bits moved `count` places to the right. The sign stays. Panics if `count` is the width of the
  /// type or more, such as 32 for `i32`; `try_shift_right` gives `None` instead.
  /// also: shr
  fn shift_right(self, count: usize) -> Self

  /// `shift_left`, or `None` if `count` is the width of the type or more.
  fn try_shift_left(self, count: usize) -> Option[Self]

  /// `shift_right`, or `None` if `count` is the width of the type or more.
  fn try_shift_right(self, count: usize) -> Option[Self]

  /// How many bits are 1. A number below 0 has those of two's complement.
  /// also: popcount, bit_count
  fn count_ones(self) -> usize

  /// How many bits are 0 before the first 1. All of them are for 0: 32 for `i32`, 53 for `usize`.
  /// also: clz
  fn leading_zeros(self) -> usize

  /// How many bits are 0 after the last 1.
  /// also: ctz
  fn trailing_zeros(self) -> usize

  /// The number in the digits of another base, from 2 to 36, with small letters: 255 is `ff` with
  /// the base 16, and -255 is `-ff`. Panics for another base.
  /// also: to_hex, to_string_radix, to_binary
  ///
  /// ```ml
  /// assert(255.to_base(16) == "ff" && (-255).to_base(16) == "-ff")
  /// ```
  fn to_base(self, base: u32) -> String

  /// Reads a whole number such as `12` or `-12`. Nothing else can be in the text, not even spaces.
  /// also: from_string, from_str, value_of
  ///
  /// ```ml
  /// assert(["1", "-2"].map(i32.parse) == Ok([1, -2]))
  /// assert(u8.parse("256") == Err(OutOfRange) && u8.parse("1 ") == Err(NotANumber))
  /// ```
  fn parse(text: local String) -> Self does Fail[NumberError]

  /// Reads a whole number in another base, from 2 to 36, whose digits after 9 are small or capital
  /// letters. Nothing else can be in the text but a `-` before them. Panics for another base.
  /// also: from_str_radix, parse_hex, from_hex
  ///
  /// ```ml
  /// assert(i32.parse_base("-FF", 16) == Ok(-255))
  /// ```
  fn parse_base(text: local String, base: u32) -> Self does Fail[NumberError]
}

/// Types that `for` can go through. Only `start` and `next` have to be written for a type. All other
/// functions need nothing else, and each goes through the elements in their order.
pub trait Iter {
  type Item
  type State

  /// Where a loop begins. The state cannot be the value itself, which is `local`, but what is in
  /// it, as the rest of a list.
  fn start(local self) -> Self.State

  /// The next element and the state after it, or `None` at the end.
  fn next(local self, state: Self.State) -> Option[(Self.Item, Self.State)]

  /// An array of the elements.
  /// also: entries, items, pairs, to_vec, to_list
  ///
  /// ```ml
  /// assert((0..3).to_array() == [0, 1, 2])
  /// ```
  fn to_array(local self) -> Array[Self.Item]

  /// An array of what `change` gives for each element.
  /// also: select, collect
  ///
  /// ```ml
  /// assert([1, 2, 3].map(fn(number) number * 2) == [2, 4, 6])
  /// ```
  fn map[B, E](local self, change: fn(Self.Item) -> B does E) -> Array[B] does E

  /// An array of the elements for which `condition` is true.
  /// also: where, retain
  ///
  /// ```ml
  /// assert([1, 2, 3, 4].filter(fn(number) number % 2 == 0) == [2, 4])
  /// ```
  fn filter[E](local self, condition: fn(Self.Item) -> Bool does E) -> Array[Self.Item] does E

  /// An array of the values that `change` gives as `Some`.
  /// also: compact_map, map_not_null
  ///
  /// ```ml
  /// assert(["1", "x", "3"].filter_map(fn(text) i32.parse(text).ok()) == [1, 3])
  /// ```
  fn filter_map[B, E](local self, change: fn(Self.Item) -> Option[B] does E) -> Array[B] does E

  /// Changes each element into an array, and joins the results in order.
  /// also: concat_map
  ///
  /// ```ml
  /// assert(["a b", "c"].flat_map(fn(line) line.split(" ")) == ["a", "b", "c"])
  /// ```
  fn flat_map[B, E](local self, change: fn(Self.Item) -> Array[B] does E) -> Array[B] does E

  /// Combines all elements into one value. It begins with `start`, and adds one element at a time.
  /// A closure that is written in the call adds to an array without copying it, as in
  /// `fold([], fn(all: Array[i32], item) all.push(item))`. This holds for a map, a set, text, and an
  /// array in a field of a record or a part of a tuple as well. A closure in a variable, or the name of a function, copies the
  /// array for each element.
  /// also: reduce, foldl, inject, aggregate
  ///
  /// ```ml
  /// assert([1, 2, 3].fold(10, fn(sum, number) sum + number) == 16)
  /// ```
  fn fold[R, E](local self, start: R, combine: fn(R, Self.Item) -> R does E) -> R does E

  /// The first element for which `condition` is true, or `None` if none fits.
  /// also: detect
  ///
  /// ```ml
  /// assert([3, 8, 9].find(fn(number) number > 5) == Some(8))
  /// ```
  fn find[E](local self, condition: fn(Self.Item) -> Bool does E) -> Option[Self.Item] does E

  /// The first value that `change` gives as `Some`, or `None`.
  ///
  /// ```ml
  /// assert(["x", "3"].find_map(fn(text) i32.parse(text).ok()) == Some(3))
  /// ```
  fn find_map[B, E](local self, change: fn(Self.Item) -> Option[B] does E) -> Option[B] does E

  /// Whether `condition` is true for at least one element.
  /// also: some, exists
  ///
  /// ```ml
  /// fn is_prime(number: i32) -> Bool {
  ///   number > 1 && !(2..number).any(fn(divisor) number % divisor == 0)
  /// }
  /// ```
  fn any[E](local self, condition: fn(Self.Item) -> Bool does E) -> Bool does E

  /// Whether `condition` is true for every element.
  /// also: every
  fn all[E](local self, condition: fn(Self.Item) -> Bool does E) -> Bool does E

  /// How many elements make `condition` true.
  fn count[E](local self, condition: fn(Self.Item) -> Bool does E) -> usize does E

  /// The sum of the elements, which is 0 if there are none. Panics if it does not fit.
  /// also: total
  ///
  /// ```ml
  /// assert([1, 2, 3].sum() == 6)
  /// assert((1..=100).sum() == 5050)
  /// ```
  fn sum[Self.Item: Zero](local self) -> Self.Item

  /// The product of the elements, which is 1 if there are none. Panics if it does not fit.
  ///
  /// ```ml
  /// assert((1..=5).product() == 120)
  /// ```
  fn product[Self.Item: One](local self) -> Self.Item

  /// The smallest element, or `None` if there are none. The first one of several that are equal.
  /// also: minimum
  ///
  /// ```ml
  /// assert([3, 1, 2].min() == Some(1))
  /// ```
  fn min[Self.Item: Ord](local self) -> Option[Self.Item]

  /// The largest element, or `None` if there are none. The first one of several that are equal.
  /// also: maximum
  ///
  /// ```ml
  /// assert(["b", "c", "a"].max() == Some("c"))
  /// ```
  fn max[Self.Item: Ord](local self) -> Option[Self.Item]
}

/// Why a text could not be read as a number.
///
/// Also known as `ParseError`, `ParseIntError`, `NumberFormatException`.
pub type NumberError =
  /// The text is not a number.
  | NotANumber
  /// The type of the number is too small for it.
  | OutOfRange
  deriving (Eq, Debug)
// Traits: Eq, Display, Debug, CanRetry

/// Types of numbers: those of `Integer` and of `Float`, and no others.
///
/// Also known as `Num`, `Number`.
pub trait Numeric: Ord + Zero + One + Sub + Mul + Div + Rem + Display + Debug {
  /// The smallest number of the type, such as -2147483648 for `i32` and 0 for `u32`. That of `f64` is
  /// the finite number that is furthest below 0, -1.7976931348623157e308.
  /// also: MIN, MIN_VALUE, min_value
  fn smallest() -> Self

  /// The largest number of the type, such as 2147483647 for `i32`. That of `f64` is the finite one,
  /// 1.7976931348623157e308.
  /// also: MAX, MAX_VALUE, max_value
  fn largest() -> Self

  /// The remainder of a division, with the sign of `divisor`, for what goes around in a circle. That
  /// of `%` has the sign of the number itself. Panics as `%` does.
  /// also: mod, floorMod, rem_euclid, positiveModulo
  ///
  /// ```ml
  /// assert((-1).modulo(7) == 6 && -1 % 7 == -1)
  /// assert((-90.0).modulo(360.0) == 270.0)
  /// ```
  fn modulo(self, divisor: Self) -> Self

  /// The number of the type that is equal to `number`, or the nearest one of a type with fractions.
  /// Panics if it does not fit. A `2` in generic code calls it.
  fn from_u64(number: u64) -> Self

  /// The same number as an `i8`, without its fraction. Panics if it does not fit; `try_to_i8` gives
  /// `None` instead.
  fn to_i8(self) -> i8

  /// The same number as an `i8`, without its fraction, or `None` if it does not fit.
  fn try_to_i8(self) -> Option[i8]

  /// The same number as an `i16`, without its fraction. Panics if it does not fit; `try_to_i16` gives
  /// `None` instead.
  fn to_i16(self) -> i16

  /// The same number as an `i16`, without its fraction, or `None` if it does not fit.
  fn try_to_i16(self) -> Option[i16]

  /// The same number as an `i32`, without its fraction. Panics if it does not fit; `try_to_i32` gives
  /// `None` instead.
  fn to_i32(self) -> i32

  /// The same number as an `i32`, without its fraction, or `None` if it does not fit.
  fn try_to_i32(self) -> Option[i32]

  /// The same number as an `i64`, without its fraction. Panics if it does not fit; `try_to_i64` gives
  /// `None` instead.
  fn to_i64(self) -> i64

  /// The same number as an `i64`, without its fraction, or `None` if it does not fit.
  fn try_to_i64(self) -> Option[i64]

  /// The same number as a `u8`, without its fraction. Panics if it does not fit; `try_to_u8` gives
  /// `None` instead.
  fn to_u8(self) -> u8

  /// The same number as a `u8`, without its fraction, or `None` if it does not fit.
  fn try_to_u8(self) -> Option[u8]

  /// The same number as a `u16`, without its fraction. Panics if it does not fit; `try_to_u16` gives
  /// `None` instead.
  fn to_u16(self) -> u16

  /// The same number as a `u16`, without its fraction, or `None` if it does not fit.
  fn try_to_u16(self) -> Option[u16]

  /// The same number as a `u32`, without its fraction. Panics if it does not fit; `try_to_u32` gives
  /// `None` instead.
  fn to_u32(self) -> u32

  /// The same number as a `u32`, without its fraction, or `None` if it does not fit.
  fn try_to_u32(self) -> Option[u32]

  /// The same number as a `u64`, without its fraction. Panics if it does not fit; `try_to_u64` gives
  /// `None` instead.
  fn to_u64(self) -> u64

  /// The same number as a `u64`, without its fraction, or `None` if it does not fit.
  fn try_to_u64(self) -> Option[u64]

  /// The same number as a `usize`, without its fraction. Panics if it does not fit; `try_to_usize` gives
  /// `None` instead.
  fn to_usize(self) -> usize

  /// The same number as a `usize`, without its fraction, or `None` if it does not fit.
  fn try_to_usize(self) -> Option[usize]

  /// The nearest `f32`. A number beyond the largest one becomes infinity.
  fn to_f32(self) -> f32

  /// The nearest `f64`. Each whole number up to 2^53 has an equal one.
  /// also: to_float, to_double
  fn to_f64(self) -> f64
}

/// Types whose values can be added. `+` calls it.
pub trait Add {
  fn add(self, other: Self) -> Self
}

/// Types whose values can be divided. `/` calls it.
pub trait Div {
  fn div(self, other: Self) -> Self
}

/// Types whose values can be multiplied. `*` calls it.
pub trait Mul {
  fn mul(self, other: Self) -> Self
}

/// Types whose values can be negated. `-` in front of a value calls it.
pub trait Neg {
  fn neg(self) -> Self
}

/// Types with a value that changes nothing when it is multiplied: 1 for numbers. It is the `product`
/// of no elements.
pub trait One: Mul {
  fn one() -> Self
}

/// Types whose values can be divided with a remainder. `%` calls it, and returns the remainder.
pub trait Rem {
  fn rem(self, other: Self) -> Self
}

/// Types whose values can be subtracted. `-` calls it.
pub trait Sub {
  fn sub(self, other: Self) -> Self
}

/// Types with a value that changes nothing when it is added: 0 for numbers. It is the `sum` of no
/// elements.
pub trait Zero: Add {
  fn zero() -> Self
}

/// A value that may be missing. `None` comes before every `Some`.
///
/// Also known as `Optional`, `Maybe`, `Nullable`.
pub type Option[T] =
  /// also: Just
  | Some(T)
  /// also: Nothing, Null, Nil
  | None
  deriving (Eq)
// Traits: Eq, Ord, Debug, FromColumn, ToSql, FromRow, FromReply, Encode, Decode, Shaped, Arguments, Arbitrary, ToHtml

/// Types whose values come one after the other, as whole numbers do, so that a range can go through
/// them. `Integer` requires it.
///
/// Also known as `Enum`, `Strideable`.
pub trait Step: Ord {
  /// How many values of the type are smaller.
  fn place_of_number(self) -> u64

  /// The value that this many values of the type are smaller than.
  fn number_at(place: u64) -> Self
}

/// The value of a call that can fail, or why it failed. `?` after it gives the value, and passes the
/// failure on.
///
/// Also known as `Either`.
pub type Result[T, E] =
  /// also: Success
  | Ok(T)
  /// also: Error, Failure
  | Err(E)
  deriving (Eq, Debug)
// Traits: Eq, Debug, Arbitrary

/// Types whose values can be written as text for people. `"${value}"` calls it.
///
/// Also known as `Show`, `ToString`.
pub trait Display {
  fn display(local self) -> String
}

/// Types whose values can be written as text for developers. It looks like the code that creates
/// the value.
pub trait Debug {
  fn debug(local self) -> String

  /// The same value as data, for the JSON of a log (`std/observe/log`).
  fn debug_parts(local self) -> debug.DebugParts
}

/// Functions with this effect can fail. A call of one gives a `Result`, and `?` after the call passes
/// the failure on.
pub effect Fail[E] {
  /// Ends the block with a failure, which `?`, `match`, or `attempt` of a caller gets.
  ///
  /// also: throw, fail
  fn raise(err: E) -> Never
}

/// In `[E: NoFail]`, the effects that `E` stands for cannot fail.
pub trait NoFail {}
```

```ml
/// The exit code with this number, which is from 0 to 255. Panics for another number.
fn exit_code(code: i32) -> ExitCode

/// The number of an exit code, from 0 to 255.
fn exit_number(code: local ExitCode) -> i32

/// Runs a block of several calls that can fail, and gives one `Result` for all of them. The first
/// failure ends the block.
///
/// ```ml
/// let sum = attempt { i32.parse("4")? + i32.parse("x")? }
/// assert(sum.is_err())
/// ```
///
/// Also known as `try`, `catch`, `except`, `rescue`.
fn attempt[T, X, E](body: fn() -> T does (Fail[X], E)) -> Result[T, X] does E

/// Stops the program, because it has a bug. The message also says where the call is.
///
/// Also known as `abort`, `unreachable`, `crash`.
fn panic(message: local String) -> Never

/// Writes a value to the standard error and gives it back, to find a mistake: the place and the code
/// of the call, and the `Debug` text of the value. It works in every function and test, and is no
/// effect. Every use gets a warning, and `asterion build` and `asterion publish` refuse it.
///
/// Also known as `dbg`, `inspect`.
fn echo[T: Debug](value: T) -> T

/// Stands for code that still has to be written, whatever its type is, and stops the program when
/// it runs. Every use gets a warning, and `asterion build` and `asterion publish` refuse it.
///
/// Also known as `unimplemented`, `not_implemented`.
fn todo() -> Never

/// Stops the program if `condition` is false. The message says where the call is and how it is
/// written, and for a comparison of values with `Debug`, what the values are.
fn assert(condition: Bool) -> Unit
```

## `std/async`
Waiting, tasks that run at the same time, and what they share. `std/async/rate` limits how often
something happens, and `std/async/cache` keeps values in memory.

```ml
import std/async (Async)
import std/time (duration)

fn price(name: String) -> usize does Async {
  Async.sleep(duration"200ms")
  name.char_len()
}

fn main() {
  let prices = async.map(["tea", "bread", "milk"], parallel: 2, change: price)
  print_line("${prices.sum()}")
}
```

### Waiting, and several things at the same time

- `Scope[E]`, an opaque type. A scope that runs tasks with the handlers for `E` and ends only after all of them do.
- `Task[T]`, an opaque type. A task whose result has type `T`. Also known as `Promise`, `Future`, `Thread`.

```ml
/// Waiting, while other tasks run. What needs it can be cancelled while it waits, and a test handles it with
/// `async.simulated`, where waiting takes no time.
pub effect Async {
  /// Waits for at least `duration`. In a loop, it does something again and again:
  ///
  /// ```ml
  /// import std/async (Async)
  /// import std/time (duration)
  ///
  /// fn every_minute(work: fn() -> Unit) -> Unit does Async {
  ///   while true {
  ///     work()
  ///     Async.sleep(duration"1m")
  ///   }
  /// }
  /// ```
  /// also: delay, pause
  fn sleep(duration: Duration) -> Unit
}
```

```ml
/// Waits for between half of `duration` and all of it, by chance, so that many programs that wait
/// for the same thing do not come back at the same moment. In `async.simulated` it is all of it.
///
/// Also known as `jitter`.
fn sleep_about(duration: Duration) -> Unit does Async

/// Stops the task here if it has been cancelled, and lets other tasks take a turn, as
/// `async.check()` in a long calculation.
///
/// Also known as `yield`.
fn check() -> Unit does Async

/// Gives `change` of each item, in the order of the items, with at most `parallel` of them running at
/// the same time. If one fails, the others are cancelled and the failure goes on. Panics if
/// `parallel` is zero.
///
/// ```ml
/// import std/async (Async)
/// import std/time (duration)
///
/// let lengths = async.simulated {
///   with word = async.map(["tea", "bread"], parallel: 8)
///   Async.sleep(duration"1s")
///   word.char_len()
/// }
/// assert(lengths == [3, 5])
/// ```
///
/// Also known as `gather`, `parallel_map`.
fn map[A, B, E](
  items: Array[A],
  parallel: usize,
  change: kept fn(A) -> B does (Async, E),
) -> Array[B] does (Async, E)

/// Runs `each` for every item of a stream, with at most `parallel` of them at the same time, also for a stream that never
/// ends, such as the orders that wait in a table. The next item is asked for only when one can begin, so
/// nothing waits in memory, and one that takes long holds up no other. If one fails, the others are cancelled,
/// the stream is closed, and the failure goes on. Panics if `parallel` is zero.
///
/// A function of your own that gives the stream leaves room for the effects of `each`, as in
/// `fn waiting[E]() -> Stream[Order, (Database, Fail[DatabaseError], E)]`.
///
/// ```ml
/// import std/async (Async)
/// import std/core/stream (Stream)
/// import std/time (Clock, Duration)
///
/// let taken = async.simulated {
///   let start = Clock.elapsed()
///   async.each(Stream.from_items([5, 1, 1, 1]), parallel: 2, each: fn(seconds) Async.sleep(Duration.seconds(seconds)))
///   Clock.elapsed() - start
/// }
/// assert(taken == Duration.seconds(5))
/// ```
///
/// Also known as `worker_pool`, `for_each_concurrent`, `parallel`, `workers`.
fn each[T, E](
  items: Stream[T, E],
  parallel: usize,
  each: kept fn(T) -> Unit does (Async, E),
) -> Unit does (Async, E)

/// Runs two things at the same time and gives both results. If one fails, the other one is
/// cancelled and the failure goes on.
///
/// ```ml
/// import std/async
///
/// let (name, price) = async.simulated { async.both(fn() "tea", fn() 3) }
/// assert(name == "tea" && price == 3)
/// ```
///
/// Also known as `join`, `zip`.
fn both[A, B, E](
  one: kept fn() -> A does (Async, E),
  other: kept fn() -> B does (Async, E),
) -> (A, B) does (Async, E)

/// Runs all of `bodies` at the same time, gives the result of the one that ends first, and cancels
/// the others. If one fails before that, the failure goes on. Panics if there is no body.
///
/// The others can have ended as well by then, and their results are lost. So two bodies that receive
/// from two channels lose values: let tasks that have different things to say send them to one channel.
///
/// Also known as `race`, `select`, `any`.
fn first[T, E](bodies: Array[fn() -> T does (Async, E)]) -> T does (Async, E)

/// Runs `body`, and gives `Some` with its result, or `None` when the time is up. Then `body` is
/// cancelled where it waits, as by `cancel`: its `defer` expressions run, its tasks end, and its
/// locks and files are free again. `timeout` waits for this, so nothing of `body` goes on after it. A `body` that ended
/// before it could be cancelled has its result, so a value that it received is not lost.
///
/// ```ml
/// import std/async (Async)
/// import std/time (duration)
///
/// let answer = async.simulated {
///   async.timeout(duration"5s") {
///     Async.sleep(duration"1h")
///     "late"
///   }
/// }
/// assert(answer == None)
/// ```
///
/// Also known as `with_timeout`, `deadline`, `within`.
fn timeout[T, E](
  within: Duration,
  body: fn() -> T does (Async, E),
) -> Option[T] does (Async, E)

/// Runs `body` with a new scope, and waits until `body` and every task in the scope have ended. If
/// one of them fails, the others are cancelled and the failure goes on.
///
/// Also known as `nursery`, `task_group`.
fn scope[T, E](body: fn(local Scope[E]) -> T does (Async, E)) -> T does (Async, E)
```

### Trying again

```ml
/// What a failure knows about trying again. `async.retry` asks it, and so does everything that goes
/// through work by itself, such as a consumer of messages. An empty `impl CanRetry for OrderError {}`
/// says that trying again does not help.
///
/// ```ml
/// import std/async (CanRetry)
///
/// type PrinterError = | Busy | NoPaper | Unclear deriving (Eq)
///
/// impl CanRetry for PrinterError {
///   fn can_retry(self) -> Bool { self == Busy }             // nothing was printed
///   fn is_temporary(self) -> Bool { true }                  // after `Unclear`, there may be a page
/// }
/// ```
pub trait CanRetry {
  /// Whether trying again is safe and can help: nothing was done, or doing it twice does no more than
  /// doing it once. It is `false` if nobody knows whether something was done.
  fn can_retry(self) -> Bool

  /// Whether the same thing can work later, because it failed for a reason that is not in what was
  /// asked, such as a service that is away. It may have been done already.
  fn is_temporary(self) -> Bool

  /// How long the other side asks to be left alone.
  fn retry_after(self) -> Option[Duration]
}
```

```ml
/// Runs `body`, and again if it fails and `can_retry` of the failure is true, at most `tries` times
/// together. All of `body` is done again: of two requests in it, the first is sent twice if the second
/// fails. A failure that is only a `String` does not say that it helps, so it is never tried again.
///
/// The pause between two tries begins with `first`, doubles up to `longest`, and is up to
/// half shorter by chance. A server that asks for a pause gets it before that, and if it asks for
/// more than `longest`, the failure goes on at once, as the last one does.
///
/// With `repeatable: true` you say that `body` can be done twice, as a payment with a key by which the
/// other side knows it again. Then `is_temporary` decides, so it is also tried again when nobody
/// knows whether it was done.
///
/// ```ml
/// import std/async (Async)
/// import std/net/http (Client, Http, HttpError)
///
/// fn title(id: u32) -> String does Http, Async, Fail[HttpError] {
///   let shop = Client.new("https://shop.example.com")
///   async.retry(tries: 3) { shop.get("/books/${id}/title")? }?.read_text()?
/// }
/// ```
///
/// Also known as `backoff`, `again`, `attempts`.
fn retry[T, X: CanRetry, Y: CanRetry, Z: CanRetry, E](
  tries: usize = 5,
  first: Duration = duration"100ms",
  longest: Duration = duration"5s",
  repeatable: Bool = false,
  body: fn() -> T does (Async, Fail[X], Fail[Y], Fail[Z], E),
) -> T does (Async, Fail[X], Fail[Y], Fail[Z], E)
```

### What tasks share

- `Channel[T]`, an opaque type. A line of values of type `T` that tasks send each other, made for a scope. `for value in channel { .. }` goes through it and closes it. Also known as `Queue`, `Mailbox`.
- `Publisher[T]`, an opaque type. Values that go to every task that subscribed, each through a channel of its own, made for a scope. Also known as `EventEmitter`, `Broadcast`, `Subject`.
- `Lock`, an opaque type. A lock that lets one task at a time run code under it, or as many as it has places. Also known as `Mutex`, `Semaphore`.

```ml
/// What `send` raises when the channel is closed.
pub type Closed = | Closed deriving (Eq, Debug)
// Traits: Eq, Display, Debug, CanRetry
```

```ml
/// Makes a channel in `scope` in which up to `capacity` values can wait. The channel is closed when
/// the scope ends, and a scope that goes on, such as that of a service, keeps it until somebody closes
/// it. Panics if `capacity` is zero.
fn channel[T, E](scope: local Scope[E], capacity: usize) -> Channel[T] does Async

/// Makes a publisher in `scope`. When the scope ends, the channels of its subscribers are closed.
fn publisher[T, E](scope: local Scope[E]) -> Publisher[T] does Async
```

### Tests

- `epoch: Time`, a value. The start of 1970 in UTC, at which a simulation begins if nobody says another time.

```ml
/// Runs `body` in a test, where waiting takes no time: the clock jumps to the next moment at which
/// something happens, so a day is over at once. Tasks take turns in a fixed order, so two runs do the
/// same. `Clock.now()` is `start` at first, and the zone is UTC. If every task waits and nothing can
/// wake one, it panics and says where each of them waits.
///
/// ```ml
/// import std/async (Async)
/// import std/time (Clock, duration)
///
/// let slept = async.simulated {
///   let start = Clock.now()
///   Async.sleep(duration"24h")
///   Clock.now().since(start)
/// }
/// assert(slept == duration"24h")
/// ```
///
/// Also known as `fake_timers`, `virtual_time`, `run_test`.
fn simulated[T, E](
  start: Time = epoch,
  body: fn() -> T does (Async, Clock, E),
) -> T does E
```

### Functions of `Scope`

```ml
/// Starts `task` in `scope`. A task that gives nothing can stand alone, and `wait` gives the result
/// of any other.
///
/// Also known as `launch`, `go`, `start`.
fn spawn[T, E](
  scope: local Scope[E],
  task: kept fn() -> T does (Async, E),
) -> Task[T] does Async
```

### Functions of `Task`

```ml
/// Waits until `task` ends and gives its result. Panics if the task has none, because `cancel` stopped it
/// or because it is of another scope that failed or was cancelled.
///
/// Also known as `await`, `join`.
fn wait[T](task: Task[T]) -> T does Async

/// Stops `task` where it waits, or at its next operation of `Async`, and runs its `defer`
/// expressions. It does not wait for them, and does nothing to a task that ended. The other tasks of
/// the scope go on, and one that waits for the result of `task` panics: cancel that one first.
///
/// Also known as `abort`, `kill`.
fn cancel[T](task: Task[T]) -> Unit does Async
```

### Functions of `Channel`

```ml
/// Puts `value` into `channel`, and first waits while the channel is full. Raises `Closed` if the
/// channel is closed.
fn send[T](channel: Channel[T], value: T) -> Unit does (Async, Fail[Closed])

/// Puts `value` into `channel` if a task waits for it or there is room, and never waits. Gives
/// whether the value went in: `false` if the channel is full or closed.
///
/// Also known as `try_send`, `offer`.
fn send_now[T](channel: Channel[T], value: T) -> Bool does Async

/// Takes the oldest value out of `channel`, and first waits while the channel is empty. Gives
/// `None` once the channel is closed and empty.
fn receive[T](channel: Channel[T]) -> Option[T] does Async

/// Closes `channel`: no value can be sent any more, and the values in it can still be received.
///
/// Also known as `finish`.
fn close[T](channel: Channel[T]) -> Unit does Async

/// The values of `channel`, until it is closed and empty. Closing the stream closes the channel, so
/// the tasks that send learn that nobody wants more.
fn stream[T, E](channel: Channel[T]) -> Stream[T, (Async, E)]

/// Sends a question to the task that reads `inbox`, and waits for its answer. `question` gets the
/// channel for the answer. `None` if the inbox is closed, or if its scope ends before the answer came.
/// While that scope goes on, the other task has to answer every question: `async.timeout` around `ask`
/// is for one that may not.
///
/// ```ml
/// import std/async (Channel)
///
/// type Question = | Double { number: i32, answer: Channel[i32] }
///
/// let found = async.simulated {
///   with tasks = async.scope
///   let inbox: Channel[Question] = tasks.channel(8)
///   defer inbox.close()
///   tasks.spawn {
///     for Double { number, answer } in inbox { let _ = answer.send_now(number * 2) }
///   }
///   inbox.ask(fn(answer) Double { number: 21, answer })
/// }
/// assert(found == Some(42))
/// ```
///
/// Also known as `call`, `request`, `actor`.
fn ask[M, T](inbox: Channel[M], question: fn(Channel[T]) -> M) -> Option[T] does Async
```

### Functions of `Publisher`

```ml
/// A channel in which up to `capacity` of the values that `publisher` publishes from now on wait.
/// Closing it ends the subscription.
fn subscribe[T](publisher: Publisher[T], capacity: usize) -> Channel[T] does Async

/// Puts `value` into the channel of every subscriber, and never waits. A subscriber whose channel
/// is full is dropped: its channel is closed, so it gets the values in it and then `None`.
///
/// Also known as `emit`, `broadcast`.
fn publish[T](publisher: Publisher[T], value: T) -> Unit does Async

/// The number of subscribers whose channels are open.
fn subscribers[T](publisher: Publisher[T]) -> usize does Async
```

### Functions of `Lock`

```ml
/// Makes a lock under which one task at a time runs, or up to `at_most` of them, as
/// `Lock.new(at_most: 5)` for a service that takes no more. Panics if `at_most` is zero.
fn new(at_most: usize = 1) -> Lock does Async

/// Waits until `lock` has a place, in the order in which the tasks came, and runs `body` with it.
/// The place is free again however `body` ends. Panics if this task runs under `lock` already,
/// because it could wait for itself.
///
/// ```ml
/// import std/async (Async, Lock)
/// import std/system/files (FileError, Files)
///
/// fn add(saving: Lock, note: String) -> Unit does Async, Fail[FileError], Files {
///   with saving.run
///   let notes = files.read_text("notes.txt")?
///   files.write_text("notes.txt", "${notes}${note}\n")?
/// }
/// ```
///
/// Also known as `with_lock`, `synchronized`, `acquire`.
fn run[T, E](lock: Lock, body: fn() -> T does (Async, E)) -> T does (Async, E)

/// `run` if `lock` has a place at this moment, and otherwise `None` without waiting.
///
/// Also known as `try_lock`, `try_acquire`.
fn run_now[T, E](lock: Lock, body: fn() -> T does (Async, E)) -> Option[T] does (Async, E)
```

## `std/async/cache`
Values in memory by key, so that a program does not ask for the same thing again and again.

```ml
import std/async (Async)
import std/async/cache (Cache)
import std/time (duration)

async.simulated {
  let prices: Cache[String, i32, Never] = Cache.new(most: 1000, lives: duration"1m")
  let price = prices.get("tea") {
    Async.sleep(duration"200ms")
    12
  }
  assert(price == 12)
}
```

- `Cache[K, V, X]`, an opaque type. Values of type `V` by keys of type `K`. `X` is what can go wrong when one is made, and `Never` if nothing can. All who have this value share what is in it. Also known as `LRU`, `Memo`.

```ml
/// A cache for at most `most` values, each for as long as `lives` after it was made. When it is
/// full, one that nobody used for a long time goes. Panics if `most` is zero.
fn new[K: Ord, V, X](most: usize, lives: Duration) -> Cache[K, V, X] does Async

/// The value under `key`. If there is none, `make` makes it, once for all tasks that ask at the same
/// time: the others wait, and get the same value or the same failure. A failure is not kept, so
/// whoever asks later tries again. A `make` that asks for the same key would wait for itself, and is a
/// panic.
///
/// Also known as `get_or_compute`, `get_or_insert_with`, `fetch`, `memoize`.
fn get[K: Ord, V, X, E](
  cache: Cache[K, V, X],
  key: K,
  make: fn() -> V does (Async, Fail[X], E),
) -> V does Async, Clock, Fail[X], E

/// `get` for values that know themselves how long they are good, such as a token with an end: one for
/// which `is_good` says no is made anew. `make` gets the old one, and can give it back if whoever
/// makes new ones is away. `lives` of the cache counts as well.
fn get_if[K: Ord, V, X, E](
  cache: Cache[K, V, X],
  key: K,
  is_good: fn(V) -> Bool,
  make: fn(Option[V]) -> V does (Async, Fail[X], E),
) -> V does Async, Clock, Fail[X], E

/// Removes the value under `key`, because it is not right any more. One that is made at this moment
/// goes to those who wait for it, and is not kept: it may be from before the change.
///
/// Also known as `forget`, `invalidate`, `delete`, `evict`.
fn remove[K: Ord, V, X](cache: Cache[K, V, X], key: K) -> Unit does Async

/// Removes all values, as `remove` does for one.
///
/// Also known as `flush`, `purge`.
fn clear[K, V, X](cache: Cache[K, V, X]) -> Unit does Async
```

## `std/async/rate`
So many in a time, for each key: tries to sign in for each name, requests for each caller.

```ml
import std/async
import std/async/rate (Rate)
import std/time (duration)

let tries = async.simulated {
  let logins = Rate.new(most: 2, each: duration"15m")
  ["ada", "ada", "bob", "ada"].map(fn(name) logins.take(name).is_ok())
}
assert(tries == [true, true, true, false])
```

- `Rate`, an opaque type. A limit that all who have this value share. It keeps its keys in memory, so each program has its own. Also known as `RateLimiter`, `Throttle`, `TokenBucket`.

```ml
/// Why something may not happen now. `wait` says how long it takes until it may.
pub type TooMany = { wait: Duration } deriving (Eq, Debug)
// Traits: Eq, Display, Debug, CanRetry
```

```ml
/// A limit of `most` for each key in any time as long as `each`. Panics if one of them is zero.
///
/// Whoever sends new keys all the time cannot fill the memory: `keys` of them are kept, a long one
/// counts as one for each KiB, and then one that nobody used for a long time begins anew. Each takes
/// 8 bytes for every one of its last `most`, so a limit of many thousands needs fewer `keys`.
fn new(most: usize, each: Duration, keys: usize = 100000) -> Rate does Async

/// Counts one for `key`, or fails without counting if there were `most` already. It can come before tasks that `wait`.
///
/// Also known as `allow`, `hit`, `consume`, `check`.
fn take(rate: Rate, key: String) -> Unit does Async, Clock, Fail[TooMany]

/// Counts one for `key`, and first waits until it may. Tasks that wait for the same key get their
/// turn in the order in which they came.
///
/// Also known as `throttle`, `until_ready`.
fn wait(rate: Rate, key: String) -> Unit does Async, Clock
```

## `std/cloud/aws`
Asking a service of AWS, or a server that takes the same signatures, as each one that speaks S3 does. What
it takes is here: keys and where they come from, and requests that are signed with them.

```ml
import std/cloud/aws (AwsError, AwsKeys)
import std/net/http (Http, HttpError, Request)
import std/time (Clock)

fn queues(region: String) -> String does (
  AwsKeys,
  Http,
  Clock,
  Fail[AwsError],
  Fail[HttpError],
) {
  let request = Request.new(Post, aws.address("sqs", region)?)
    .with_body("{}".to_bytes(), "application/x-amz-json-1.0")
    .with_header("x-amz-target", "AmazonSQS.ListQueues")
  aws.send(request, "sqs", region)?.read_text()?
}

fn main() {
  with aws.machine_keys?
  print_line(queues(aws.region()?)?)
}
```

Files are in `std/cloud/storage`, and DynamoDB in the package `dynamodb`.

Works only in native programs.

### Keys

- `Credentials`, an opaque type. A key of AWS: its name, which is no secret, its secret, and for one that ends after a while, the token that came with it. `Debug` shows only the name. Also known as `AccessKey`, `SecretAccessKey`, `SessionToken`. Traits: `Eq`, `Debug`.

```ml
/// Why there are no keys or no region.
pub type AwsError =
  /// Neither the environment nor the files of the AWS tools say it, or they say something that cannot be. The text
  /// has the names of the variables and files.
  | NotSet(String)

  /// Whoever gives the keys answered, and gave none.
  | NoKeys(String)

  /// Whoever gives the keys did not answer.
  | NoAnswer(HttpError)
  deriving (Eq, Debug)
// Traits: Eq, Display, Debug, CanRetry

/// The keys with which requests to AWS are signed. `aws.machine_keys` finds them where the tools of AWS do, and
/// `aws.keys` has one that is given. `aws.send` asks for them.
/// Its operations are for a handler, and can change.
pub effect AwsKeys {
  /// The keys. Temporary ones are renewed before they end.
  fn current() -> Credentials does Fail[AwsError]

  /// Says that AWS refused these because their time was over. Gives whether there can be others.
  fn refused(credentials: Credentials) -> Bool

  /// What the clock of AWS shows when the one of this machine shows `here`: the same, unless an answer said that
  /// they differ by too much.
  fn clock_there(here: Time) -> Time

  /// Says what the clock of AWS showed when the one of this machine showed `here`.
  fn note_clock(here: Time, there: Time) -> Unit
}
```

```ml
/// Runs `body` with the keys that this machine has for AWS, and fails at once if it has none. It looks where the
/// tools of AWS look, and takes the first place that has some:
///
/// 1. The variables `AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY`, and `AWS_SESSION_TOKEN`.
/// 2. The role `AWS_ROLE_ARN`, for the token in the file `AWS_WEB_IDENTITY_TOKEN_FILE`, as in Kubernetes.
/// 3. The profile `AWS_PROFILE`, or `default`, in the files `~/.aws/credentials` and `~/.aws/config`.
/// 4. The role of the container, and then that of the virtual machine.
///
/// With `profile`, it is only this profile. Temporary keys are renewed by one task, five minutes before
/// they end, while all others go on with the old ones.
///
/// ```ml
/// import std/cloud/aws
/// import std/net/http (Request)
///
/// fn main() {
///   with aws.machine_keys?
///   let region = aws.region()?
///   let request = Request.new(Get, "${aws.address("lambda", region)?}/2015-03-31/functions/")
///   print_line(aws.send(request, "lambda", region)?.read_text()?)
/// }
/// ```
///
/// Also known as `connect`, `default_credentials`.
fn machine_keys[T, E](
  profile: Option[String] = None,
  body: fn() -> T does (AwsKeys, E),
) -> T does Http, Env, Files, Clock, Async, Fail[AwsError], E

/// Runs `body` with one key, for a server of your own that speaks S3, or for a test:
///
/// ```ml
/// import std/cloud/aws (AwsKeys, Credentials)
///
/// fn main() {
///   with aws.keys(Credentials.new("AKIDEXAMPLE", "a secret"))
///   print_line(AwsKeys.current()?.id())
/// }
/// ```
fn keys[T, E](credentials: Credentials, body: fn() -> T does (AwsKeys, E)) -> T does E
```

### Services

```ml
/// The address of a service in a region: `https://dynamodb.eu-north-1.amazonaws.com`. A region or a service from
/// outside that is none fails, so that no text leads the request to another server.
///
/// Also known as `endpoint`.
fn address(service: String, region: String) -> String does Fail[AwsError]

/// The region that the environment names, in `AWS_REGION` or `AWS_DEFAULT_REGION`, or else the profile in the
/// files of the AWS tools.
fn region() -> String does Env, Files, Fail[AwsError]

/// Signs a request to a service such as `dynamodb` with the keys of the moment, sends it, and gives its answer. A
/// status from 400 on is a failure, as everywhere in `std/net/http`. An answer that points to another
/// address is not followed, so nobody else gets the token of the keys.
///
/// If AWS says that the time of the keys is over, or that the clock of this machine is wrong, the
/// request was not done: it is signed again with other keys or with the time of AWS, and sent once more. Any other
/// failure is for `async.retry`.
///
/// Also known as `fetch`, `request`.
fn send(
  request: Request,
  service: String,
  region: String,
  within: Duration = duration"30s",
  most_bytes: usize = 16777216,
) -> Response does AwsKeys, Http, Clock, Fail[HttpError], Fail[AwsError]
```

### Signatures alone

- `PartSigner`, an opaque type. Signs one part after the other. `write` runs a block with it. One task writes, because each signature needs the one before.

```ml
/// A request whose body is still to be written, and what signs the parts of that.
pub type SignedStream = { request: Request, parts: PartSigner }
```

```ml
/// The request with a signature for a service such as `dynamodb` or `s3`, and with the time in
/// `x-amz-date`. A service takes it for some minutes. The signature covers every header that the request
/// has, but for those that something on the way changes, so it is the last step before sending. `aws.send` does this and more, so it is only for programs that send
/// in a way of their own.
///
/// For `s3`, the request also gets the digest of its body in `x-amz-content-sha256`, with which the server
/// checks the body. A request that has this header keeps it: `UNSIGNED-PAYLOAD` is for a body that nobody
/// can read twice.
fn sign(
  request: Request,
  credentials: Credentials,
  service: String,
  region: String,
  time: Time,
) -> Request

/// The URL of `request` with a signature in its query, so that somebody without keys, such as a browser,
/// can send the request until `lives` after `time`, or until temporary keys end. The method and the
/// headers have to be the same. For `s3`, the body is not signed. Panics if `lives` is less than a second or more than
/// seven days, because AWS takes no such URL.
///
/// Also known as `presign`, `presigned_url`.
fn sign_url(
  request: Request,
  credentials: Credentials,
  service: String,
  region: String,
  time: Time,
  lives: Duration,
) -> String

/// Signs a request to S3 whose body has `size` bytes, of which only 64 KiB have to be in memory. Each part has a
/// signature of its own that builds on the one before, so the server finds out if somebody changed, left
/// out, or moved one.
///
/// ```ml
/// import std/cloud/aws (Credentials)
/// import std/net/http (Client, Http, HttpError, Request)
/// import std/time (Time)
///
/// fn upload(shop: Client, key: Credentials, time: Time) -> Unit does Http, Fail[HttpError] {
///   let request = Request.new(Put, "https://storage.example.com/photos/tea.txt")
///   let signed = aws.sign_stream(request, key, "us-east-1", time, size: 10)
///   let _ = shop.send_stream(signed.request, fn(out) {
///     with out = signed.parts.write(out)
///     out.write_text("green ")?
///     out.write_text("tea\n")?
///   })?
/// }
/// ```
fn sign_stream(
  request: Request,
  credentials: Credentials,
  region: String,
  time: Time,
  size: u64,
) -> SignedStream
```

### Functions of `Credentials`

```ml
/// The key that AWS or another server gave a program: what they call the access key ID, the secret access
/// key, and for a temporary one the session token. An empty token, as from a variable that is set to nothing, is none.
/// White space around the three is no part of them, as the line end of a file, and neither are line ends inside, which a
/// terminal puts into a long token.
fn new(id: String, secret: String, session: Option[String] = None) -> Credentials

/// The name of the key, which stands in every signature.
fn id(credentials: local Credentials) -> String
```

### Functions of `PartSigner`

```ml
/// Runs `body` with a writer that passes on signed parts to `out`.
fn write[T, E](
  signer: PartSigner,
  out: Writer[E],
  body: fn(Writer[E]) -> T does E,
) -> T does E
```

## `std/cloud/storage`
Files with keys that many programs share: on a server that speaks S3, in a folder during development, or in memory
for tests. `main` chooses, and the rest of the program is the same.

```ml
import std/cloud/aws (Credentials)
import std/cloud/storage (About, Storage, StorageError)
import std/system/env (Env)
import std/time (Duration)

fn keep(name: String, letter: String) -> String does Storage, Fail[StorageError] {
  storage.put("letters/${name}", letter.to_bytes(), About.new("text/plain"), only: IfAbsent)?
  storage.download_link("letters/${name}", Duration.minutes(10))?
}

fn main() {
  with aws.keys(Credentials.new(Env.variable("STORAGE_KEY")?, Env.variable("STORAGE_SECRET")?))
  with storage.in_s3("https://storage.example.com", "letters", "us-east-1")
  print_line(keep("tea.txt", "Dear Ada")?)
}
```

| To | Write |
|---|---|
| Write | `put`, `write` for one after the other, `put_file` |
| Read | `get`, `get_stream`, `get_range`, `get_file` |
| Look | `info`, `find`, `list`, `page` |
| Let others | `download_link`, `upload_link`, `start_upload` |

Works only in native programs.

### Where the objects are

```ml
/// Runs `body` with the objects of a bucket on the server at `address`, such as `https://storage.example.com`, with the
/// keys of `aws.keys` or `aws.machine_keys` around it. Nothing is sent before the first operation.
///
/// - `region` is the one that signatures name: `us-east-1` for most servers that have only one.
/// - `bucket_in_name` is for `https://photos.example.com` in place of `https://example.com/photos`, as AWS wants it.
/// - `link_address` is for links, if others reach the server by another name than this program.
/// - `within` is how long the server may be silent. A large object can take as long as it needs.
///
/// What can pass, such as a lost connection or a server with too much to do, is tried 5 times.
///
/// At AWS, keys that may read and write objects need the right to list them (`s3:ListBucket`) as well: without it, AWS
/// does not say that an object is not there, so `find` and a write with a condition fail with `NotAllowed`.
///
/// ```ml
/// import std/cloud/aws
/// import std/cloud/storage
///
/// fn main() {
///   with aws.machine_keys?
///   with storage.in_s3(
///     "https://s3.eu-north-1.amazonaws.com",
///     "photos",
///     "eu-north-1",
///     bucket_in_name: true,
///   )
///   for photo in storage.list("2026/")? { print_line(photo.key) }
/// }
/// ```
///
/// Also known as `connect`, `s3`.
fn in_s3[T, E](
  address: String,
  bucket: String,
  region: String,
  bucket_in_name: Bool = false,
  link_address: Option[String] = None,
  within: Duration = duration"60s",
  body: fn() -> T does (Storage, E),
) -> T does AwsKeys, Http, Async, Clock, Random, E

/// Runs `body` with the objects in the folder at `path`, which is made with the first one. Each is a file at its key,
/// so an editor can open it, and a file that somebody puts there is an object. What is said about them is in the
/// folder `.objects` in it. One program at a time uses a folder.
///
/// The program answers links itself, with `links.answer(request)`, and without `links` there are none.
///
/// ```ml
/// import std/cloud/storage (About, FolderLinks)
/// import std/crypto (Key)
/// import std/net/http
/// import std/observe/log
/// import std/time (duration)
///
/// fn main() {
///   with log.to_standard_error
///   let links = FolderLinks.new("http://localhost:8080/files", Key.new())
///   with storage.in_folder("photos", links: Some(links))
///   storage.put_file("tea.png", "tea.png", About.new("image/png"))?
///   print_line(storage.download_link("tea.png", duration"1h")?)
///   http.serve("127.0.0.1:8080", fn(request) links.answer(request)?)?
/// }
/// ```
fn in_folder[T, E](
  path: String,
  links: Option[FolderLinks] = None,
  body: fn() -> T does (Storage, E),
) -> T does Files, Async, Clock, E

/// Runs `body` with a storage that is empty at the beginning, for tests. It takes and refuses the same as the others. Its first
/// object is written at the start of 2026, and each other one a second later. Its links have the key in
/// them and lead nowhere: a test that goes on as if somebody used one writes the object itself.
///
/// ```ml
/// import std/cloud/storage (About)
///
/// let text = {
///   with storage.in_memory
///   storage.put("letters/7", "Dear Ada".to_bytes(), About.new("text/plain"))?
///   storage.get("letters/7")?.read_text()?
/// }
/// assert(text == "Dear Ada")
/// ```
///
/// Also known as `mock`, `fake`.
fn in_memory[T, E](body: fn() -> T does (Storage, E)) -> T does E

/// Runs `body` with a storage in which everything about the object with this key fails with `error`, and all others work as
/// before: what does a program do when its storage is away? Lists and links still work.
///
/// ```ml
/// import std/cloud/storage (About)
///
/// let kept = {
///   with storage.in_memory
///   with storage.failing("letters/7", TimedOut("nobody answered"))
///   storage.put("letters/7", "Dear Ada".to_bytes(), About.new("text/plain"))
/// }
/// assert(kept.is_err())
/// ```
fn failing[T, E](
  key: String,
  error: StorageError,
  body: fn() -> T does (Storage, E),
) -> T does Storage, E
```

### Writing

```ml
/// What is said about an object when it is written, and to everybody who reads it. `About.new("image/png")` makes
/// one.
///
/// Also known as `ObjectMetadata`, `PutObjectOptions`.
pub type About = {
  /// The kind of its content, such as `image/png`.
  content_type: String,

  /// Names and values that the program keeps with it. A name has small letters, digits, and `-`, and a
  /// value is any text. All of them together have at most 1900 bytes, where a value with
  /// other characters than those of ASCII counts as a server keeps it, about a third longer and 12 more for each 45 bytes.
  metadata: Array[(String, String)],

  /// How long a browser keeps it, such as `max-age=3600`.
  cache: Option[String],

  /// What a browser does with it. `attachment` makes one with which it saves a file.
  disposition: Option[String],

  /// How its bytes are packed, such as `gzip`. A browser unpacks them, and `Storage` gives them as they are.
  encoding: Option[String],
} deriving (Eq, Debug, Codec)
// Traits: Eq, Debug, Encode, Decode
```

```ml
/// Writes an object, in place of the one that is there. It is there as a whole or not at all. With `only`, it
/// fails with `Changed` if the condition does not hold: `IfAbsent` for a name that nobody has yet, and
/// `IfVersion { version: object.info.version }` for one that was read and changed.
///
/// Also known as `put_object`, `upload`, `save`.
fn put(
  key: String,
  bytes: Array[u8],
  about: About,
  only: PutCondition = Always,
) -> Unit does Storage, Fail[StorageError]

/// Writes an object whose bytes `body` writes one after the other, so that it can be larger than the memory. It is
/// there when `body` has ended. If that fails or is cancelled, nothing of it is left but at most the name of an
/// upload without parts, and what was there before stays. Several tasks can write, in any order.
///
/// ```ml
/// import std/async (Async)
/// import std/cloud/storage (About, Storage, StorageError)
///
/// fn report() -> Unit does Storage, Async, Fail[StorageError] {
///   with out = storage.write("reports/2026.csv", About.new("text/csv"))?
///   for number in 1..=1000 { out.write_text("${number}\n")? }
/// }
/// ```
///
/// The bytes go out in parts of 8 MiB, `parallel` of them at the same time, and all of these are in memory: up to
/// 500 MB, because a byte in an array takes eight. With `parallel: 1`, it is 300 MB. An
/// object that is much larger has larger parts, because it can have only 10,000: `size`, if you know
/// about how many bytes there will be, chooses them right from the start.
///
/// Also known as `upload`, `multipart`, `writer`.
fn write[T, E](
  key: String,
  about: About,
  only: PutCondition = Always,
  size: Option[u64] = None,
  parallel: usize = 4,
  body: fn(Writer[(Storage, Async, Fail[StorageError])]) -> T does (
    Storage,
    Async,
    Fail[StorageError],
    E,
  ),
) -> T does Storage, Async, Fail[StorageError], E

/// Writes the file at `path` as an object, in the same way as `write`.
///
/// Also known as `upload_file`.
fn put_file(
  key: String,
  path: String,
  about: About,
  only: PutCondition = Always,
  parallel: usize = 4,
) -> Unit does Storage, Files, Async, Fail[StorageError], Fail[FileError]

/// Copies an object inside of the storage, with what is said about it unless there is something new to say. Its
/// bytes do not go through this program.
///
/// Also known as `copy_object`, `rename`, `move`.
fn copy(
  from: String,
  to: String,
  about: Option[About] = None,
) -> Unit does Storage, Fail[StorageError]

/// Removes an object. Does nothing if there is none with this key.
///
/// Also known as `delete`, `delete_object`.
fn remove(key: String) -> Unit does Storage, Fail[StorageError]

/// The `disposition` with which a browser saves an object as a file with this name.
///
/// Also known as `content_disposition`, `save_as`.
fn attachment(name: String) -> String
```

### Reading

```ml
/// The object with this key, all of it in memory. Fails with `TooLarge` before it reads one that has more than
/// `most_bytes`, and with `Damaged` if its bytes are not those that were written, as far as the storage knows a
/// sum of them.
///
/// Also known as `read`, `download`, `get_object`.
fn get(
  key: String,
  most_bytes: usize = 16777216,
) -> StoredObject does Storage, Fail[StorageError]

/// `info`, or `None` if there is no object with this key.
///
/// Also known as `exists`.
fn find(key: String) -> Option[ObjectInfo] does Storage, Fail[StorageError]

/// The bytes of an object one part after the other, of which only one is in memory. If the connection is lost, it
/// goes on where it was. It fails with `Changed` if somebody writes the object meanwhile, and at the end
/// with `Damaged` if the bytes are not those that were written, so what was made of them counts only when the loop
/// is over.
///
/// `from` and `count` are for a part of it, as for a video in which somebody jumps.
///
/// Also known as `download`, `reader`, `open`.
fn get_stream[E](
  key: String,
  from: u64 = 0,
  count: Option[u64] = None,
  version: Option[String] = None,
) -> Stream[Array[u8], (Storage, Fail[StorageError], E)]

/// `count` bytes of an object from the position `from` on, or fewer if it ends before. With `version`, it fails with
/// `Changed` if the object has another one, so that several parts belong together.
///
/// Also known as `read_at`, `range`.
fn get_range(
  key: String,
  from: u64,
  count: usize,
  version: Option[String] = None,
) -> StoredObject does Storage, Fail[StorageError]

/// Writes an object into the file at `path`, which stays as it was if something fails. A large object comes
/// in parts of 8 MiB, `parallel` of them at the same time, and all of these are in memory.
///
/// Also known as `download_file`.
fn get_file(
  key: String,
  path: String,
  parallel: usize = 4,
) -> Unit does Storage, Files, Async, Fail[StorageError], Fail[FileError]

/// What is known about an object, without its bytes.
///
/// Also known as `stat`, `head`.
fn info(key: String) -> ObjectInfo does Storage, Fail[StorageError]

/// The objects whose keys begin with `prefix`, in the order of the bytes of their keys, such as all with `photos/`.
/// 1000 of them are in memory. If others write meanwhile, each key comes at most once, those that are
/// there all the time come, and those that come or go may or may not.
///
/// Also known as `list_objects`, `iterate`, `keys`.
fn list[E](prefix: String) -> Stream[ObjectItem, (Storage, Fail[StorageError], E)]

/// One page of the same list, for a page of a program that shows it. With `by_folder`, keys that have a `/` after the
/// prefix are put together, as files in a folder are. `most` is at most 1000, and a page can have fewer although
/// there are more: only `next` says whether it was the last one.
fn page(
  prefix: String,
  by_folder: Bool = false,
  most: usize = 1000,
  after: Option[String] = None,
) -> ObjectPage does Storage, Fail[StorageError]
```

### Links that anybody can use for a while

- `FolderLinks`, an opaque type. Where the links of a folder go, and the key that shows that this program made them. Traits: `Debug`.

```ml
/// A URL with which anybody can read the object for as long as it `lives`: from a second to seven days, and with
/// temporary keys at most as long as these. A browser shows the object, or saves it under the name `save_as`. Making one asks
/// nobody, so it is made also if there is no such object.
///
/// Also known as `presigned_url`, `signed_url`, `share`.
fn download_link(
  key: String,
  lives: Duration,
  save_as: Option[String] = None,
) -> String does Storage, Fail[StorageError]

/// A request with which anybody can write this one object, for as long as it `lives`. It has to have the headers of the
/// link, and with a `size` exactly this many bytes. Without a size, the storage takes any, so a page
/// should say how large its file is. A page of another server needs the permission of the storage for it (CORS).
///
/// Also known as `presigned_put`.
fn upload_link(
  key: String,
  lives: Duration,
  about: About,
  only: PutCondition = Always,
  size: Option[u64] = None,
) -> UploadLink does Storage, Fail[StorageError]
```

### Uploads in parts, which can go on after a break

```ml
/// Begins an object that others send in parts: a page through links from `part_link`, or several programs with `put_part`.
/// It is there when `finish` made it of its parts. Until then or until `cancel`, a server keeps the parts and may
/// want money for them, so set up a rule there that removes what nobody finished.
///
/// A program that lets a page choose the upload for the other functions lets it choose the key as well, so
/// it compares them.
///
/// Also known as `create_multipart_upload`.
fn start_upload(key: String, about: About) -> PartUpload does Storage, Fail[StorageError]

/// Writes the part `number`, or writes it again: from 1 to 10000, each but the last one with at least 5 MiB.
fn put_part(
  upload: PartUpload,
  number: usize,
  bytes: Array[u8],
) -> UploadedPart does Storage, Fail[StorageError]

/// A request with which anybody can write the part `number`, as with `upload_link`.
fn part_link(
  upload: PartUpload,
  number: usize,
  lives: Duration,
  size: Option[u64] = None,
) -> UploadLink does Storage, Fail[StorageError]

/// The parts that are there, for `finish`, or for going on after an interruption.
///
/// Also known as `list_parts`.
fn uploaded_parts(
  upload: PartUpload,
) -> Array[UploadedPart] does Storage, Fail[StorageError]

/// Makes the object of these parts, in the order of their numbers.
///
/// Also known as `complete_multipart_upload`.
fn finish(
  upload: PartUpload,
  parts: Array[UploadedPart],
  only: PutCondition = Always,
) -> Unit does Storage, Fail[StorageError]

/// Removes the parts. Does nothing if there are none any more.
///
/// Also known as `abort_multipart_upload`.
fn cancel(upload: PartUpload) -> Unit does Storage, Fail[StorageError]
```

### The effect, and what the functions take and give

```ml
/// A storage of objects: files that many programs read and write, each under a key. Programs call
/// `storage.put`, `storage.get`, and so on. Its operations are for a handler, and can change. While one waits, other tasks run.
///
/// Also known as `S3`, `Bucket`, `ObjectStore`, `BlobStorage`.
pub effect Storage {
  fn put_object(
    key: ObjectKey,
    bytes: Array[u8],
    about: CheckedAbout,
    only: PutCondition,
  ) -> Unit does Fail[StorageError]

  /// Begins to read an object.
  fn open_object(key: ObjectKey, range: ObjectRange) -> OpenObject does Fail[StorageError]

  /// The next bytes, and none at the end.
  fn next_bytes(open: OpenObject) -> Array[u8] does Fail[StorageError]
  fn close_object(open: OpenObject) -> Unit
  fn object_info(key: ObjectKey) -> ObjectInfo does Fail[StorageError]
  fn remove_object(key: ObjectKey) -> Unit does Fail[StorageError]
  fn list_page(search: ObjectSearch) -> ObjectPage does Fail[StorageError]

  /// Without `about`, what is said about the object stays.
  fn copy_object(
    from: ObjectKey,
    to: ObjectKey,
    about: Option[CheckedAbout],
  ) -> Unit does Fail[StorageError]

  fn make_link(purpose: LinkPurpose, lives: Duration) -> UploadLink does Fail[StorageError]

  /// Begins an object in parts, which is there when it is finished. With `has_sums`, each part and the whole
  /// are finished with a CRC-32.
  fn begin_upload(
    key: ObjectKey,
    about: CheckedAbout,
    has_sums: Bool,
  ) -> PartUpload does Fail[StorageError]

  /// Writes one part, or writes it again.
  fn write_part(
    upload: CheckedUpload,
    number: usize,
    bytes: Array[u8],
  ) -> UploadedPart does Fail[StorageError]

  /// The parts that were written, in their order.
  fn list_parts(upload: CheckedUpload) -> Array[UploadedPart] does Fail[StorageError]

  /// Makes the object of these parts.
  fn finish_upload(
    upload: CheckedUpload,
    parts: Array[UploadedPart],
    only: PutCondition,
    crc32: Option[u32],
  ) -> Unit does Fail[StorageError]

  /// Removes the parts. Does nothing if there are none any more.
  fn cancel_upload(upload: CheckedUpload) -> Unit does Fail[StorageError]
}

/// An object with its bytes, or with some of them.
pub type StoredObject = { info: ObjectInfo, bytes: Array[u8] } deriving (Eq, Debug)
// Traits: Eq, Debug

/// What is known about an object.
///
/// Also known as `Stat`, `Head`, `FileStatus`.
pub type ObjectInfo = {
  key: String,
  size: u64,
  /// When it was written.
  changed: Time,
  /// A text that is another one when the bytes are, for `IfVersion`. Others call it the ETag.
  version: String,
  about: About,
  /// The SHA-256 of its bytes in hexadecimal digits, if the storage knows it. It does for an object that was
  /// written at once by `storage.put`.
  sha256: Option[String],
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// An object in a list.
pub type ObjectItem = {
  key: String,
  size: u64,
  changed: Time,
  version: String,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// A part of a list.
pub type ObjectPage = {
  items: Array[ObjectItem],
  /// The beginnings that keys were put together by, such as `photos/2026/`.
  folders: Array[String],
  /// Where the next page begins, if there is one, for `after`.
  next: Option[String],
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// When an object is written.
///
/// Also known as `IfNoneMatch`, `IfMatch`, `precondition`.
pub type PutCondition =
  | Always
  /// Only if there is none with this key.
  | IfAbsent
  /// Only if the one that is there has this version.
  | IfVersion { version: String }
  deriving (Eq, Debug, Codec(tag: "only"))
// Traits: Eq, Debug, Encode, Decode

/// A request with which anybody can write one object or one part for some time. It has to have these headers.
///
/// Also known as `PresignedRequest`.
pub type UploadLink = {
  method: Method,
  url: String,
  headers: Array[Header],
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// An object that is being written in parts, by somebody with links or by several programs. It can be kept as
/// JSON, so that another program goes on.
///
/// Also known as `MultipartUpload`.
pub type PartUpload = { key: String, id: String } deriving (Eq, Debug, Codec)
// Traits: Eq, Debug, Encode, Decode

/// A part that was written. The first one has the number 1.
pub type UploadedPart = {
  number: usize,
  version: String,
  size: u64,
  /// The CRC-32 of its bytes, if the storage was told one.
  crc32: Option[u32],
} deriving (Eq, Debug, Codec)
// Traits: Eq, Debug, Encode, Decode

/// Why something could not be done with an object. After the variants up to `TimedOut`, doing the same again
/// is safe, and can help.
pub type StorageError =
  /// Nobody reached the storage, with the reason.
  | NotConnected(String)

  /// The connection was lost before the answer was whole. What was asked for may have been done, and doing it
  /// twice does no more than doing it once.
  | ConnectionLost(String)

  /// The storage did not answer in time.
  | TimedOut(String)

  /// The storage refused it, with its name for the reason, such as `NoSuchBucket`.
  | Rejected { code: String, message: String }

  /// There is no object with this key.
  | NotFound(String)

  /// Somebody else wrote the object with this key: it is there, or it is another one than the condition says.
  | Changed(String)

  /// The storage does not let this program do it, or the program has no keys for it.
  | NotAllowed(String)
  | TooLarge { key: String, most_bytes: usize }

  /// The bytes of the object with this key are not those that were written.
  | Damaged(String)

  /// What was asked for is not possible in any storage, such as a key without a text.
  | Invalid(String)

  /// Anything else, such as a full disk, or a write with a condition of which nobody knows whether it was done.
  | Other(String)
  deriving (Eq, Debug)
// Traits: Eq, Display, Debug, CanRetry
```

### Functions of `About`

```ml
/// What is said about an object, as in `About.new("image/png")`.
fn new(
  content_type: String,
  metadata: Array[(String, String)] = [],
  cache: Option[String] = None,
  disposition: Option[String] = None,
  encoding: Option[String] = None,
) -> About
```

### Functions of `FolderLinks`

```ml
/// Links to `address`, such as `http://localhost:8080/files`, where the server of this program has the `routes`. After a
/// start with another `key`, old links are not valid any more. Panics for an `address` without `http` or `https`, or with a
/// query: its links would lead to an address of the page that shows them.
fn new(address: String, key: Key) -> FolderLinks

/// The routes for the address of the links. What somebody sends has at most `most_bytes`. A link that this program
/// did not make, or whose time is over, gets the status 403, as from a server.
fn routes[E](
  links: FolderLinks,
  most_bytes: usize = 16777216,
) -> Array[Route[(Storage, Clock, HttpStream, E)]]

/// Answers a request for the address of the links, for a service that is a function. A link that this program did not make,
/// or whose time is over, gets the status 403, as from a server.
///
/// ```ml
/// import std/cloud/storage (FolderLinks, Storage, StorageError)
/// import std/net/http (HttpStream, Refusal, Request, Response, path)
/// import std/time (Clock)
///
/// fn answer(
///   request: Request,
///   links: FolderLinks,
/// ) -> Response does Storage, Clock, HttpStream, Fail[Refusal], Fail[StorageError] {
///   match request.path()? {
///     path"/files" => links.answer(request)?
///     _ => http.not_found()
///   }
/// }
/// ```
fn answer(
  links: FolderLinks,
  request: Request,
) -> Response does Storage, Clock, HttpStream, Fail[Refusal], Fail[StorageError]
```

### Functions of `StoredObject`

```ml
/// The bytes of an object as text. Fails with `Invalid` if they are not UTF-8.
fn read_text(object: local StoredObject) -> String does Fail[StorageError]
```

## `std/cloud/storage/handler`
What stands between the functions of `std/cloud/storage` and a storage, for a handler of your own: one that keeps the
objects somewhere else, or one that changes what another one does. Here is one that lets a program only read:

```ml
import std/cloud/storage (About, Storage, StorageError)

fn only_reading[T, E](body: fn() -> T does (Storage, E)) -> T does Storage, E {
  let no = StorageError.NotAllowed("this program only reads")
  handle body() {
    Storage.open_object(key, range) => Storage.open_object(key, range)?
    Storage.next_bytes(open) => Storage.next_bytes(open)?
    Storage.close_object(open) => Storage.close_object(open)
    Storage.object_info(key) => Storage.object_info(key)?
    Storage.list_page(search) => Storage.list_page(search)?
    Storage.make_link(_, _) => Fail.raise(no)
    Storage.put_object(_, _, _, _) => Fail.raise(no)
    Storage.copy_object(_, _, _) => Fail.raise(no)
    Storage.remove_object(_) => Fail.raise(no)
    Storage.begin_upload(_, _, _) => Fail.raise(no)
    Storage.write_part(_, _, _) => Fail.raise(no)
    Storage.list_parts(_) => Fail.raise(no)
    Storage.finish_upload(_, _, _, _) => Fail.raise(no)
    Storage.cancel_upload(_) => Fail.raise(no)
  }
}

let written = {
  with storage.in_memory
  with only_reading
  storage.put("a", [], About.new("text/plain"))
}
assert(written == Err(NotAllowed("this program only reads")))
```

Programs that only read and write objects do not need it. The keys and what is said about an object were checked
before they come here. An object whose bytes are in memory is opened with `object_of`.

Works only in native programs.

### Functions of `ObjectKey`

```ml
/// The text of a key.
fn text(key: local ObjectKey) -> String
```

### Functions of `OpenObject`

```ml
/// What is known about the object.
fn info(open: local OpenObject) -> ObjectInfo
```

### More

- `CheckedAbout`, an opaque type. What is said about an object after it was checked: every storage can keep it. Traits: `Eq`, `Debug`, `Encode`, `Decode`.
- `ObjectKey`, an opaque type. The key of an object, which was checked. The operations of `Storage` take only this, so nothing can ask a server for the key without a text, whose address is that of the whole bucket. Traits: `Eq`, `Ord`, `Debug`, `Encode`, `Decode`.
- `OpenObject`, an opaque type. An object that is being read. `Storage.open_object` gives one, and `Storage.close_object` ends its use.

```ml
/// An upload whose key was checked.
pub type CheckedUpload = { key: ObjectKey, id: String } deriving (Eq, Debug, Codec)
// Traits: Eq, Debug, Encode, Decode

/// What a link is for.
pub type LinkPurpose =
  /// Reading an object, which a browser saves under a name if there is one.
  | ToRead { key: ObjectKey, save_as: Option[String] }

  /// Writing an object, with exactly `size` bytes if there is a number.
  | ToWrite {
    key: ObjectKey,
    about: CheckedAbout,
    only: PutCondition,
    size: Option[u64],
  }

  | ToWritePart { upload: CheckedUpload, number: usize, size: Option[u64] }
  deriving (Eq, Debug, Codec(tag: "purpose"))
// Traits: Eq, Debug, Encode, Decode

/// What to read of an object.
pub type ObjectRange = {
  from: u64,
  /// Up to the end without a number.
  count: Option[u64],
  /// Fails with `Changed` if the object has another version.
  version: Option[String],
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// Which objects a page has, in the order of their keys.
pub type ObjectSearch = {
  prefix: String,
  by_folder: Bool,
  most: usize,
  /// The `next` of the page before.
  after: Option[String],
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// What shows at the end whether all bytes of an object came as they were written.
pub type Sum =
  /// In hexadecimal digits.
  | OfSha256(String)
  | OfCrc32(u32)
  deriving (Eq, Debug)
// Traits: Eq, Debug
```

```ml
/// The next bytes of one that `object_of` made, and none at the end.
fn next_of(open: OpenObject) -> Array[u8]

/// An object whose bytes are in memory, for a handler of your own: those of `bytes` from the position `from` on, and
/// at most `count` of them.
fn object_of(
  info: ObjectInfo,
  bytes: Array[u8],
  from: u64 = 0,
  count: Option[u64] = None,
  sum: Option[Sum] = None,
) -> OpenObject
```

## `std/cloud/storage/observed`
What a program does with its files, seen in the log, in numbers, and in traces. `logged` and `measured` stand after
the line that connects. `traced` stands around the answer to each request, because its spans are parts of the
span around it.

```ml
import std/cloud/storage
import std/cloud/storage/observed
import std/observe/log

fn main() {
  with log.to_standard_error
  with storage.in_folder("photos")
  with observed.logged
  print_line("${storage.find("tea.png")?.is_some()}")
}
```

```ml
import std/cloud/storage (Storage)
import std/cloud/storage/observed as files
import std/net/http (Refusal, Request, Response)
import std/net/http/observed
import std/observe/log (Log)
import std/observe/trace (Trace)

effect App = Storage, Log, Trace

fn answer(request: Request) -> Response does App, Fail[Refusal] {
  with observed.traced(request)
  with files.traced
  match (request.method, request.path()?) {
    // What the service answers.
    _ => http.not_found()
  }
}
```

Keys are shown, because they say what was slow or failed, so a key has nothing in it that nobody may see. The bytes, what
is said about an object, and links are never shown.

Works only in native programs.

```ml
/// Runs `body`, and writes a warning into the log for everything that fails, and for what takes longer than
/// `longest`, with the key and how many bytes went. Reading an object ends when the program closes it, so what the
/// program does with the bytes counts too. That there is no object, and that somebody else wrote it, is no failure
/// here.
fn logged[T, E](
  longest: Duration = duration"2s",
  body: fn() -> T does (Storage, E),
) -> T does Storage, Log, Clock, E

/// Runs `body`, and measures its storage, for a page as `Metrics.text()` makes it:
///
/// | Measurement | What it is |
/// |---|---|
/// | `storage_operation_duration_seconds` | How long operations took, by `operation`: `put`, `get`, `info`, `list`, `copy`, `remove`, and those of an upload |
/// | `storage_bytes_total` | How many bytes were read and written, by `operation` |
/// | `storage_failures_total` | What failed, by `operation` and `failure`, such as `TimedOut` |
fn measured[T, E](body: fn() -> T does (Storage, E)) -> T does Storage, Metrics, Clock, E

/// Runs `body` with a span for everything that it does with the storage, such as `storage put`, each a part of the
/// span around this block, with the key and how many bytes went. In a service, it stands in `route.around_all` after
/// `observed.traced(request)` of `std/net/http/observed`. In `main`, where no request is around it, each would begin
/// a trace of its own.
fn traced[T, E](body: fn() -> T does (Storage, E)) -> T does Storage, Trace, E
```

## `std/core/decimal`
Exact numbers with decimal places, for money and for everything else where 0.1 + 0.2 has to be 0.3.

```ml
import std/core/decimal (Decimal)

let prices = [decimal"19.99", decimal"5", decimal"0.01"]
assert(prices.sum() == decimal"25")
assert((prices.sum() * decimal"0.19").to_fixed(2) == "4.75")
assert(decimal"10".divide(decimal"3", 2) == Some(decimal"3.33"))
assert(Decimal.parse("1,5") == Err(NotANumber))
```

### Functions of `Decimal`

```ml
/// A whole number.
///
/// ```ml
/// import std/core/decimal (Decimal)
///
/// assert("${Decimal.new(-3)}" == "-3")
/// ```
///
/// Also known as `from`, `of`, `from_int`.
fn new[N: Integer](number: N) -> Decimal

/// The number that `"${number}"` shows: `0.1` is exactly 0.1. `None` for `NaN` and the infinite
/// numbers.
fn from_f64(number: f64) -> Option[Decimal]

/// Reads a number such as `12`, `-12`, or `12.50`. Nothing else can be in the text, not even
/// spaces, and there are digits on both sides of a `.`. There is no limit for their count, and the
/// time of `*` and `divide` grows with its square: refuse long texts from strangers before.
///
/// Also known as `from_string`, `from_str`.
fn parse(text: local String) -> Decimal does Fail[NumberError]

/// The nearest `f64`. A number beyond the largest `f64` becomes infinity.
///
/// Also known as `to_float`, `to_double`.
fn to_f64(value: local Decimal) -> f64

/// The same number as an `i64`, or `None` if it has a fraction or does not fit.
/// `value.round().try_to_i64()` leaves the fraction out.
///
/// ```ml
/// import std/core/decimal
///
/// assert((decimal"12.34" * decimal"100").try_to_i64() == Some(1234))
/// assert(decimal"12.34".try_to_i64() == None)
/// ```
///
/// Also known as `to_int`, `to_integer`.
fn try_to_i64(value: local Decimal) -> Option[i64]

/// How many digits the number has after the `.`. Zeros at the end do not count: `1.50` has one.
///
/// Also known as `scale`.
fn places(value: local Decimal) -> usize

/// The number as text with exactly `places` digits after the `.`, such as `1.50`. It is rounded as
/// `round` does if it has more.
///
/// Also known as `format`.
fn to_fixed(value: local Decimal, places: usize) -> String

/// The number without its sign.
fn abs(value: local Decimal) -> Decimal

/// The nearest whole number, or the nearest number with at most `places` digits after the `.`. In
/// the middle between two, it is the one that is further from 0: `2.345` with two places is `2.35`.
///
/// ```ml
/// import std/core/decimal
///
/// assert(decimal"2.345".round(places: 2) == decimal"2.35" && decimal"2.5".round() == decimal"3")
/// ```
fn round(value: local Decimal, places: usize = 0) -> Decimal

/// `value / divisor`, rounded to `places` digits after the `.` as `round` does. `None` if
/// `divisor` is 0.
///
/// ```ml
/// import std/core/decimal
///
/// assert(decimal"100".divide(decimal"7", 3) == Some(decimal"14.286"))
/// ```
///
/// Also known as `div`, `quotient`.
fn divide(value: local Decimal, divisor: local Decimal, places: usize) -> Option[Decimal]
```

### More

- `Decimal`, an opaque type. A number with decimal places that is exact: `0.1 + 0.2 == 0.3`. It has no largest value. Also known as `BigDecimal`, `Money`, `Numeric`. Traits: `Eq`, `Ord`, `Add`, `Mul`, `Neg`, `One`, `Sub`, `Zero`, `Display`, `Debug`, `FromColumn`, `ToSql`, `FromRow`, `Encode`, `Decode`, `Shaped`, `Numeral`, `Arguments`, `Arbitrary`, `ToHtml`.

```ml
/// The number in a text of the program. The compiler checks it, so it cannot fail. `Decimal.parse`
/// reads a number from outside.
fn decimal(text: Array[String], _values: Array[Never]) -> Decimal
```

## `std/core/list`
Lists, whose first element is taken off and put on without a copy.

```ml
import std/core/list (List)

fn depth(open: List[Char], text: List[Char]) -> usize {
  match text {
    [] => open.len()
    ['(', ..rest] => depth(['(', ..open], rest)
    [_, ..rest] => depth(open, rest)
  }
}

assert(depth([], List.from_array("a(b(c".chars())) == 2)
```

`List` is for a function that takes a value apart from its front, as above, and for a stack whose
older states stay. Everything else is easier and faster with an `Array`: `to_array` makes one.

- `List[T]`, an opaque type. Elements that are linked one to the next. It has also what `Iter` gives. Also known as `LinkedList`, `Stack`. Traits: `Eq`, `Ord`, `Iter`, `Debug`, `Encode`, `Decode`, `Shaped`, `Arbitrary`.

```ml
/// The elements of an array.
///
/// Also known as `to_list`, `from_list`.
fn from_array[T](items: local Array[T]) -> List[T]

/// How many elements there are. It counts them each time.
///
/// Also known as `length`, `size`.
fn len[T](list: local List[T]) -> usize

/// Whether there are no elements.
fn is_empty[T](list: local List[T]) -> Bool

/// The first element, or `None` if there is none.
///
/// Also known as `head`, `peek`.
fn first[T](list: local List[T]) -> Option[T]

/// The elements after the first one, or none if there is none.
///
/// Also known as `tail`, `pop`.
fn rest[T](list: local List[T]) -> List[T]

/// The elements from the last one to the first.
fn reverse[T](list: local List[T]) -> List[T]

/// The smallest element, as `Iter` finds it. `Ord.min(one, other)` is the smaller one of two lists.
fn min[T: Ord](list: local List[T]) -> Option[T]

/// The largest element, as `Iter` finds it. `Ord.max(one, other)` is the larger one of two lists.
fn max[T: Ord](list: local List[T]) -> Option[T]

/// The elements in their order, in one array.
///
/// Also known as `entries`, `items`, `to_vec`.
fn to_array[T](list: local List[T]) -> Array[T]

/// The elements from the last one to the first.
///
/// Also known as `reversed`.
fn to_array_reversed[T](list: local List[T]) -> Array[T]
```

## `std/core/queue`
Queues, from which the element that came first is taken first.

```ml
import std/core/queue (Queue)

// How many steps it is from each number to 0, where a step halves it or takes 1 away.
let mut steps = Map.from_array([(10, 0)])
let mut next = Queue.new().push(10)
while let Some((number, rest)) = next.pop() {
  next = rest
  for other in [number / 2, number - 1].filter(fn(other) other >= 0) {
    if !steps.contains(other) {
      steps = steps.insert(other, steps.get_or(number, 0) + 1)
      next = next.push(other)
    }
  }
}
assert(steps.get(0) == Some(4))
```

Adding at the end and taking from the front cost the same for a long queue as for a short one. An
array would move all other elements for each one that is taken from the front.

- `Queue[T]`, an opaque type. Elements in the order in which they came. A queue has also what `Iter` gives. Also known as `Deque`, `FIFO`, `VecDeque`. Traits: `Eq`, `Iter`, `Debug`.

```ml
/// A queue without elements.
///
/// Also known as `empty`.
fn new[T]() -> Queue[T]

/// A queue of these elements, of which the first one is taken first.
fn from_array[T](items: local Array[T]) -> Queue[T]

/// How many elements there are.
///
/// Also known as `length`, `size`, `count`.
fn len[T](items: local Queue[T]) -> usize

/// Whether there are no elements.
fn is_empty[T](items: local Queue[T]) -> Bool

/// The queue with `item` at its end.
///
/// Also known as `enqueue`, `append`, `add`, `push_back`, `offer`.
fn push[T](items: Queue[T], item: T) -> Queue[T]

/// The first element and the queue without it, or `None` if there is none. From a queue that somebody
/// keeps, taking the first element again can take as long as the queue is each time: go on with the queue
/// that `pop` gives.
///
/// Also known as `dequeue`, `shift`, `pop_front`, `poll`, `first`, `peek`.
fn pop[T](items: Queue[T]) -> Option[(T, Queue[T])]
```

## `std/core/record`
The fields of records as values: `.title` names the field `title`, and any function can take it.

```ml
import std/core/record (FieldOf)

type Order = { title: String, total: i32 } deriving (Debug, Eq)

fn doubled[R](record: R, number: FieldOf[R, i32]) -> R {
  number.set(record, number.get(record) * 2)
}

let order = Order { title: "Cake", total: 5 }
assert(doubled(order, .total) == Order { title: "Cake", total: 10 })
```

The compiler knows the fields of the record, so `.totl` is a mistake that it finds, and
`doubled(order, .title)` is one as well, because a title is no number.

- `FieldOf[R, V]`, an opaque type. A field with a value of the type `V` in the record `R`, or in a record inside of it, as in `.pool.size`. Only its name after a dot makes one, so the name, `get`, and `set` belong together. also: lens, key path, property Traits: `Display`, `Debug`.

```ml
/// The names in the code, from the outside in: `["pool", "size"]` for `.pool.size`. What other
/// programs see of the record can have other names.
fn names[R, V](field: local FieldOf[R, V]) -> Array[String]

/// The value of the field in a record. As a function, with a gap: `records.map(field.get(_))`.
fn get[R, V](field: FieldOf[R, V], whole: R) -> V

/// The record with another value in the field.
fn set[R, V](field: FieldOf[R, V], whole: R, value: V) -> R
```

## `std/core/secret`
Values that nobody sees by accident, such as a password or a key.

```ml
import std/core/secret (Secret)

type Login = { name: String, password: Secret[String] } deriving (Debug)

let login = Login { name: "ada", password: Secret.new("1234") }
assert(login.debug() == "Login { name: \"ada\", password: *** }")
assert(login.password.reveal() == "1234")
```

- `Secret[T]`, an opaque type. A value that is only seen where the program asks for it with `reveal`. Its `Debug` is `***`, also inside of a record, and so in every log. It has no `Encode` and no `Display`, so a program that puts it into JSON or into a text does not compile: with `***` in its place, a file or another service would get that as the password. `==` compares two secrets, as in a test. It stops at the first difference, and somebody who can measure that finds out a password letter by letter, so what comes from outside is not compared with it, but with `crypto.is_same`. Traits: `Eq`, `Debug`, `Decode`, `Shaped`, `Arguments`.

```ml
/// Hides a value.
fn new[T](value: T) -> Secret[T]

/// The value of a secret, for the one place that needs it.
fn reveal[T](secret: Secret[T]) -> T
```

## `std/core/sorted_map`
Values that are kept in the order of their keys.

```ml
import std/core/sorted_map (SortedMap)

let mut prices = SortedMap.from_array([("tea", 3), ("bread", 2), ("milk", 1)])
assert(prices.first() == Some(("bread", 2)) && prices.last() == Some(("tea", 3)))
prices = prices.remove("bread")
assert(prices.keys() == ["milk", "tea"])
```

A `SortedMap` does what a `Map` does, with the same results, and knows its first and its last entry. It
is for programs that take the smallest or the largest key again and again, or that go through a map after
each key that comes or goes, for which a `Map` sorts its keys. Finding, adding, and removing a key takes a
time that grows with the logarithm of the number of entries, which is slower than in a `Map`.

A changed map is a new one, and whoever has the old one keeps it as it was. `map = map.insert(key,
value)` still changes the map in place if only this variable has it. A map has also what `Iter` gives,
such as `map` and `any`, where an element is a pair of a key and its value.

- `SortedMap[K, V]`, an opaque type. Values by their keys, in the order of the keys. Also known as `BTreeMap`, `TreeMap`, `OrderedMap`. Traits: `Eq`, `Ord`, `Iter`, `Debug`, `Encode`, `Decode`, `Shaped`, `Arbitrary`.

```ml
/// A map without entries.
///
/// Also known as `empty`.
fn new[K, V]() -> SortedMap[K, V]

/// The map with these pairs of a key and its value. Of several pairs with the same key, the last one
/// counts.
///
/// Also known as `from`, `from_entries`, `from_list`, `of`.
fn from_array[K: Ord, V](pairs: local Array[(K, V)]) -> SortedMap[K, V]

/// How many entries there are.
///
/// Also known as `length`, `size`, `count`.
fn len[K, V](map: local SortedMap[K, V]) -> usize

/// Whether there are no entries.
fn is_empty[K, V](map: local SortedMap[K, V]) -> Bool

/// The value of a key, or `None` if the key is not there.
///
/// Also known as `lookup`, `find`.
fn get[K: Ord, V](map: local SortedMap[K, V], key: local K) -> Option[V]

/// The value of a key, or `default` if the key is not there.
///
/// Also known as `get_or_default`, `get_default`, `unwrap_or`.
fn get_or[K: Ord, V](map: local SortedMap[K, V], key: local K, default: V) -> V

/// Whether there is a value for a key.
///
/// Also known as `contains_key`, `has`, `has_key`, `includes`.
fn contains[K: Ord, V](map: local SortedMap[K, V], key: local K) -> Bool

/// The map with `value` for `key`, in place of the one that it had.
///
/// Also known as `set`, `put`, `add`.
fn insert[K: Ord, V](map: local SortedMap[K, V], key: K, value: V) -> SortedMap[K, V]

/// The map with `value` for `key`, or with `combine(old, value)` if the key has a value already. An array
/// that is a value is copied when `combine` adds to it, or not, as with `update`.
///
/// Also known as `merge_value`, `accumulate`, `upsert`.
fn insert_with[K: Ord, V, E](
  map: local SortedMap[K, V],
  key: K,
  value: V,
  combine: fn(V, V) -> V does E,
) -> SortedMap[K, V] does E

/// The map with what `change` gives for the value of `key`, which is `None` if the key is not there.
/// In `map = map.update(key, fn(old) old.unwrap_or([]).push(item))`, the array grows in place in a
/// native program if nobody else has the map, also if it is a field, as in `state.groups`. In a browser, it is copied each
/// time, and so it is if a closure shares the variable and the function calls others: `group_by` makes groups at once.
///
/// Also known as `upsert`, `modify`, `alter`, `entry`.
fn update[K: Ord, V, E](
  map: local SortedMap[K, V],
  key: K,
  change: fn(Option[V]) -> V does E,
) -> SortedMap[K, V] does E

/// The map without `key`, or the same map if the key is not there.
///
/// Also known as `delete`, `pop`, `erase`, `without`.
fn remove[K: Ord, V](map: local SortedMap[K, V], key: local K) -> SortedMap[K, V]

/// The entry with the smallest key, or `None` if there is none.
///
/// Also known as `min`, `min_key`.
fn first[K, V](map: local SortedMap[K, V]) -> Option[(K, V)]

/// The entry with the smallest key, as `Iter.min` finds it.
fn min[K: Ord, V: Ord](map: local SortedMap[K, V]) -> Option[(K, V)]

/// The entry with the largest key, as `Iter.max` finds it.
fn max[K: Ord, V: Ord](map: local SortedMap[K, V]) -> Option[(K, V)]

/// The entry with the largest key, or `None` if there is none.
///
/// Also known as `max`, `max_key`.
fn last[K, V](map: local SortedMap[K, V]) -> Option[(K, V)]

/// The keys, in their order.
fn keys[K, V](map: local SortedMap[K, V]) -> Array[K]

/// The values, in the order of their keys.
fn values[K, V](map: local SortedMap[K, V]) -> Array[V]

/// The entries for which `condition` is true.
fn filter[K, V, E](
  map: local SortedMap[K, V],
  condition: fn((K, V)) -> Bool does E,
) -> SortedMap[K, V] does E

/// The same keys with what `change` gives for their values. `map` gives an array.
///
/// Also known as `map`, `transform_values`.
fn map_values[K, V, B, E](
  map: local SortedMap[K, V],
  change: fn(V) -> B does E,
) -> SortedMap[K, B] does E

/// The entries of both maps. If both have a key, the value of `other` counts.
///
/// Also known as `union`, `extend`, `concat`, `plus`, `put_all`.
fn merge[K: Ord, V](map: SortedMap[K, V], other: SortedMap[K, V]) -> SortedMap[K, V]

/// The entries of both maps, with `combine(mine, theirs)` for a key that both have.
///
/// Also known as `union_with`.
fn merge_with[K: Ord, V, E](
  map: SortedMap[K, V],
  other: SortedMap[K, V],
  combine: fn(V, V) -> V does E,
) -> SortedMap[K, V] does E
```

## `std/core/sorted_set`
Different values that are kept in their order.

```ml
import std/core/sorted_set (SortedSet)

// The next job is the one with the smallest time.
let mut jobs = SortedSet.from_array([(30, "report"), (10, "mail")])
jobs = jobs.insert((20, "backup"))
assert(jobs.first() == Some((10, "mail")))
jobs = jobs.remove((10, "mail"))
assert(jobs.first() == Some((20, "backup")))
```

A set is a `SortedMap` whose keys are its elements, and all that holds for one holds for the other. It
does what a `Set` does, with the same results, and knows its first and its last element.

- `SortedSet[T]`, an opaque type. Values of which no two are equal, in their order. With pairs such as `(time, job)`, `first` and `remove` take the smallest one next. Also known as `BTreeSet`, `TreeSet`, `OrderedSet`, `Heap`, `PriorityQueue`. Traits: `Eq`, `Ord`, `Iter`, `Debug`, `Encode`, `Decode`, `Shaped`, `Arbitrary`.

```ml
/// A set without elements.
///
/// Also known as `empty`.
fn new[T]() -> SortedSet[T]

/// The set of these elements. Of several equal ones, the first one stays.
///
/// Also known as `from`, `from_list`, `of`.
fn from_array[T: Ord](items: local Array[T]) -> SortedSet[T]

/// How many elements there are.
///
/// Also known as `length`, `size`, `count`.
fn len[T](set: local SortedSet[T]) -> usize

/// Whether there are no elements.
fn is_empty[T](set: local SortedSet[T]) -> Bool

/// Whether `item` is in the set.
///
/// Also known as `has`, `includes`.
fn contains[T: Ord](set: local SortedSet[T], item: local T) -> Bool

/// The set with `item`. If it is there already, the set is the same.
///
/// Also known as `add`, `push`, `put`.
fn insert[T: Ord](set: local SortedSet[T], item: T) -> SortedSet[T]

/// The set without `item`, or the same set if the item is not there.
///
/// Also known as `delete`, `discard`, `erase`.
fn remove[T: Ord](set: local SortedSet[T], item: local T) -> SortedSet[T]

/// The smallest element, or `None` if there is none.
///
/// Also known as `min`.
fn first[T](set: local SortedSet[T]) -> Option[T]

/// The largest element, or `None` if there is none.
///
/// Also known as `max`.
fn last[T](set: local SortedSet[T]) -> Option[T]

/// The smallest element, as `Iter.min` finds it.
fn min[T: Ord](set: local SortedSet[T]) -> Option[T]

/// The largest element, as `Iter.max` finds it.
fn max[T: Ord](set: local SortedSet[T]) -> Option[T]

/// The elements, in their order.
///
/// Also known as `values`, `to_list`.
fn to_array[T](set: local SortedSet[T]) -> Array[T]

/// The elements for which `condition` is true.
fn filter[T, E](
  set: local SortedSet[T],
  condition: fn(T) -> Bool does E,
) -> SortedSet[T] does E

/// The elements that are in one of the sets or in both.
///
/// Also known as `merge`, `plus`, `add`, `extend`, `bit_or`.
fn union[T: Ord](set: SortedSet[T], other: SortedSet[T]) -> SortedSet[T]

/// The elements that are in both sets.
///
/// Also known as `intersect`, `bit_and`.
fn intersection[T: Ord](set: local SortedSet[T], other: local SortedSet[T]) -> SortedSet[T]

/// The elements that are not in `other`.
///
/// Also known as `minus`, `sub`, `subtract`, `except`.
fn difference[T: Ord](set: SortedSet[T], other: local SortedSet[T]) -> SortedSet[T]

/// Whether all elements are in `other` too.
///
/// Also known as `is_subset_of`.
fn is_subset[T: Ord](set: local SortedSet[T], other: local SortedSet[T]) -> Bool

/// Whether no element is in both sets.
fn is_disjoint[T: Ord](set: local SortedSet[T], other: local SortedSet[T]) -> Bool
```

## `std/core/steps`
Values that are steps, such as the path of an address, and the texts that write them.

```ml
import std/core/steps (Steps)

/// The key of a file in a storage: `key"/photos/${person}/${number}"`.
opaque type Key = Array[String]

impl Steps for Key {}

fn key(text: Array[String], values: Array[String] from Display) -> Key {
  Key(steps.put_together(text, values))
}

fn owner(key: Key) -> Option[String] {
  match key {
    key"/photos/${person}/${_}" => Some(person)
    _ => None
  }
}

assert(owner(key"/photos/ada/${7}") == Some("ada"))
```

```ml
/// An opaque type around an `Array[String]` whose tag puts each value into one step of its own. The same text with the tag
/// then takes such a value apart in a pattern, where each `${name}` is one step.
pub trait Steps {}
```

```ml
/// The steps that a text with a tag writes, for the function of the tag. The fixed text is cut at each `/`, and each value is
/// one step, whatever is in it.
fn put_together(text: Array[String], values: Array[String]) -> Array[String]
```

## `std/core/stream`
Values that come one after the other, such as the lines of a file, the rows of a query, or the
messages of a channel, and bytes that are written in parts.

```ml
import std/core/stream (Stream)

fn main() {
  let numbers = Stream.from_items([3, 8, 12, 5])
  for large in numbers.filter(fn(number) number > 4).take(2) {
    print_line("${large}")
  }
}
```

### Many values together

```ml
/// Arrays of `size` values each, and what is left in the last one. Panics if `size` is zero.
///
/// Also known as `batch`, `window`, `buffer`.
fn chunks[T, E](stream: Stream[T, E], size: usize) -> Stream[Array[T], E]

/// `add` of all values, one after the other: at first with `start`, and then with what it gave.
/// A closure that is written in the call can add to an array without copying it each time, as in
/// `Iter.fold`.
///
/// Also known as `reduce`.
fn fold[T, B, E](stream: Stream[T, E], start: B, add: fn(B, T) -> B does E) -> B does E

/// All values together, or `None` if there are more than `most`, so that no stream from outside
/// fills the memory.
///
/// Also known as `collect`, `to_list`.
fn to_array[T, E](stream: Stream[T, E], most: usize = 100000) -> Option[Array[T]] does E

/// All bytes together, or `None` if there are more than `most_bytes`.
fn to_bytes[E](
  bytes: Stream[Array[u8], E],
  most_bytes: usize = 16777216,
) -> Option[Array[u8]] does E

/// The lines of a text in UTF-8 that comes in parts, without their ends, which are `\n` or `\r\n`.
/// Bytes that are no UTF-8 become `U+FFFD`. A line of more than `most_bytes` comes in several pieces,
/// so that a text without line ends does not fill the memory; with less than 4, characters are cut. Panics if
/// `most_bytes` is 0.
///
/// Also known as `read_lines`, `split_lines`.
fn lines[E](
  bytes: Stream[Array[u8], E],
  most_bytes: usize = 1048576,
) -> Stream[String, E]
```

### Two streams as one

- `Writer[E]`, an opaque type. Where bytes are written in parts, such as a file, the answer to a request, or an archive. A function that makes one passes it to a block, and what was written is complete when the block ends. `E` are the effects of writing. What packs the bytes on their way, such as `zip.create` and `compress.writer`, can only do what `out` does. If it has to read a file or a table as well, give it a writer of your own, which leaves room for that: ```ml import std/core/stream (Writer) import std/encoding/compress import std/net/http (HttpStream, Request, Response) import std/system/files (FileError, Files) fn log(_request: Request) -> Response does HttpStream, Files, Fail[FileError] { with out = http.stream_answer("application/gzip") with packed = compress.writer(Gzip, Writer.new(fn(bytes) out.write(bytes))) for part in files.parts("server.log")? { packed.write(part)? } } ``` Also known as `Sink`, `OutputStream`.

```ml
/// The values of `stream`, and then those of `after`, which nobody reads before: what is there now, and then
/// each change.
///
/// ```ml
/// import std/core/stream (Stream)
///
/// let all = Stream.from_items([1, 2]).concat(Stream.from_items([3]))
/// assert(all.to_array() == Some([1, 2, 3]))
/// ```
///
/// Also known as `chain`, `then`, `followed_by`, `append`, `start_with`.
fn concat[T, E](stream: Stream[T, E], after: Stream[T, E]) -> Stream[T, E]

/// Pairs of the values that both streams give at the same position, up to the end of the shorter one.
/// Both streams are closed then.
///
/// ```ml
/// import std/core/stream (Stream)
///
/// let pairs = Stream.from_items(["a", "b"]).zip(Stream.from_items([1, 2, 3]))
/// assert(pairs.to_array() == Some([("a", 1), ("b", 2)]))
/// ```
///
/// Also known as `pair`, `combine`.
fn zip[A, B, E](stream: Stream[A, E], others: Stream[B, E]) -> Stream[(A, B), E]
```

### Functions of `Stream`

```ml
/// A stream of something that it opens outside of the program, such as a file. `open` runs before the
/// first value is read, `next` gives a value or `None` at the end, and `close` runs once, at the end
/// or when nobody wants more, but not if `open` never ran: what is open already goes to `unfold`.
///
/// ```ml
/// import std/core/stream (Stream)
/// import std/system/files (FileError, Files)
///
/// fn lines(path: String) -> Stream[String, (Files, Fail[FileError])] {
///   Stream.new(
///     fn() files.open(path, Read)?,
///     fn(file) file.read_line()?,
///     fn(file) file.close(),
///   )
/// }
/// ```
fn new[S, T, E](
  open: kept fn() -> S does E,
  next: kept fn(S) -> Option[T] does E,
  close: kept fn(S) -> Unit does E,
) -> Stream[T, E]

/// A stream that is calculated step by step: `next` gets what it remembers, at first `start`, and
/// gives a value and what to remember now, or `None` at the end. `close` runs once, at the end or
/// when nobody wants more, for what `next` reads from. If `next` fails, that is what it remembered then, or
/// some values before. So `next` opens nothing: that is what `new` is for.
///
/// ```ml
/// import std/core/stream (Stream)
///
/// let powers = Stream.unfold(1, fn(number) Some((number, number * 2)), fn(_) ())
/// assert(powers.take(5).to_array() == Some([1, 2, 4, 8, 16]))
/// ```
///
/// Also known as `generate`, `iterate`, `scan`.
fn unfold[S, T, E](
  start: S,
  next: kept fn(S) -> Option[(T, S)] does E,
  close: kept fn(S) -> Unit does E,
) -> Stream[T, E]

/// The items of an array, a range, a map, or anything else that `for` goes through.
///
/// Also known as `from_array`, `of`, `iter`.
fn from_items[I: Iter, E](items: I) -> Stream[I.Item, E]

/// The first value and the stream after it, or `None` at the end. `for` does all of this by itself. This is for code
/// that cannot be a loop, such as one that reads two streams in turns.
///
/// Whoever calls it holds one stream at a time, and closes that at the end with `close`: the one after the last
/// value, also after `None` and after a failure. After a failure, or if a task stops waiting, as by `async.timeout`, the
/// stream can be asked again. What was read from outside for a part of a value, as `chunks` and `lines` do it, is lost
/// then.
///
/// ```ml
/// import std/core/stream (Stream)
///
/// let numbers = Stream.from_items([1, 2, 3])
/// let Some((first, rest)) = numbers.next() else { panic("there are none") }
/// assert(first == 1)
/// assert(rest.to_array() == Some([2, 3]))
/// assert(numbers.to_array() == Some([1, 2, 3]))
/// ```
///
/// Also known as `uncons`, `head`, `pop`, `step`.
fn next[T, E](stream: Stream[T, E]) -> Option[(T, Stream[T, E])] does E

/// Closes what is open in the stream, also if its task is cancelled meanwhile. A loop does it by itself: only code that
/// calls `next` needs it, once for the stream that it has at its end.
fn close[T, E](stream: Stream[T, E]) -> Unit does E

/// A stream of `change` of each value.
fn map[A, B, E](stream: Stream[A, E], change: kept fn(A) -> B does E) -> Stream[B, E]

/// The values for which `condition` holds.
///
/// Also known as `where`, `select`.
fn filter[T, E](stream: Stream[T, E], condition: kept fn(T) -> Bool does E) -> Stream[T, E]

/// The first `count` values. The stream is closed after them, and no value more is read.
///
/// Also known as `limit`, `first`.
fn take[T, E](stream: Stream[T, E], count: usize) -> Stream[T, E]

/// The values after the first `count`, which are read and dropped when the first value is asked for.
///
/// ```ml
/// import std/core/stream (Stream)
///
/// assert(Stream.from_items(1..=5).skip(3).to_array() == Some([4, 5]))
/// ```
///
/// Also known as `drop`, `offset`.
fn skip[T, E](stream: Stream[T, E], count: usize) -> Stream[T, E]

/// The values before the first one for which `condition` is false. That one is read and lost, and the
/// stream is closed after it.
///
/// ```ml
/// import std/core/stream (Stream)
///
/// let powers = Stream.unfold(1, fn(number) Some((number, number * 2)), fn(_) ())
/// assert(powers.take_while(fn(number) number < 10).to_array() == Some([1, 2, 4, 8]))
/// ```
///
/// Also known as `take_until`.
fn take_while[T, E](
  stream: Stream[T, E],
  condition: kept fn(T) -> Bool does E,
) -> Stream[T, E]

/// Pairs of each position and its value. The first position is 0.
///
/// ```ml
/// import std/core/stream (Stream)
///
/// assert(Stream.from_items(["a", "b"]).enumerate().to_array() == Some([(0, "a"), (1, "b")]))
/// ```
///
/// Also known as `with_index`, `indexed`.
fn enumerate[T, E](stream: Stream[T, E]) -> Stream[(usize, T), E]

/// Changes each value into an array, and gives the elements of all of them, one after the other.
///
/// ```ml
/// import std/core/stream (Stream)
///
/// let words = Stream.from_items(["a b", "", "c"]).flat_map(fn(line) line.words())
/// assert(words.to_array() == Some(["a", "b", "c"]))
/// ```
///
/// Also known as `concat_map`, `flatten`, `select_many`.
fn flat_map[A, B, E](
  stream: Stream[A, E],
  change: kept fn(A) -> Array[B] does E,
) -> Stream[B, E]

/// The same values with another error: `change` makes one of what goes wrong.
fn map_err[T, X, Y, E](
  stream: Stream[T, (Fail[X], E)],
  change: kept fn(X) -> Y,
) -> Stream[T, (Fail[Y], E)]
```

### Functions of `Writer`

```ml
/// A writer that gives each part to `write`.
fn new[E](write: kept fn(Array[u8]) -> Unit does E) -> Writer[E]

/// All bytes that `body` writes, for what fits into the memory:
/// `let page = Writer.in_memory(fn(out) out.write_text("<p>Hello</p>"))`
///
/// Several tasks can write at once. Each part stays whole then, and those of one task are in their order.
///
/// Also known as `buffer`, `BytesIO`, `to_bytes`.
fn in_memory[E](body: fn(Writer[E]) -> Unit does E) -> Array[u8] does E

/// Writes the next bytes.
fn write[E](out: Writer[E], bytes: Array[u8]) -> Unit does E

/// Writes a text as UTF-8.
fn write_text[E](out: Writer[E], text: String) -> Unit does E
```

### More

- `Stream[T, E]`, an opaque type. Values that come one after the other. A `for` loop goes through them and closes what is open, however it ends. Only one of them is in memory at a time. A stream is a value that says how to begin. So two loops through `files.lines("server.log")` read the file twice. Who wants its values twice and reads them once puts them into an array with `to_array`. What comes from outside and cannot begin again, such as the values of a channel, gives a second loop what is left of it. `E` are the effects of reading the next value. If a `Fail` is among them, the loop needs a `?`: `for line in files.lines("server.log")? { .. }`. Also known as `Iterator`, `Generator`, `Observable`, `AsyncIterable`. Traits: `Debug`.

## `std/crypto`
Cryptography where nothing is left to choose: hiding bytes with a key, digests, and comparing
secrets. `std/crypto/passwords` keeps passwords, `std/crypto/jwt` makes signed tokens, and
`std/crypto/keys` signs with a pair of keys.

```ml
import std/crypto (Key)
import std/system/random (Random)

fn main() -> Unit does Random, Console {
  let key = Key.new()
  let sealed = key.seal("a letter".to_bytes(), bound: "customer 7")
  assert(key.open(sealed, bound: "customer 7") == Some("a letter".to_bytes()))
  assert(key.open(sealed, bound: "customer 8") == None)
}
```

There is one way to hide bytes, and no other algorithm or nonce to choose. What a format of others
asks for beyond digests, HMAC, and signatures is not here, and neither are certificates: TLS is in
`std/net/http`.

Works only in native programs.

### Functions of `Key`

```ml
/// A new random key.
///
/// Also known as `generate`, `random`, `new_key`.
fn new() -> Key does Random

/// The key in a text of `to_text` or of `openssl rand -base64 32`, or several with a `,` between
/// them, of which the first one seals and all open. Both forms of base64 are read, with and without
/// `=` at the end.
///
/// Also known as `from_text`, `from_base64`.
fn parse(text: local String) -> Key does Fail[KeyError]

/// The key as text for `parse`, to keep in a file or a variable of the environment. Whoever sees it
/// can open everything, so the file is one that only the user can read.
fn to_text(key: local Key) -> String

/// A key from its 32 bytes, or `None` if there are more or fewer.
fn from_bytes(bytes: local Array[u8]) -> Option[Key]

/// The 32 bytes of the key that seals.
fn to_bytes(key: local Key) -> Array[u8]

/// Another key for each `purpose`, always the same one for the same purpose. So a program keeps
/// one secret, and no key is used for two things. Who has the new key cannot find `key`.
///
/// Also known as `hkdf`, `subkey`.
fn derive(key: local Key, purpose: local String) -> Key

/// `bytes` hidden, so that only who has the key can read them, and nobody can change them without
/// the key. The same bytes look different each time, and are 29 bytes longer.
///
/// `bound` says what they belong to. It is not hidden and not in the result, but `open` needs the
/// same: with the number of a customer there, nobody can put what belongs to one customer in the place
/// of what belongs to another one.
///
/// A key is good for four thousand million calls, and one of `derive` for as many again.
///
/// Also known as `encrypt`.
fn seal(
  key: local Key,
  bytes: local Array[u8],
  bound: local String = "",
) -> Array[u8] does Random

/// The bytes that `seal` hid, or `None` if the key or `bound` is another one, or if anything was
/// changed.
///
/// Also known as `decrypt`, `unseal`.
fn open(
  key: local Key,
  sealed: local Array[u8],
  bound: local String = "",
) -> Option[Array[u8]]

/// `seal` for bytes that come in parts, such as those of a large file, of which one is in memory.
/// Nobody can leave a part out, change its place, or cut the end off without `open_stream` seeing
/// it. What it makes is for `open_stream` only, and for `AES256_GCM_HKDF_4KB` of Tink, which other
/// languages have.
///
/// ```ml
/// import std/crypto (Key)
/// import std/system/files (FileError, Files)
/// import std/system/random (Random)
///
/// fn back_up(key: Key) -> Unit does Files, Random, Fail[FileError] {
///   with file = files.write("orders.sealed")?
///   for part in key.seal_stream(files.parts("orders.db"))? { file.write(part)? }
/// }
/// ```
fn seal_stream[E](
  key: Key,
  bytes: Stream[Array[u8], E],
  bound: String = "",
) -> Stream[Array[u8], (Random, E)]

/// The bytes that `seal_stream` hid, in parts. Each part is genuine, but only the end of the stream
/// shows that nothing is missing: a program that writes them into a file keeps the file only then.
fn open_stream[E](
  key: Key,
  sealed: Stream[Array[u8], E],
  bound: String = "",
) -> Stream[Array[u8], (Fail[KeyError], E)]
```

### More

- `Key`, an opaque type. A secret key that hides bytes. It never shows itself: its `Debug` is `Key(***)`, it has no `Encode`, and its memory is overwritten when it is freed. Changing it needs no other code. The text of a key can have several with a `,` between them: the first one seals, and each of them opens. So a new key goes in front, and the old one goes when nothing that it sealed is left. Traits: `Eq`, `Ord`, `Debug`, `Decode`, `Shaped`.

```ml
/// What makes a digest.
pub type Hash =
  /// 32 bytes. The usual one.
  | Sha256
  /// 48 bytes.
  | Sha384
  /// 64 bytes.
  | Sha512
  /// 20 bytes, for old formats that ask for it. People have made two files with the same SHA-1, so
  /// it does not show that a file is the right one.
  | Sha1
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// Why something is not a key, or not the right one. It has nothing of the text, which may be almost
/// all of the key.
pub type KeyError =
  /// It does not have the form of a key, for this reason.
  | NotAKey(String)

  /// It has this many bytes, and a `Key` has 32.
  | WrongLength(usize)

  /// A secret for signing has this many bytes, and with fewer than `least` somebody could guess it.
  | TooShort { bytes: usize, least: usize }

  /// It is a key, but another one or another `bound` sealed this, or this was changed or cut off.
  /// Which of these it is cannot be known.
  | WrongKey
  deriving (Eq, Debug)
// Traits: Eq, Display, Debug, CanRetry
```

```ml
/// The digest of `bytes`: a few bytes that are others as soon as one bit is another. It is fast, so
/// it is not for passwords, which `std/crypto/passwords` is for.
///
/// Also known as `hash`, `sha256`, `sha512`, `sha1`, `checksum`.
fn digest(hash: Hash, bytes: local Array[u8]) -> Array[u8]

/// The digest of bytes that come in parts, such as those of a large file, of which only one part is
/// in memory: `crypto.digest_stream(Sha256, files.parts(path))?`.
fn digest_stream[E](hash: Hash, bytes: Stream[Array[u8], E]) -> Array[u8] does E

/// The HMAC of `bytes` with the secret `key`, which can have any length: a digest that only who has
/// the key can make, as for the signature of a webhook. Compare it with `is_same`.
///
/// Also known as `hmac_sha256`, `mac`.
fn hmac(hash: Hash, key: local Array[u8], bytes: local Array[u8]) -> Array[u8]

/// Whether two arrays have the same bytes. The time it takes says nothing about where they differ,
/// so it is the way to compare what someone sent with a secret. It can say how long the secret is.
///
/// Also known as `constant_time_eq`, `timing_safe_equal`, `compare_digest`.
fn is_same(bytes: local Array[u8], others: local Array[u8]) -> Bool
```

## `std/crypto/jwt`
Signed tokens (JSON Web Tokens, RFC 7519): short texts that say who someone is and until when,
which only the holder of a key can make, and everybody can read.

```ml
import std/time (Clock, Duration)
import std/crypto/jwt (Claims, TokenKey)
import std/crypto/keys (PrivateKey)
import std/system/random (Random)

fn main() -> Unit does Clock, Random, Console {
  let key = TokenKey.signing(PrivateKey.new(Ed25519), "https://board.example.com")
  let token = jwt.sign(Claims.new("ada", "orders", Duration.hours(1)), key)
  print_line("${jwt.check(token, [key], "orders").map(fn(claims) claims.subject).debug()}")
  print_line("${jwt.check(token, [key], "photos").is_err()}")
}
```

Encrypted tokens are not there: what nobody should read stays on the server, or is sealed with a
`Key` of `std/crypto`. For the tokens of a provider of accounts, `std/web/oauth/bearer` asks for its keys.

Works only in native programs.

### Functions of `Claims`

```ml
/// Claims about `subject` for the service `audience`, from now until `lives` is over, to change as
/// in `{ ..claims, issuer: Some(name) }`. Whoever has the token can use it until then, and can read all of it, so it ends soon and
/// holds no secret.
fn new(subject: String, audience: String, lives: Duration) -> Claims does Clock
```

### Functions of `TokenKey`

```ml
/// A key from a secret that both sides have (HS256, HS384, or HS512). It fails if the secret is shorter
/// than the digest, because who has one token could then try secrets until one fits. `id` is the name
/// that its tokens have for it (`kid`). Panics for `Sha1`.
///
/// Also known as `hs256`, `from_secret`.
fn shared(
  secret: local Array[u8],
  issuer: String,
  id: Option[String] = None,
  hash: Hash = Sha256,
) -> TokenKey does Fail[KeyError]

/// A key that signs and checks: EdDSA for `Ed25519`, ES256 for `P256`, ES384 for `P384`, and RS256 for
/// `Rsa`, or what `scheme` says instead for `Rsa`. `id` is the name that its tokens have for it (`kid`),
/// so that others know which of several keys to check with. Panics for a scheme of another kind of key.
fn signing(
  key: PrivateKey,
  issuer: String,
  id: Option[String] = None,
  scheme: Option[Scheme] = None,
) -> TokenKey

/// A key that only checks, with the parameters of `signing`. With an `id`, it takes no token that names
/// another one.
fn checking(
  key: PublicKey,
  issuer: String,
  id: Option[String] = None,
  scheme: Option[Scheme] = None,
) -> TokenKey

/// The keys that an issuer publishes to check its tokens with (JSON Web Key Set, RFC 7517).
///
/// What is no such key is left out: keys that are not for signatures or not for the algorithm that
/// they name, those that name another issuer, as some of Microsoft do, those of a kind that this module
/// does not know, and all after the first hundred. So the result can be empty.
///
/// Also known as `jwks`, `key_set`.
fn from_json(set: Value, issuer: String) -> Array[TokenKey]

/// The public halves of these keys as such a set, for others who check the tokens that this program
/// signs. A secret that both sides have is left out.
fn to_json(keys: Array[TokenKey]) -> Value
```

### More

- `TokenKey`, an opaque type. A key for the tokens of one issuer. It has one algorithm, in which the token has no say, and takes only tokens that name its issuer (`iss`), so that no issuer can speak for another one when a program has the keys of several. To change a key, `jwt.check` takes the old one beside the new one until the last token of the old one has ended. Also known as `SigningKey`, `CheckingKey`, `Jwk`. Traits: `Debug`.

```ml
/// What a token says.
pub type Claims = {
  /// Who it is about (`sub`).
  subject: Option[String],

  /// Who made it (`iss`). `sign` fills it in with the issuer of its key.
  issuer: Option[String],

  /// Who it is for (`aud`).
  audience: Array[String],

  /// When it ends (`exp`), in whole seconds. This and the other times are of the years 1970 to 9999: `check` takes no
  /// token with another one.
  expires: Option[Time],

  /// When it begins (`nbf`).
  not_before: Option[Time],

  /// When it was made (`iat`).
  issued: Option[Time],

  /// Its own name (`jti`).
  id: Option[String],

  /// Everything else, in its order, and a number with all of its digits. `sign` leaves out what has a
  /// field of its own above, and a name that was there before.
  more: Array[(String, Value)],
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// Why a token was refused. Only a token whose signature is right gives another one than
/// `NotGenuine`.
pub type TokenError =
  /// None of the keys made it, it was changed, or it is not a token.
  | NotGenuine

  /// It ended at this time.
  | Expired(Time)

  /// It begins at this time.
  | NotYetValid(Time)

  /// It has no end.
  | NoEnd

  /// It is for someone else.
  | WrongAudience

  /// The key belongs to another issuer than the token names.
  | WrongIssuer

  /// It is for another use, such as `refresh+jwt`.
  | WrongKind

  /// It is genuine, but a claim does not have the form that RFC 7519 says.
  | Unreadable
  deriving (Eq, Debug)
// Traits: Eq, Display, Debug, CanRetry
```

```ml
/// What a token says, after everything about it was checked: that one of `keys` made it, with the
/// algorithm of the key and for its issuer; that it is for `audience`, which is the name of this
/// service, and of this `kind`, in small or capital letters; and that it has begun and not ended.
///
/// `needs_end: false` also takes tokens that never end. `leeway` is how much the clock of the issuer may
/// differ.
///
/// Also known as `verify`, `decode`, `parse`.
fn check(
  token: local String,
  keys: local Array[TokenKey],
  audience: local String,
  kind: local String = "JWT",
  needs_end: Bool = true,
  leeway: Duration = duration"60s",
) -> Claims does Clock, Fail[TokenError]

/// A token that says `claims`, signed with `key`, and with its issuer if they name none. Its `kind`
/// (`typ`) is for programs that make tokens for several uses, such as `refresh+jwt`: `check` takes only
/// the kind that it was asked for. Panics for a key that only checks, and for claims that name another
/// issuer than the key.
///
/// Also known as `encode`, `issue`.
fn sign(claims: Claims, key: local TokenKey, kind: String = "JWT") -> String does Random
```

## `std/crypto/keys`
Pairs of keys for signatures: who has the private key signs, and everybody with the public one
can check it. Both are read from and written to the files of OpenSSL.

```ml
import std/crypto/keys (PrivateKey)
import std/system/random (Random)

fn main() -> Unit does Random, Console {
  let key = PrivateKey.new(Ed25519)
  let signature = key.sign("tea for two".to_bytes())
  print_line(key.public_key().to_pem())
  assert(key.public_key().verify("tea for two".to_bytes(), signature))
  assert(!key.public_key().verify("tea for ten".to_bytes(), signature))
}
```

There is no way to agree on a secret with the key of somebody else (ECDH). To send something that
only they can read, use a connection with TLS, which does it, or a tool such as `age`.

Works only in native programs.

### Functions of `PrivateKey`

```ml
/// A new random key. Panics for `Rsa`, which only other programs make:
/// `openssl genpkey -algorithm RSA -pkeyopt rsa_keygen_bits:3072` prints one for `from_pem`.
///
/// Also known as `generate`, `random`.
fn new(kind: KeyKind) -> PrivateKey does Random

/// What the key was made with.
fn kind(key: local PrivateKey) -> KeyKind

/// The other half of the pair, for those who check signatures.
fn public_key(key: PrivateKey) -> PublicKey

/// The signature of `bytes`, which shows that who has the key has seen them. Without `scheme`, it is
/// `EdDsa` for `Ed25519`, `EcDsaDer` for `P256` and `P384`, and `RsaPkcs1(Sha256)` for `Rsa`, as most
/// other programs have it. Panics for a scheme of another kind of key, and for one with `Sha1`.
///
/// ECDSA and PSS take random bytes from the system itself, also under another handler of `Random`,
/// because bytes that somebody can guess would give the key away.
fn sign(
  key: local PrivateKey,
  bytes: local Array[u8],
  scheme: Option[Scheme] = None,
) -> Array[u8] does Random

/// The key in a file with `PRIVATE KEY`, `EC PRIVATE KEY`, or `RSA PRIVATE KEY`, without a password.
///
/// Also known as `parse`, `load`.
fn from_pem(text: local String) -> PrivateKey does Fail[KeyError]

/// The key as a file with `PRIVATE KEY`, which OpenSSL and most others read.
fn to_pem(key: local PrivateKey) -> String

/// The key in the bytes of such a file: PKCS#8, PKCS#1 for RSA, or the form of SEC 1 for `P256` and
/// `P384`.
fn from_der(bytes: local Array[u8]) -> PrivateKey does Fail[KeyError]

/// The bytes of a file with the key (PKCS#8).
fn to_der(key: local PrivateKey) -> Array[u8]

/// A key from its plain bytes: 32 for `Ed25519` and `P256`, 48 for `P384`, and the DER of PKCS#1 for
/// `Rsa`. `None` if they are not a key of this kind.
fn from_bytes(kind: KeyKind, bytes: local Array[u8]) -> Option[PrivateKey]

/// The plain bytes, as `from_bytes` reads them.
fn to_bytes(key: local PrivateKey) -> Array[u8]
```

### Functions of `PublicKey`

```ml
/// What the key was made with.
fn kind(key: local PublicKey) -> KeyKind

/// Whether `signature` was made of `bytes` with the other half of `key`. Without `scheme` it is the
/// one of `PrivateKey.sign`. A scheme for another kind of key is `false`.
fn verify(
  key: local PublicKey,
  bytes: local Array[u8],
  signature: local Array[u8],
  scheme: Option[Scheme] = None,
) -> Bool

/// The key in a file with `PUBLIC KEY` or `RSA PUBLIC KEY`.
///
/// Also known as `parse`, `load`.
fn from_pem(text: local String) -> PublicKey does Fail[KeyError]

/// The key as a file with `PUBLIC KEY`, which OpenSSL and most others read.
fn to_pem(key: local PublicKey) -> String

/// The key in the bytes of such a file (SubjectPublicKeyInfo, or PKCS#1 for RSA).
fn from_der(bytes: local Array[u8]) -> PublicKey does Fail[KeyError]

/// The bytes of a file with the key (SubjectPublicKeyInfo).
fn to_der(key: local PublicKey) -> Array[u8]

/// A key from its plain bytes: 32 for `Ed25519`, the point with the byte 4 in front for `P256` (65
/// bytes) and `P384` (97 bytes), and the DER of PKCS#1 for `Rsa`. `None` if they do not have this
/// form, or if they are RSA numbers with which nothing can be checked. That a point lies on its curve is not looked at:
/// with one that does not, `verify` is always `false`.
fn from_bytes(kind: KeyKind, bytes: local Array[u8]) -> Option[PublicKey]

/// The plain bytes, as `from_bytes` reads them.
fn to_bytes(key: local PublicKey) -> Array[u8]

/// An RSA key from its two numbers, the first byte first, as other formats have them.
fn from_rsa(modulus: local Array[u8], exponent: local Array[u8]) -> Option[PublicKey]

/// The two numbers of an RSA key, the first byte first, or `None` for a key of another kind.
fn rsa_numbers(key: local PublicKey) -> Option[(Array[u8], Array[u8])]
```

### More

- `PrivateKey`, an opaque type. The secret half of a pair of keys. It never shows itself: its `Debug` has only its kind, it has no `Encode`, and its memory is overwritten when it is freed. Also known as `SigningKey`, `KeyPair`. Traits: `Debug`.
- `PublicKey`, an opaque type. The half of a pair of keys that everyone can have. It checks signatures. Also known as `VerifyingKey`. Traits: `Eq`, `Debug`.

```ml
/// What a pair of keys is made with.
pub type KeyKind =
  /// The one to choose if nobody else has a say: small, fast, and with one way to sign.
  | Ed25519

  /// ECDSA on the curve P-256 of NIST, for others who ask for it.
  | P256

  /// The same on the larger curve P-384.
  | P384

  /// Keys of 2048 to 4096 bits can sign, if their exponent is 65537 or more and the bits are a multiple of 512, as
  /// `openssl` makes them. Those of up to 8192 bits can check.
  | Rsa
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// How a signature is made, and how it is written.
pub type Scheme =
  /// The one for `Ed25519`.
  | EdDsa

  /// The two numbers of ECDSA one after the other, as in tokens and in WebCrypto: with SHA-256 for
  /// `P256`, and with SHA-384 for `P384`.
  | EcDsaFixed

  /// The same numbers as DER, as in certificates, in OpenSSL, and in most libraries.
  | EcDsaDer

  /// RSA with the padding of PKCS#1 version 1.5, which most formats have.
  | RsaPkcs1(Hash)

  /// RSA with the padding PSS, whose salt is as long as the digest.
  | RsaPss(Hash)
  deriving (Eq, Debug)
// Traits: Eq, Debug
```

## `std/crypto/passwords`
What a service keeps of a password, so that who steals it does not learn the password.

```ml
import std/async (Async)
import std/crypto/passwords
import std/system/random (Random)

fn main() -> Unit does Random, Async, Console {
  let kept = passwords.hash("correct horse")
  assert(passwords.matches("correct horse", Some(kept)))
  assert(!passwords.matches("battery staple", Some(kept)))
  assert(!passwords.needs_new(kept))
}
```

There is no bcrypt and no scrypt: `matches` is `false` for their texts. A service that has some asks
for a new password.

Works only in native programs.

```ml
/// A function that makes a key of a password slowly, and how much work that is. The more work, the
/// fewer passwords can someone try who has stolen the hashes.
pub type PasswordMethod =
  /// Argon2id (RFC 9106), which also needs much memory for each try: `memory` in KiB, at least 8 for
  /// each lane, `passes` over it, and `lanes` that could be worked on at once.
  | Argon2id { memory: u32, passes: u32, lanes: u32 }
  /// PBKDF2 with HMAC, for systems that ask for it. OWASP says at least 600000 rounds with SHA-256
  /// and 220000 with SHA-512.
  | Pbkdf2 { hash: Hash, rounds: u32 }
  deriving (Eq, Debug)
// Traits: Eq, Debug
```

```ml
/// A text to keep instead of `password`, for `matches`. It has a random salt, so the same password
/// gives another text each time. It takes some hundredths of a second on purpose, and other tasks
/// run meanwhile.
///
/// Without `method`, it is Argon2id with 19 MiB and 2 passes. Panics for a method that is no work, or
/// more than some seconds of it. An `é` can be one character or two, so the same password from another
/// keyboard can be another text; the library takes it as it is.
fn hash(
  password: local String,
  method: Option[PasswordMethod] = None,
) -> String does Random, Async

/// Whether `stored` was made of `password`. It is an `Option` because the store has nothing for an
/// unknown name: `None` is `false`, and takes as long as a text of `hash`, so that nobody can find out
/// from the time which names exist. So does a text that cannot be read. A text with another method
/// takes its own time, which gives its name away until `needs_new` replaced it.
///
/// It reads what `hash` makes in every version, and the texts of other systems for Argon2id and PBKDF2
/// in the usual form, `$argon2id$...` and `$pbkdf2-sha256$...`. Other tasks run meanwhile.
///
/// Also known as `verify`, `check`, `compare`.
fn matches(password: local String, stored: local Option[String]) -> Bool does Async

/// Whether `hash` should be made again, because it has less work than `method` or another function, or
/// cannot be read. A service asks this after `matches`, when it has the password, and then keeps a new
/// hash. The work of Argon2id is its memory times its passes, and less than 7 MiB of memory is too
/// little unless the method has less itself.
///
/// Also known as `needs_rehash`.
fn needs_new(hash: local String, method: Option[PasswordMethod] = None) -> Bool

/// `length` bytes made of a password, to use as a key. The same password and `salt` give the same key,
/// so the salt is kept, and is 16 random bytes for each password. Other tasks run meanwhile.
///
/// Panics as `hash` does, for no bytes and for more than 1024, and with Argon2id for a salt below 8
/// bytes and a key below 4 bytes.
///
/// Also known as `derive_key`, `argon2`, `pbkdf2`.
fn key(
  password: local String,
  salt: local Array[u8],
  length: usize,
  method: Option[PasswordMethod] = None,
) -> Array[u8] does Async
```

## `std/database`
Databases that speak SQL: queries whose values never become a part of the SQL, rows as records,
transactions, and migrations. `std/database/postgres` and `std/database/sqlite` connect to one.

```ml
import std/database (Database, DatabaseError, FromRow, Migration, sql)
import std/database/sqlite

type Note = { id: i64, text: String } deriving (Eq, Debug, FromRow)

fn keep(text: String) -> Note does Database, Fail[DatabaseError] {
  database.query_one(sql"insert into notes (text) values (${text}) returning id, text")?
}

test "a note gets a number" {
  with sqlite.in_memory
  let sql = "create table notes (id integer primary key, text text not null) strict"
  database.migrate([Migration { name: "1-notes", sql, runs: InTransaction }])?
  assert(keep("'; drop table notes; --")? == Note { id: 1, text: "'; drop table notes; --" })
  assert(database.query_one(sql"select count(*) from notes") == Ok(1))
}
```

| To | Write |
|---|---|
| Read rows, one row, or perhaps one | `database.query`, `database.query_one`, `database.query_optional` |
| Read more rows than fit into memory | `database.query_stream` |
| Change something, and hear how much | `database.execute`, `database.execute_count` |
| Add many rows | `database.insert_all`, or `Query.rows` with `on conflict` |
| Put a query together | `Query.join`, `Query.list`, `Query.identifier` |
| Keep several changes or none | `database.transaction` |
| See what is slow, and why | `observed.logged` of `std/database/observed` |

`Database` works only in native programs.

### Functions of `ColumnCell`

```ml
/// The value in a cell.
fn value(cell: local ColumnCell) -> ColumnValue

/// The name of the type of a cell in the database, such as `int8`, or `INTEGER` in SQLite.
fn kind(cell: local ColumnCell) -> String
```

### Functions of `Migration`

```ml
/// The migrations in the `.sql` files of a folder, in the order of the number that each name begins with,
/// such as `0007-shops-by-name.sql`. Other files do not count. Each is a transaction, but for those whose
/// names stand in `one_by_one`, without `.sql`. Fails with `BadMigration` if a name has no number, two have
/// the same, a file is no text, or a name in `one_by_one` is none of them.
///
/// ```ml
/// import std/database (Migration)
///
/// let files = [("10-index.sql", "create index names on shops (name)".to_bytes()),
///   ("2-shops.sql", "create table shops (name text not null)".to_bytes())]
/// let all = Migration.from_files(files, one_by_one: ["10-index"])?
/// assert(all.map(fn(one) one.name) == ["2-shops", "10-index"])
/// assert(all.map(fn(one) one.runs) == [InTransaction, OneByOne])
/// ```
fn from_files(
  files: Array[(String, Array[u8])],
  one_by_one: Array[String] = [],
) -> Array[Migration] does Fail[DatabaseError]
```

### Functions of `Query`

```ml
/// SQL that the program made or read, without values. Never make its text of something that came from
/// outside: that is what `${}` in `sql` is for.
///
/// Also known as `raw`, `unsafe`.
fn from_text(text: String) -> Query

/// The pieces with `between` between them, as conditions that come and go in
/// `Query.join(conditions, sql" and ")`.
fn join(pieces: Array[Query], between: Query) -> Query

/// The items for `in`, as in `sql"id in (${Query.list(ids)})"`, one value for each. Without items, `in`
/// finds nothing. After `not in`, that would find nothing as well, although everything is meant, so the
/// query fails with `BadValue`: leave the condition out then.
fn list[T: ToSql](items: Array[T]) -> Query

/// The items as one value, which is an array of Postgres, as in `sql"id = any(${Query.array(ids)})"` or
/// `sql"id <> all(${Query.array(ids)})"`. It can have any number of items. SQLite has no arrays, and
/// takes it as text with an array of JSON, as in `sql"id in (select value from json_each(${..}))"`.
/// The items of an array of arrays are `Query.array(row)` themselves.
fn array[T: ToSql](items: Array[T]) -> Query

/// The name of a table or a column that is not known before, in quotes, so that any text is only a
/// name. A dot stands between a schema and a table.
///
/// It is safe from statements in the name, but not from names that nobody should see: take a column to
/// sort by from a list of your own.
///
/// Also known as `quote_ident`.
fn identifier(name: local String) -> Query

/// The columns and the values for `insert`, as in
/// `sql"insert into events ${Query.rows(events)} on conflict do nothing"`. Without items, the statement
/// adds nothing. One statement takes up to 65,535 values, and in SQLite 32,766;
/// `database.insert_all` adds any number of rows, but only as they are.
fn rows[T: ToRow](items: Array[T]) -> Query

/// The text of a query for logs, with `$1` for its first value.
fn text(query: local Query) -> String

/// The values of a query, in order, for a handler that answers it.
fn values(query: local Query) -> Array[ColumnValue]
```

### Functions of `Row`

```ml
/// Reads the column with this name, for a `FromRow` by hand, as after a join whose rows are two records.
/// Fails with `BadColumn` if there is none, or more than one.
///
/// ```ml
/// import std/database (DatabaseError, FromRow, Row)
///
/// type Customer = { id: i64, name: String }
/// type Order = { id: i64, customer: Customer }
///
/// /// From `select orders.id, customers.id as customer_id, customers.name from orders join ..`.
/// impl FromRow for Order {
///   fn from_row(row: Row) -> Self does Fail[DatabaseError] {
///     let customer = Customer { id: row.column("customer_id")?, name: row.column("name")? }
///     Order { id: row.column("id")?, customer }
///   }
/// }
/// ```
fn column[T: FromColumn](row: local Row, name: String) -> T does Fail[DatabaseError]
```

### More

- `ColumnCell`, an opaque type. A value in a row, with its column. Traits: `Eq`, `Debug`.
- `Query`, an opaque type. A statement of SQL and its values, which go to the database apart from its text. The tag `sql` makes one. In a log and in a failed test, `$1` stands for the first value, and no value is shown. ```ml import std/database (Query, sql) fn search(city: Option[String], kinds: Array[String]) -> Query { let mut conditions = [sql"true"] if let Some(city) = city { conditions = conditions.push(sql"city = ${city}") } if !kinds.is_empty() { conditions = conditions.push(sql"kind in (${Query.list(kinds)})") } sql"select * from shops where ${Query.join(conditions, sql" and ")} limit 50" } let all = search(Some("Oslo"), ["tea", "books"]) assert(all.text() == "select * from shops where true and city = $1 and kind in ($2, $3) limit 50") ``` Also known as `Statement`, `Prepared`. Traits: `Eq`, `Debug`, `ToSql`.
- `SqlPart`, an opaque type. What a `${}` of `sql` stands for.
- `Row`, an opaque type. One row of an answer. Traits: `Debug`.

```ml
/// A database. `postgres.database` and `sqlite.database` give one to the code in their block, and
/// `sqlite.in_memory` and `postgres.in_test` to a test. Programs call `database.query`
/// and the others. Its operations are for a handler, and can change: `driver.answered` is one.
pub effect Database {
  /// Runs a statement inside a transaction, or on its own.
  fn run_query(transaction: Option[Transaction], query: Query) -> Rows does Fail[DatabaseError]

  /// Begins a statement whose rows come in parts.
  fn open_rows(transaction: Option[Transaction], query: Query) -> OpenRows does Fail[DatabaseError]

  /// The next part of the rows, or `None` after the last one.
  fn next_rows(rows: OpenRows) -> Option[Rows] does Fail[DatabaseError]

  /// Ends a statement whose rows come in parts. It does not wait.
  fn close_rows(rows: OpenRows) -> Unit

  /// Adds rows to a table, each with a value for each column, all or none.
  fn copy_rows(
    transaction: Option[Transaction],
    table: String,
    columns: Array[String],
    rows: Array[Array[ColumnValue]],
  ) -> Unit does Fail[DatabaseError]

  /// Applies the migrations that the database does not have yet, each within a time.
  fn apply(migrations: Array[Migration], within: Duration) -> Unit does Fail[DatabaseError]

  /// Begins a transaction, or a part of `transaction` that can be taken back alone.
  fn begin(
    transaction: Option[Transaction],
    isolation: Isolation,
    read_only: Bool,
  ) -> Transaction does Fail[DatabaseError]

  /// Keeps the changes of a transaction.
  fn commit(transaction: Transaction) -> Unit does Fail[DatabaseError]

  /// Ends the use of a transaction, and takes its changes back if it was not committed. It does not
  /// wait.
  fn finish(transaction: Transaction) -> Unit
}

/// How a transaction runs beside others. In SQLite, only one transaction that can change something runs
/// at a time, so all of them are as `Serializable` there.
pub type Isolation =
  /// What the database is set to. In Postgres that is `read committed` unless somebody changed it: each
  /// statement sees what others have kept by then.
  | Standard

  /// The data as it was when the transaction began. If another one changed a row meanwhile that this
  /// one changes too, that is a `Conflict`.
  | RepeatableRead

  /// As if the transactions ran one after the other. One for which that is not possible fails with
  /// `Conflict`. It protects only if all that write the same tables use it.
  | Serializable
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// Types whose values can be read from a column. `deriving (FromColumn)` writes it for a sum type whose
/// variants all hold nothing, which is text with the name of the variant or an enum of Postgres, and
/// `deriving (FromColumn(check))` for an opaque type around another.
///
/// ```ml
/// import std/database (DatabaseError, FromColumn, ToSql, sql)
/// import std/database/driver
///
/// type Size = | Small | Large deriving (Eq, Debug, ToSql, FromColumn)
///
/// opaque type Email = String deriving (Eq, Debug, ToSql, FromColumn(email))
///
/// fn email(text: String) -> Email does Fail[String] {
///   if text.contains("@") { Email(text) } else { Fail.raise("an address has an `@`") }
/// }
///
/// let answer = driver.rows(["size", "email"], [[Text("Large"), Text("ada@example.com")]])
/// let found: Result[(Size, Email), DatabaseError] = driver.answered(fn(_) answer) {
///   database.query_one(sql"select size, email from cups")?
/// }
/// assert(found == Ok((Large, Email("ada@example.com"))))
/// ```
pub trait FromColumn {
  /// Reads a value of this type. `driver.expected` makes the failure for a cell that has none.
  fn from_column(cell: ColumnCell) -> Self does Fail[DatabaseError]

  /// Reads an array of values of this type: an array of Postgres, or text of SQLite with JSON. Only
  /// `u8` has one of its own, for bytes.
  fn array_from_column(cell: ColumnCell) -> Array[Self] does Fail[DatabaseError]
}

/// The kind of rule that a change broke.
pub type Constraint =
  /// `unique` or `primary key`.
  | Unique
  | ForeignKey
  | Check
  | NotNull
  | Exclusion
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// Why the database did not do what was asked. The variant says whether something was kept.
pub type DatabaseError =
  /// Nothing was kept, and trying again can help: there was no connection, none was free in time, it
  /// was lost before the end of the transaction, or the server only reads now.
  | NotConnected(String)

  /// Nobody knows whether it was kept: the answer to the end of a transaction, or to a statement on its
  /// own, did not come. Ask with something that only this change can have made, such as a key that
  /// the caller chose.
  | ConnectionLost(String)

  /// A limit stopped the statement, and nothing was kept.
  | TimedOut(String)

  /// Another transaction was in the way, and nothing was kept. Do the whole transaction again.
  | Conflict(String)

  /// A change broke a rule of a table. `name` is the name of the constraint, or of the column for
  /// `NotNull`. SQLite names no table for `Check`, and neither for `ForeignKey`.
  | Violated {
    constraint: Constraint,
    name: String,
    table: String,
    message: String,
  }

  /// The database refused the statement, with the code of Postgres (SQLSTATE) or the name that SQLite
  /// gives its code, such as `SQLITE_FULL`. A wrong password is one as well.
  | Rejected { code: String, message: String }

  /// A value does not fit the place in the statement where it stands.
  | BadValue(String)

  /// A value has the right type, and the database cannot keep it: a text that is longer than its column, a number
  /// that is out of range, or a character U+0000 in Postgres. Nothing was kept. Such a value often comes from
  /// outside, and then the answer for whoever sent it is 400.
  | BadInput(String)

  /// A column cannot be read as the type of its field, or is not there.
  | BadColumn { column: String, problem: String }

  /// `query_one` found no row.
  | NoRow

  /// `query_one` or `query_optional` found several.
  | ManyRows

  /// The rows take more memory than one answer may. `query_stream` reads any number of them, and `limit`
  /// in the statement asks for fewer.
  | TooLarge { most_bytes: usize }

  /// The database does not fit the list of migrations, or a statement of one failed.
  | BadMigration { name: String, problem: String }
  deriving (Eq, Debug)
// Traits: Eq, Display, Debug, CanRetry

/// A change of the tables. `sql` has any number of statements, as a file has them, and `name` is one
/// that no other has.
pub type Migration = { name: String, sql: String, runs: MigrationRun } deriving (Eq, Debug)
// Traits: Eq, Debug

/// How the statements of a migration run.
pub type MigrationRun =
  /// All of them are one transaction, so a migration that fails leaves nothing.
  | InTransaction

  /// One after the other, and each is kept at once, as `create index concurrently` of Postgres needs it, which
  /// does not stop those who write, and `vacuum`. If the second one fails, the first one stays, so they have to
  /// be such that all of them can run again.
  | OneByOne
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// Types whose values can be added to a table as a row. `deriving (ToRow)` writes it for a record: each
/// field is the column with its name. A column that is not in the record gets what the table has for it,
/// such as the next number.
pub trait ToRow {
  /// The names of the columns and their values.
  fn to_row(self) -> Array[(String, SqlPart)]
}

/// Types whose values can stand in a `${}` of `sql`: numbers, `Bool`, `String`, `Decimal`, `Time`, `Date`,
/// `TimeOfDay`, `Duration` for an interval, `Uuid`, `Value` for JSON, bytes, an `Option`, whose `None` is `null`, and
/// a `Query`, which becomes a piece of the new one. `deriving (ToSql)` writes
/// it for an opaque type around another, and for a sum type whose variants all hold nothing, which is
/// text.
///
/// An array is none of them, because it can mean several things: `Query.list(ids)` is for
/// `id in (..)`, and `Query.array(ids)` is one value that is an array of Postgres. Only `Array[u8]` is
/// always one value, which is bytes.
pub trait ToSql {
  /// The part that `self` stands for. By hand, it is that of another value, as in
  /// `self.name.to_sql()`.
  fn to_sql(self) -> SqlPart
}

/// Types that a whole row can be read as: a record with `deriving (FromRow)`, whose fields are the
/// columns with their names, a tuple of two to six, by place, and everything that a column can hold, if
/// the row has only one. An opaque type around another, and a sum type whose variants all hold nothing,
/// derive `FromRow` next to `FromColumn` for that.
///
/// A column that the record has no field for is ignored, other than a field of JSON that nobody knows
/// (TYP-103). The program wrote the statement itself, and with `select *` an older version of it goes on after
/// the table got a new column. A field without its column is a mistake.
///
/// ```ml
/// import std/database (Database, DatabaseError, FromRow, sql)
///
/// type Shop = { id: i64, name: String, city: Option[String] } deriving (FromRow)
///
/// fn report() -> String does Database, Fail[DatabaseError] {
///   let count: i64 = database.query_one(sql"select count(*) from shops")?
///   let cities: Array[(String, i64)] = database.query(sql"select city, count(*) from shops where city is not null group by city order by city")?
///   let newest: Option[Shop] = database.query_optional(sql"select id, name, city from shops order by id desc limit 1")?
///   "${count} shops in ${cities.len()} cities, the last one is ${newest.map(fn(shop) shop.name).unwrap_or("none")}"
/// }
/// ```
///
/// Also known as `Row`, `FromSqlRow`.
pub trait FromRow {
  /// Reads a value of this type. By hand, `row.column("name")` reads a column, for a row that is not
  /// like the record.
  fn from_row(row: Row) -> Self does Fail[DatabaseError]
}
```

```ml
/// Runs a query and reads each row, as `FromRow` says. All rows are in memory: more than 256 MiB of them
/// fail with `TooLarge`, so a table that grows needs a `limit`.
///
/// Also known as `all`, `fetch_all`, `query_all`, `select`, `find_many`.
fn query[T: FromRow](query: Query) -> Array[T] does Database, Fail[DatabaseError]

/// Runs a query whose answer is one row, as `select count(*) ..` or `insert .. returning id`. Fails with
/// `NoRow` or `ManyRows` if it is not.
///
/// Also known as `fetch_one`, `one`, `get_one`, `single`, `value`, `scalar`.
fn query_one[T: FromRow](query: Query) -> T does Database, Fail[DatabaseError]

/// Runs a query whose answer is one row or none. Fails with `ManyRows` if there are more.
///
/// Also known as `fetch_optional`, `maybe`, `first`, `query_row`, `find_unique`.
fn query_optional[T: FromRow](
  query: Query,
) -> Option[T] does Database, Fail[DatabaseError]

/// The rows of a query one after the other, for any number of them: about 1 MiB is in memory at a time.
/// They are all as they were when the first one was read.
///
/// ```ml
/// import std/database (Database, DatabaseError, FromRow, sql)
///
/// type Sale = { item: String, cents: i64 } deriving (FromRow)
///
/// fn total() -> i64 does Database, Fail[DatabaseError] {
///   let mut cents = 0
///   for sale: Sale in database.query_stream(sql"select item, cents from sales order by id")? {
///     cents += sale.cents
///   }
///   cents
/// }
/// ```
///
/// The stream has a connection from its first row to its end, also while the loop does something slow.
/// Other statements in the loop take another connection. Inside of a transaction, they share that of the
/// transaction. SQLite then shows changes that the loop itself makes to rows that were not read yet, and
/// Postgres does not. Outside of a transaction, a stream only reads: a statement that changes something fails.
///
/// Also known as `fetch`, `cursor`, `iterate`, `stream`.
fn query_stream[T: FromRow, E](
  query: Query,
) -> Stream[T, (Database, Fail[DatabaseError], E)]

/// Runs a statement whose answer does not matter, such as `insert` or `create table`.
///
/// Also known as `run`, `exec`.
fn execute(query: Query) -> Unit does Database, Fail[DatabaseError]

/// Runs a statement and gives how many rows it changed, as in
/// `database.execute_count(sql"delete from orders where id = ${id}")? == 1`.
///
/// Also known as `affected_rows`, `rows_affected`, `row_count`.
fn execute_count(query: Query) -> usize does Database, Fail[DatabaseError]

/// Adds rows to a table, all or none, as fast as the database can: any number, in Postgres with `copy`.
/// Without rows, it does nothing. A value or a rule that does not fit names the row, as in `in row 2 of
/// 10000`. For rows that can be there already, `Query.rows` stands in an `insert .. on conflict`.
///
/// ```ml
/// import std/database (Database, DatabaseError, ToRow)
///
/// type Sale = { item: String, cents: i64 } deriving (ToRow)
///
/// fn keep(sales: Array[Sale]) -> Unit does Database, Fail[DatabaseError] {
///   database.insert_all("sales", sales)?
/// }
/// ```
///
/// Also known as `bulk_insert`, `copy`, `create_many`, `insert_many`.
fn insert_all[T: ToRow](
  table: String,
  rows: Array[T],
) -> Unit does Database, Fail[DatabaseError]

/// Applies the migrations that the database does not have yet, one after the other. Each is a transaction
/// of its own, so one that fails leaves nothing behind, and those before it stay. Programs that start at
/// the same time share the work. The table `asterion_migrations` remembers what was applied.
///
/// Fails with `BadMigration` if a statement fails, or if one that was applied has changed since. The
/// database may have more migrations than the list, after all of it, so the version before this one can
/// be started again: let a migration only add, and remove what nobody uses in a later one. Two programs with
/// migrations of their own need a database each, or in Postgres a schema each, with
/// `?options=-c%20search_path%3Dbooks` in the address.
///
/// `within` is the time for each of them, and for waiting for another program that migrates. A migration
/// that waits for a table lets the others go first and tries again until then, because everybody else
/// waits behind it.
fn migrate(
  migrations: Array[Migration],
  within: Duration = duration"1h",
) -> Unit does Database, Fail[DatabaseError]

/// Makes a query, as in `sql"select name from users where id = ${id}"`. A value goes to the database apart
/// from the text, whatever is in it, so it can never become a part of the statement. A `Query` in a `${}`
/// becomes a piece of the new one, with its own values.
fn sql(text: Array[String], parts: Array[SqlPart] from ToSql) -> Query

/// Runs `body` as one transaction: its changes are kept together when it ends, and taken back if it
/// fails, panics, or is cancelled. Everything that asks the database in `body` belongs to it.
///
/// ```ml
/// import std/database (Database, DatabaseError, sql)
///
/// fn move(from: i64, to: i64, cents: i64) -> Unit does Database, Fail[DatabaseError] {
///   database.transaction {
///     database.execute(sql"update accounts set cents = cents - ${cents} where id = ${from}")?
///     database.execute(sql"update accounts set cents = cents + ${cents} where id = ${to}")?
///   }?
/// }
/// ```
///
/// Two that change the same rows in another order stop each other, and one of them fails with
/// `Conflict`: do it again, or change rows in the same order everywhere. With `read_only`, `body` sees
/// the data as it was at its start and changes nothing, and it never waits for those that do.
///
/// A transaction inside of another takes back only its own changes. After a statement failed, no other
/// one of the same transaction runs, so put one that may fail into a transaction of its own. Only a time limit
/// of the program around that one does not help in Postgres: a statement that is cancelled in its middle ends
/// the connection, and with it all of the transaction, which fails with `NotConnected`.
///
/// Also known as `with_transaction`, `begin`, `atomic`.
fn transaction[T, E](
  isolation: Isolation = Standard,
  read_only: Bool = false,
  body: fn() -> T does (Database, E),
) -> T does Database, Fail[DatabaseError], E
```

## `std/database/driver`
What stands between `std/database` and a database: its values and answers, for a test that answers
queries itself, for a type that reads a column in its own way, and for a client of another database.
Programs that only ask a database do not need it.

```ml
import std/database (Database, DatabaseError, sql)
import std/database/driver

fn stock(item: String) -> i64 does Database, Fail[DatabaseError] {
  database.query_one(sql"select available from stock where item = ${item}")?
}

let found = driver.answered(fn(query) {
  assert(query.values() == [Text("tea")])
  driver.rows(["available"], [[Integer(12)]])
}) { stock("tea") }
assert(found == Ok(12))
```

### Functions of `Rows`

```ml
/// How many rows a statement changed, or how many a `select` found.
fn count(rows: local Rows) -> usize

/// How long the statement waited until a connection was free.
fn waited(rows: local Rows) -> Duration
```

### Functions of `Transaction`

```ml
/// The number of a transaction, which the handler of `Database` gave it.
fn number(transaction: local Transaction) -> i64

/// How long `begin` waited until a connection was free. A transaction inside another has that one's.
fn waited(transaction: local Transaction) -> Duration
```

### Functions of `OpenRows`

```ml
/// The number of a statement whose rows come in parts, which the handler of `Database` gave it.
fn number_of(rows: local OpenRows) -> i64
```

### More

- `Rows`, an opaque type. The answer of a database to a statement. Traits: `Eq`, `Debug`.
- `OpenRows`, an opaque type. A statement whose rows come in parts, for a handler of `Database`.
- `Transaction`, an opaque type. A transaction that has begun, for a handler of `Database`.

```ml
/// A value as it goes to a database and comes back. What stands here first is its type in Postgres,
/// and then the one in SQLite, which has only five.
///
/// ```ml
/// import std/database/driver (ColumnValue)
///
/// /// What a value in a list of values looks like.
/// fn shown(value: ColumnValue) -> String {
///   match value {
///     Null => "nothing"
///     Text(text) => text
///     Integer(number) => "${number}"
///     other => other.debug()
///   }
/// }
///
/// assert(shown(Text("tea")) == "tea" && shown(Bool(true)) == "Bool(true)")
/// ```
pub type ColumnValue =
  | Null

  /// `bool`, or `integer` with 0 and 1.
  | Bool(Bool)

  /// `int2`, `int4`, `int8`, or `oid`, or `integer`.
  | Integer(i64)

  /// `float4` or `float8`, or `real`.
  | Float(f64)

  /// The digits of a `numeric`, or `text`.
  | Decimal(String)

  /// Text, the name in an enum, or the form in which Postgres writes a value of any other type, such
  /// as `inet` or `infinity`.
  | Text(String)

  /// `bytea`, or `blob`.
  | Bytes(Array[u8])

  /// An array, or `text` with an array of JSON.
  | List(Array[ColumnValue])

  /// `timestamptz`, or `text` in UTC such as `2026-12-24 09:30:00.250`.
  | Timestamp(Time)

  /// `date`, or `text` such as `2026-12-24`.
  | Date(Date)

  /// `time`, or `text` such as `09:30:00.250`.
  | TimeOfDay(TimeOfDay)

  /// `timestamp`, which has no time zone, or `text` such as `2026-12-24 09:30:00.250`.
  | LocalDateTime(LocalDateTime)

  /// `uuid`, or `text`.
  | Uuid(Uuid)

  /// The text of a `json` or `jsonb`, or `text`.
  | JsonText(String)

  /// `interval`, or `integer` with its microseconds. Reading an `interval` gives `Text`, because one with
  /// months has no fixed length.
  | Duration(Duration)

  /// A value whose form nobody knew, because somebody changed the type of the column a moment ago. The
  /// next statement reads it.
  | Unread

  /// A whole number above the largest `i64`, which goes only to a `numeric`. No other type of a whole number, and
  /// nothing in SQLite, has room for it. It never comes back: a `numeric` gives `Decimal`.
  | TooLargeInteger(u64)
  deriving (Eq, Debug)
// Traits: Eq, Debug, ToSql
```

```ml
/// Makes the answer of a statement that changed `count` rows, for `driver.answered` or another handler of
/// `Database`.
fn changed(count: usize) -> Rows

/// Makes an answer with rows, for `driver.answered` or another handler of `Database`: the names of the
/// columns, and for each row a value for each of them. Panics if a row has more or fewer.
fn rows(columns: Array[String], rows: Array[Array[ColumnValue]]) -> Rows

/// Runs `body` with a database that is only a function from a statement to its answer, for a test that
/// needs no real one. Transactions and migrations do nothing, and `database.insert_all` comes as an
/// `insert` with `Query.rows`. `sqlite.in_memory` and `postgres.in_test` run the SQL, so they find
/// mistakes in it.
fn answered[T, E](
  answer: kept fn(Query) -> Rows does (Fail[DatabaseError], E),
  body: fn() -> T does (Database, E),
) -> T does E

/// Fails because the value of a cell is not `what`, which is a type or words such as `an array`, for a
/// `FromColumn` by hand.
///
/// ```ml
/// import std/database (ColumnCell, DatabaseError, FromColumn)
/// import std/database/driver
///
/// type Point = { x: f64, y: f64 }
///
/// /// From a `point` of Postgres, which comes as text such as `(1.5,2)`.
/// impl FromColumn for Point {
///   fn from_column(cell: ColumnCell) -> Self does Fail[DatabaseError] {
///     let Text(text) = cell.value() else { driver.expected("Point", cell) }
///     let parts = text.replace("(", "").replace(")", "").split(",")
///     match parts.map(fn(part) f64.parse(part).ok()) {
///       [Some(x), Some(y)] => Point { x, y }
///       _ => driver.expected("Point", cell)
///     }
///   }
/// }
/// ```
fn expected(
  what: local String,
  found: local ColumnCell,
) -> Never does Fail[DatabaseError]

/// Makes a statement whose rows come in parts from a number, so a handler of `Database` can give one.
fn open_rows_of(number: i64) -> OpenRows

/// Makes a transaction from a number, so a handler of `Database` can give one.
fn transaction_of(number: i64) -> Transaction
```

## `std/database/observed`
What a program asks of its database, seen in the log, in numbers, and in traces. `logged` and
`measured` stand after the line that connects. `traced` stands around the answer to each request,
because its spans are parts of the span around it.

```ml
import std/database (sql)
import std/database/observed
import std/database/postgres
import std/observe/log
import std/system/env (Env)
import std/time (duration)

fn main() {
  with log.to_standard_error
  with postgres.database(Env.variable("DATABASE_URL")?)?
  with observed.logged(longest: duration"200ms")
  let count: i64 = database.query_one(sql"select count(*) from orders")?
  print_line("${count}")
}
```

```ml
import std/database (Database)
import std/database/observed as statements
import std/net/http (Refusal, Request, Response)
import std/net/http/observed
import std/observe/log (Log)
import std/observe/trace (Trace)

effect App = Database, Log, Trace

fn answer(request: Request) -> Response does App, Fail[Refusal] {
  with observed.traced(request)
  with statements.traced
  match (request.method, request.path()?) {
    // What the service answers.
    _ => http.not_found()
  }
}
```

| To see | Write |
|---|---|
| Which statement is slow, and why | `observed.logged` |
| How long statements take, wait, and how many fail | `observed.measured` |
| What a request asked, one after the other | `observed.traced` |

Works only in native programs.

```ml
/// Runs `body`, and writes a warning into the log for everything in it that took longer than
/// `longest`: a statement, with its text, its rows, how long it ran, and how long it waited until a
/// connection was free; and a transaction or a stream that was open for longer, because it has a
/// connection for itself and others wait for the rows that it changed. No value is in the log.
///
/// ```ml
/// import std/database (sql)
/// import std/database/observed
/// import std/database/postgres
/// import std/observe/log
/// import std/system/env (Env)
/// import std/time (duration)
///
/// fn main() {
///   with log.to_standard_error
///   with postgres.database(Env.variable("DATABASE_URL")?)?
///   with observed.logged(longest: duration"200ms")
///   let count: i64 = database.query_one(sql"select count(*) from orders")?
///   print_line("${count}")
/// }
/// ```
fn logged[T, E](
  longest: Duration = duration"500ms",
  body: fn() -> T does (Database, E),
) -> T does Database, Log, Clock, E

/// Runs `body`, and measures its database, for a page as `Metrics.text()` makes it:
///
/// | Measurement | What it is |
/// |---|---|
/// | `database_statement_duration_seconds` | How long statements ran, by `statement`: `select`, `insert`, `update`, `delete`, or `other`. That of `insert_all` and of the first rows of a stream has the time in it that they waited for a connection |
/// | `database_wait_duration_seconds` | How long they waited until a connection was free |
/// | `database_transaction_duration_seconds` | How long transactions were open |
/// | `database_failures_total` | What failed, by `statement` and `failure`, such as `Conflict` |
fn measured[T, E](
  body: fn() -> T does (Database, E),
) -> T does Database, Metrics, Clock, E

/// Runs `body` with a span for each statement, stream, and transaction in it, each a part of the span
/// around this block. It has the text of the statement in the field `db.query.text`, and never a value.
///
/// In a service, it stands in `route.around_all` after `observed.traced(request)` of
/// `std/net/http/observed`. In `main`, where no request is around it, each statement begins a trace of
/// its own.
fn traced[T, E](body: fn() -> T does (Database, E)) -> T does Database, Trace, E
```

## `std/database/postgres`
Postgres: how a program connects to it. Everything else is in `std/database`.

```ml
import std/database (sql)
import std/database/postgres
import std/observe/log
import std/system/env (Env)

fn main() {
  with log.to_standard_error
  with postgres.database(Env.variable("DATABASE_URL")?, connections: 20)?
  let count: i64 = database.query_one(sql"select count(*) from orders")?
  print_line("${count} orders")
}
```

Works only in native programs.

- `PostgresPool`, an opaque type. For a handler of `Postgres`: connections to a server. `Postgres.close` ends their use.
- `Notifications`, an opaque type. For a handler of `Postgres`: a connection that hears what others send to a channel.

```ml
/// The client of Postgres, which only the native target has. `database`, `postgres.listen`, and
/// `in_test` perform its operations. Its operations are for a handler, and can change.
pub effect Postgres {
  /// Opens a first connection, so that a wrong address or password is a failure at once.
  fn open(
    url: String,
    connections: usize,
    wait: Duration,
    within: Duration,
  ) -> PostgresPool does Fail[DatabaseError]

  /// The server, if its address says that nobody checks who answers there.
  fn unchecked(pool: local PostgresPool) -> Option[String]

  /// Like `Database.run_query`, as all of the next ones are like those of `Database`.
  fn run_query(
    pool: local PostgresPool,
    transaction: Option[Transaction],
    query: Query,
  ) -> Rows does Fail[DatabaseError]

  fn open_rows(
    pool: local PostgresPool,
    transaction: Option[Transaction],
    query: Query,
  ) -> OpenRows does Fail[DatabaseError]

  fn next_rows(rows: OpenRows) -> Option[Rows] does Fail[DatabaseError]
  fn close_rows(rows: OpenRows) -> Unit

  fn copy_rows(
    pool: local PostgresPool,
    transaction: Option[Transaction],
    table: String,
    columns: Array[String],
    rows: Array[Array[ColumnValue]],
  ) -> Unit does Fail[DatabaseError]

  fn apply(
    pool: local PostgresPool,
    migrations: Array[Migration],
    within: Duration,
  ) -> Unit does Fail[DatabaseError]

  fn begin(
    pool: local PostgresPool,
    transaction: Option[Transaction],
    isolation: Isolation,
    read_only: Bool,
  ) -> Transaction does Fail[DatabaseError]

  fn commit(transaction: Transaction) -> Unit does Fail[DatabaseError]
  fn finish(transaction: Transaction) -> Unit

  /// Closes the connections.
  fn close(pool: PostgresPool) -> Unit

  /// Opens a connection of its own that hears what others send to a channel.
  fn start_listening(url: String, channel: String) -> Notifications does Fail[DatabaseError]

  /// Waits for the next text, or for `None`, which says that the program has to look for itself.
  fn next_notification(listening: Notifications) -> Option[String]

  /// Closes the connection.
  fn stop_listening(listening: Notifications) -> Unit

  /// Makes a database with these migrations on the server for tests, and gives its name.
  fn create_test_database(migrations: Array[Migration]) -> String does Fail[DatabaseError]

  /// Connects to such a database.
  fn open_test_database(name: String) -> PostgresPool does Fail[DatabaseError]

  /// Removes such a database.
  fn remove_test_database(name: String) -> Unit does Fail[DatabaseError]
}
```

```ml
/// Connects to a database, runs `body` with it, and closes the connections however `body` ends.
///
/// `url` is an address such as `postgres://ada:secret@db.example.com:5432/shop`, as `libpq` and every host
/// write it. The connection is encrypted and the certificate of the server checked, unless the address
/// says something else, as `?sslmode=disable` for a server on the same machine does. With `?sslmode=no-verify`, a
/// warning in the log says that nobody checks who answers.
///
/// At most `connections` are open at the same time. A statement waits up to `wait` for one that is free,
/// or for a server that starts, and may take `within`. A server that goes away, a pooler such as
/// PgBouncer between the two, and a password in the address that is changed later need no settings:
/// statements that cannot be sent fail with `NotConnected`, and the next ones find a new connection.
///
/// Also known as `connect`, `pool`.
fn database[T, E](
  url: String,
  connections: usize = 10,
  wait: Duration = duration"5s",
  within: Duration = duration"30s",
  body: fn() -> T does (Database, E),
) -> T does Postgres, Log, Fail[DatabaseError], E

/// The texts that others send to a channel with `notify`, or with `select pg_notify(${channel}, ${text})`
/// in the transaction that makes the change: they come after its commit. `None` says "look for yourself":
/// it comes first, after each new connection, and once a minute, because a text that is sent while the
/// connection is lost never arrives.
///
/// ```ml
/// import std/database (Database, DatabaseError, sql)
/// import std/database/postgres (Postgres)
///
/// /// Does the jobs in a table, and waits for more.
/// fn work(url: String) -> Unit does Postgres, Database, Fail[DatabaseError] {
///   for _ in postgres.listen(url, "jobs")? {
///     while next_job()? {}
///   }
/// }
///
/// /// Does one job, if there is one. Other workers take others meanwhile.
/// fn next_job() -> Bool does Database, Fail[DatabaseError] {
///   let next = sql"select id from jobs order by id for update skip locked limit 1"
///   database.execute_count(sql"delete from jobs where id = (${next})")? == 1
/// }
/// ```
///
/// It has a connection of its own beside those of `database`, and connects again for as long as it takes.
/// It fails only if the first connection does, or if a pooler stands between, where nothing would ever
/// arrive: use the address of the database itself then.
///
/// Also known as `subscribe`, `notify`.
fn listen[E](
  url: String,
  channel: String,
) -> Stream[Option[String], (Postgres, Fail[DatabaseError], E)]

/// Runs `body` with a database of its own on a real server, which has the migrations and nothing else, and
/// removes it afterwards. Only a test can call it. `body` also has the real `Async` and `Clock`, so
/// tasks in it are at the database at the same time.
///
/// The variable `TEST_POSTGRES_URL` has the address of the server, and of a user who may make databases.
/// Without it the test fails, and says how to start a server. The migrations are applied once, to a
/// database that all others are copies of, so a test takes about two tenths of a second. If a test is
/// stopped, a later one removes its database.
///
/// ```ml
/// import std/database (Migration, sql)
/// import std/database/postgres
///
/// test "two orders cannot take the last cup" {
///   let stock = "create table stock (item text primary key, cups int check (cups >= 0))"
///   with postgres.in_test([Migration { name: "1-stock", sql: stock, runs: InTransaction }])
///   database.execute(sql"insert into stock values ('cup', 1)")?
///   // ... `async.map` with two orders at the same time
/// }
/// ```
fn in_test[T, E](
  migrations: Array[Migration],
  body: fn() -> T does (Database, Async, Clock, E),
) -> T does Test, E
```

## `std/database/redis`
Redis and Valkey: values that every program of a system can reach, each under a key and with an end
if it needs one, and messages between programs. The modules below this one have hashes, lists,
sets, sorted sets, streams, and locks.

```ml
import std/database/redis (Redis, RedisError)
import std/encoding (Codec)
import std/time (Duration)

type Visitor = { name: String, visits: i64 } deriving (Debug, Codec)

fn welcome(session: String, name: String) -> Option[Visitor] does Redis, Fail[RedisError] {
  let visits = redis.increment("visits:${name}")?
  redis.set(session, Visitor { name, visits }, expires: After(Duration.minutes(30)))?
  redis.get(session)?
}

fn main() {
  with redis.client("redis://localhost:6379")?
  print_line(welcome("session:7", "Ada")?.debug())
}
```

Works only in native programs.

### Reaching a server

```ml
/// Why Redis did not do what was asked. Each variant says what is known: whether something was
/// changed is only unclear after `ConnectionLost`. No text has a key or a value in it.
pub type RedisError =
  /// Nothing was changed: no connection could be opened, none was free in time, or it was lost while
  /// something was only read.
  | NotConnected(String)

  /// Nobody knows whether something was changed: the connection was lost, or the reply took too long.
  | ConnectionLost(String)

  /// Something that was only read took longer than `within`, so nothing was changed.
  | TimedOut(String)

  /// The server refused it, with its word for the reason, such as `WRONGTYPE`. Nothing was changed,
  /// but for a script, which keeps what it did before.
  | Rejected { code: String, message: String }

  /// The server refused one of several commands, and `done` of the others were done.
  | Partly { done: usize, code: String, message: String }

  /// The value that is there, or the reply, cannot be read as the type that was asked for.
  | Unreadable(String)

  /// The reply has more bytes than `client` allows. The command was done.
  | TooLarge { most_bytes: usize }

  /// The address or the command cannot be used, so nothing was sent.
  | BadValue(String)

  /// `streams.consume` ends, because the code for an entry of the stream failed or never ended.
  | Unhandled { entry: String, problem: String }
  deriving (Eq, Debug)
// Traits: Eq, Display, Debug, CanRetry
```

```ml
/// Connects to the server at `url`, such as `rediss://user:password@redis.example.com:6379/0`, runs
/// `body` with it, and closes the connections however `body` ends. With `rediss`, the connection is
/// encrypted and the certificate of the server checked; with `redis`, it is neither.
///
/// At most `connections` are open for commands at the same time. A subscription, and a command that
/// waits at the server, has one more. `wait` is how long to wait for one, also while the server
/// starts or another one takes its place; after that, everything fails at once until it is there.
/// `within` is how long commands that are sent together can take, and `most_bytes` how much their
/// replies can have.
///
/// It needs a server on its own, or the one of a group that takes writes, and not a cluster, whose
/// servers share the keys.
///
/// Also known as `connect`, `pool`.
fn client[T, E](
  url: String,
  connections: usize = 10,
  wait: Duration = duration"5s",
  within: Duration = duration"5s",
  most_bytes: usize = 67108864,
  body: fn() -> T does (Redis, E),
) -> T does Tcp, Async, Clock, Fail[RedisError], E

/// Runs `body` with a server in memory that is empty at the beginning, for tests. It knows the commands
/// behind the functions of `std/database/redis` and the modules below it, and some more, and does with
/// them what a real one does. It refuses other commands, and scripts, and says so. Values end by
/// `Clock`, so in `async.simulated` they end with the time that the code sleeps.
///
/// ```ml
/// import std/async
/// import std/database/redis
///
/// test "each visit counts" {
///   with async.simulated
///   with redis.in_memory
///   let _ = redis.increment("visits:Ada")?
///   assert(redis.increment("visits:Ada")? == 2)
/// }
/// ```
///
/// Also known as `fake`, `mock`, `fakeredis`.
fn in_memory[T, E](body: fn() -> T does (Redis, E)) -> T does Async, Clock, E

/// Runs `body` with a database of its own on a real server, which is empty at the beginning and emptied afterwards. Only a
/// test can call it. It is for what `redis.in_memory` cannot do, such as `redis.script`. `body` also has the real
/// `Async` and `Clock`, so values end by the clock of the server.
///
/// The variable `TEST_REDIS_URL` has the address of the server. Without it the test fails, and says how to start one.
/// A server has 16 databases, unless it is told otherwise. The first one is left alone, and each of the others is for one
/// test at a time; a test waits for up to a minute for one. Topics are those of the whole server, so a test
/// that listens needs a name for them that no other one uses.
///
/// ```ml
/// import std/database/redis
///
/// test "a name is taken once" {
///   with redis.in_test
///   let script = "return redis.call('set', KEYS[1], ARGV[1], 'nx') and 1 or 0"
///   let first: i64 = redis.script(script, ["name:tea"], ["Ada"])?
///   let second: i64 = redis.script(script, ["name:tea"], ["Grace"])?
///   assert(first == 1 && second == 0)
/// }
/// ```
/// also: testcontainers, real server
fn in_test[T, E](body: fn() -> T does (Redis, Async, Clock, E)) -> T does Test, E
```

### Values under a key

```ml
/// When a value is gone by itself.
pub type Expiry =
  | Never
  /// After this time from now.
  | After(Duration)
  /// At this time.
  | At(Time)
  /// When the value that it replaces would be.
  | Unchanged
  deriving (Eq, Debug)
// Traits: Eq, Debug
```

```ml
/// The value of a key, or `None` if there is none.
fn get[T: Decode](key: String) -> Option[T] does Redis, Fail[RedisError]

/// Gives a key a value, in place of the one before, whatever that was. Without `expires`, the end of the
/// one before is gone too.
fn set[T: Encode](
  key: String,
  value: T,
  expires: Expiry = Never,
) -> Unit does Redis, Fail[RedisError]

/// Removes a key with everything in it, and says whether it was there.
///
/// Also known as `del`, `delete`, `unlink`.
fn remove(key: String) -> Bool does Redis, Fail[RedisError]

/// Adds to the number of a key, which is 0 if there is none, and gives the sum. The end of the key stays.
///
/// Also known as `incr`, `decr`, `add`, `increase`.
fn increment(key: String, by: i64 = 1) -> i64 does Redis, Fail[RedisError]

/// The value of a key, or else what `make` gives, which is kept under the key for the next ones. It is
/// a cache, and never the reason why something fails: a value that cannot be read, as after a new
/// version of the program, is made again, and so is every value while Redis is away. `redis.logged`
/// writes down when that happens. Several who ask at the same time may each make the value.
///
/// ```ml
/// import std/time (Duration)
/// import std/database/redis (Redis)
///
/// fn greeting(name: String) -> String does Redis {
///   redis.cached("greeting:${name}", After(Duration.minutes(10))) { "Good evening, ${name}" }
/// }
/// ```
///
/// Also known as `remember`, `fetch`, `memoize`.
fn cached[T: Codec, E](
  key: String,
  expires: Expiry,
  make: fn() -> T does E,
) -> T does Redis, E

/// Whether a key is there.
///
/// Also known as `exists`, `has`.
fn contains(key: String) -> Bool does Redis, Fail[RedisError]

/// Says when a key is gone, and gives whether it was there. A time that is over takes the key away at once.
///
/// Also known as `pexpire`, `persist`, `ttl`, `set_ttl`.
fn expire(key: String, expires: Expiry) -> Bool does Redis, Fail[RedisError]

/// How long a key is still there, or `None` if it has no end or is not there.
///
/// Also known as `ttl`, `pttl`.
fn time_left(key: String) -> Option[Duration] does Redis, Fail[RedisError]

/// The value of a key, which is gone then: only one of those who ask at the same time gets it.
///
/// Also known as `getdel`, `pop`.
fn take[T: Decode](key: String) -> Option[T] does Redis, Fail[RedisError]

/// Gives a key a value if it has none, and says whether it did.
///
/// Also known as `setnx`, `add`.
fn set_if_absent[T: Encode](
  key: String,
  value: T,
  expires: Expiry = Never,
) -> Bool does Redis, Fail[RedisError]

/// The values of several keys, in the same order.
///
/// Also known as `mget`.
fn get_all[T: Decode](
  keys: Array[String],
) -> Array[Option[T]] does Redis, Fail[RedisError]

/// Removes several keys, and gives the number of those that were there.
fn remove_all(keys: Array[String]) -> usize does Redis, Fail[RedisError]

/// Every key that fits a pattern such as `user:*`. They are read a few at a time, so that the server
/// goes on with other work, and it looks at all keys for it. A key that comes or goes meanwhile may be
/// left out, and one can come twice.
///
/// Also known as `scan`.
fn keys[E](pattern: String) -> Stream[String, (Redis, Fail[RedisError], E)]

/// Reads what `set` and the other functions kept, or another program did: a text and bytes as they
/// are, a number as its digits, and everything else as JSON.
fn read[T: Decode](bytes: Array[u8]) -> T does Fail[RedisError]
```

### Messages for everybody who listens now

```ml
/// What to listen to.
pub type Topic =
  /// What is published under this name.
  | Named(String)
  /// What is published under every name that fits a pattern such as `orders:*`.
  | Like(String)
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// What comes to somebody who listens.
pub type TopicEvent =
  /// It begins, or it begins again after the connection was lost: what was published before is
  /// missing, so this is the time to look up how things are.
  | Listening
  | Message { topic: String, content: Array[u8] }
  deriving (Eq, Debug)
// Traits: Eq, Debug
```

```ml
/// Sends a message to everybody who listens to a topic now, and gives how many heard it. Nobody
/// keeps it: `streams.add` of `std/database/redis/streams` is for what must not be lost.
fn publish[T: Encode](topic: String, message: T) -> usize does Redis, Fail[RedisError]

/// What is published to the topics from now on, and `Listening` before that. If the connection is
/// lost, it connects again, for as long as that takes, and `Listening` comes once more, because
/// messages can be missing. It fails if the first connection does, or if the server refuses it. A
/// message that fits several of the topics comes once for each. The `content` is read with
/// `redis.read`.
///
/// ```ml
/// import std/async (Async)
/// import std/database/redis (Redis, RedisError)
///
/// fn news() -> Unit does Redis, Async, Console, Fail[RedisError] {
///   for heard in redis.listen([Named("news")])? {
///     match heard {
///       Listening => print_line("listening")
///       Message { content, .. } => {
///         let text: String = redis.read(content)?
///         print_line(text)
///       }
///     }
///   }
/// }
/// ```
///
/// Also known as `subscribe`, `psubscribe`, `pubsub`.
fn listen[E](
  topics: Array[Topic],
) -> Stream[TopicEvent, (Redis, Async, Fail[RedisError], E)]
```

### Every other command

- `RedisCommand`, an opaque type. A command as a list of parts, which go to the server apart from each other. `cmd` makes one. Its `Debug` text has `$1` where a value is. Traits: `Eq`, `Debug`, `ToParts`.

```ml
/// Types whose values can stand in a `${}` of `cmd`, each for one part or for several.
pub trait ToParts {
  /// The parts that `self` stands for.
  fn to_parts(self) -> Array[Array[u8]]

  /// The parts that an array of the type stands for.
  fn array_to_parts(items: Array[Self]) -> Array[Array[u8]]
}

/// What the server replies to a command.
pub type Reply =
  /// There is no value.
  | Nothing
  | Count(i64)
  /// Text or other bytes.
  | Data(Array[u8])
  | Several(Array[Reply])
  /// The server refused the command, with a word for the reason, such as `WRONGTYPE`.
  | Refused { code: String, message: String }
  deriving (Eq, Debug)
// Traits: Eq, Debug, FromReply

/// Types that a reply can be read as, as in `let size: usize = redis.ask(cmd"strlen ${key}")?`.
pub trait FromReply {
  /// Reads a reply that is no refusal.
  fn from_reply(reply: Reply) -> Self does Fail[RedisError]

  /// Reads an array of the type.
  fn array_from_reply(reply: Reply) -> Array[Self] does Fail[RedisError]
}
```

```ml
/// Sends a command and reads its reply, as in `let count: i64 = redis.ask(cmd"strlen ${key}")?`. For a
/// command that lets the server wait, such as `blpop`, `wait` says for how long, and it gets a
/// connection beside the others. A command that changes the connection, such as `select`, is a
/// `BadValue`.
fn ask[T: FromReply](
  command: RedisCommand,
  wait: Duration = duration"0s",
) -> T does Redis, Fail[RedisError]

/// Sends several commands at once, which takes about the time of one, and gives the reply to each.
/// What others send can come in between. If one is refused, the others are done all the same, and this
/// fails with `Partly`.
///
/// Also known as `pipeline`.
fn ask_all(commands: Array[RedisCommand]) -> Array[Reply] does Redis, Fail[RedisError]

/// Runs several commands with nothing in between, and gives the reply to each. If one of them is no
/// command, or the server cannot do any now, none runs. One that is refused for what is stored, such as
/// `incr` of a text, is left out, the others are done, and this fails with `Partly`: Redis takes
/// nothing back. What depends on a value that is there needs `redis.script`.
///
/// Also known as `multi`, `exec`, `atomic`.
fn transaction(
  commands: Array[RedisCommand],
) -> Array[Reply] does Redis, Fail[RedisError]

/// Runs a script in Lua, which does everything it does with nothing in between. It finds `keys` in
/// `KEYS` and `values` in `ARGV`. What it changed before a failure stays.
///
/// ```ml
/// import std/database/redis (Redis, RedisError)
///
/// /// Takes one from the stock if there is one.
/// fn take_one(item: String) -> Bool does Redis, Fail[RedisError] {
///   let text = "if tonumber(redis.call('get', KEYS[1]) or 0) < 1 then return 0 end; redis.call('decr', KEYS[1]); return 1"
///   redis.script(text, ["stock:${item}"], [])?
/// }
/// ```
///
/// Also known as `eval`, `lua`.
fn script[T: FromReply](
  text: String,
  keys: Array[String],
  values: Array[String],
) -> T does Redis, Fail[RedisError]

/// The tag of a command, such as `cmd"set ${key} ${value} ex ${60}"`. Its words are the parts, and
/// each `${}` is one part, or a piece of one, whatever is in it. An array is as many parts as it has
/// elements.
fn cmd(text: Array[String], values: Array[Array[Array[u8]]] from ToParts) -> RedisCommand
```

### Seeing what happens

```ml
/// Runs `body`, and writes a warning into the log for everything that fails, and for what takes longer
/// than `longest`, with how long it ran and how long it waited for a connection. It also shows
/// what `redis.cached` says to nobody, such as that Redis is away.
///
/// ```ml
/// import std/database/redis
/// import std/system/env (Env)
/// import std/observe/log
///
/// fn main() {
///   with log.to_standard_error
///   with redis.client(Env.variable("REDIS_URL")?)?
///   with redis.logged
///   redis.set("greeting", "Good evening")?
/// }
/// ```
fn logged[T, E](
  longest: Duration = duration"100ms",
  body: fn() -> T does (Redis, E),
) -> T does Redis, Log, Clock, E

/// Runs `body`, and measures its commands, for a page as `Metrics.text()` makes it:
///
/// | Measurement | What it is |
/// |---|---|
/// | `redis_command_duration_seconds` | How long commands ran, by `command`: its first word, or `several` |
/// | `redis_wait_duration_seconds` | How long they waited until a connection was free |
/// | `redis_failures_total` | What failed, by `command` and `failure`, such as `NotConnected` or `OOM` |
fn measured[T, E](body: fn() -> T does (Redis, E)) -> T does Redis, Metrics, Clock, E

/// Runs `body` with a span for everything that is sent together, such as `redis get`, a part of the
/// span around this block. In a service, it stands in `route.around_all` after `observed.traced(request)`
/// of `std/net/http/observed`: in `main`, where no request is around it, each question would begin a trace
/// of its own. The field `db.query.text` has the commands, and never a value. A span has failed if
/// the server refused one of its commands.
fn traced[T, E](body: fn() -> T does (Redis, E)) -> T does Redis, Trace, E
```

### The effect

- `Subscription`, an opaque type. For a handler of `Redis`: somebody who listens. `Redis.unsubscribe` ends it.

```ml
/// A server of Redis or Valkey: call `redis.get(key)` and the others, also those of the modules below this one.
/// `redis.client` and `redis.in_memory` handle it. Its operations are for a handler, and can change. While one
/// waits, other tasks run.
pub effect Redis {
  /// Sends commands one right after the other over one connection, and gives the reply to each.
  /// `wait` is how long the server may take because a command asks it to wait.
  fn send_commands(commands: Array[RedisCommand], wait: Duration) -> Answers does Fail[RedisError]
  /// Begins to listen to what is published to the topics.
  fn subscribe(topics: Array[Topic]) -> Subscription does Fail[RedisError]
  /// Waits for the next messages.
  fn next_messages(subscription: Subscription) -> Array[TopicEvent] does Fail[RedisError]
  /// Ends the use of a subscription.
  fn unsubscribe(subscription: Subscription) -> Unit
}

/// For a handler of `Redis`: the reply to each command, and how long the commands waited for a
/// connection.
pub type Answers = { replies: Array[Reply], waited: Duration }
```

### Functions of `RedisCommand`

```ml
/// The command as text for a log, with `$1` where a value is.
fn text(command: local RedisCommand) -> String
```

## `std/database/redis/hashes`
Hashes of Redis: fields with a name and a value under one key, which can be read and changed one by
one. The key ends as a whole, with `redis.expire`.

```ml
import std/database/redis (Redis, RedisError)
import std/database/redis/hashes

fn add_to_cart(cart: String, item: String) -> i64 does Redis, Fail[RedisError] {
  hashes.increment("cart:${cart}", item)?
}
```

Works only in native programs.

```ml
/// Gives a field a value.
fn set[T: Encode](key: String, field: String, value: T) -> Unit does Redis, Fail[RedisError]

/// Gives several fields their values at once.
fn set_all[T: Encode](
  key: String,
  fields: Map[String, T],
) -> Unit does Redis, Fail[RedisError]

/// The value of a field, or `None` if there is none.
fn get[T: Decode](key: String, field: String) -> Option[T] does Redis, Fail[RedisError]

/// All fields with their values. None are there if the key is not.
///
/// Also known as `hgetall`.
fn all[T: Decode](key: String) -> Map[String, T] does Redis, Fail[RedisError]

/// Adds to the number in a field, which is 0 if there is none, and gives the sum.
///
/// Also known as `hincrby`, `increase`.
fn increment(key: String, field: String, by: i64 = 1) -> i64 does Redis, Fail[RedisError]

/// Removes a field, and says whether it was there.
fn remove(key: String, field: String) -> Bool does Redis, Fail[RedisError]

/// Whether a field is there.
///
/// Also known as `hexists`, `has`.
fn contains(key: String, field: String) -> Bool does Redis, Fail[RedisError]

/// How many fields there are.
fn len(key: String) -> usize does Redis, Fail[RedisError]
```

## `std/database/redis/lists`
Lists of Redis: a line of values that programs share. A list that has nothing in it is not there, so
the first value makes it.

A value that was taken is gone from the list, also if the program that took it stops before it is
done with it. Work that must not be lost belongs into a stream of `std/database/redis/streams`.

```ml
import std/database/redis (Redis, RedisError)
import std/database/redis/lists

/// The last 20 searches of somebody.
fn note_search(person: String, text: String) -> Unit does Redis, Fail[RedisError] {
  let _count = lists.push("searches:${person}", text)?
  lists.keep_last("searches:${person}", 20)?
}
```

Works only in native programs.

```ml
/// Adds a value at the end, and gives how many there are then.
fn push[T: Encode](list: String, value: T) -> usize does Redis, Fail[RedisError]

/// Adds several values at the end, in order.
fn push_all[T: Encode](list: String, values: Array[T]) -> usize does Redis, Fail[RedisError]

/// Adds a value at the beginning.
fn push_first[T: Encode](list: String, value: T) -> usize does Redis, Fail[RedisError]

/// Takes the first value away. Only one of those who ask at the same time gets it.
fn take_first[T: Decode](list: String) -> Option[T] does Redis, Fail[RedisError]

/// Takes the last value away.
fn take_last[T: Decode](list: String) -> Option[T] does Redis, Fail[RedisError]

/// Takes the first value away, or waits for one for at most `wait`. Those who wait get one in the
/// order in which they came. While it waits, it has a connection beside the others.
///
/// Also known as `blpop`, `pop_wait`.
fn wait_for_first[T: Decode](
  list: String,
  wait: Duration,
) -> Option[T] does Redis, Fail[RedisError]

/// The values from one position to another, which is included. The first one has the position 0, and
/// the last one -1.
fn items[T: Decode](
  list: String,
  from: i64 = 0,
  to: i64 = -1,
) -> Array[T] does Redis, Fail[RedisError]

/// Keeps only the last `count` values, as for a log that must not grow.
fn keep_last(list: String, count: usize) -> Unit does Redis, Fail[RedisError]

/// How many values there are.
fn len(list: String) -> usize does Redis, Fail[RedisError]
```

## `std/database/redis/locks`
A lock that programs on several machines share. It has an end, so that a program that crashed does
not keep it.

```ml
import std/async (Async)
import std/time (Clock)
import std/database/redis (Redis, RedisError)
import std/database/redis/locks (LockError)

fn nightly(report: fn() -> Unit) -> Unit
  does Redis, Async, Clock, Fail[LockError], Fail[RedisError] {
  with _number = locks.alone("nightly-report")?
  report()
}
```

Works only in native programs.

```ml
/// Why code did not run under a lock, or not to its end.
pub type LockError =
  /// Somebody else had it for all of the time that this program wanted to wait. Nothing ran.
  | NotFree(String)
  /// Somebody else can have had it before the code was done: the server was not reached in time, or it
  /// forgot the lock.
  | Lost(String)
  deriving (Eq, Debug)
// Traits: Eq, Display, Debug, CanRetry
```

```ml
/// Runs `body` while no other program runs code under the lock `name`, and waits up to `wait` until
/// it is free. The lock ends by itself `lives` after this program stopped without giving it back.
/// Meanwhile it is kept, however long `body` takes. If that does not work, `body` is cancelled where
/// it waits, before the lock can end, and this fails with `Lost`.
///
/// No lock with an end is safe alone: a program that stood still can go on for a moment after the
/// end, and a server that takes the place of another may not know the lock. So `body` gets a number
/// that is larger for everybody who has the lock later. What it writes to can keep the largest number
/// that it saw, and refuse a smaller one, as with `update .. set lock = ${number} where lock <= ${number}`.
///
/// Also known as `mutex`, `redlock`, `fencing_token`.
fn alone[T, E](
  name: String,
  lives: Duration = duration"30s",
  wait: Duration = duration"10s",
  body: fn(i64) -> T does (Async, E),
) -> T does Redis, Async, Clock, Fail[LockError], Fail[RedisError], E
```

## `std/database/redis/rates`
So many in a time for all machines of a service together. `std/async/rate` counts those of one program.

```ml
import std/async/rate (TooMany)
import std/database/redis (Redis, RedisError)
import std/database/redis/rates
import std/net/http (Refusal)
import std/time (duration)

fn sign_in(name: String) -> Unit does Redis, Fail[RedisError], Fail[Refusal] {
  let counted: Result[Unit, TooMany] = rates.take("sign-in:${name}", most: 5, each: duration"15m")?
  counted.map_err(fn(problem) http.refusal(429, "${problem}"))?
}
```

Works only in native programs.

```ml
/// Counts one for `key`, or fails without counting if there were `most` in any time as long as `each` already, as
/// `Rate.take` does. The clock is that of the server. Panics if `most` or `each` is zero.
///
/// The server keeps a list of the last `most` times under the key `{key}:rate`, about 20 bytes for each, until `each`
/// is over. If the server is away, the program decides what is right: to go on without a limit, or to refuse.
///
/// Also known as `allow`, `hit`, `consume`, `throttle`.
fn take(
  key: String,
  most: usize,
  each: Duration,
) -> Unit does Redis, Fail[TooMany], Fail[RedisError]
```

## `std/database/redis/sets`
Sets of Redis: different values without an order.

```ml
import std/database/redis (Redis, RedisError)
import std/database/redis/sets

fn visitors(day: String, person: String) -> usize does Redis, Fail[RedisError] {
  let _is_new = sets.add("visitors:${day}", person)?
  sets.len("visitors:${day}")?
}
```

Works only in native programs.

```ml
/// Adds a value, and says whether it was not there before.
fn add[T: Encode](set: String, value: T) -> Bool does Redis, Fail[RedisError]

/// Removes a value, and says whether it was there.
fn remove[T: Encode](set: String, value: T) -> Bool does Redis, Fail[RedisError]

/// Whether a value is there.
///
/// Also known as `sismember`, `has`.
fn contains[T: Encode](set: String, value: T) -> Bool does Redis, Fail[RedisError]

/// Takes any one of the values away.
fn take[T: Decode](set: String) -> Option[T] does Redis, Fail[RedisError]

/// All values, in no order. A large set is read at once, which holds the server up for others.
fn items[T: Decode](set: String) -> Array[T] does Redis, Fail[RedisError]

/// The values that are in every one of the sets.
fn in_all[T: Decode](keys: Array[String]) -> Array[T] does Redis, Fail[RedisError]

/// The values that are in at least one of the sets.
fn in_any[T: Decode](keys: Array[String]) -> Array[T] does Redis, Fail[RedisError]

/// How many values there are.
fn len(set: String) -> usize does Redis, Fail[RedisError]
```

## `std/database/redis/sorted_sets`
Sorted sets of Redis: different values, each with a number that orders them, its score, such as the
points of players or the time at which something is due. A score is a `f64`, so whole numbers above
9007199254740992 are rounded.

```ml
import std/database/redis (Redis, RedisError)
import std/database/redis/sorted_sets

fn best(player: String, points: f64) -> Array[(String, f64)] does Redis, Fail[RedisError] {
  let _sum = sorted_sets.increment("points", player, points)?
  sorted_sets.top("points", 10)?
}
```

Works only in native programs.

```ml
/// Gives a value a score, and says whether the value is new.
fn set[T: Encode](set: String, value: T, score: f64) -> Bool does Redis, Fail[RedisError]

/// Adds to the score of a value, which is 0 if it is new, and gives the sum.
///
/// Also known as `zincrby`, `increase`.
fn increment[T: Encode](set: String, value: T, by: f64) -> f64 does Redis, Fail[RedisError]

/// The score of a value, or `None` if it is not there.
fn get[T: Encode](set: String, value: T) -> Option[f64] does Redis, Fail[RedisError]

/// How many values have a higher score, so 0 for the best one. Of values with the same score, the
/// one whose text is later comes first.
fn rank[T: Encode](set: String, value: T) -> Option[usize] does Redis, Fail[RedisError]

/// The values with the highest scores, the highest first.
fn top[T: Decode](set: String, count: usize) -> Array[(T, f64)] does Redis, Fail[RedisError]

/// The values with a score from `low` to `high`, both included, the lowest first.
fn between[T: Decode](
  set: String,
  low: f64,
  high: f64,
  most: usize = 1000,
) -> Array[(T, f64)] does Redis, Fail[RedisError]

/// Removes a value, and says whether it was there.
fn remove[T: Encode](set: String, value: T) -> Bool does Redis, Fail[RedisError]

/// Removes the values with a score from `low` to `high`, both included, and gives their number.
fn remove_between(set: String, low: f64, high: f64) -> usize does Redis, Fail[RedisError]

/// How many values there are.
fn len(set: String) -> usize does Redis, Fail[RedisError]
```

## `std/database/redis/streams`
Streams of Redis: a log of entries that groups of programs work on, each entry one of the group,
and again until it is done.

```ml
import std/async (Async)
import std/database/redis (Redis, RedisError)
import std/database/redis/streams
import std/encoding (Codec)
import std/time (Clock)

type Letter = { to: String, text: String } deriving (Codec)

fn post(letter: Letter) -> Unit does Redis, Fail[RedisError] {
  let _id = streams.add("letters", letter)?
}

fn send_all() -> Unit does Redis, Async, Clock, Console, Fail[RedisError] {
  with entry = streams.consume("letters", "mail", set_aside: Some("letters-failed"))?
  let letter: Letter = streams.decode(entry)?
  print_line("to ${letter.to}: ${letter.text}")
}
```

Works only in native programs.

```ml
/// An entry of a stream, with the name that the server gave it, such as `1798104600250-0`: the
/// milliseconds since 1970, and a number. `add` writes the field `value`, and other programs may
/// write others.
pub type StreamEntry = { id: String, fields: Map[String, Array[u8]] } deriving (Eq, Debug)
// Traits: Eq, Debug

/// Where a group begins that is not there yet.
pub type GroupStart =
  /// With the first entry that is in the stream.
  | Oldest
  /// With what is added after the group was made.
  | Newest
  deriving (Eq, Debug)
// Traits: Eq, Debug
```

```ml
/// Adds a value at the end, and gives the name of its entry. With `most`, the oldest entries go when
/// there are about that many, also those that a group has not worked on yet. Without it, the stream
/// grows for ever.
///
/// Also known as `xadd`, `append`, `produce`.
fn add[T: Encode](
  stream: String,
  value: T,
  most: Option[usize] = None,
) -> String does Redis, Fail[RedisError]

/// Reads the value that `add` wrote.
fn decode[T: Decode](entry: local StreamEntry) -> T does Fail[RedisError]

/// The entries after the one with the name `after`, or from the first one, the oldest first.
///
/// Also known as `xrange`.
fn entries(
  stream: String,
  after: Option[String] = None,
  most: usize = 100,
) -> Array[StreamEntry] does Redis, Fail[RedisError]

/// The entries after the one with the name `after`, and then every one that is added, as it comes.
/// Without `after`, only those that are added from now on. Each program that follows a stream gets all
/// of them. If the connection is lost, it goes on where it was, for as long as that takes. It fails if
/// the first question does.
///
/// Also known as `tail`, `xread`.
fn follow[E](
  stream: String,
  after: Option[String] = None,
) -> Stream[StreamEntry, (Redis, Async, Fail[RedisError], E)]

/// The last entries, or those before the one with the name `before`, the oldest first: what somebody sees who comes to a
/// chat, and what comes when they go back. `follow` with the name of the newest one goes on from there.
///
/// Also known as `xrevrange`, `tail`, `latest`, `newest`, `history`.
fn last(
  stream: String,
  before: Option[String] = None,
  most: usize = 100,
) -> Array[StreamEntry] does Redis, Fail[RedisError]

/// How many entries there are.
fn len(stream: String) -> usize does Redis, Fail[RedisError]

/// Calls `each` with every entry of the stream that comes to this program, `parallel` of them at the
/// same time, until the task is cancelled. All programs that name the same `group` share the entries. An
/// entry is done when `each` has ended for it, and never before. So none is lost, and one can come
/// twice: `each` has to be safe to repeat.
///
/// If `each` fails and its failure `is_temporary`, or takes longer than `within`, it is tried again,
/// with longer and longer pauses, for `retry_for`. After that, or at once if the failure is for good,
/// the entry goes to the stream `set_aside`, with the fields `failed-stream`, `failed-id`, and
/// `failed-problem`. Without `set_aside`, `consume` ends with `Unhandled`, and the entry comes again
/// after the next start. It ends as well if ten entries were set aside and none went well in between.
///
/// An entry is kept for this program for as long as `each` works on it. If the program stops in the
/// middle, another one gets its entries, after half a minute if it had no time to give them back. An
/// entry that was begun five times and never came to an end is set aside as well.
///
/// Also known as `xreadgroup`, `subscribe`, `worker`, `consumer_group`.
fn consume[X: Display + CanRetry, Y: Display + CanRetry, Z: Display + CanRetry, E](
  stream: String,
  group: String,
  start: GroupStart = Oldest,
  parallel: usize = 10,
  within: Duration = duration"1m",
  retry_for: Duration = duration"15m",
  set_aside: Option[String] = None,
  each: kept fn(StreamEntry) -> Unit does (Async, Fail[X], Fail[Y], Fail[Z], E),
) -> Unit does Redis, Async, Clock, Fail[RedisError], E
```

## `std/database/sqlite`
SQLite: a database that is one file, or only in memory, in the process of the program. Everything else
is in `std/database`.

```ml
import std/database (Migration, sql)
import std/database/sqlite

fn main() {
  with sqlite.database("notes.db")?
  let sql = "create table notes (id integer primary key, text text not null) strict"
  database.migrate([Migration { name: "1-notes", sql, runs: InTransaction }])?
  let count: i64 = database.query_one(sql"select count(*) from notes")?
  print_line("${count} notes")
}
```

Works only in native programs.

- `SqlitePool`, an opaque type. For a handler of `Sqlite`: a database that is open. `Sqlite.close` ends its use.

```ml
/// Files with a database, which only the native target has. `database` performs its operations.
/// Its operations are for a handler, and can change.
pub effect Sqlite {
  /// Opens the file, so that one that is no database is a failure at once.
  fn open(
    path: String,
    readers: usize,
    wait: Duration,
    within: Duration,
  ) -> SqlitePool does Fail[DatabaseError]

  /// Like `Database.run_query`, as all of the next ones are like those of `Database`.
  fn run_query(
    pool: local SqlitePool,
    transaction: Option[Transaction],
    query: Query,
  ) -> Rows does Fail[DatabaseError]

  fn open_rows(
    pool: local SqlitePool,
    transaction: Option[Transaction],
    query: Query,
  ) -> OpenRows does Fail[DatabaseError]

  fn next_rows(rows: OpenRows) -> Option[Rows] does Fail[DatabaseError]
  fn close_rows(rows: OpenRows) -> Unit

  fn copy_rows(
    pool: local SqlitePool,
    transaction: Option[Transaction],
    table: String,
    columns: Array[String],
    rows: Array[Array[ColumnValue]],
  ) -> Unit does Fail[DatabaseError]

  fn apply(
    pool: local SqlitePool,
    migrations: Array[Migration],
    within: Duration,
  ) -> Unit does Fail[DatabaseError]

  fn begin(
    pool: local SqlitePool,
    transaction: Option[Transaction],
    isolation: Isolation,
    read_only: Bool,
  ) -> Transaction does Fail[DatabaseError]

  fn commit(transaction: Transaction) -> Unit does Fail[DatabaseError]
  fn finish(transaction: Transaction) -> Unit

  /// Closes the file.
  fn close(pool: SqlitePool) -> Unit
}
```

```ml
/// Opens the database in the file `path`, runs `body` with it, and closes the file however `body` ends.
/// The file is made if it is not there, but its folder is not. An empty path fails, and so does `:memory:`, for which
/// there is `in_memory`.
///
/// One statement or transaction that changes something runs at a time, and up to `readers` that only read
/// run beside it. Others wait up to `wait`, also for another program that has the file open, and a
/// statement may take `within`.
///
/// So a program has several connections, and what holds for one of them is refused as a statement: `attach`, and a
/// `pragma` that changes a setting, such as `foreign_keys`. A temporary table belongs to one of them as well,
/// so a transaction that makes one also drops it.
///
/// Also known as `connect`, `open`.
fn database[T, E](
  path: String,
  readers: usize = 4,
  wait: Duration = duration"5s",
  within: Duration = duration"30s",
  body: fn() -> T does (Database, E),
) -> T does Sqlite, Fail[DatabaseError], E

/// Runs `body` with a new, empty database that is only in memory and gone afterwards, for tests that run
/// real SQL. It has one connection, so what is outside of a transaction or a stream waits for its end;
/// where no other task runs at the same time, as in a test, that is the failure `Conflict`.
fn in_memory[T, E](body: fn() -> T does (Database, E)) -> T does E
```

## `std/debug`
The value that `Debug` shows, taken apart: `std/observe/log` makes the JSON of a log from it. A
program needs this module only for a `Debug` by hand, which `deriving (Debug)` makes unnecessary.

The type `DebugParts` has the variants of `Value`, and is not `Value` itself, because every program has the
prelude, and would have all of `std/encoding` with it.

```ml
/// A value in the parts that `debug_parts` of `Debug` gives. `deriving (Debug)` writes that function.
/// An implementation by hand needs it only if the value is more than one text in a log.
pub type DebugParts =
  /// There is no value, as for `None`.
  | Null
  | Boolean(Bool)

  /// The digits of a number as JSON writes them, such as `12`, `0.5`, or `1e30`, so that none is lost.
  | Number(String)
  | Text(String)
  | List(Array[DebugParts])

  /// Names with values, as those of a record.
  | Object(Array[(String, DebugParts)])
  deriving (Eq, Debug)
// Traits: Eq, Debug
```

## `std/encoding`
What all formats share: the value into which each is read, the traits that a type of the program
derives, and what is said of a mistake.

```ml
import std/encoding (Codec, DecodeError)
import std/encoding/json
import std/encoding/yaml

type Service = { name: String, port: u16, tags: Array[String] } deriving (Debug, Codec)

fn main() {
  let service: Service = yaml.decode("name: shop\nport: 8080\ntags: [a, b]")?
  print_line(json.encode(service))   // {"name":"shop","port":8080,"tags":["a","b"]}

  let wrong: Result[Service, DecodeError] = json.decode("{\"name\": \"shop\", \"port\": \"80\"}")
  if let Err(error) = wrong { print_line(error) }
  // line 1, column 25: port: expected a whole number, found a string
  // line 1, column 1: tags: the field is missing
}
```

Every format has the same words: `parse` reads into a `Value`, `decode` into a type of the
program, and `encode` writes. All that read fail with a `DecodeError`.

### Values, and types of the program

- `Number`, an opaque type. A number of a file or of another program. It keeps what was written: `19.90`, `1e400`, and `9007199254740993` come out as they went in, and `1.0` is not `1`. Two numbers are equal if they are written the same way, so compare amounts after `to_decimal` or `to_f64`. Also known as `BigDecimal`, `BigInt`. Traits: `Eq`, `Display`, `Debug`, `Encode`, `Decode`, `Shaped`.

```ml
/// A value of a file, of a request, or of another program, whatever its format is. The fields of an
/// object keep their order.
///
/// Also known as `Json`, `JsonValue`, `JsonNode`.
pub type Value =
  /// also: nil, none
  | Null

  /// also: Bool, true, false
  | Boolean(Bool)
  | Number(Number)

  /// also: string, String
  | Text(String)

  /// JSON, TOML, YAML, and CSV write bytes as a text in base64, so reading gives a `Text`. Only `!!binary` of
  /// YAML gives this one.
  /// also: Blob
  | Bytes(Array[u8])

  /// A date or a time in the form of RFC 3339. TOML writes it without quotes, and the others as a
  /// text, so only TOML gives one when it reads.
  /// also: Date, Time, DateTime, Timestamp
  | Moment(String)

  /// also: array
  | List(Array[Value])

  /// also: object, dict, table
  | Object(Array[(String, Value)])
  deriving (Eq)
// Traits: Eq, Debug, FromColumn, ToSql, FromRow, Encode, Decode, Shaped

/// Types that can be written and read.
///
/// Also known as `Serde`, `Codable`.
pub trait Codec = Encode + Decode

/// Types whose values can be written in every format. Each type has one form, which `Encode` writes and which is
/// the only one that `Decode` reads (TYP-26, PRG-298):
///
/// | Type | What it is in JSON |
/// |---|---|
/// | `i8` to `i64`, `u8` to `u64`, `usize` | A number with all of its digits: `9007199254740993` |
/// | `f32`, `f64` | A number with a point: `0.5`, `1.0`. JSON has no number for `"NaN"`, `"Infinity"`, and `"-Infinity"`, which are texts |
/// | `Decimal` | A number with all of its digits: `19.99` |
/// | `Quoted[T]` for a type `T` of numbers | A number in quotes: `"9007199254740993"` |
/// | `Bool` | `true` or `false` |
/// | `String`, `Char` | A text |
/// | `Array[u8]` | A text in base64 with `+`, `/`, and `=` at the end: `"AP8Q"` |
/// | `Time` | A text in the form of RFC 3339: `"2026-12-18T19:31:52.004000Z"` |
/// | `Duration` | A text in the form of ISO 8601: `"PT1H30M"` |
/// | `Date`, `TimeOfDay`, `LocalDateTime` | `"2026-12-22"`, `"09:30:00"`, `"2026-12-22T09:30:00"` |
/// | `Zone`, `Uuid`, `Url`, `LogLevel` | Its text: `"Europe/Stockholm"`, `"warning"` |
/// | `Unit` | `null` |
/// | `Option[T]` | `null` for `None`, and the value itself for `Some`. It has no form if `T` can be `null` itself |
/// | `Array`, `List`, `Set`, a tuple | A list. Reading a `Set` takes a value that comes twice once |
/// | `Map[K, V]` | An object: `{"tea": 3}`. A key is a text, a number, a `Bool`, or the name of a variant, and any other type of key has no form |
/// | `Value` | What it is |
/// | A record | An object with the names of its fields |
/// | A sum type whose variants all hold nothing | A text with the name of the variant: `"Open"` |
/// | The same with `tag: "kind"` | An object: `{"kind": "Open"}` |
/// | Any other sum type, which needs a `tag` | An object with the fields of the variant too: `{"kind": "Paid", "amount": 5}`. A variant whose values have no names has no form |
/// | An opaque type | What is in it |
///
/// `deriving` writes both for a type of the program, and what stands after the trait changes the form where another
/// program has a different one:
///
/// ```ml
/// import std/encoding (Codec)
/// import std/encoding/json
///
/// type Payment =
///   | Cash { amount_paid: i32 }
///   | Free
///   deriving (Codec(tag: "kind", names: "camelCase"))
///
/// assert(json.encode([Cash { amount_paid: 5 }, Free]) == "[{\"kind\":\"cash\",\"amountPaid\":5},{\"kind\":\"free\"}]")
/// ```
///
/// Other formats write the same as far as they can:
///
/// - **YAML** writes numbers that are none as `.nan` and `.inf`, and **TOML** as `nan` and `inf`. TOML has dates and
///   times of its own, without quotes, for `Time`, `Date`, `TimeOfDay`, and `LocalDateTime`. It has no `null`, so a
///   field that would be one is left out.
/// - **CSV**, queries, forms, environment variables, and the command line have only texts. A number and a `Bool` are
///   read from the text that JSON has without quotes, and the type of the field says which of them it is. A record
///   or a map in a field has no form there.
/// - A list in a query or a form is its name several times: `tag=a&tag=b`. In an environment variable and on the
///   command line, it is its values with commas between them: `80,443`.
/// - **A database** has types of its own (PRG-216), and a **log** is for people, so it takes every value (PRG-33).
///
/// Also known as `Serialize`, `Serializable`, `ToJson`.
pub trait Encode: Shaped {
  fn encode(self) -> Value

  /// An array of values of this type. Only bytes have a form of their own.
  fn encode_many(items: Array[Self]) -> Value

  /// Writes one value to a writer without a `Value` in between.
  fn write[R: ValueWriter](self, writer: R) -> Unit

  /// Writes an array of values to a writer. Only bytes have a form of their own.
  fn write_many[R: ValueWriter](items: Array[Self], writer: R) -> Unit
}

/// Types whose values can be read from every format, in the one form that the table of `Encode` has. A text is no
/// number and a number is no text, and what does not fit fails with every mistake and its place.
///
/// A field that the type does not have is a mistake too, so nobody wonders why `prot = 80` changes nothing. A type
/// that reads what others send, who add fields when they like, says that it takes no notice of them:
///
/// ```ml
/// import std/encoding (Decode)
/// import std/encoding/json
///
/// type Release = { name: String } deriving (Decode(unknown: Ignored))
///
/// let release: Release = json.decode("{\"name\": \"1.2\", \"stars\": 7}")?
/// assert(release.name == "1.2")
/// ```
///
/// Also known as `Deserialize`, `Deserializable`, `FromJson`.
pub trait Decode: Shaped {
  /// Fails if the value is none of this type. `expected` words the failure.
  fn decode(value: Value) -> Self does Fail[DecodeError]

  /// An array of values of this type. Only bytes have a form of their own.
  fn decode_many(value: Value) -> Array[Self] does Fail[DecodeError]

  /// Reads one value from a reader without a `Value` in between. `None` if the text does not fit.
  fn read[R: ValueReader](reader: R) -> Option[Self]

  /// An array of values of this type from a reader. Only bytes have a form of their own.
  fn read_many[R: ValueReader](reader: R) -> Option[Array[Self]]
}

/// Types that say what their values look like outside of the program, which `deriving` writes with
/// `Encode` and with `Decode`. So whoever reads a setting, a column of CSV, or a file knows what fits
/// before it reads.
pub trait Shaped {
  fn shape() -> Shape

  /// The shape of an array of values of this type. Only bytes have one of their own.
  fn shape_of_many() -> Shape
}

/// A reader of one format, which a `Decode` uses to fill a value while it reads the text, without a
/// `Value` in between. `None` means that the text does not fit, and then the format reads a `Value`
/// to give the mistakes with their places.
pub trait ValueReader {
  /// Reads one value at the place where reading is.
  fn read_value(self) -> Option[Value]

  /// Takes `null` if it is there, and leaves the place where it is otherwise.
  fn take_null(self) -> Bool

  /// Takes `true` or `false` if one is there.
  fn take_boolean(self) -> Option[Bool]

  /// Takes a number if one is there.
  fn take_number(self) -> Option[Number]

  /// Takes a text if one is there.
  fn take_text(self) -> Option[String]

  /// Takes the start of a list. False if a list does not begin here.
  fn open_list(self) -> Bool

  /// At a list after its `[`, with `first` true before its first element: `1` if an element follows,
  /// with the separator before it taken, `0` at the `]`, and `-1` if the text does not fit.
  fn next_item(self, first: Bool) -> i32

  /// Takes the start of an object. False if an object does not begin here.
  fn open_object(self) -> Bool

  /// At an object after its `{`, with `first` true before its first field: `Some(name)` if a field
  /// follows, with its name and the `:` taken, and `None` at the `}`. `failed` says whether the text
  /// did not fit instead.
  fn next_field(self, first: Bool) -> Option[String]

  /// Whether a method gave up because the text does not fit.
  fn failed(self) -> Bool

  /// Whether only space is left after the value.
  fn at_end(self) -> Bool
}

/// A writer of one format, which an `Encode` uses to write a value while it goes through the type,
/// without a `Value` in between.
pub trait ValueWriter {
  /// Writes a value that is already a `Value`.
  fn write_value(self, value: local Value) -> Unit

  /// Writes `null`.
  fn write_null(self) -> Unit

  /// Writes `true` or `false`.
  fn write_boolean(self, value: Bool) -> Unit

  /// Writes a number as the format writes it.
  fn write_number(self, value: Number) -> Unit

  /// Writes a whole number of 64 bits with a sign.
  fn write_i64(self, value: i64) -> Unit

  /// Writes a whole number of 64 bits without a sign.
  fn write_u64(self, value: u64) -> Unit

  /// Writes a floating-point number of 64 bits.
  fn write_f64(self, value: f64) -> Unit

  /// Writes a text, with the escapes that the format needs.
  fn write_text(self, value: String) -> Unit

  /// Writes bytes in the form that the type has outside, such as base64 in JSON.
  fn write_bytes(self, value: Array[u8]) -> Unit

  /// Writes the start of a list.
  fn begin_list(self) -> Unit

  /// Writes the end of a list.
  fn end_list(self) -> Unit

  /// Writes the start of an object.
  fn begin_object(self) -> Unit

  /// Writes the end of an object.
  fn end_object(self) -> Unit

  /// Writes the name of a field and the sign after it, with the escapes that the format needs, and
  /// the sign before it unless it is the first field.
  fn write_field(self, first: Bool, name: String) -> Unit

  /// Writes the sign between two elements or fields.
  fn write_comma(self) -> Unit
}

/// A number that stands in quotes outside of the program: `"9007199254740993"`. Programs in JavaScript
/// round numbers above 2^53, and some send amounts of money as `"19.99"`, so they and a type of this
/// program agree on quotes. It is read from quotes only, and a plain number is a mistake.
///
/// ```ml
/// import std/encoding (Codec, Quoted)
/// import std/encoding/json
///
/// type Post = { id: Quoted[i64], likes: i64 } deriving (Codec)
///
/// let post: Post = json.decode("{\"id\": \"9007199254740993\", \"likes\": 7}")?
/// assert(post.id.value == 9007199254740993)
/// assert(json.encode(post) == "{\"id\":\"9007199254740993\",\"likes\":7}")
/// ```
///
/// Also known as `StringNumber`, `BigInt`, `stringified`.
pub type Quoted[T] = { value: T } deriving (Eq, Ord, Debug)
// Traits: Eq, Ord, Debug, Encode, Decode, Shaped

/// What the values of a type look like outside of the program. The parts are in a function,
/// because a type can have a part of its own type.
///
/// Also known as `Schema`.
pub type Shape =
  /// Any text: a `String`, or an opaque type around it.
  | AnyText

  /// Text with a form of its own, such as a `Date`.
  | FormedText

  /// `true` or `false`.
  | Flag
  | Numeric

  /// An `Array[u8]`.
  | Binary

  /// A list, with the shape of its elements.
  | Elements(fn() -> Shape)

  /// A list of values that are all different: a `Set`.
  | Distinct(fn() -> Shape)

  /// A list with one value of each of these shapes: a tuple.
  | Together(fn() -> Array[Shape])

  /// An object with any names, and the shape of its values.
  | Entries(fn() -> Shape)

  /// `Null`, or a value with this shape.
  | Nullable(fn() -> Shape)

  /// A record, with the names of its fields, and whether it takes no notice of others, as with
  /// `Decode(unknown: Ignored)`.
  | Fields {
    fields: fn() -> Array[(String, Shape)],

    /// The names that the same fields have in the code, for `outside_names`.
    in_code: fn() -> Array[String],
    ignores_unknown: Bool,
  }

  /// A text that is one of these names: a sum type whose variants all hold nothing. `takes_others` is
  /// whether it takes every other name too, as with `Other as _`.
  | Names { names: fn() -> Array[String], takes_others: Bool }

  /// An object with the name of a variant in the field `tag`, and the fields that this variant has: a
  /// sum type with `Codec(tag: "type")`.
  | Variants {
    tag: String,
    variants: fn() -> Array[(String, Array[(String, Shape)])],
    takes_others: Bool,
    ignores_unknown: Bool,
  }

  /// Nothing more is known.
  | AnyValue
// Traits: Eq, Debug
```

```ml
/// Fails because the value is not what a type needs, for a `Decode` that is written by hand:
/// `expected("a color", found)` is the failure `expected a color, found a number`.
fn expected(what: local String, found: local Value) -> Never does Fail[DecodeError]

/// The names that other programs know a field by, from the outside in: `["pool", "maxSize"]` for
/// `.pool.max_size` in a type with `Codec(names: "camelCase")`. `None` if the shape of the type has no
/// such field, which is only so if it was written by hand.
fn outside_names[T: Shaped, V](field: FieldOf[T, V]) -> Option[Array[String]]
```

### Mistakes

```ml
/// Why a text could not be read, or does not fit a type. It has all mistakes that were found, in
/// their order, and at most 50. As text, each is on a line of its own.
///
/// Also known as `ParseError`, `SyntaxError`, `ValidationError`.
pub type DecodeError = { mistakes: Array[Mistake] } deriving (Eq, Debug)
// Traits: Eq, Display, Debug, CanRetry

/// One thing that is wrong, and where. As text, it is such as
/// `line 12, column 9: services[0].port: expected a number, found a string`.
pub type Mistake = {
  /// The names of the fields and the positions in lists, from the outside in, such as
  /// `["services", "0", "port"]`. Empty for a mistake in the form of the text.
  path: Array[String],

  /// Where the value or its name is in the text, both beginning with 1. `None` if the value does not come
  /// from a text.
  line: Option[usize],
  column: Option[usize],
  problem: String,

  /// Whether the value has the form of the type, and the function that checks the values of an
  /// opaque type refused it (MOD-21). So the value is wrong, and not its form.
  by_check: Bool,

  /// Whether the name at the end of `path` is what is wrong, because the type does not have it
  /// (TYP-103).
  in_name: Bool,
} deriving (Eq, Debug)
// Traits: Eq, Display, Debug
```

### Functions of `Value`

```ml
/// The value inside of objects and lists, by the names of the fields and the positions in lists, as
/// a `Mistake` has them. `None` if there is none.
///
/// ```ml
/// import std/encoding/json
///
/// let order = json.parse("{\"items\": [{\"price\": 19.90}]}")?
/// assert(order.at(["items", "0", "price"]).debug() == "Some(Number(19.90))")
/// ```
///
/// Also known as `get`, `get_in`, `pointer`.
fn at(value: Value, path: local Array[String]) -> Option[Value]

/// The value at a place inside of another one, as a type of the program:
///
/// ```ml
/// import std/core/decimal (Decimal)
/// import std/encoding/json
///
/// let order = json.parse("{\"items\": [{\"price\": 19.99}]}")?
/// let price: Decimal = order.read(["items", "0", "price"])?
/// assert(price == decimal"19.99")
/// ```
///
/// What is not there is read as `Null`, so an `Option` is `None` then.
fn read[T: Decode](value: Value, path: Array[String]) -> T does Fail[DecodeError]
```

### Functions of `Number`

```ml
/// A whole number, as in `Number.new(8080)`.
fn new(value: i64) -> Number

/// A whole number that an `i64` may not have.
fn from_u64(value: u64) -> Number

/// A number with a point, also for `1.0`. `NaN` and the infinite numbers are kept as well.
fn from_f64(value: f64) -> Number

/// All digits of a `Decimal`.
fn from_decimal(value: local Decimal) -> Number

/// The nearest `f64`. It is infinite if the number is larger than each of them.
///
/// Also known as `as_number`, `as_f64`, `float`.
fn to_f64(number: local Number) -> f64

/// The number if it is whole and fits, however it is written: `5`, `5.0`, and `5e0` are 5.
fn try_to_i64(number: local Number) -> Option[i64]

/// The number if it is whole and fits, as `try_to_i64` does.
fn try_to_u64(number: local Number) -> Option[u64]

/// The number with all of its digits. `None` for `NaN`, for an infinite number, and for one with
/// more than a hundred zeros that are not written, such as `1e999`. A list of those would need a
/// thousand times the memory of its text.
fn try_to_decimal(number: local Number) -> Option[Decimal]
```

### Functions of `Mistake`

```ml
/// The path as people write it, such as `services[0].port`. A name that is no plain word is
/// `["the name"]`, so that it cannot be taken for several. One of digits looks like a position.
fn place(mistake: local Mistake) -> String
```

## `std/encoding/base64`
Bytes as text in base64 (RFC 4648): four characters for each three bytes.

```ml
import std/encoding/base64

assert(base64.encode([104, 105]) == "aGk=")
assert(base64.encode_url([255, 254]) == "__4")
assert(base64.decode("aGk") == Some([104, 105]))
assert(base64.decode("not!") == None)
```

```ml
/// The bytes with `+` and `/`, and with `=` at the end, so that the text is a multiple of four long.
///
/// Also known as `to_base64`, `b64encode`, `btoa`.
fn encode(bytes: local Array[u8]) -> String

/// The bytes for addresses, names of files, and tokens: with `-` and `_`, and without `=`.
///
/// Also known as `urlsafe_b64encode`, `base64url`.
fn encode_url(bytes: local Array[u8]) -> String

/// The bytes of a text in either alphabet, with or without `=` at its end. `None` for every other
/// text: one with a space, with letters of both alphabets, or with bits at its end that no byte has.
///
/// Also known as `from_base64`, `b64decode`, `atob`.
fn decode(text: local String) -> Option[Array[u8]]
```

## `std/encoding/compress`
Making bytes smaller and back: gzip, zlib, deflate, zstd, and brotli, at once or in parts.

```ml
import std/encoding/compress

fn main() {
  let text = "the same words again and again and again and again"
  let small = compress.pack(Gzip, text.to_bytes())
  let whole = compress.unpack(Gzip, small)?
  print_line("${small.len() < whole.len()}")   // true
}
```

Works only in native programs.

```ml
/// A form of smaller bytes.
pub type Format =
  /// The one that every tool and every browser reads, with a check of the bytes (RFC 1952).
  | Gzip

  /// The same inside another envelope, which HTTP calls `deflate` (RFC 1950).
  | Zlib

  /// The inside of both, without an envelope (RFC 1951).
  | Deflate

  /// For files and services that need this form (RFC 8878). Packing has one level, whatever `level` says. It takes
  /// about as long as `Gzip` and gives more bytes, and many more than the `zstd` of others. Bytes that need a window
  /// of more than 8 MiB, as large files of `zstd --ultra` and `zstd --long` do, are `Broken`.
  | Zstd

  /// The smallest for text, for browsers (RFC 7932).
  | Brotli
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// How much work packing is. More work makes fewer bytes.
pub type CompressLevel =
  | Fast
  | Usual
  /// For bytes that are packed once and read often. It can take a hundred times as long as `Fast`.
  | Small
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// Why bytes could not be unpacked.
pub type CompressError =
  /// They are not whole bytes of this form, with the reason.
  | Broken { format: Format, reason: String }
  /// They would become more bytes than the limit.
  | TooLarge { most_bytes: usize }
  deriving (Eq, Debug)
// Traits: Eq, Display, Debug, CanRetry
```

```ml
/// The bytes in a smaller form.
fn pack(format: Format, bytes: local Array[u8], level: CompressLevel = Usual) -> Array[u8]

/// The bytes that `pack` or another program made smaller. Fails with `TooLarge` if they become more
/// than `most_bytes`, so that a few bytes from somebody else cannot fill the memory.
fn unpack(
  format: Format,
  bytes: local Array[u8],
  most_bytes: usize = 16777216,
) -> Array[u8] does Fail[CompressError]

/// Packs what `body` writes, and passes it on to `out` as it is made, with about 1 MiB in memory:
///
/// ```ml
/// import std/core/stream (Writer)
/// import std/encoding/compress
///
/// fn log_file[E](out: Writer[E], lines: Array[String]) -> Unit does E {
///   with packed = compress.writer(Gzip, out)
///   for line in lines { packed.write_text("${line}\n") }
/// }
/// ```
///
/// `body` can do what `out` does. `Writer` shows how it can do more, such as read a table.
///
/// Also known as `GzipWriter`, `GZIPOutputStream`, `createGzip`.
fn writer[T, E](
  format: Format,
  out: Writer[E],
  level: CompressLevel = Usual,
  body: fn(Writer[E]) -> T does E,
) -> T does E

/// Unpacks bytes that come one part after the other, such as those of a file, at most 64 KiB at
/// once. It ends with `TooLarge` before there are more than `most_bytes`, and with `Broken` where it
/// finds that the bytes are, which can be after it gave some of them.
///
/// ```ml
/// import std/encoding/compress
/// import std/system/files
///
/// fn main() {
///   let mut size: usize = 0
///   for part in compress.unpack_stream(Gzip, files.parts("log.gz"))? { size += part.len() }
///   print_line("${size}")
/// }
/// ```
///
/// Also known as `GzipReader`, `GZIPInputStream`, `createGunzip`.
fn unpack_stream[E](
  format: Format,
  bytes: Stream[Array[u8], E],
  most_bytes: usize = 1073741824,
) -> Stream[Array[u8], (Fail[CompressError], E)]

/// The CRC-32 of `bytes`, which finds bytes that were changed by accident. It finds nothing that
/// somebody changed on purpose: `crypto.digest` does. For bytes in parts, `before` is the CRC-32
/// of those that came first.
fn crc32(bytes: local Array[u8], before: u32 = 0) -> u32
```

## `std/encoding/csv`
Comma-separated values (RFC 4180), as spreadsheets and databases write them.

```ml
import std/core/decimal (Decimal)
import std/encoding (Codec)
import std/encoding/csv

type Sale = { item: String, price: Decimal, note: Option[String] } deriving (Debug, Codec)

fn main() {
  let sales: Array[Sale] = csv.decode("item,price,note\ntea,4.50,\n\"cake, big\",12,\n")?
  print_line(sales[1].item)   // cake, big
  print_line(csv.encode(sales))
}
```

Fields are found by the names in the first line, so columns can be in any order, and others are
left out. With `header: false` there is no such line, and the fields have the order of the type.

CSV has one text for each field. An empty one is `None` for an `Option`, so an empty text is
read back as `None` too. A list or a record inside of a row is JSON in its field. A row has as
many fields as the header: another number is a mistake, because it moves values to other columns.

### Rows as types of the program

```ml
/// Reads the rows of a text. All mistakes in all rows are told at once, each with its line. A column that
/// the type does not have is one, unless the type has `Decode(unknown: Ignored)`. A type with a list or a
/// record in a field is a panic, because a field of CSV is one text.
///
/// Also known as `read_records`, `DictReader`, `from_csv`.
fn decode[T: Decode](
  text: local String,
  separator: Char = ',',
  header: Bool = true,
) -> Array[T] does Fail[DecodeError]

/// Reads the rows of a text that comes in parts, one by one, so a file of any size needs little
/// memory. The stream ends with the first row that has a mistake. A row of more than `most_bytes` is
/// one.
///
/// ```ml
/// import std/encoding (Codec)
/// import std/encoding/csv
/// import std/system/files
///
/// type Visit = { page: String, seconds: i32 } deriving (Codec)
///
/// fn main() {
///   let mut seconds = 0
///   for visit: Visit in csv.decode_stream(files.parts("visits.csv"))? {
///     seconds += visit.seconds
///   }
///   print_line("${seconds}")
/// }
/// ```
fn decode_stream[T: Decode, E](
  bytes: Stream[Array[u8], E],
  separator: Char = ',',
  header: Bool = true,
  most_bytes: usize = 16777216,
) -> Stream[T, (Fail[DecodeError], E)]

/// `decode_stream` that does not stop at a row that is wrong: such a row is an `Err` that says where it is and
/// what is wrong with it, and the next one comes after it. If a quote has no partner, the row ends with its
/// line. What the header has wrong, a row of more than `most_bytes`, and bytes that are no UTF-8 are still
/// failures.
///
/// ```ml
/// import std/core/stream (Stream)
/// import std/encoding (Codec, DecodeError)
/// import std/encoding/csv
///
/// type Visit = { page: String, seconds: i32 } deriving (Codec)
///
/// let file = Stream.from_items(["page,seconds\nstart,12\nabout\nprices,soon\nend,3\n".to_bytes()])
/// let mut seconds = 0
/// let mut wrong: Array[String] = []
/// for visit: Result[Visit, DecodeError] in csv.decode_results(file)? {
///   match visit {
///     Ok(visit) => seconds += visit.seconds
///     Err(error) => wrong = wrong.push("${error}")
///   }
/// }
/// assert(seconds == 15 && wrong.len() == 2)
/// assert(wrong[0] == "line 3, column 1: the row has 1 field, and the header has 2")
/// ```
///
/// Also known as `skip_errors`, `on_bad_lines`, `ignore_errors`.
fn decode_results[T: Decode, E](
  bytes: Stream[Array[u8], E],
  separator: Char = ',',
  header: Bool = true,
  most_bytes: usize = 16777216,
) -> Stream[Result[T, DecodeError], (Fail[DecodeError], E)]

/// The rows of some records, each line with `\r\n` at its end, as the standard asks. With
/// `guard_formulas`, a text that a spreadsheet would run as a formula gets a `'` before it, for
/// values that come from others. A type with a list or a record in a field is a panic, because a field of CSV
/// is one text.
///
/// Also known as `write`, `stringify`, `DictWriter`, `to_csv`.
fn encode[T: Encode](
  records: Array[T],
  separator: Char = ',',
  header: Bool = true,
  guard_formulas: Bool = false,
) -> String

/// The bytes of the rows of records that come one after the other, for a file or an answer of any
/// size. For records without a type, the first one says which columns there are, and a later one with
/// another name is a panic.
///
/// Also known as `to_csv_stream`.
fn encode_stream[T: Encode, E](
  records: Stream[T, E],
  separator: Char = ',',
  header: Bool = true,
  guard_formulas: Bool = false,
) -> Stream[Array[u8], E]
```

### Rows whose columns are known only while the program runs

- `CsvRow`, an opaque type. One row, with the names of the columns if the text has them. Also known as `Record`, `StringRecord`. Traits: `Eq`, `Debug`.

```ml
/// The rows of a text, whose fields are read by name: `row.get("price")`. To read them into a type
/// of the program, use `decode`.
///
/// ```ml
/// import std/encoding/csv
///
/// let rows = csv.parse("item;price\ntea;4,50\n", separator: ';')?
/// assert(rows[0].get("price") == Some("4,50"))
/// ```
///
/// Also known as `reader`, `DictReader`.
fn parse(
  text: local String,
  separator: Char = ',',
  header: Bool = true,
) -> Array[CsvRow] does Fail[DecodeError]

/// The rows of a text that comes in parts and need not fit into the memory, such as that of
/// `files.parts`. A row of more than `most_bytes` is a mistake.
///
/// Also known as `iter`, `reader`.
fn parse_stream[E](
  bytes: Stream[Array[u8], E],
  separator: Char = ',',
  header: Bool = true,
  most_bytes: usize = 16777216,
) -> Stream[CsvRow, (Fail[DecodeError], E)]
```

### Functions of `CsvRow`

```ml
/// The line of the text on which the row begins, counted from 1.
fn line(row: local CsvRow) -> usize

/// The fields in their order.
///
/// Also known as `fields`, `columns`.
fn values(row: local CsvRow) -> Array[String]

/// The field of the column with a name: the first one if there are several, and `None` if there is
/// none.
///
/// Also known as `field`.
fn get(row: local CsvRow, column: local String) -> Option[String]
```

## `std/encoding/hex`
Bytes as hexadecimal digits, two for each.

```ml
import std/encoding/hex

assert(hex.encode([1, 254]) == "01fe")
assert(hex.decode("01FE") == Some([1, 254]))
assert(hex.decode("1fe") == None)
```

```ml
/// The bytes in small letters.
///
/// Also known as `to_hex`, `hexlify`.
fn encode(bytes: local Array[u8]) -> String

/// The bytes that the digits stand for, in small or capital letters. `None` for every other text.
///
/// Also known as `from_hex`, `unhexlify`.
fn decode(text: local String) -> Option[Array[u8]]
```

## `std/encoding/json`
JSON (RFC 8259): the format of most services.

```ml
import std/encoding (Codec)
import std/encoding/json

type Item = { name: String, price: f64 } deriving (Eq, Debug, Codec)

fn main() {
  let items: Array[Item] = json.decode("[{\"name\": \"tea\", \"price\": 4.5}]")?
  print_line(items.map(fn(item) item.name).join(", "))   // tea
  print_line(json.encode(items, indent: 2))

  let value = json.parse("{\"shop\": {\"open\": true}}")?
  let is_open: Bool = value.read(["shop", "open"])?
  print_line("${is_open}")   // true
}
```

A field that is there twice is a mistake, because two programs that take different ones can be
tricked. JSON has no comments, no `NaN`, and no infinite numbers: the three are written as the
texts `"NaN"`, `"Infinity"`, and `"-Infinity"`, which an `f64` is read from.

### Reading

```ml
/// Reads a value of the program. A name that the type does not have is a mistake, unless the type has
/// `Decode(unknown: Ignored)`.
///
/// Also known as `deserialize`, `unmarshal`, `from_text`, `from_json`.
fn decode[T: Decode](text: local String) -> T does Fail[DecodeError]

/// The value of a text, for JSON whose form is not known.
///
/// Also known as `loads`.
fn parse(text: local String) -> Value does Fail[DecodeError]

/// Reads a value from the bytes of a text in UTF-8, such as the body of a request.
///
/// Also known as `from_bytes`.
fn decode_bytes[T: Decode](bytes: Array[u8]) -> T does Fail[DecodeError]
```

### Writing

```ml
/// The text of a value: on one line and without spaces, or for people with an `indent`, where each
/// element and field has its own line with that many spaces for each list or object around it.
///
/// ```ml
/// import std/encoding/json
///
/// assert(json.encode([1, 2]) == "[1,2]")
/// ```
///
/// Also known as `stringify`, `dumps`, `serialize`, `marshal`, `to_json`, `to_string`.
fn encode[T: Encode](value: T, indent: usize = 0) -> String
```

### Values one after the other

```ml
/// Reads many values from a file or an answer that need not fit into the memory: lines of JSON, or
/// any values with space between them. With `in_list`, the text is one list, and its elements come
/// one by one. The stream ends with the first mistake, whose line is that in the whole text.
///
/// A value of more than `most_bytes` is a mistake, so that a text from outside cannot fill the
/// memory.
///
/// ```ml
/// import std/encoding (Codec)
/// import std/encoding/json
/// import std/system/files
///
/// type Visit = { page: String, seconds: i32 } deriving (Codec)
///
/// fn main() {
///   let mut seconds = 0
///   for visit: Visit in json.decode_stream(files.parts("visits.jsonl"))? {
///     seconds += visit.seconds
///   }
///   print_line("${seconds}")
/// }
/// ```
///
/// Also known as `json_lines`, `ndjson`, `iterparse`.
fn decode_stream[T: Decode, E](
  bytes: Stream[Array[u8], E],
  in_list: Bool = false,
  most_bytes: usize = 16777216,
) -> Stream[T, (Fail[DecodeError], E)]

/// Lines of JSON: each value on its own line, for logs and exports, which others read line by line.
///
/// ```ml
/// import std/core/stream (Stream)
/// import std/encoding/json
///
/// let bytes = json.encode_stream(Stream.from_items([1, 2])).to_array()
/// assert(bytes == Some(["1\n".to_bytes(), "2\n".to_bytes()]))
/// ```
///
/// Also known as `to_json_lines`, `ndjson`.
fn encode_stream[T: Encode, E](values: Stream[T, E]) -> Stream[Array[u8], E]
```

## `std/encoding/proto`
Protocol Buffers: messages of `.proto` files as records of the program, as the bytes that programs
in other languages read, and as JSON. `asterion proto` writes a module for each `.proto` file.

```ml
import std/encoding/proto
import std/encoding/proto/well_known (FieldMask)

fn main() {
  let mask = { ..FieldMask.empty(), paths: ["customer.name", "unit_price"] }
  let bytes = proto.encode(mask)
  let same: FieldMask = proto.decode(bytes)?
  print_line("${bytes.len()} bytes, ${proto.encode_json(same)?}")   // 27 bytes, "customer.name,unitPrice"
}
```

### Messages

- `Unknown`, an opaque type. The fields of a message that the program does not know, because it was built with an older `.proto` file than whoever sent the message. They are written again with the others. Traits: `Eq`, `Debug`.

```ml
/// A message of a `.proto` file. `asterion proto` writes the implementation.
pub trait ProtoMessage {
  /// Its whole name, such as `shop.v1.Order`.
  fn full_name() -> String

  /// The `.proto` file that has it.
  fn file() -> File

  /// The message without anything in it: zeros, empty texts, and `None`. So
  /// `{ ..Order.empty(), id: 7 }` still compiles when the message gets another field.
  fn empty() -> Self

  fn to_fields(self) -> Array[Field]
  fn from_fields(read: Fields) -> Self does Fail[DecodeError]
}

/// An `enum` of a `.proto` file. `asterion proto` writes the implementation.
pub trait Enumeration {
  fn number(self) -> i32

  /// The value with this number, or `Other(number)`.
  fn from_number(number: i32) -> Self
}
```

```ml
/// The bytes of a message.
///
/// Also known as `marshal`, `serialize`, `to_bytes`.
fn encode[T: ProtoMessage](message: T) -> Array[u8]

/// The message in bytes. What the program does not know stays in its field `unknown`.
///
/// Also known as `unmarshal`, `parse`, `from_bytes`.
fn decode[T: ProtoMessage](bytes: local Array[u8]) -> T does Fail[DecodeError]

/// No unknown fields, for a message that is written with all of its fields.
fn no_unknown() -> Unknown
```

### JSON

```ml
/// Why a message has no JSON: a time after the year 9999, a name in a `FieldMask` that would not come
/// back, `NaN` in a `Value`, or an `Any` with a message whose type is not known. Its bytes always
/// can be written.
pub type ProtoJsonError = {
  /// Where the value is, as in a `Mistake`, such as `["orders", "3", "placedAt"]`.
  path: Array[String],
  problem: String,
} deriving (Eq, Debug)
// Traits: Eq, Display, Debug, CanRetry
```

```ml
/// `to_value` as text, on one line, or with `indent` spaces before each level.
///
/// Also known as `MessageToJson`, `protojson`, `to_json`.
fn encode_json[T: ProtoMessage](
  message: T,
  indent: usize = 0,
  types: Array[File] = [],
) -> String does Fail[ProtoJsonError]

/// `from_value` of a text.
///
/// Also known as `ignoringUnknownFields`, `DiscardUnknown`, `from_json`.
fn decode_json[T: ProtoMessage](
  text: local String,
  strict: Bool = true,
  types: Array[File] = [],
) -> T does Fail[DecodeError]

/// The message as JSON: an object whose names are those of the `.proto` file with a capital letter
/// where a `_` was. What is empty is left out. An `Any` can hold messages of the files that the file
/// of the message imports, and of `types`.
///
/// Also known as `MessageToDict`, `to_json`.
fn to_value[T: ProtoMessage](
  message: T,
  types: Array[File] = [],
) -> Value does Fail[ProtoJsonError]

/// The message in JSON. Fields can have the names of the `.proto` file as well. A name that the
/// message does not have is a mistake, as the makers of the format want it. `strict: false` leaves it out, as
/// for the answer of a service that may be newer than the program.
///
/// Also known as `ParseDict`, `from_json`.
fn from_value[T: ProtoMessage](
  value: Value,
  strict: Bool = true,
  types: Array[File] = [],
) -> T does Fail[DecodeError]
```

## `std/encoding/proto/coding`
What the code that `asterion proto` writes calls: how each type of a `.proto` file goes into the
fields of a message and comes back, and what the file says. Programs use `std/encoding/proto`.

```ml
import std/encoding/proto
import std/encoding/proto/well_known (StringValue)

fn main() {
  let name = { ..StringValue.empty(), value: "Ada" }
  print_line("${name.to_fields().len()} field in ${StringValue.file().path()}")
  print_line(proto.encode(name).debug())   // [10, 3, 65, 100, 97]
}
```

### The fields of a message

- `Fields`, an opaque type. The fields in the bytes of a message, which `from_fields` reads.

```ml
/// A field of a message in its bytes.
pub type Field = { number: u32, value: Wire } deriving (Eq, Debug)
// Traits: Eq, Debug

/// The value of a field in the form that it has in the bytes.
pub type Wire =
  /// A whole number with seven bits in each byte.
  | Varint(u64)
  | Fixed64(u64)
  | Fixed32(u32)
  /// A text, bytes, a message, or packed numbers.
  | Bytes(Array[u8])
  /// A message in the old form of `proto2`.
  | Group(Array[Field])
  deriving (Eq, Debug)
// Traits: Eq, Debug
```

### The types of fields

- `Kind[T]`, an opaque type. How the values of a type go into a field and come back. Each type of a `.proto` file has one, such as `coding.sint32`. Traits: `Eq`, `Debug`.
- `bool: Kind[Bool]`, a value. 
- `bytes: Kind[Array[u8]]`, a value. 
- `double: Kind[f64]`, a value. 
- `fixed32: Kind[u32]`, a value. 
- `fixed64: Kind[u64]`, a value. 
- `float: Kind[f32]`, a value. 
- `int32: Kind[i32]`, a value. 
- `int64: Kind[i64]`, a value. 
- `sfixed32: Kind[i32]`, a value. 
- `sfixed64: Kind[i64]`, a value. 
- `sint32: Kind[i32]`, a value. 
- `sint64: Kind[i64]`, a value. 
- `string: Kind[String]`, a value. 
- `uint32: Kind[u32]`, a value. 
- `uint64: Kind[u64]`, a value. 

```ml
/// The kind of an `enum`.
fn enumeration[T: Enumeration]() -> Kind[T]

/// The kind of a message in the old form of `proto2` that is called a group.
fn group[T: ProtoMessage]() -> Kind[T]

/// The kind of a message.
fn message[T: ProtoMessage]() -> Kind[T]
```

### Writing

```ml
/// A field that is always written, such as the one of a `oneof` that a message has.
fn always[T](number: u32, kind: Kind[T], value: T) -> Array[Field]

/// All fields of a message, from those of each field, and the unknown ones at the end.
fn fields(known: Array[Array[Field]], unknown: Unknown) -> Array[Field]

/// A `map` field.
fn map[K, V](
  number: u32,
  key: Kind[K],
  value: Kind[V],
  entries: Map[K, V],
) -> Array[Field]

/// A field that is left out when it has the value that it has without being there.
fn one[T](number: u32, kind: Kind[T], value: T) -> Array[Field]

/// A field that says whether it is there.
fn optional[T](number: u32, kind: Kind[T], value: Option[T]) -> Array[Field]

/// A `repeated` field of numbers, all together.
fn packed[T](number: u32, kind: Kind[T], values: Array[T]) -> Array[Field]

/// A `repeated` field, each value for itself.
fn repeated[T](number: u32, kind: Kind[T], values: Array[T]) -> Array[Field]
```

### Reading

```ml
/// The message `number` of a `oneof`, of which it is the last one that is there. Its parts become one
/// message, but for those before one of `others`: that took the place of the message.
fn read_chosen[T](
  fields: Fields,
  number: u32,
  others: Array[u32],
  kind: Kind[T],
) -> T does Fail[DecodeError]

/// The entries of a `map` field.
fn read_map[K: Ord, V](
  fields: Fields,
  number: u32,
  key: Kind[K],
  value: Kind[V],
) -> Map[K, V] does Fail[DecodeError]

/// The field `number`, or what it is without being there.
fn read_one[T](fields: Fields, number: u32, kind: Kind[T]) -> T does Fail[DecodeError]

/// The field `number`, if it is there. If it is there several times, the last one counts, and
/// messages become one, as the rules of Protocol Buffers say.
fn read_optional[T](
  fields: Fields,
  number: u32,
  kind: Kind[T],
) -> Option[T] does Fail[DecodeError]

/// The values of a `repeated` field, together or each for itself.
fn read_repeated[T](
  fields: Fields,
  number: u32,
  kind: Kind[T],
) -> Array[T] does Fail[DecodeError]

/// The field `number`, which has to be there.
fn read_required[T](
  fields: Fields,
  number: u32,
  kind: Kind[T],
) -> T does Fail[DecodeError]

/// The fields that the message does not have.
fn read_unknown(fields: Fields) -> Unknown

/// Which of the fields of a `oneof` is there: the last one, or 0 for none.
fn read_which(fields: Fields, numbers: Array[u32]) -> u32
```

### Files

- `File`, an opaque type. A `.proto` file. Traits: `Debug`.

```ml
/// Reads the description of a file: a `FileDescriptorProto` in base64. It panics if the text is
/// something else, because only `asterion proto` writes it.
fn file(description: String, imports: Array[File]) -> File
```

### Functions of `File`

```ml
/// The path of the file, such as `shop/v1/orders.proto`.
fn path(file: local File) -> String

/// The description of the file: a `FileDescriptorProto`.
fn description(file: local File) -> Array[u8]

/// The files that this one imports.
fn imports(file: local File) -> Array[File]

/// The whole names of the services in the file.
fn services(file: local File) -> Array[String]

/// Whether the file itself has a message, an `enum`, or a service with this whole name, or a part
/// of one, such as a method of a service.
fn declares(file: local File, name: local String) -> Bool
```

## `std/encoding/proto/well_known`
The messages of `google/protobuf` that `.proto` files import: moments, lengths of time, any
message, JSON, and plain values that can be missing.

```ml
import std/time (Clock, Duration)
import std/encoding/proto/well_known (Timestamp)

fn main() {
  let now = Timestamp.from_time(Clock.now())
  let any = now.to_any()
  let same: Option[Timestamp] = any.from_any()?
  assert(same == Some(now) && any.type_name() == "google.protobuf.Timestamp")

  let long = well_known.from_duration(Duration.seconds(90))
  assert(long.to_duration() == Some(Duration.seconds(90)))
}
```

### Messages

- `any_file: coding.File`, a value. What `google/protobuf/any.proto` says, for JSON and for tools.
- `duration_file: coding.File`, a value. What `google/protobuf/duration.proto` says, for JSON and for tools.
- `empty_file: coding.File`, a value. What `google/protobuf/empty.proto` says, for JSON and for tools.
- `field_mask_file: coding.File`, a value. What `google/protobuf/field_mask.proto` says, for JSON and for tools.
- `struct_file: coding.File`, a value. What `google/protobuf/struct.proto` says, for JSON and for tools.
- `timestamp_file: coding.File`, a value. What `google/protobuf/timestamp.proto` says, for JSON and for tools.

```ml
/// Any message, with the name of its type. `message.to_any()` makes one, and `any.from_any()` reads it.
pub type Any = {
  /// The name of the type after the last `/`, such as `type.googleapis.com/shop.v1.Order`.
  type_url: String,
  /// The bytes of the message.
  value: Array[u8],
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// A length of time, also one below zero. `to_duration` makes one of `std/time` of it, and `well_known.from_duration` goes back.
pub type Duration = {
  seconds: i64,
  /// The billionths of a second, with the same sign as the seconds.
  nanos: i32,
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Ord, Add, Sub, Zero, Display, Debug, FromColumn, ToSql, FromRow, ToParts, Encode, Decode, Shaped, Arguments, Arbitrary, ToHtml

/// A message without anything in it.
pub type Empty = {
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// Names of fields, such as those that a request changes.
pub type FieldMask = {
  /// Each with dots between the names, such as `customer.name`.
  paths: Array[String],
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// A JSON list.
pub type ListValue = {
  values: Array[Value],
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// The `null` of JSON.
pub type NullValue =
  | NullValue
  /// A number that this program does not know.
  | Other(i32)
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// A JSON object. `to_value` and `from_value` of `std/encoding/proto` go between it and a value of JSON.
pub type Struct = {
  fields: Map[String, Value],
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// A moment. `to_time` makes a `Time` of `std/time` of it, and `Timestamp.from_time` goes back.
pub type Timestamp = {
  /// The seconds since the start of 1970 in UTC.
  seconds: i64,
  /// The billionths of a second after them, never below zero.
  nanos: i32,
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// A JSON value.
pub type Value = {
  kind: Option[ValueKind],
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Debug, FromColumn, ToSql, FromRow, Encode, Decode, Shaped

/// What `kind` of `Value` can be.
pub type ValueKind =
  | NullValue(NullValue)
  | NumberValue(f64)
  | StringValue(String)
  | BoolValue(Bool)
  | StructValue(Struct)
  | ListValue(ListValue)
  deriving (Eq, Debug)
// Traits: Eq, Debug
```

### Plain values that can be missing

- `wrappers_file: coding.File`, a value. What `google/protobuf/wrappers.proto` says, for JSON and for tools.

```ml
/// A `bool` that can be missing. Newer `.proto` files say `optional` instead.
pub type BoolValue = {
  value: Bool,
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// A `bytes` that can be missing. Newer `.proto` files say `optional` instead.
pub type BytesValue = {
  value: Array[u8],
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// A `double` that can be missing. Newer `.proto` files say `optional` instead.
pub type DoubleValue = {
  value: f64,
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// A `float` that can be missing. Newer `.proto` files say `optional` instead.
pub type FloatValue = {
  value: f32,
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// A `int32` that can be missing. Newer `.proto` files say `optional` instead.
pub type Int32Value = {
  value: i32,
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// A `int64` that can be missing. Newer `.proto` files say `optional` instead.
pub type Int64Value = {
  value: i64,
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// A `string` that can be missing. Newer `.proto` files say `optional` instead.
pub type StringValue = {
  value: String,
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// A `uint32` that can be missing. Newer `.proto` files say `optional` instead.
pub type UInt32Value = {
  value: u32,
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// A `uint64` that can be missing. Newer `.proto` files say `optional` instead.
pub type UInt64Value = {
  value: u64,
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Debug
```

### Times

```ml
/// The length of time of a `Duration` of `std/time`.
fn from_duration(duration: local time.Duration) -> Duration

/// The moment of a `Time`.
fn from_time(moment: local Time) -> Timestamp

/// The length of time as a `Duration` of `std/time`, which has millionths of a second: what is
/// smaller is left out. `None` for one below zero, which `std/time` does not have, and for one that
/// is wrong or longer than about 10,000 years.
fn to_duration(duration: local Duration) -> Option[time.Duration]

/// The moment as a `Time`, which has millionths of a second: what is smaller is left out. `None`
/// if the message has no moment of the years 1 to 9999.
fn to_time(timestamp: local Timestamp) -> Option[Time]
```

### Any message

```ml
/// The message inside, as in `let paid: Option[Paid] = event.from_any()?`. `None` if it is one of
/// another type.
///
/// Also known as `unpack`, `unmarshal`.
fn from_any[T: ProtoMessage](any: local Any) -> Option[T] does Fail[DecodeError]

/// A message with the name of its type.
///
/// Also known as `pack`.
fn to_any[T: ProtoMessage](message: T) -> Any

/// The whole name of the type of the message inside, such as `shop.v1.Paid`.
fn type_name(any: local Any) -> String
```

## `std/encoding/toml`
TOML 1.0, for settings that people write.

```ml
import std/encoding (Codec)
import std/encoding/toml

type Database = { url: String, connections: u32 } deriving (Debug, Codec)
type Config = { name: String, database: Database } deriving (Debug, Codec)

fn main() {
  let config: Config = toml.decode("""
    name = "shop"

    [database]
    url = "postgres://localhost/shop"
    connections = 20
    """)?
  print_line(toml.encode(config)?)
}
```

Whole numbers and those with a point are two types, and dates and times are values of their own:
`Value` keeps all of them, so a text that is read and written again says the same. TOML has no
`null`. A field that is `None` is left out and read back as `None`, and in a list it is a failure.

### Reading

```ml
/// Reads a value of the program. A name that the type does not have is a mistake, unless the type has
/// `Decode(unknown: Ignored)`.
///
/// Also known as `from_toml`, `unmarshal`.
fn decode[T: Decode](text: local String) -> T does Fail[DecodeError]

/// The value of a text, which is an object.
///
/// Also known as `loads`.
fn parse(text: local String) -> Value does Fail[DecodeError]
```

### Writing

```ml
/// Why a value cannot be written as TOML.
pub type EncodeError = {
  /// Where the value is, as in a `Mistake`.
  path: Array[String],
  problem: String,
} deriving (Eq, Debug)
// Traits: Eq, Display, Debug, CanRetry
```

```ml
/// The text of a record or a map. A field that is `None` is left out. Fails for a `None` in a list,
/// which TOML has no text for, and if the value has no names at the top.
///
/// ```ml
/// import std/encoding/toml
///
/// let ports = Map.from_array([("http", Some(80)), ("https", None)])
/// assert(toml.encode(ports)? == "http = 80\n")
/// ```
///
/// Also known as `dumps`, `stringify`, `to_toml`, `marshal`.
fn encode[T: Encode](value: T) -> String does Fail[EncodeError]
```

## `std/encoding/yaml`
YAML 1.2, for files that people write and for those of other programs, such as Kubernetes and CI.

```ml
import std/encoding (Codec)
import std/encoding/yaml

type Config = { name: String, port: u16, hosts: Array[String] } deriving (Debug, Codec)

fn main() {
  let config: Config = yaml.decode("""
    name: shop   # a comment
    port: 8080
    hosts: [a.example.com, b.example.com]
    """)?
  print_line(yaml.encode(config))
}
```

It has all of the syntax of the specification: lists and maps by indent and in brackets, texts
over several lines, anchors, several documents, and the tags `!!str`, `!!int`, and the others of
the core schema. The merge key `<<` is that of YAML 1.1. `no` and `on` are texts, as YAML 1.2 says.

A name that is there twice, a list or a map as a name, and a tag of another program are mistakes.
A text from outside is safe to read: it is at most 128 lists and maps deep, anchors stand for at
most 10000 values, and the time is in proportion to the text.

### Reading

```ml
/// Reads a value of the program. A name that the type does not have is a mistake, unless the type has
/// `Decode(unknown: Ignored)`.
///
/// Also known as `from_yaml`, `unmarshal`.
fn decode[T: Decode](text: local String) -> T does Fail[DecodeError]

/// The value of a text with one document. A text without any is `Null`.
///
/// Also known as `load`, `safe_load`.
fn parse(text: local String) -> Value does Fail[DecodeError]

/// The values of all documents of a text, which `---` stands between, as in a file for Kubernetes.
///
/// Also known as `load_all`, `safe_load_all`.
fn parse_all(text: local String) -> Array[Value] does Fail[DecodeError]
```

### Writing

```ml
/// The text of a value, which ends with a line end.
///
/// ```ml
/// import std/encoding/yaml
///
/// assert(yaml.encode([Some("web"), Some("no"), None]) == "- web\n- \"no\"\n- null\n")
/// ```
///
/// Also known as `dump`, `safe_dump`, `to_yaml`, `marshal`.
fn encode[T: Encode](value: T) -> String
```

## `std/foreign`
Code that is not written in Asterion.

Works only in the browser.

```ml
/// Marks functions that call foreign code. It has no operations, so a test cannot replace it.
pub effect IO {}
```

## `std/net/grpc`
Calls of gRPC, which programs in all languages speak. A service is an effect that `asterion proto`
makes from a `.proto` file: the caller performs it, and a server handles it. For a service `Orders`
in `proto/orders.proto`, the module `orders` has `orders_at`, which sends its operations to a
server, and `orders_service`, which makes a service for `serve` of the handler that does the work.

```ml
import std/net/grpc (Target)
import std/net/grpc/health
import std/observe/log
import std/system/env (Env)
import std/time (Duration)

fn main() {
  with log.to_standard_error
  if Env.arguments() == ["serve"] {
    // The list has `orders.orders_service(taking.orders)` as well.
    grpc.serve("0.0.0.0:50051", health.with_health([]))?
  } else {
    // `with orders.orders_at(server)` begins the code that performs `Orders`.
    let server = Target.new("http://127.0.0.1:50051", within: Duration.seconds(5))
    print_line("${health.is_serving(server)?}")
  }
}
```

Works only in native programs.

### Calls

- `Target`, an opaque type. Where a service is, and how it is called. Its headers are not shown in a log. Also known as `Channel`, `Dial`, `Stub`. Traits: `Debug`.

```ml
/// Runs `body`, and gives each of its calls these headers as well, such as the ID of the request that
/// they are for: `with grpc.request_headers([..])` below the line of the service.
fn request_headers[T, E](
  headers: Array[Header],
  body: fn() -> T does (Grpc, E),
) -> T does Grpc, E
```

### Servers

- `Service[E]`, an opaque type. A service for `serve`. The function of each service that `asterion proto` makes gives one.

```ml
/// Who calls, and what is said besides the messages. The code of a service performs it.
///
/// Also known as `metadata`, `context`, `ServerContext`.
pub effect GrpcCaller {
  /// The service and the method, such as `/shop.v1.Orders/Place`.
  fn method() -> String

  /// What the caller said besides the request.
  fn headers() -> Array[Header]

  /// The address of the caller, or of the proxy before the server.
  fn address() -> String

  /// The name in the certificate that the caller presented, if the server asks for one.
  fn name() -> Option[String]

  /// Says something before the answer. It goes out at once, and only the first time counts. Here and at the end, a
  /// header that cannot be sent is left out, as is one about the connection such as `te`. The value of a name that ends
  /// in `-bin` is base64.
  fn send_headers(headers: Array[Header]) -> Unit

  /// Says something after the answer, in addition to what was said before.
  fn add_trailers(trailers: Array[Header]) -> Unit

  /// For a log: the message and the calls of the first panic of the call that is not in one yet. Only a `defer`
  /// expression has something to ask here.
  fn panicked() -> Option[(String, Array[String])]
}
```

```ml
/// Takes the calls at `address`, such as `0.0.0.0:50051`, and answers each with one of the services in
/// a task of its own. When the client leaves or the time that it gave is up, the task is cancelled. A
/// panic ends only its call, which then fails with `Internal`.
///
/// What it has to say are entries of `Log`: that it `listens`, why a call failed, and what is wrong with connections. So
/// `with log.to_standard_error` stands before it, or `with log.ignored`. A slow log holds up nobody.
///
/// `most` connections and as many calls are open at once, and `most_calls` of them on one connection:
/// more than 100 are needed behind a proxy that sends the calls of all clients over a few. A message
/// with more than `most_bytes` is refused before it is read. `tls` is for `https`, and `clients` says
/// whether clients have to present a certificate, which needs `tls`. When the program is asked to stop, no call begins any
/// more, and those that run have up to `ends_within` to end.
fn serve[E](
  address: String,
  services: Array[Service[E]],
  tls: Option[Tls] = None,
  clients: ClientCertificates = NotAsked,
  most: usize = 10000,
  most_calls: usize = 100,
  most_bytes: usize = 4194304,
  ends_within: Duration = duration"10s",
) -> Unit does Grpc, Async, Log, Fail[Status], E

/// The value of the first header of the caller with this name, without regard to case.
fn header(name: local String) -> Option[String] does GrpcCaller

/// Runs the code of a service in a test, as if a caller said these headers. Their names arrive in small letters, as from
/// a real one.
fn called_with[T, E](
  headers: Array[Header],
  body: fn() -> T does (GrpcCaller, E),
) -> T does E
```

### Messages one after the other

```ml
/// Messages that come one after the other, or are sent so: a `Stream` of the library that waits, and
/// that fails as the call does.
pub type MessageStream[T] = Stream[T, (Async, Fail[Status])]
```

```ml
/// A stream that fails at once, as the answer of a service that does not have what is asked for.
fn failed[T](status: Status) -> MessageStream[T]

/// A stream whose values need more effects than a call has, such as `Database`, as one for a call: a
/// task of `scope` reads it, one message ahead.
///
/// ```ml
/// import std/async (Async, Scope)
/// import std/time (Clock)
/// import std/core/stream (Stream)
/// import std/encoding/proto/well_known (Timestamp)
/// import std/net/grpc (MessageStream)
///
/// fn times[E](scope: local Scope[(Clock, E)]) -> MessageStream[Timestamp] does Async {
///   grpc.messages(scope, Stream.from_items(0..3).map(fn(_) Timestamp.from_time(Clock.now())))
/// }
/// ```
fn messages[T, E](
  scope: local Scope[E],
  stream: Stream[T, (Async, Fail[Status], E)],
) -> MessageStream[T] does Async
```

### Failures

```ml
/// Why a call failed, as all programs with gRPC say it.
pub type Code =
  /// Who asked does not want the answer any more.
  | Cancelled

  /// Nothing more is known, as when a server does not say.
  | Unknown

  /// The request is wrong, whatever the server has.
  | InvalidArgument

  /// The time for the call was up before the answer.
  | DeadlineExceeded
  | NotFound
  | AlreadyExists

  /// The caller may not do this. Without a caller that is known, it is `Unauthenticated`.
  | PermissionDenied

  /// A limit was reached, or the server has no more room.
  | ResourceExhausted

  /// What the server has is not in the state for this, as a folder that is not empty.
  | FailedPrecondition

  /// Another call came in between. Trying all of it again can work.
  | Aborted

  /// The request goes past the end of something.
  | OutOfRange

  /// The server does not have this method.
  | Unimplemented

  /// Something broke that should not.
  | Internal

  /// The server cannot be reached, or does not take calls now. Trying again can work.
  | Unavailable

  /// Something was lost for good.
  | DataLoss

  /// It is not known who calls.
  | Unauthenticated
  deriving (Eq, Debug)
// Traits: Eq, Display, Debug

/// How a call failed.
///
/// Also known as `StatusError`, `RpcError`, `StatusRuntimeException`.
pub type Status = {
  code: Code,

  /// Why, for people who work with the programs. It can be shown to everyone who calls.
  message: String,

  /// Why, for programs. `with_detail` adds one, and `detail` finds one.
  details: Array[Any],

  /// More that the server sent at the end, as names and values.
  trailers: Array[Header],

  /// Whether making the call again does no more than making it once, because no server began it: there
  /// was no connection, or the server refused the call before that.
  repeatable: Bool,

  /// What went wrong behind it, as `from_failure` keeps it, for the people who run the service. It never leaves the
  /// program: the log has it, and whoever called does not get it.
  cause: Option[String],
} deriving (Eq, Debug)
// Traits: Eq, Display, Debug, CanRetry
```

### The effect of the system

- `Server`, an opaque type. For a handler of `Grpc`: a server that listens.
- `Link`, an opaque type. For a handler of `Grpc`: a call that is open, on either side.

```ml
/// For a handler of `Grpc`: a call that came to a server.
pub type Arrived = {
  link: Link,
  method: String,
  headers: Array[Header],
  /// How many milliseconds the client waits.
  limit: Option[i64],
  address: String,
  /// The name in the certificate of the client.
  name: Option[String],
  /// Whether the client sends and reads messages that are made smaller.
  is_small: Bool,
}

/// Connections of gRPC: those of the caller, and servers. Only `std/net/grpc` performs and handles
/// it. Its operations are for a handler, and can change.
pub effect Grpc {
  /// Starts to take calls at `address`, such as `0.0.0.0:50051`. Port 0 lets the system choose.
  fn listen(address: String, settings: Settings) -> Server does Fail[Status]

  /// Waits for the next call.
  fn next(server: local Server) -> Arrived does Fail[Status]

  /// Ends the use of a server, and the calls on it.
  fn stop(server: Server) -> Unit

  /// Begins a call, on a connection that is kept for the calls after it.
  fn open(call: Outgoing) -> Link does Fail[Status]

  /// Says how a call ended that was opened, for a handler that watches the calls. The system does nothing
  /// then. A call whose answer is a stream says it when it has begun, because its messages come later.
  fn ended(link: Link, status: Option[Status]) -> Unit
}

/// For a handler of `Grpc`: how a call begins.
pub type Outgoing = {
  url: String,
  certificate: Option[Tls],
  /// The service and the method, such as `/shop.v1.Orders/Place`.
  method: String,
  headers: Array[Header],
  /// How many milliseconds the call may take. The `async.timeout` around a call holds as well.
  limit: Option[i64],
  most_bytes: usize,
  /// A PEM file with the roots that the certificate of the server has to lead to.
  roots: Option[String],
}

/// For a handler of `Grpc`: how a server works.
pub type Settings = {
  most: usize,
  most_calls: usize,
  most_bytes: usize,
  tls: Option[Tls],
  clients: ClientCertificates,
  /// How many milliseconds the calls that run have to end when the program is asked to stop.
  ends_within: u64,
  /// Where it says what goes on.
  notices: Notices,
}
```

### Functions of `Target`

```ml
/// The service at a URL with a port and no path, which begins with `https://`, or with `http://` for one without
/// TLS. Nothing connects before the first call, and all calls to a server share its connections.
///
/// `headers` go with each call. A call that sends one message and gets one may take as long as `within`.
/// One with a stream takes as long as its messages come: use `async.timeout` around it. `certificate`
/// is for a server that asks who calls, and `roots` a PEM file with the roots that the certificate of the
/// server has to lead to, in place of those of the system. A message with more than `most_bytes` is refused, and
/// `compresses` makes large ones smaller with gzip.
///
/// ```ml
/// import std/time (Duration)
/// import std/net/grpc (Target)
///
/// let orders = Target.new("https://orders.example.com:443", within: Duration.seconds(5))
/// assert("${orders.debug()}" == "Target(\"https://orders.example.com:443\")")
/// ```
fn new(
  address: String,
  headers: Array[Header] = [],
  within: Duration = duration"30s",
  certificate: Option[Tls] = None,
  roots: Option[String] = None,
  most_bytes: usize = 4194304,
  compresses: Bool = false,
) -> Target
```

### Functions of `Service`

```ml
/// The same service under another whole name, for clients that know it by an older one.
fn renamed[E](service: Service[E], name: String) -> Service[E]

/// The services with `wrap` around the answer to each call, such as a log. `next` answers the call, and what `wrap`
/// gives back has to come from it. The caller has the answer already when `next` ends, so a failure after it does not
/// get there: what can refuse a call stands before. A call for a service that is not in the list never gets here.
///
/// ```ml
/// import std/net/grpc (Service)
/// import std/net/grpc/health
/// import std/net/grpc/observed
/// import std/observe/log
///
/// fn main() {
///   with log.to_standard_error
///   let services = health.with_health([]) |> Service.around(_, fn(next) {
///     with observed.logged
///     next()
///   })
///   grpc.serve("0.0.0.0:50051", services)?
/// }
/// ```
///
/// Also known as `interceptor`, `middleware`.
fn around[X: Display + CanRetry, Y: Display + CanRetry, Z: Display + CanRetry, E, F](
  services: Array[Service[E]],
  wrap: kept fn(fn() -> Answered does (GrpcCaller, Async, E)) -> Answered does (
    GrpcCaller,
    Async,
    Fail[Status],
    Fail[X],
    Fail[Y],
    Fail[Z],
    F,
  ),
) -> Array[Service[F]]
```

### Functions of `Code`

```ml
/// The failure of a call, as in `Fail.raise(Status.new(NotFound, "there is no order 7"))`.
fn new(code: Code, message: String) -> Status
```

### Functions of `Status`

```ml
/// The status for a failure of what a service needs, such as a database: `Unavailable` if the same can work later, which
/// `is_temporary` says, and otherwise `Internal`. Its message says nothing about why, but its `cause` does. So
/// it is what a failure of a route is in a web service:
///
/// ```ml
/// import std/database (Database, sql)
/// import std/net/grpc (Status)
///
/// fn count() -> i64 does Database, Fail[Status] {
///   database.query_one(sql"select count(*) from parcels").map_err(Status.from_failure)?
/// }
/// ```
///
/// Also known as `wrap`, `convert`, `internal`.
fn from_failure[X: Display + CanRetry](failure: X) -> Status

/// The status with one more detail for programs: a message of your own, or one of those that all
/// languages have, such as `BadRequest`, which are in the package `grpc_extras`.
fn with_detail[T: ProtoMessage](status: Status, detail: T) -> Status

/// The first detail of a type, as in `let wrong: Option[BadRequest] = status.detail()`.
fn detail[T: ProtoMessage](status: Status) -> Option[T]
```

## `std/net/grpc/health`
Whether the services of a server work, for whoever starts it or sends calls to it, such as
Kubernetes or a proxy: the service `grpc.health.v1.Health`.

```ml
import std/async (Async)
import std/net/grpc (Target)
import std/net/grpc/health
import std/observe/log

fn main() {
  with log.to_standard_error
  // The list has the services of the program, such as `orders.orders_service(taking.orders)`.
  grpc.serve("0.0.0.0:50051", health.with_health([]))?
}

fn is_there(address: String) -> Bool does grpc.Grpc, Async {
  health.is_serving(Target.new("http://${address}")).unwrap_or(false)
}
```

Works only in native programs.

```ml
/// Whether the server at `target`, or one of its services by its whole name, says that it works. Fails
/// if it does not say it, with `Unavailable` for one that is not there.
fn is_serving(
  target: Target,
  service: String = "",
) -> Bool does Grpc, Async, Fail[Status]

/// The services with one more, which says whether each of them works: always, or as `is_well` says for
/// its whole name. It is asked with an empty name for the server as a whole. Who watches a service is
/// told of a change within five seconds.
fn with_health[E](
  services: Array[Service[E]],
  is_well: Option[fn(String) -> Bool does (Async, E)] = None,
) -> Array[Service[E]]
```

## `std/net/grpc/observed`
What gRPC does, seen in the log, in numbers, and in traces.

```ml
import std/net/grpc (Service)
import std/net/grpc/health
import std/net/grpc/observed
import std/observe/log
import std/observe/metrics
import std/observe/trace

fn main() {
  with log.to_standard_error
  with metrics.in_memory
  with trace.ignored
  // The list has the services of the program, such as `orders.orders_service(taking.orders)`.
  let services = health.with_health([]) |> Service.around(_, fn(next) {
    with observed.traced
    with observed.logged
    with observed.measured
    with observed.calls_traced
    next()
  })
  grpc.serve("0.0.0.0:50051", services)?
}
```

`traced` stands first, so that the entries of the others have the trace, and `calls_traced` after it and not
in `main`, where nothing says which call another one belongs to. `calls_logged` and `calls_measured` can stand
in `main`. The names of numbers and spans are those of OpenTelemetry, so tools know them.

Works only in native programs.

### The calls that a service answers

```ml
/// Answers a call with `body`, and writes one entry `call` about it with the fields `method`, `status`, such as
/// `NOT_FOUND`, and `millis`, the time that `body` took. A call that failed has the text in the field `failure`,
/// or the cause that `Status.from_failure` kept. The
/// level is `Error` if the service did not do its work, as with `Internal` or `Unavailable`, and `Info` otherwise,
/// also for a method that the service does not have.
///
/// This entry and all of `body` have the field `request_id`: the header `request-id` of the call, or else a new
/// one with 16 hexadecimal digits.
///
/// A panic of `body` is an entry with the status `INTERNAL`, whose field `calls` says where it was, and goes on. If
/// `body` is stopped, as when the caller went away or the time for the call was up, the entry is `call stopped`, without
/// a status.
///
/// Also known as `access_log`, `logger`.
fn logged[E](
  body: fn() -> Answered does (GrpcCaller, Log, E),
) -> Answered does GrpcCaller, Log, Clock, Random, E

/// Answers a call with `body`, and measures it: the histogram `rpc_server_call_duration_seconds` with the labels
/// `rpc_system_name`, which is `grpc`, `rpc_method`, such as `shop.v1.Orders/Place`, and `rpc_status_code`, such as
/// `OK`. Its `_count` is the number of calls. A method that the service does not have is `_OTHER`. A call that is
/// stopped, as when the caller went away, is not in the histogram.
fn measured[E](
  body: fn() -> Answered does (GrpcCaller, Metrics, E),
) -> Answered does GrpcCaller, Metrics, Clock, E

/// Answers a call with `body` as a span with the name of the method. If the call has the header `traceparent`, the
/// span is a part of the caller's. All entries of `body` have the field `trace_id`, so that a person finds what
/// belongs to a trace. The span has failed if the service did not do its work, as with `Internal`, and not if it
/// says that there is no such thing.
fn traced[E](
  body: fn() -> Answered does (GrpcCaller, Trace, Log, E),
) -> Answered does GrpcCaller, Trace, Log, E
```

### The calls that the program makes

```ml
/// Runs `body`, and writes a warning into the log for each of its calls that failed because the other side did not
/// do its work, as with `Unavailable` or `DeadlineExceeded`, and for one that took longer than `longest`: with the
/// method, the address of the service, and the time. That there is no such order is no failure here. A call whose
/// answer is a stream is watched until it has begun.
///
/// ```ml
/// import std/net/grpc (Target)
/// import std/net/grpc/health
/// import std/net/grpc/observed
/// import std/observe/log
///
/// fn main() {
///   with log.to_standard_error
///   with observed.calls_logged
///   print_line("${health.is_serving(Target.new("http://127.0.0.1:50051"))?}")
/// }
/// ```
fn calls_logged[T, E](
  longest: Duration = duration"1s",
  body: fn() -> T does (Grpc, E),
) -> T does Grpc, Log, Clock, E

/// Runs `body`, and measures each of its calls: the histogram `rpc_client_call_duration_seconds` with the labels
/// `rpc_system_name`, which is `grpc`, `rpc_method`, `server_address`, `server_port`, and `rpc_status_code`, such
/// as `OK` or `UNAVAILABLE`. A call whose answer is a stream is measured until it has begun.
fn calls_measured[T, E](body: fn() -> T does (Grpc, E)) -> T does Grpc, Metrics, Clock, E

/// Runs `body`, and makes a span of each of its calls, with the name of the method. The call gets the header
/// `traceparent`, so that the spans of the service that is asked are parts of that span. It has failed with every
/// status but `OK`. A call whose answer is a stream has a span until it has begun.
///
/// The spans are parts of the one around this function, and not of one inside of `body`. So in a service it stands
/// after `traced`: in `main`, each call would begin a trace of its own.
fn calls_traced[T, E](body: fn() -> T does (Grpc, E)) -> T does Grpc, Trace, E
```

## `std/net/grpc/stubs`
What the code that `asterion proto` writes for a service calls. Programs use `std/net/grpc`, and
perform the operations of the service. Only what a server says besides its answer needs a call of
this module:

```ml
import std/async (Async)
import std/encoding/proto
import std/encoding/proto/well_known (Empty)
import std/net/grpc (Grpc, Status, Target)
import std/net/grpc/stubs (Replied)

fn ping(target: Target) -> Replied[Empty] does Grpc, Async, Fail[Status] {
  stubs.ask_with_headers(target, "/shop.v1.Orders/Ping", Empty.empty())?
}
```

Works only in native programs.

### The side that calls

```ml
/// Why the tasks of `sending` stop: its body has ended with this value.
pub type Ended[T] = { value: T }

/// What came for a call: the `answer`, and what the server said besides it, `headers` before it and
/// `trailers` after it.
pub type Replied[A] = {
  answer: A,
  headers: Array[Header],
  trailers: Array[Header],
} deriving (Eq, Debug)
// Traits: Eq, Debug
```

```ml
/// Calls a method with one message for one message.
fn ask[Q: ProtoMessage, A: ProtoMessage](
  target: Target,
  method: String,
  request: Q,
) -> A does Grpc, Async, Fail[Status]

/// Calls a method with one message for a stream. The call begins at once.
fn ask_for_many[Q: ProtoMessage, A: ProtoMessage](
  target: Target,
  method: String,
  request: Q,
) -> MessageStream[A] does Grpc, Async

/// The same as `ask`, with what the server said besides the answer.
fn ask_with_headers[Q: ProtoMessage, A: ProtoMessage](
  target: Target,
  method: String,
  request: Q,
) -> Replied[A] does Grpc, Async, Fail[Status]

/// Calls a method with a stream for a stream. The call begins at once.
fn exchange_many[Q: ProtoMessage, A: ProtoMessage, E](
  scope: local Scope[E],
  target: Target,
  method: String,
  requests: MessageStream[Q],
) -> MessageStream[A] does Grpc, Async

/// Calls a method with a stream for one message.
fn send_many[Q: ProtoMessage, A: ProtoMessage, E](
  scope: local Scope[E],
  target: Target,
  method: String,
  requests: MessageStream[Q],
) -> A does Grpc, Async, Fail[Status]

/// Runs `body` with a scope for the tasks that send the streams of its calls. When `body` ends, they
/// stop.
fn sending[T, E](
  body: fn(local Scope[(Fail[Ended[T]], E)]) -> T does (Async, E),
) -> T does Async, E
```

### The side that answers

- `Answered`, an opaque type. How a call ended, which goes through the handler of a service.
- `Call`, an opaque type. A call for the code that `asterion proto` writes.

```ml
/// Why the call failed, or `None` if it did not.
fn failure(answered: local Answered) -> Option[Status]

/// The name of the method, such as `Place`.
fn method(call: local Call) -> String

/// Makes a service from its whole name, its file, and the function that answers a call. If `answer` fails, only this call
/// does: with the `Status` that it fails with, or with `Status.from_failure` of another failure.
fn service[X: Display + CanRetry, Y: Display + CanRetry, Z: Display + CanRetry, E](
  name: String,
  file: File,
  answer: kept fn(Call) -> Answered does (
    GrpcCaller,
    Async,
    Fail[Status],
    Fail[X],
    Fail[Y],
    Fail[Z],
    E,
  ),
) -> Service[E]

/// The `.proto` file of a service.
fn service_file[E](service: local Service[E]) -> File

/// The whole name of a service, such as `shop.v1.Orders`.
fn service_name[E](service: local Service[E]) -> String

/// Answers a call with one message for one message.
fn answer[Q: ProtoMessage, A: ProtoMessage, E](
  call: Call,
  code: fn(Q) -> A does (Fail[Status], E),
) -> Answered does Async, E

/// Answers a call with a stream with one message.
fn answer_many[Q: ProtoMessage, A: ProtoMessage, E](
  call: Call,
  code: fn(MessageStream[Q]) -> A does (Fail[Status], E),
) -> Answered does Async, E

/// Answers a call with a stream with a stream.
fn answer_many_with_many[Q: ProtoMessage, A: ProtoMessage, E](
  call: Call,
  code: fn(MessageStream[Q]) -> MessageStream[A] does E,
) -> Answered does Async, E

/// Answers a call of a method that the service does not have.
fn answer_unknown(call: Call) -> Answered does Async

/// Answers a call with one message with a stream.
fn answer_with_many[Q: ProtoMessage, A: ProtoMessage, E](
  call: Call,
  code: fn(Q) -> MessageStream[A] does E,
) -> Answered does Async, E
```

### Functions of `Answered`

```ml
/// The services with `wrap` around the answer to each call, such as a log. `next` answers the call, and what `wrap`
/// gives back has to come from it. The caller has the answer already when `next` ends, so a failure after it does not
/// get there: what can refuse a call stands before. A call for a service that is not in the list never gets here.
///
/// ```ml
/// import std/net/grpc (Service)
/// import std/net/grpc/health
/// import std/net/grpc/observed
/// import std/observe/log
///
/// fn main() {
///   with log.to_standard_error
///   let services = health.with_health([]) |> Service.around(_, fn(next) {
///     with observed.logged
///     next()
///   })
///   grpc.serve("0.0.0.0:50051", services)?
/// }
/// ```
///
/// Also known as `interceptor`, `middleware`.
fn around[X: Display + CanRetry, Y: Display + CanRetry, Z: Display + CanRetry, E, F](
  services: Array[Service[E]],
  wrap: kept fn(fn() -> Answered does (GrpcCaller, Async, E)) -> Answered does (
    GrpcCaller,
    Async,
    Fail[Status],
    Fail[X],
    Fail[Y],
    Fail[Z],
    F,
  ),
) -> Array[Service[F]]
```

## `std/net/http`
HTTP: services that answer requests, and requests to other services.

```ml
import std/encoding (Codec)
import std/net/http (Refusal, Request, Response, path)
import std/observe/log

type Note = { id: i64, text: String } deriving (Eq, Debug, Codec)

fn answer(request: Request) -> Response does Fail[Refusal] {
  match (request.method, request.path()?) {
    (Get, path"/notes/${id}") => find(http.part(id)?)?
    _ => http.not_found()
  }
}

fn find(id: i64) -> Response does Fail[Refusal] {
  if id != 7 { http.refuse(404, "there is no note ${id}") }
  http.json(Note { id, text: "tea" })
}

fn main() {
  with log.to_standard_error
  http.serve("127.0.0.1:8080", answer)?
}

test "a note is found" {
  let found = http.answer(answer, Request.new(Get, "/notes/7"))
  let note: Note = found.read_json()?
  assert(note.text == "tea")
}
```

`Http` asks one address, and a `Client` asks a service again and again:

```ml
import std/net/http (Client)

fn main() {
  print_line(http.get("https://example.com")?.read_text()?)
  let shop = Client.new("https://shop.example.com/api").with_header("accept", "application/json")
  print_line(shop.get("/books")?.read_text()?)
}
```

What goes around the answers of a service, such as a log and a limit of time, is in `std/net/http/around` and
`std/net/http/observed`. Files, forms with files, events, and web sockets are in `static`, `upload`, `events`, and
`socket` below this module.

`HttpServer` and `HttpStream` work only in native programs.

### Requests and answers

- `Path`, an opaque type. The path of an address, such as `/orders/7`, as its steps. `path"/orders/${id}"` makes one, and takes one apart in a pattern, where `id` is a whole step. In a pattern, `path"/shop/${..rest}"` gives all that is left as a `Path` again, so that another function can take that apart. `request.path()` of a server gives one. Its text has `%` codes for what a step cannot have as it is, so a value from outside is always one step and never leads elsewhere. Traits: `Eq`, `Display`, `Debug`, `Steps`.
- `Cookie`, an opaque type. A cookie that an answer sets. Traits: `Eq`, `Debug`.

```ml
/// One name and value sent with a request or an answer. `Debug` shows `***` in place of a value that can
/// be a key, such as that of `authorization`, `cookie`, or `x-api-key`, because it ends up in logs and in
/// failed tests.
pub type Header = { name: String, value: String } deriving (Eq)
// Traits: Eq, Debug

/// What a request wants to do with what is at its address.
///
/// Also known as `Verb`.
pub type Method =
  | Get
  | Head
  | Post
  | Put
  | Patch
  | Delete
  | Options
  deriving (Eq, Debug)
// Traits: Eq, Display, Debug

/// A request to a server. `Request.new(Put, "/books/7").with_json(book)` makes one.
pub type Request = {
  method: Method,

  /// The whole URL, or for a request that came to a server, the path with the query.
  url: String,
  headers: Array[Header],

  /// The body, if it has at most 2 MiB. A larger one comes only to a server with a larger `most_bytes`: this is empty
  /// then, and `body_stream` gives it.
  body: Array[u8],

  /// The parts of the path that the route of a server names, with their texts: `param` reads one.
  params: Array[(String, String)],

  /// The path of the route that answers it, as it was written, such as `/orders/:id`. So all requests of one kind can be
  /// counted together. `None` if no route fits, and for a request that a program made.
  /// also: pattern, matched_path
  route: Option[String],

  /// What the server knows of the request that came. `None` for one that a program made.
  arrival: Option[Arrival],

  /// Whether the client sent `Head`, so that only the headers of the answer go out. `method` is `Get` then. The server
  /// leaves the body out by itself; this is for a function that can save work.
  only_head: Bool,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// Why a request got no answer, or one that is of no use, or why a server cannot listen.
pub type HttpError = {
  url: String,
  problem: HttpProblem,
  /// Whether sending the request again does no more than sending it once: it is no `Post` or `Patch`, or
  /// it has the header `idempotency-key`, by which the server knows it again.
  repeatable: Bool,
} deriving (Eq)
// Traits: Eq, Display, Debug, CanRetry

/// What went wrong, in an `HttpError`.
pub type HttpProblem =
  /// There was no connection to the server, so it got nothing. The text says why.
  | NotConnected(String)

  /// The connection was lost before the answer was whole.
  | ConnectionLost(String)

  /// The answer was not whole in time.
  | TimedOut

  /// The status is 400 or higher. It has the whole answer.
  | Status(Response)

  /// The URL cannot be read, starts with neither `http` nor `https`, or leads out of the address of a
  /// `Client`.
  | BadUrl
  | TooLarge { most_bytes: usize }

  /// The body is not text in UTF-8.
  | NotText

  /// The body is not JSON of the type that was asked for.
  | Unreadable(DecodeError)

  /// The program may not do this here, such as listen at this address.
  | NotAllowed

  /// Another server listens at the address.
  | InUse
  | Other(String)

  /// The function of a route failed, with this text. `next` of `Route.around` and `http.answer` fail with it. The client
  /// gets a 500 without it, and the log all of it.
  | Failed(String)

  /// As `Failed`, for a reason that goes away again, such as a database that does not answer: `is_temporary` of the
  /// failure says so. The client gets a 503, with the header `retry-after` if the failure names a time.
  | Away { reason: String, retry_after: Option[Duration] }
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// An answer with its whole body.
pub type Response = {
  status: u16,
  headers: Array[Header],
  body: Array[u8],
  /// The address that a client asked, for messages. A service leaves it empty.
  url: String,
  /// Why a service could not answer, for its own log, as `with_cause` keeps it. Nobody else gets it.
  cause: Option[String],
  /// What kind of request this answers, such as `/orders/:id`, as `observed.named` keeps it for numbers and spans. Nobody else
  /// gets it.
  named: Option[String],
} deriving (Eq)
// Traits: Eq, Debug

/// Whether a browser sends a cookie with requests that come from pages of other sites.
pub type SameSite =
  /// Only from pages of the same site.
  | Strict
  /// Also when a person follows a link from another site, but not when a page of it sends a form.
  | Lax
  /// From every site. Such a cookie is always sent only over `https`.
  | Anywhere
  deriving (Eq, Debug)
// Traits: Eq, Debug
```

```ml
/// The tag of `path"/orders/${id}"`. A value is anything with a text, and one step.
///
/// An empty text, `.`, and `..` cannot be a step in any form, because browsers and proxies leave them out or follow them. For
/// each of them, the step is the character `U+FFFD`, so that the address leads to nothing.
fn path(text: Array[String], values: Array[String] from Display) -> Path
```

### The answers of a service

- `Arrival`, an opaque type. For a handler of `HttpStream`: a request that came to a server and waits for its answer. Traits: `Eq`, `Debug`.
- `HttpOpen`, an opaque type. For a handler of `Http`, `HttpServer`, or `HttpStream`: something that is open, as a server, an answer that is read, or a body that is sent.

```ml
/// Why a request is refused. A route that fails with it answers with it, as JSON of the kind
/// `application/problem+json` (RFC 9457).
///
/// Also known as `ProblemDetails`, `HttpException`, `ErrorResponse`.
pub type Refusal = {
  status: u16,
  /// What is wrong, for the person who sent the request.
  message: String,
  /// What is wrong with each value of the request.
  mistakes: Array[Mistake],
  headers: Array[Header],
  /// Why, for the log of the service, as `with_cause` keeps it. Nobody else gets it.
  cause: Option[String],
} deriving (Eq, Debug)
// Traits: Eq, Display, Debug, CanRetry

/// The body of the request that a route answers, and its answer, in parts. Its operations are for a handler,
/// and can change: a route calls `request.body_stream()` and `http.stream_answer`.
pub effect HttpStream {
  /// The next bytes of the body of a request, at most `count`, and none at its end. After an answer with
  /// the status 101, they come from the connection itself.
  fn next_part(arrival: local Arrival, count: usize) -> Array[u8] does Fail[HttpError]

  /// Sends the status and the headers of the answer. Each request is answered once.
  fn begin(arrival: Arrival, status: u16, headers: Array[Header]) -> HttpOpen does Fail[HttpError]

  /// Sends the next bytes, and returns when the connection can take more.
  fn send_part(out: local HttpOpen, bytes: Array[u8]) -> Unit does Fail[HttpError]

  /// Ends the body, so that the client sees it whole.
  fn finish(out: local HttpOpen) -> Unit does Fail[HttpError]

  /// Ends the use of `out`. A body that was not finished is broken off.
  fn leave(out: HttpOpen) -> Unit
}
```

```ml
/// An answer with these bytes. `content_type` says what they are, such as `image/png`. Panics if it cannot be the value
/// of a header.
///
/// Also known as `blob`, `file`.
fn bytes(content: Array[u8], content_type: String, status: u16 = 200) -> Response

/// An answer without a body, for something that is done.
///
/// Also known as `no_content`.
fn empty(status: u16 = 204) -> Response

/// An answer with a page, which `html"..."` of `std/text/html` makes: no value in it can change the page. A page
/// that is text already, such as a file, is `html.trusted(text)`.
///
/// ```ml
/// import std/text/html
/// import std/net/http (Response)
///
/// fn hello(who: String) -> Response { http.html(html"<p>Hello ${who}</p>") }
/// ```
fn html(page: Html, status: u16 = 200) -> Response

/// An answer with `value` in JSON: `http.json(order, status: 201)`.
fn json[T: Encode](value: T, status: u16 = 200) -> Response

/// The `content-type` of a file by the extension of its name, and `application/octet-stream` for one that is not
/// known.
///
/// Also known as `mime_type`, `content_type`.
fn media_type(path: String) -> String

/// An answer that sends the browser to another address. 303 is right after a form, 302 and 307 for an address
/// that is elsewhere for now, and 308 for one that moved for good. What an address cannot have, such as a
/// line end, becomes `%` codes.
fn redirect(location: String, status: u16 = 303) -> Response

/// An answer with a text. Use `refuse` to say why a request is refused.
fn text(text: String, status: u16 = 200) -> Response

/// Runs `body`, and makes the answer of a refusal, for a function that looks at every answer, such as a log of your own.
///
/// Also known as `recover`, `catch`.
fn or_refused[E](body: fn() -> Response does (Fail[Refusal], E)) -> Response does E

/// A refusal, as in `orders.find(id).ok_or(http.refusal(404, "there is no such order"))?`.
fn refusal(status: u16, message: String) -> Refusal

/// Ends the function of a route with this answer.
///
/// Also known as `abort`, `error`, `throw`.
fn refuse(status: u16, message: String) -> Never does Fail[Refusal]

/// Refuses a request with 404: there is nothing at its address.
///
/// ```ml
/// import std/net/http (Refusal, Request, Response, path)
///
/// fn answer(request: Request) -> Response does Fail[Refusal] {
///   match (request.method, request.path()?) {
///     (Get, path"/hours") => http.text("from 8 to 18")
///     (_, path"/hours") => http.only(request, [Get])
///     _ => http.not_found()
///   }
/// }
/// ```
///
/// Also known as `fallback`.
fn not_found() -> Never does Fail[Refusal]

/// The answer to a request whose address has only these `methods`: 405, or 204 for `Options`, which asks for them. Both have
/// the header `allow`. It comes after the arms for the methods that are there. Panics if `methods` is empty.
///
/// Also known as `method_not_allowed`, `allow`.
fn only(request: Request, methods: Array[Method]) -> Response

/// A step of a path as the type that is asked for: `let id: u32 = http.part(id)?`. Every type with `Decode` that is a text or
/// a number in JSON can be read, also an own one with a check. Any other text is refused with 404, because there is nothing at
/// such an address.
///
/// ```ml
/// import std/net/http (Refusal, Request, Response, path)
///
/// fn answer(request: Request) -> Response does Fail[Refusal] {
///   match (request.method, request.path()?) {
///     (Get, path"/orders/${id}") => {
///       let id: u32 = http.part(id)?
///       http.text("order ${id}")
///     }
///     (_, path"/orders/${_}") => http.only(request, [Get])
///     _ => http.not_found()
///   }
/// }
/// ```
///
/// Also known as `param`, `path_value`.
fn part[T: Decode](step: String) -> T does Fail[Refusal]

/// For a test of a service with `HttpStream`: runs `body` where no server is. An answer in parts comes whole there.
///
/// ```ml
/// import std/net/http (HttpStream, Request, Response)
///
/// fn numbers(_request: Request) -> Response does HttpStream {
///   http.stream_answer("text/plain", fn(out) for one in 1..=3 { out.write_text("${one}\n") })
/// }
///
/// let answer = {
///   with http.without_server
///   http.answer(numbers, Request.new(Get, "/"))
/// }
/// assert(answer.body.len() == 6)
/// ```
///
/// Around a real server it is a mistake, whose answers in parts would be empty: they panic.
fn without_server[T, E](body: fn() -> T does (HttpStream, E)) -> T does E

/// Answers the request of this route with a body that `body` writes in parts, so that it is never all in
/// memory, or goes out while it is made. It is what the route gives in the end:
///
/// ```ml
/// import std/net/http (HttpStream, Request, Response)
///
/// fn numbers(_request: Request) -> Response does HttpStream {
///   with out = http.stream_answer("text/csv")
///   for number in 1..=1000 { out.write_text("${number}\n") }
/// }
/// ```
///
/// If the client goes away, the route is cancelled, so what waits in `body` stops and its `defer` expressions
/// run. If `body` fails, the answer is broken off, and the client sees that it is not whole. In a test
/// without a server, the answer has the whole body.
fn stream_answer[E](
  content_type: String,
  status: u16 = 200,
  headers: Array[Header] = [],
  body: fn(Writer[HttpStream]) -> Unit does (HttpStream, E),
) -> Response does HttpStream, E
```

### Servers

- `Route[E]`, an opaque type. One kind of request that a server answers, and the function that answers it. An array of them is a service function, which `http.routed` makes. A path is a text with parts that have a name: `/orders/:id` answers `/orders/7`, and `request.param("id")` is the 7. `*` at the end stands for all that is left: `/files/*path`. If several routes fit, the one that says most counts, whatever their order: `/orders/new` before `/orders/:id`, and that before `/*path`. `E` are the effects of its function, and those of one array are the same. An app gives them one name, `effect App = Database, Log`, and has an `Array[Route[App]]`. A part of it that is used elsewhere can leave the others open: `fn health[E]() -> Array[Route[(Clock, E)]]`. Also known as `Router`, `Handler`, `Endpoint`.
- `HttpSettings`, an opaque type. For a handler of `HttpServer`: how a server listens. Lengths of time are in milliseconds.

```ml
/// Whether a server asks its clients for certificates. The path is that of a PEM file with the roots that
/// the certificates must lead to.
///
/// Also known as `ClientAuth`, `mTLS`.
pub type ClientCertificates =
  | NotAsked
  /// A client may present a certificate. One that is not accepted ends the connection.
  | Optional(String)
  /// A client without a certificate that is accepted gets no answer.
  | Required(String)
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// Servers that answer requests. Its operations are for a handler, and can change:
/// call `http.serve`.
pub effect HttpServer {
  /// Starts to take requests at `address`. Port 0 lets the system choose.
  fn listen_at(address: String, settings: HttpSettings) -> HttpOpen does Fail[HttpError]

  /// Waits for the next request, which comes as soon as its head has. Its `body` is empty.
  fn next_request(server: local HttpOpen) -> Request does Fail[HttpError]

  /// The next bytes of the body of a request, at most `count`, and none at its end; with more than 65536 it waits until so many came or the end.
  fn read_request(arrival: local Arrival, count: usize) -> Array[u8] does Fail[HttpError]

  /// Reads and throws away up to `count` bytes of the body of a request, and gives how many, without making an array.
  fn discard_request(arrival: local Arrival, count: usize) -> usize does Fail[HttpError]

  /// Sends the answer to a request. Each request is answered once.
  fn send_answer(arrival: local Arrival, response: Response) -> Unit does Fail[HttpError]

  /// Ends the use of a server. Requests that are not answered yet get no answer.
  fn stop_server(server: HttpOpen) -> Unit
}
```

```ml
/// The routes as the function of a service, which `http.serve` takes. Panics if two of them answer the same requests.
fn routed[E](
  routes: Array[Route[E]],
) -> fn(Request) -> Response does (Fail[HttpError], E)

/// The answer that a service is alive: 200, which no cache keeps. What does not give it is started again.
///
/// ```ml
/// import std/database (Database, sql)
/// import std/net/http (Refusal, Request, Response, path)
///
/// fn answer(request: Request) -> Response does Database, Fail[Refusal] {
///   match (request.method, request.path()?) {
///     (Get, path"/health/live") => http.alive()
///     (Get, path"/health/ready") => http.ready { let _ = database.execute(sql"select 1")? }?
///     _ => http.not_found()
///   }
/// }
/// ```
///
/// Also known as `liveness`, `healthz`, `livez`.
fn alive() -> Response

/// The routes `/health/live`, which answers 200 as long as the service answers at all, and `/health/ready`, which
/// answers 200 if `check` returns, and 503 if it fails. What is not alive is started again, and what is not ready gets
/// no requests until it is. So `check` asks for what the requests need, such as the database, and not for what the
/// service can do without. Nobody outside sees why it failed, but the log says it.
///
/// ```ml
/// import std/database (Database, sql)
/// import std/net/http (Route)
///
/// fn routes() -> Array[Route[Database]] {
///   http.health(fn() {
///     let _ = database.execute(sql"select 1")?
///   }).concat([Route.get("/", fn(_) http.text("hello"))])
/// }
/// ```
///
/// Also known as `liveness`, `readiness`, `healthz`, `probe`.
fn health[X: Display, E](check: kept fn() -> Unit does (Fail[X], E)) -> Array[Route[E]]

/// The answer whether a service is ready for requests: 200 if `check` returns, and 503 if it fails. No cache keeps it, and
/// only the log says why it failed. `check` asks for what the requests need, such as the database, and not for what the
/// service can do without.
///
/// Also known as `readiness`, `readyz`, `probe`.
fn ready[X: Display, E](
  check: fn() -> Unit does (Fail[X], E),
) -> Response does Fail[Refusal], E

/// The answer of `answer` to `request` as a server gives it, but without one: what a test calls. A failure of `answer` is a
/// 500, or a 503 if it `is_temporary`, with its reason as `cause`. For a function with `HttpStream`,
/// `with http.without_server` comes before it.
///
/// ```ml
/// import std/net/http (Request, Response, path)
///
/// fn hello(request: Request) -> Response does Fail[http.Refusal] {
///   match (request.method, request.path()?) {
///     (Get, path"/hello/${name}") => http.text("hello ${name}")
///     _ => http.not_found()
///   }
/// }
///
/// assert(http.answer(hello, Request.new(Get, "/hello/ada")).read_text()? == "hello ada")
/// assert(http.answer(hello, Request.new(Get, "/")).status == 404)
/// ```
///
/// Also known as `oneshot`, `inject`, `handle`.
fn answer[
  X1: Display + CanRetry,
  X2: Display + CanRetry,
  X3: Display + CanRetry,
  X4: Display + CanRetry,
  X5: Display + CanRetry,
  X6: Display + CanRetry,
  E,
](
  answer: kept fn(Request) -> Response does (
    Fail[Refusal],
    Fail[X1],
    Fail[X2],
    Fail[X3],
    Fail[X4],
    Fail[X5],
    Fail[X6],
    E,
  ),
  request: Request,
  most_bytes: usize = 2097152,
) -> Response does E

/// Listens at `address`, such as `0.0.0.0:8080`, and answers each request with `answer`, in a task of its own. A
/// `Refusal` of `answer` is its answer. Each other failure gives that request a 500, or a 503 if it `is_temporary`, and a
/// panic a 500. The log says why, and the server goes on. `answer` can fail with up to six kinds of them.
///
/// What it has to say are entries of `Log`: that it `listens`, each failure of a request, and what is wrong with
/// connections. So `with log.to_standard_error` stands before it, or `with log.ignored`. A slow log holds up nobody.
///
/// A request with `Head` comes to `answer` as one with `Get`, and only the headers of the answer go out.
///
/// - `most_bytes` is how many bytes the body of a request can have. A larger one gets 413. Up to 2 MiB of it are read before
///   `answer` begins, and `request.body_stream()` and `upload.save` read what is larger.
/// - `tls` is for `https`, with HTTP/2, and `clients` says whether clients have to present a certificate, which needs
///   `tls`.
/// - `most` is how many connections are open at once. More wait until one closes.
/// - `idle` is how long a connection stays open without a request. A load balancer keeps its own for less.
/// - When the system asks the program to stop, no more connections are taken, and the requests that run have
///   `ends_within` to end.
/// - `proxies` are those whose header `x-forwarded-for` is believed, as addresses or as ranges such as
///   `10.0.0.0/8`, so that `client_address` is that of a person. Everybody else could write anything there.
///
/// Also known as `listen`, `run`.
fn serve[
  X1: Display + CanRetry,
  X2: Display + CanRetry,
  X3: Display + CanRetry,
  X4: Display + CanRetry,
  X5: Display + CanRetry,
  X6: Display + CanRetry,
  E,
](
  address: String,
  answer: kept fn(Request) -> Response does (
    Fail[Refusal],
    Fail[X1],
    Fail[X2],
    Fail[X3],
    Fail[X4],
    Fail[X5],
    Fail[X6],
    E,
  ),
  most_bytes: usize = 2097152,
  tls: Option[Tls] = None,
  clients: ClientCertificates = NotAsked,
  most: usize = 10000,
  idle: Duration = duration"620s",
  ends_within: Duration = duration"10s",
  proxies: Array[String] = [],
) -> Unit does HttpServer, Async, Log, Fail[HttpError], E

/// For a program that tests a service with a network: runs `body` with the URL of the server that `serve` starts, such
/// as `http://127.0.0.1:40123`, and stops it then. The server listens at a free port of this machine, whatever
/// address `serve` names, so it can be the function that the real program calls.
///
/// ```ml
/// import std/net/http
/// import std/observe/log
///
/// fn main() {
///   with log.to_standard_error
///   with url = http.served(fn() http.serve("0.0.0.0:8080", fn(_) http.text("hello"))?)?
///   assert(http.get("${url}/hello")?.read_text()? == "hello")
/// }
/// ```
fn served[T, E](
  serve: kept fn() -> Unit does (HttpServer, Async, Fail[HttpError], E),
  body: fn(String) -> T does (Async, E),
) -> T does HttpServer, Async, Fail[HttpError], E
```

### Clients

- `HttpCall`, an opaque type. For a handler of `Http`: a request with how it is sent.
- `Client`, an opaque type. A service and how to ask it. Its headers never go to another address, also if an answer points there. Also known as `Session`, `Agent`. Traits: `Eq`, `Debug`.

```ml
/// Requests to other services. Its operations are for a handler, and can change: call
/// `http.get(url)` and a `Client`, and answer them in a test with `http.answered`.
///
/// Also known as `HttpClient`, `Fetch`, `Requests`.
pub effect Http {
  /// Sends a request with its whole body, and waits for the status and the headers of the answer.
  fn ask(call: HttpCall) -> HttpOpen does Fail[HttpError]

  /// Sends a request without its body, which follows in parts.
  fn begin_call(call: HttpCall) -> HttpOpen does Fail[HttpError]

  /// Sends the next bytes of the body, and returns when the connection can take more.
  fn upload(upload: local HttpOpen, bytes: Array[u8]) -> Unit does Fail[HttpError]

  /// Ends the body, and waits for the status and the headers of the answer.
  fn reply(upload: local HttpOpen) -> HttpOpen does Fail[HttpError]

  /// Ends the use of `upload`. A body that did not end is broken off.
  fn drop_call(upload: HttpOpen) -> Unit

  /// The next bytes of the body of an answer, at most `count`, and none at its end.
  fn download(incoming: local HttpOpen, count: usize) -> Array[u8] does Fail[HttpError]

  /// Ends the use of an answer, and stops the transfer if its body has not ended.
  fn drop_answer(incoming: HttpOpen) -> Unit
}

/// The certificate and the key of a server, or of a client that presents them: the paths of two PEM files,
/// of which the first one also has the certificates that lead to a root.
pub type Tls = { certificate: String, key: String } deriving (Eq, Debug)
// Traits: Eq, Debug

/// An answer whose body comes in parts.
pub type Download = {
  status: u16,
  headers: Array[Header],
  url: String,
  /// It has to be read to its end or closed, as a `for` does it.
  body: Stream[Array[u8], (Http, Fail[HttpError])],
}
```

```ml
/// The answer to a `Get` of `url`. It has 30 seconds and 16 MiB, and a status from 400 on is a failure, here
/// and everywhere: `error.status()` says which one.
///
/// Also known as `fetch`, `download`.
fn get(url: String) -> Response does Http, Fail[HttpError]

/// Sends `value` to `url` in JSON.
fn post[T: Encode](url: String, value: T) -> Response does Http, Fail[HttpError]

/// Sends a request with a method, headers, or a body of its own, in the same way as `get`.
///
/// Also known as `request`, `fetch`.
fn send(request: Request) -> Response does Http, Fail[HttpError]

/// Runs `body` with every request that it sends answered by `answer`, whatever its address, without a
/// network: a client in a test against a service, as in
/// `with http.answered(fn(request) http.answer(service, request))`. If `answer` fails with an `HttpError`, the
/// request fails with it, as if the network did. A failure of `answer` that is not an `HttpError` gets the answer that
/// a server gives, with status 503 or 500. An answer that points elsewhere is not followed, and
/// nobody waits for a limit of time: `Fail.raise(HttpError { url: "", problem: TimedOut, repeatable: false })`
/// plays a service that is too slow.
///
/// ```ml
/// import std/net/http (Http)
///
/// fn title(id: i32) -> String does Http {
///   http.get("https://shop.example.com/books/${id}")
///     .and_then(fn(answer) answer.read_text())
///     .unwrap_or("nothing")
/// }
///
/// let found = {
///   with http.answered(fn(request) http.text("asked for ${request.raw_path()}"))
///   title(7)
/// }
/// assert(found == "asked for /books/7")
/// ```
///
/// Also known as `mock`, `stub`, `fake`, `intercept`.
fn answered[T, X, E](
  answer: fn(Request) -> Response does (Fail[HttpError], Fail[X], HttpStream, E),
  body: fn() -> T does (Http, E),
) -> T does E
```

### Functions of `Request`

```ml
/// A request without headers and a body.
fn new(method: Method, url: String) -> Request

/// The request with `value` as its body in JSON.
fn with_json[T: Encode](request: Request, value: T) -> Request

/// The request with the fields of the record `value` as its body, as a form of a page sends them. Panics for a value
/// that is no record and no map, and for one with a record or a map in a field, for which a form has no place.
fn with_form[T: Encode](request: Request, value: T) -> Request

/// The request with these bytes as its body. `content_type` says what they are, such as `image/png` or
/// `text/plain; charset=utf-8`. Panics if it cannot be the value of a header.
fn with_body(request: Request, body: Array[u8], content_type: String) -> Request

/// The value of the first header with `name`, without regard to case.
fn header(request: local Request, name: String) -> Option[String]

/// The values of all headers with `name`, in order.
fn header_values(request: local Request, name: String) -> Array[String]

/// The request with this header, in place of those with the same name. Panics on what no header can have,
/// such as a line end.
fn with_header(request: Request, name: String, value: String) -> Request

/// The request with one more header, also if it has one with this name already. Panics as `with_header` does.
fn add_header(request: Request, name: String, value: String) -> Request

/// The header `request-id`, which a page sends with each call, so that a problem that a person reports can be found in the
/// log. `None` for one that has more than 64 characters or others than letters of English, digits, `-`, and `_`, so that
/// it can be written into a log as it is.
fn request_id(request: local Request) -> Option[String]

/// Whether a browser says that a page of another site sent the request. `origins` are sites that count as this one, such as
/// `https://shop.example.com`. A program that is no browser says nothing, and is not from another site.
///
/// Also known as `csrf`, `same_origin`.
fn is_from_another_site(request: Request, origins: Array[String] = []) -> Bool

/// The path in steps, without `%` codes, for a `match`: `path"/orders/${id}"` takes it apart. A `/` at the end says nothing.
///
/// What cannot be a path is refused with 404: one with an empty step or with `.` or `..`, also after a `/` or a `\` that a
/// `%` code stands for, one with a code that is not UTF-8, and one with a step that is only `U+FFFD`, which stands for a text
/// that could not be a step where the link was made.
///
/// ```ml
/// import std/net/http (Refusal, Request, Response, path)
///
/// fn answer(request: Request) -> Response does Fail[Refusal] {
///   match (request.method, request.path()?) {
///     (Get, path"/") => http.text("welcome")
///     (Get, path"/shops/${name}") => http.text("the shop ${name}")
///     _ => http.not_found()
///   }
/// }
/// ```
///
/// Also known as `segments`, `path_segments`, `pathname`.
fn path(request: local Request) -> Path does Fail[Refusal]

/// The path as it came, before the `?`, with its `%` codes. It is for a log or for sending it on: two texts can be the same
/// path, so a program that decides by it can be led around. `path` is for that.
fn raw_path(request: local Request) -> String

/// The part `:name` of the path of the route, as the type that is asked for: `let id: i64 =
/// request.param("id")?`. Every type with `Decode` that is a text or a number in JSON fits, also an own one
/// with a check. A part that does not fit gives 404, because there is nothing at such an address. Panics if the route has
/// no part with this name.
///
/// Also known as `path_value`, `part`.
fn param[T: Decode](request: Request, name: String) -> T does Fail[Refusal]

/// The first value in the query with `name`. `read_query` reads the whole query into a record.
fn query(request: local Request, name: String) -> Option[String]

/// The value of a cookie that the browser sent, the first one if there are several with this name.
fn cookie(request: local Request, name: String) -> Option[String]

/// The query as a record: `type Search = { text: String, page: Option[i32], tags: Array[String] }` with
/// `Decode` reads `?text=tea&tags=a&tags=b`. A name that is there twice and takes one value does not fit, and
/// neither does one that the type does not have. The type for a page that others link to has
/// `Decode(unknown: Ignored)`, because they add names of their own, such as `utm_source`. A query that does not
/// fit gives 400, with every mistake. A record in a field is a panic, because a query has no place for one.
fn read_query[T: Decode](request: Request) -> T does Fail[Refusal]

/// The fields of a form of a page as a record, in the same way as `read_query`. The files of a form are
/// left out: `upload.save` of `std/net/http/upload` keeps them. A body of another kind gives 415, and one that
/// does not fit 422, with every mistake.
fn read_form[T: Decode](request: Request) -> T does Fail[Refusal]

/// The JSON of the body as the type that is asked for: `let order: NewOrder = request.read_json()?`. A body
/// of another kind gives 415, one that is no JSON 400, and one that does not fit the type 422, with every
/// mistake.
///
/// Also known as `json`, `body`, `bind`.
fn read_json[T: Decode](request: Request) -> T does Fail[Refusal]

/// The body as text in UTF-8. Another one gives 400, and one with more than 2 MiB 413.
///
/// Also known as `text`.
fn read_text(request: Request) -> String does Fail[Refusal]

/// The body in parts, so that it is never all in memory. It can have as many bytes as `most_bytes` of `http.serve` allows. One
/// with at most 2 MiB was read already, and comes in one part.
///
/// Also known as `body_reader`, `chunks`.
fn body_stream[E](request: Request) -> Stream[Array[u8], (HttpStream, Fail[Refusal], E)]

/// The token in the header `authorization: Bearer <token>`. Without one, it gives 401 and asks for it.
/// Whom it belongs to is for the program to say, as with `std/crypto/jwt`.
fn bearer_token(request: Request) -> String does Fail[Refusal]

/// The address of the person that sent the request, such as `203.0.113.7`. Behind a proxy it is that of the
/// proxy, unless `serve` got its address in `proxies`. `None` for a request of a test.
///
/// Also known as `remote_addr`, `ip`.
fn client_address(request: local Request) -> Option[String]

/// The name in the certificate that the client presented, if the server asked for one.
///
/// Also known as `common_name`, `peer_certificate`.
fn certificate_name(request: local Request) -> Option[String]
```

### Functions of `Path`

```ml
/// The texts between the `/`, without `%` codes: `["orders", "7"]` for `path"/orders/7"`. None of them is empty.
///
/// Also known as `segments`, `split`.
fn steps(path: Path) -> Array[String]

/// The path with the steps of `rest` after its own. So a part of a service that does not know its own address makes a link
/// from the path that it was given: `at.join(path"/items/${id}")`.
///
/// ```ml
/// import std/net/http (path)
///
/// let at = path"/shop"
/// assert("${at.join(path"/items/${7}")}" == "/shop/items/7")
/// ```
///
/// Also known as `append`, `concat`, `mount`.
fn join(path: Path, rest: Path) -> Path
```

### Functions of `Response`

```ml
/// The value of the first header with `name`, without regard to case.
fn header(response: local Response, name: String) -> Option[String]

/// The values of all headers with `name`, in order.
fn header_values(response: local Response, name: String) -> Array[String]

/// The answer with this header, in place of those with the same name. Panics on what no header can have,
/// such as a line end.
fn with_header(response: Response, name: String, value: String) -> Response

/// The answer with one more header, also if it has one with this name already, as for `set-cookie`. Panics as
/// `with_header` does.
fn add_header(response: Response, name: String, value: String) -> Response

/// The answer with the reason why there is no better one, for the people who run the service. The log has
/// it if the status is 500 or more, or with `observed.logged`. Whoever asked does not get it. For a refusal, there is
/// `Refusal.with_cause`.
fn with_cause(response: Response, cause: String) -> Response

/// The answer that gives the browser this cookie.
///
/// Also known as `set_cookie`.
fn with_cookie(response: Response, cookie: Cookie) -> Response

/// The answer that lets the browser forget a cookie of this host with the path `/`, which `Cookie.new` gives it. One with
/// another path or a domain, or with `same_site: Anywhere`, needs the same in a cookie that `lives` for no time. Panics if
/// no cookie can have the name.
///
/// Also known as `delete_cookie`, `clear_cookie`.
fn without_cookie(response: Response, name: String) -> Response

/// The JSON of the body as the type that is asked for: `let book: Book = shop.get("/books/7")?.read_json()?`.
/// An answer without a body is `null`, which `Unit` and an `Option` have.
///
/// Also known as `json`, `decode`.
fn read_json[T: Decode](response: Response) -> T does Fail[HttpError]

/// The body as text in UTF-8.
///
/// Also known as `text`, `body_text`.
fn read_text(response: Response) -> String does Fail[HttpError]
```

### Functions of `HttpError`

```ml
/// The status of the answer, if the failure is about it: `Err(error) if error.status() == Some(404) => None`.
fn status(error: HttpError) -> Option[u16]

/// What went wrong with a request, as the end of a sentence about the service that was asked. It has no
/// address, because a person who used a page reads it.
fn reason(error: HttpError) -> String
```

### Functions of `Cookie`

```ml
/// A cookie for every path of this host until the browser is closed, that only `https` carries, that
/// scripts cannot read, and that pages of other sites cannot send with a form. `domain` also gives it to
/// the subdomains of that host, and `lives` is how long the browser keeps it. The value can have every
/// character. Panics if the name, the path, or the domain has one that it cannot have, and for what browsers leave out
/// or throw away without a word: a path that does not begin with `/`, a domain that is a URL or has a port, a name with
/// `__Host-` or `__Secure-` in front for a cookie that such a name does not allow, and a name and a value that have more
/// than 4096 bytes together, where most letters outside of English and most signs count three times or more.
fn new(
  name: String,
  value: String,
  path: String = "/",
  domain: Option[String] = None,
  lives: Option[Duration] = None,
  same_site: SameSite = Lax,
  https_only: Bool = true,
  hidden_from_scripts: Bool = true,
) -> Cookie
```

### Functions of `Refusal`

```ml
/// The refusal with a header, in place of one with the same name. Panics on what no header can have.
fn with_header(refusal: Refusal, name: String, value: String) -> Refusal

/// The refusal with one more header. Panics as `with_header` does.
fn add_header(refusal: Refusal, name: String, value: String) -> Refusal

/// The refusal with what went wrong behind it, such as the failure of a database, for the people who run the
/// service: `http.refusal(503, "try again in a moment").with_cause("${error}")`. The log has it
/// if the status is 500 or more, or with `observed.logged`. Whoever asked does not get it.
fn with_cause(refusal: Refusal, cause: String) -> Refusal
```

### Functions of `Route`

```ml
/// Answers `Get` at `path` with `answer`, and `Head` as well. A refusal of `answer` is its answer, and each other
/// failure an answer with status 503 if it `is_temporary` and 500 if not, whose text goes to the people who run the
/// server. Up to three kinds of them fit.
fn get[X: Display + CanRetry, Y: Display + CanRetry, Z: Display + CanRetry, E](
  path: String,
  answer: kept fn(Request) -> Response does (Fail[Refusal], Fail[X], Fail[Y], Fail[Z], E),
) -> Route[E]

/// Answers `Post` at `path`, as `get` does for `Get`.
fn post[X: Display + CanRetry, Y: Display + CanRetry, Z: Display + CanRetry, E](
  path: String,
  answer: kept fn(Request) -> Response does (Fail[Refusal], Fail[X], Fail[Y], Fail[Z], E),
) -> Route[E]

/// Answers `Put` at `path`, as `get` does for `Get`.
fn put[X: Display + CanRetry, Y: Display + CanRetry, Z: Display + CanRetry, E](
  path: String,
  answer: kept fn(Request) -> Response does (Fail[Refusal], Fail[X], Fail[Y], Fail[Z], E),
) -> Route[E]

/// Answers `Patch` at `path`, as `get` does for `Get`.
fn patch[X: Display + CanRetry, Y: Display + CanRetry, Z: Display + CanRetry, E](
  path: String,
  answer: kept fn(Request) -> Response does (Fail[Refusal], Fail[X], Fail[Y], Fail[Z], E),
) -> Route[E]

/// Answers `Delete` at `path`, as `get` does for `Get`.
fn delete[X: Display + CanRetry, Y: Display + CanRetry, Z: Display + CanRetry, E](
  path: String,
  answer: kept fn(Request) -> Response does (Fail[Refusal], Fail[X], Fail[Y], Fail[Z], E),
) -> Route[E]

/// Answers `method` at `path`, as `get` does for `Get`.
fn on[X: Display + CanRetry, Y: Display + CanRetry, Z: Display + CanRetry, E](
  method: Method,
  path: String,
  answer: kept fn(Request) -> Response does (Fail[Refusal], Fail[X], Fail[Y], Fail[Z], E),
) -> Route[E]

/// Answers every request that no other route answers, whatever its method and path.
///
/// Also known as `fallback`, `not_found`, `any`.
fn all[X: Display + CanRetry, Y: Display + CanRetry, Z: Display + CanRetry, E](
  answer: kept fn(Request) -> Response does (Fail[Refusal], Fail[X], Fail[Y], Fail[Z], E),
) -> Route[E]

/// Answers every method at `path`, as the function that answers the calls of an API needs it:
/// `Route.at("/api/stock/*call", stock_api.answer)`.
///
/// Also known as `any`, `mount`.
fn at[X: Display + CanRetry, Y: Display + CanRetry, Z: Display + CanRetry, E](
  path: String,
  answer: kept fn(Request) -> Response does (Fail[Refusal], Fail[X], Fail[Y], Fail[Z], E),
) -> Route[E]

/// The route with `most_bytes` as the largest body of a request. A larger one gets 413.
fn at_most[E](route: Route[E], most_bytes: usize) -> Route[E]

/// The route whose function reads the body itself, with `request.body_stream()` or
/// `upload.save` of `std/net/http/upload`, so that a body can be larger than the memory. Only the function
/// limits it, or `at_most` after this.
fn streamed[E](route: Route[E]) -> Route[E]

/// The routes with `path` in front of the path of each, such as `/api`. The route `/` is `path` itself then, and a `/`
/// at the end of `path` changes nothing for the others.
///
/// Also known as `prefix`, `mount`, `nest`.
fn group[E](path: String, routes: Array[Route[E]]) -> Array[Route[E]]

/// Puts `wrap` around the function of each route. It gets the request, and `next`, which answers it, so it can
/// do something before and after, answer itself, or take an effect of the routes away:
///
/// `orders() |> Route.around(_, fn(request, next) { with signed_in(request)  next()? })`
///
/// The body of a request was read before, unless the route reads it itself.
///
/// Also known as `middleware`, `layer`, `use`.
fn around[X: Display + CanRetry, Y: Display + CanRetry, Z: Display + CanRetry, E, F](
  routes: Array[Route[E]],
  wrap: kept fn(Request, fn() -> Response does (Fail[HttpError], E)) -> Response does (
    Fail[Refusal],
    Fail[X],
    Fail[Y],
    Fail[Z],
    F,
  ),
) -> Array[Route[F]]

/// `around` for what goes around a whole server, such as a log: also around the answers that it gives on its
/// own, which are 404, 405, and those to `Options`.
fn around_all[X: Display + CanRetry, Y: Display + CanRetry, Z: Display + CanRetry, E, F](
  routes: Array[Route[E]],
  wrap: kept fn(Request, fn() -> Response does (Fail[HttpError], E)) -> Response does (
    Fail[Refusal],
    Fail[X],
    Fail[Y],
    Fail[Z],
    F,
  ),
) -> Array[Route[F]]

/// What a server answers: the method and the path of each route, as in `GET /orders/:id`, in order. A test
/// can compare it, so that no address goes away unnoticed. `any` stands for every method. Panics if two
/// routes answer the same requests.
fn list[E](routes: Array[Route[E]]) -> Array[String]
```

### Functions of `Client`

```ml
/// A client for the service at `address`, such as `https://shop.example.com/api`, without a query: paths come after it.
///
/// - `within` is how long a request may take until its answer is whole, at least a millisecond, and
///   `most_bytes` how large the answer may be.
/// - `certificate` is for a service that asks its clients for one, and `roots` a PEM file with the roots
///   that the certificate of the service has to lead to, in place of those of the system.
/// - `proxy` is the address of a proxy, such as `http://proxy.example.com:3128`, also with a name and a
///   password before the server. Without it, the variables `https_proxy`, `http_proxy`, and `no_proxy` count,
///   as for `curl`.
fn new(
  address: String,
  headers: Array[Header] = [],
  within: Duration = duration"30s",
  most_bytes: usize = 16777216,
  follows_redirects: Bool = true,
  certificate: Option[Tls] = None,
  roots: Option[String] = None,
  proxy: Option[String] = None,
) -> Client

/// The client with a header for each request, in place of one with this name. Panics on what no header can have, such as
/// a line end.
fn with_header(client: Client, name: String, value: String) -> Client

/// The client with a token for each request, in the header `authorization`. Panics as `with_header` does, so a token from
/// a file is trimmed first.
fn with_bearer(client: Client, token: String) -> Client

/// The client with a name and a password for each request, in the header `authorization`. Panics for a name with a `:`,
/// because a server would take what comes after it for the password.
fn with_basic(client: Client, name: String, password: String) -> Client

/// What is at `path`, which begins with `/`: `api.get("/books/${urls.encode(id)}")?`. A path with a step `.` or
/// `..` fails with `BadUrl`, so that no text from outside leads elsewhere.
fn get(
  client: Client,
  path: String,
  query: Array[(String, String)] = [],
) -> Response does Http, Fail[HttpError]

/// Sends `value` to `path` in JSON.
fn post[T: Encode](
  client: Client,
  path: String,
  value: T,
) -> Response does Http, Fail[HttpError]

/// Puts `value` in place of what is at `path`.
fn put[T: Encode](
  client: Client,
  path: String,
  value: T,
) -> Response does Http, Fail[HttpError]

/// Changes what is at `path` with `value`.
fn patch[T: Encode](
  client: Client,
  path: String,
  value: T,
) -> Response does Http, Fail[HttpError]

/// Removes what is at `path`.
///
/// Also known as `remove`.
fn delete(client: Client, path: String) -> Response does Http, Fail[HttpError]

/// Sends a request whose URL is a path of this service, for one with headers or a body of its own.
///
/// Also known as `request`.
fn send(client: Client, request: Request) -> Response does Http, Fail[HttpError]

/// Sends a request whose body `body` writes in parts, so that it is never all in memory. The time of the
/// client begins when the body has ended.
fn send_stream[E](
  client: Client,
  request: Request,
  body: fn(Writer[(Http, Fail[HttpError])]) -> Unit does (Http, Fail[HttpError], E),
) -> Response does Http, Fail[HttpError], E

/// Sends a request and gives the answer as soon as it begins, for one that is large or does not end. The
/// time of the client is for the start of the answer and for each part of it.
///
/// Also known as `stream`, `download`.
fn open(client: Client, request: Request) -> Download does Http, Fail[HttpError]
```

### Functions of `Download`

```ml
/// The value of the first header with `name`, without regard to case.
fn header(download: Download, name: String) -> Option[String]
```

## `std/net/http/around`
What goes around the answers of a service, one `with` for each, in the order in which a request meets them:

```ml
import std/async (Async)
import std/net/http (HttpStream, Refusal, Request, Response, path)
import std/net/http/around
import std/net/http/observed
import std/observe/log (Log)
import std/system/random (Random)
import std/time (Clock, duration)

effect App = Async, Clock, Log, Random, HttpStream

fn answer(request: Request) -> Response does App, Fail[Refusal] {
  with observed.logged(request)
  with around.secure_headers
  with around.compressed(request)
  with around.timeout(duration"20s")

  match (request.method, request.path()?) {
    (Get, path"/orders") => http.text("none")
    _ => http.not_found()
  }
}
```

Works only in native programs.

```ml
/// Lets the pages of other sites read the answers, also a refusal, and answers the question that browsers ask before a
/// request (CORS). A request from elsewhere goes on without this, so its browser keeps the answer from the page. It
/// goes before the `match` of a service, because the question comes with `Options`.
///
/// `origins` are the addresses of the sites, such as `https://shop.example.com`, or `*` for every one, which works only
/// without `cookies`. Without `methods`, all of them may be sent, and without `headers`, `content-type` and
/// `authorization`. `shown` are headers of the answers that the pages may read besides the usual ones, `cookies` says
/// whether browsers send those of the person, and `lives` how long they remember all this.
fn cors[E](
  request: Request,
  origins: Array[String],
  methods: Array[Method] = [],
  headers: Array[String] = [],
  shown: Array[String] = [],
  cookies: Bool = false,
  lives: Duration = duration"10m",
  body: fn() -> Response does (Fail[Refusal], E),
) -> Response does E

/// Refuses a request that changes something and that a page of another site sent, with status 403, so that no other
/// page can use the cookies of a person. `origins` are sites that may. It is for a server that knows people by a
/// cookie.
///
/// Also known as `csrf`.
fn same_site[E](
  request: Request,
  origins: Array[String] = [],
  body: fn() -> Response does (Fail[Refusal], E),
) -> Response does Fail[Refusal], E

/// Answers with status 503 if `body` takes longer than `within`, and cancels it. An answer in parts that has begun is
/// broken off.
fn timeout[E](
  within: Duration,
  body: fn() -> Response does (Async, E),
) -> Response does Async, E

/// Adds headers that make a browser more careful with a page, also with a refusal, unless the answer has them: it takes the type of a file
/// as it is sent, shows the page in no frame of another site, and tells other sites no address of this one.
///
/// Also known as `helmet`, `security_headers`.
fn secure_headers[E](body: fn() -> Response does (Fail[Refusal], E)) -> Response does E

/// Makes the answer smaller in the best form that the client takes: brotli, gzip, or zstd. It is for text, such as HTML,
/// JSON, and scripts, from 1 KiB on, and also for files of `std/net/http/static` of at most 4 MiB. What a program sends
/// over time goes out as it comes.
///
/// Whoever sees how long an answer is could guess a secret in it, if a page of another site can choose a text that
/// stands in the same answer. So an answer to a request with a cookie or a password is only made smaller if a browser
/// says that a page of this site asked for it.
///
/// Also known as `gzip`, `compression`.
fn compressed[E](
  request: Request,
  body: fn() -> Response does (HttpStream, E),
) -> Response does HttpStream, E

/// Lets browsers and caches keep the answer to a `Get` for `lives` without asking again. After that, they ask whether it
/// is still the same, and a 304 without a body says so. With a length of zero they ask each time. What a person sees
/// who sent a cookie or a token is only kept by the browser of this person, and what somebody without one sees is not
/// given to them. Only an answer that comes whole, has
/// status 200, and says nothing else in `cache-control` is kept.
///
/// Also known as `etag`, `cache_control`.
fn cached[E](
  request: Request,
  lives: Duration,
  body: fn() -> Response does E,
) -> Response does E

/// Refuses more requests for `key` than `rate` allows, with status 429 and the header `retry-after`. The key says who
/// asks, such as `request.client_address().unwrap_or("")`, or the name of an account that somebody tries to use.
///
/// Also known as `throttle`.
fn rate_limit[E](
  key: String,
  rate: Rate,
  body: fn() -> Response does (Fail[Refusal], E),
) -> Response does Async, Clock, Fail[Refusal], E

/// Asks for a name and a password, which browsers do with a window of their own. `check` says whether they are right; for
/// passwords that are kept it is `passwords.matches`, and for one of the settings `crypto.is_same`. It is for tools
/// inside of a company, and needs `https`.
fn basic_auth[E](
  request: Request,
  check: fn(String, String) -> Bool does E,
  body: fn() -> Response does (Fail[Refusal], E),
) -> Response does Fail[Refusal], E
```

## `std/net/http/events`
Events over time (`text/event-stream`): one long answer whose parts a page gets as they happen, with `EventSource`,
or another service with `listen`.

```ml
import std/async (Async, Publisher)
import std/net/http (HttpStream, Refusal, Request, Response, path)
import std/net/http/events (Event)

fn answer(
  request: Request,
  news: Publisher[String],
) -> Response does HttpStream, Async, Fail[Refusal] {
  match (request.method, request.path()?) {
    (Get, path"/news") => events.answer(news.subscribe(8).stream().map(Event.text))
    _ => http.not_found()
  }
}
```

```ml
/// One event. `Event.text` and `Event.json` make one, to change as in `{ ..event, id: Some("7") }`.
pub type Event = {
  /// What happened, for a page that listens to several kinds.
  name: Option[String],
  /// Its number, which a browser sends as `last-event-id` when it connects again.
  id: Option[String],
  data: String,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// Why events cannot be read.
pub type EventError =
  /// There is no answer, or the connection broke.
  | NoAnswer(HttpError)
  /// An event is longer than 1 MiB.
  | TooLong
  /// The stream ended in the middle of a line, so the server did not end it there.
  | Cut
  deriving (Eq, Debug)
// Traits: Eq, Display, Debug, CanRetry
```

```ml
/// An event with a text, which can have several lines.
fn text(data: String) -> Event

/// An event with a value in JSON.
fn json[T: Encode](value: T) -> Event

/// Answers the request of this route with the events of `stream`, such as those of a channel or a publisher, until it
/// ends. While nothing happens, a comment is sent every 15 seconds. If the other side goes away, the stream is closed.
/// `headers` are more of them for the answer, and one `cache-control` in them stands in place of `no-cache`.
///
/// Also known as `sse`, `event_stream`.
fn answer[E](
  stream: Stream[Event, (Async, E)],
  headers: Array[Header] = [],
) -> Response does HttpStream, Async, E

/// The events that a service sends at `path`, until it ends them. Nothing is sent before the first one is asked for,
/// and each loop sends a request of its own. An answer that is no stream of events, such as a page, is `NoAnswer`, and one with
/// status 204 has none.
///
/// Also known as `subscribe`, `EventSource`.
fn listen[E](client: Client, path: String) -> Stream[Event, (Http, Fail[EventError], E)]

/// The events in the body of an answer, for a request that `listen` does not make, such as one with `Post`:
/// `events.from_body(client.open(request)?.body)`.
fn from_body[E](
  body: Stream[Array[u8], (Http, Fail[HttpError])],
) -> Stream[Event, (Http, Fail[EventError], E)]
```

## `std/net/http/observed`
What HTTP does, seen in logs, numbers, and traces.

```ml
import std/time (Clock)
import std/net/http (Http, Refusal, Request, Response, path)
import std/net/http/observed
import std/observe/log (Log)
import std/observe/metrics (Metrics)
import std/observe/trace (Trace)
import std/system/random (Random)

effect App = Clock, Http, Log, Metrics, Random, Trace

fn answer(request: Request) -> Response does App, Fail[Refusal] {
  with observed.traced(request)
  with observed.logged(request)
  with observed.measured(request)
  with observed.calls_traced

  match (request.method, request.path()?) {
    (Get, path"/orders") => observed.named("/orders") { http.text("none") }
    _ => http.not_found()
  }
}
```

`named` says which kind of request this is, and `traced` and `measured` have it. `traced` stands first, so that the entries of the other two have the trace, and `calls_traced` after it
and not in `main`, where nothing says which request a call belongs to. The names of numbers and spans
are those of OpenTelemetry, so tools know them.

### The requests of a service

```ml
/// Answers a request with `body`, and writes one entry `request` about it with the fields `method`,
/// `path` without the query, `status`, and `millis`, the time that `body` took. Its level is `Error`
/// from status 500 on, and `Info` otherwise.
///
/// This entry and all of `body` have the field `request_id`: the header `request-id` of the request,
/// or else a new one with 16 hexadecimal digits.
///
/// If `body` fails, the answer has status 500, or 503 if the failure `is_temporary`, and says nothing about why. The entry
/// has the text of the failure in the field `failure`, so nothing writes it a second time. The field is also there for an
/// answer that `body` made itself, if that has a cause, as `Refusal.with_cause` gives it one. A panic of `body` is an entry
/// with status 500 as well, whose field `calls` says where it was, and goes on. If `body` is stopped, as when the caller went away, the entry is `request stopped`,
/// without a status.
///
/// Also known as `access_log`, `logger`.
fn logged[
  X1: Display + CanRetry,
  X2: Display + CanRetry,
  X3: Display + CanRetry,
  X4: Display + CanRetry,
  X5: Display + CanRetry,
  X6: Display + CanRetry,
  E,
](
  request: Request,
  body: fn() -> Response does (
    Fail[Refusal],
    Fail[X1],
    Fail[X2],
    Fail[X3],
    Fail[X4],
    Fail[X5],
    Fail[X6],
    Log,
    E,
  ),
) -> Response does Log, Clock, Random, E

/// Answers a request with `body`, and measures it: the histogram `http_server_request_duration_seconds`
/// with the labels `http_request_method`, `http_route`, and `http_response_status_code`, whose `_count` is the number
/// of requests, and the gauge `http_server_active_requests`. `http_route` is the name that `named` gives the answer, or empty.
/// If `body` fails, the answer has status 500, or 503 if the failure `is_temporary`. A request that is stopped, as when the
/// caller went away, is not in the histogram.
fn measured[
  X1: Display + CanRetry,
  X2: Display + CanRetry,
  X3: Display + CanRetry,
  X4: Display + CanRetry,
  X5: Display + CanRetry,
  X6: Display + CanRetry,
  E,
](
  request: Request,
  body: fn() -> Response does (
    Fail[Refusal],
    Fail[X1],
    Fail[X2],
    Fail[X3],
    Fail[X4],
    Fail[X5],
    Fail[X6],
    Metrics,
    E,
  ),
) -> Response does Metrics, Clock, E

/// Says which kind of request `body` answers, for the numbers of `measured` and the spans of `traced`:
///
/// `(Get, path"/orders/${id}") => observed.named("/orders/:id") { find(http.part(id)?)? }`
///
/// It is always the same text for one kind, and never the path itself, because each name is kept for as long as the program
/// runs. In a small service inside of a large one, each says what it knows: with `named("/orders")` around it and
/// `named("/:id")` in it, the name is `/orders/:id`. If `body` fails, the answer is the one that a server gives, so it has the
/// name as well. What has to be taken back then, such as a transaction, goes inside.
///
/// Also known as `route`, `matched_path`, `pattern`.
fn named[
  X1: Display + CanRetry,
  X2: Display + CanRetry,
  X3: Display + CanRetry,
  X4: Display + CanRetry,
  X5: Display + CanRetry,
  X6: Display + CanRetry,
  E,
](
  name: String,
  body: fn() -> Response does (
    Fail[Refusal],
    Fail[X1],
    Fail[X2],
    Fail[X3],
    Fail[X4],
    Fail[X5],
    Fail[X6],
    E,
  ),
) -> Response does E

/// Answers a request with `body` as a span. If the request has the header `traceparent`, the span is a
/// part of the caller's. All entries of `body` have the field `trace_id`, so that a person finds what
/// belongs to a trace. The name of the span is the method with the name that `named` gives the answer. If `body` fails, the
/// answer has status 500, or 503 if the failure `is_temporary`. The span has failed with a status from 500 on.
fn traced[
  X1: Display + CanRetry,
  X2: Display + CanRetry,
  X3: Display + CanRetry,
  X4: Display + CanRetry,
  X5: Display + CanRetry,
  X6: Display + CanRetry,
  E,
](
  request: Request,
  body: fn() -> Response does (
    Fail[Refusal],
    Fail[X1],
    Fail[X2],
    Fail[X3],
    Fail[X4],
    Fail[X5],
    Fail[X6],
    Trace,
    Log,
    E,
  ),
) -> Response does Trace, Log, E
```

### The requests that the program sends

```ml
/// Runs `body`, and measures each request that it sends with `Http`: the histogram
/// `http_client_request_duration_seconds` with the labels `http_request_method`, `server_address`,
/// `server_port`, `http_response_status_code`, which is empty without an answer, and `error_type`: the
/// status from 400 on, or the name of an `HttpProblem`.
fn calls_measured[T, E](body: fn() -> T does (Http, E)) -> T does Http, Metrics, Clock, E

/// Runs `body`, and makes a span of each request that it sends with `Http`, up to the head of the
/// answer. The request gets the header `traceparent`, so that the spans of the service that is asked
/// are parts of that span. It has failed without an answer, and with a status from 400 on. Its address
/// has no query, because that often has a secret. A request whose body is written in parts gets the
/// header, but no span of its own.
///
/// The spans are parts of the one around this function, and not of one inside of `body`. So in a service
/// it stands after `observed.traced(request)`: in `main`, each call would begin a trace of its own.
fn calls_traced[T, E](body: fn() -> T does (Http, E)) -> T does Http, Trace, E
```

### Sending what `std/observe/trace` sees

```ml
/// Runs `body`, and sends its spans once a second to `url`, which takes them as OTLP over HTTP with
/// JSON, such as `http://127.0.0.1:4318/v1/traces` of an OpenTelemetry Collector or of Jaeger.
/// `service` is the name of the program there, and `headers` go with each request, as for the key of a
/// service that asks for one. The spans that are left are sent when `body` ends or is stopped.
///
/// `part` is how many of all traces are kept, from 0 to 1, and any other number is a panic. Whoever starts a trace decides: the traces of
/// a caller are kept if the caller keeps them, so all programs keep the same ones.
///
/// While the collector is away, 10000 spans wait for it, and it is asked less and less often, at least
/// twice a minute. More spans are lost. The program goes on in any case: the log has a warning when it
/// starts, and an entry with the number of the lost spans when it is over.
///
/// Also known as `exporter`, `otlp`, `opentelemetry`.
fn traces_sent[T, E](
  url: String,
  service: String,
  part: f64 = 1.0,
  headers: Array[Header] = [],
  body: fn() -> T does (Trace, Async, E),
) -> T does Http, Async, Clock, Random, Log, E
```

## `std/net/http/socket`
Web sockets (RFC 6455): a connection on which both sides send messages whenever they want.

```ml
import std/async (Async)
import std/net/http (HttpStream, Refusal, Request, Response, path)
import std/net/http/socket
fn answer(request: Request) -> Response does HttpStream, Async, Fail[Refusal] {
  match (request.method, request.path()?) {
    (Get, path"/echo") => {
      with chat = socket.accept(request)?
      for message in chat.messages()? { chat.send(message)? }
    }
    _ => http.not_found()
  }
}
```

Works only in native programs.

- `Socket`, an opaque type. A web socket that is open. Tasks can share it: one waits for messages, and others send some. Also known as `WebSocket`, `ws`.

```ml
/// What one side sends to the other.
pub type SocketMessage =
  | Text(String)
  | Bytes(Array[u8])
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// Why a socket cannot be used.
pub type SocketError =
  /// The server did not take the socket: there was no answer, or another one than 101.
  | NoAnswer(HttpError)
  /// The other side is gone, or was silent for too long.
  | Closed
  /// The other side sent something that a web socket does not have.
  | Wrong(String)
  /// The other side sent a message that is larger than it may be.
  | TooLarge { most_bytes: usize }
  deriving (Eq, Debug)
// Traits: Eq, Display, Debug, CanRetry
```

```ml
/// Answers a request that asks for a web socket, and runs `body` with it. It closes the socket when `body` returns. Another
/// request is refused with status 426, and a page of another site with 403, because any page could use the cookies of a
/// person otherwise: `origins` are sites whose pages may connect, such as `https://shop.example.com`. A message may have
/// `most_bytes`. An other side that is silent for `quiet` is asked whether it is still there, and if it does not answer
/// in the same time again, the socket is closed.
///
/// Once the other side closed the socket, made a mistake, or is gone, `body` has a second to end by itself, and then what
/// it sends fails with `Closed`. A `body` that never asks for a message learns this only if the other side sent none.
///
/// It is what a route with `Get` gives in the end.
///
/// Also known as `upgrade`.
fn accept[E](
  request: Request,
  origins: Array[String] = [],
  most_bytes: usize = 1048576,
  quiet: Duration = duration"30s",
  body: fn(Socket) -> Unit does (HttpStream, Async, Fail[SocketError], E),
) -> Response does HttpStream, Async, Fail[Refusal], E

/// Connects to the server at `address`, which starts with `wss://` or `ws://`, and runs `body` with the socket. It closes
/// the socket when `body` returns. `headers` are more of them for the request, such as `authorization`.
///
/// ```ml
/// import std/async (Async)
/// import std/net/http (Http)
/// import std/net/http/socket (SocketError, SocketMessage)
/// import std/system/random (Random)
///
/// fn first() -> Option[SocketMessage] does Http, Async, Random, Fail[SocketError] {
///   with chat = socket.connect("wss://chat.example.com/")?
///   chat.send_text("hello")?
///   chat.messages().next()?.map(fn(found) found.0)
/// }
/// ```
fn connect[T, E](
  address: String,
  headers: Array[Header] = [],
  most_bytes: usize = 1048576,
  quiet: Duration = duration"30s",
  body: fn(Socket) -> T does (Http, Async, Fail[SocketError], E),
) -> T does Http, Async, Random, Fail[SocketError], E

/// The messages of the other side, until it closes the socket. They fail with `Closed` if it goes away without that, as
/// when a program ends or a network breaks: what it wanted to send can be lost. This also answers when the other side asks
/// whether this one is still there. Only one task may go through them at a time.
///
/// Also known as `receive`, `recv`, `on_message`.
fn messages[E](socket: Socket) -> Stream[SocketMessage, (Async, Fail[SocketError], E)]

/// Sends a message, and first waits while many others wait to be sent. It fails with `Closed` if the other side is gone.
fn send(socket: Socket, message: SocketMessage) -> Unit does Async, Fail[SocketError]

/// Sends a text.
fn send_text(socket: Socket, text: String) -> Unit does Async, Fail[SocketError]

/// Runs `body` with a socket that is not connected to anything, as a test does: the other side sends `given` and then
/// closes it. Gives what `body` sent.
fn collected[E](
  given: Array[SocketMessage],
  body: fn(Socket) -> Unit does (Async, Fail[SocketError], E),
) -> Array[SocketMessage] does Async, Fail[SocketError], E
```

## `std/net/http/static`
Answering with the files of a folder, such as the pictures and scripts of a site.

```ml
import std/net/http (HttpStream, Refusal, Request, Response, path)
import std/net/http/static
import std/system/files (FileError, Files)

fn answer(
  request: Request,
) -> Response does Files, HttpStream, Fail[Refusal], Fail[FileError] {
  match request.path()? {
    path"/photos/${..rest}" => static.file(request, "/srv/photos", rest.steps())?
    path"/${..rest}" => static.file(request, "public", rest.steps())?
  }
}
```

Works only in native programs.

```ml
/// Answers `Get` below `path` with the files in `folder`. The type of a file comes from its extension, and a path that
/// ends with `/` is the file `index.html` there. A path that names no file, leaves the folder, has a step that starts
/// with a dot, or goes through a link gets 404.
///
/// A browser keeps a file and asks each time whether it is still the same, with `etag` and `last-modified`. A
/// request for a part, as for a video or a download that goes on, gets that part. A file goes out in parts, so a large
/// one is never all in memory.
///
/// Panics for an empty `folder`, as from a variable that is not set: `.` is the current one.
///
/// Also known as `serve_dir`, `public`, `file_server`.
fn files[E](path: String, folder: String) -> Route[(Files, HttpStream, E)]

/// Answers with the file of `folder` that `steps` name, in the same way as `files`, or refuses with 404. No step, and a path
/// of the request that ends with `/`, mean the file `index.html` there. Other methods than `Get` and `Head` get 405.
///
/// Panics for an empty `folder`, as from a variable that is not set: `.` is the current one.
///
/// ```ml
/// import std/net/http (HttpStream, Refusal, Request, Response)
/// import std/net/http/static
/// import std/system/files (FileError, Files)
///
/// fn answer(
///   request: Request,
/// ) -> Response does Files, HttpStream, Fail[Refusal], Fail[FileError] {
///   match request.raw_path() {
///     "/logo" => static.file(request, "public", ["pictures", "logo.svg"])?
///     _ => http.not_found()
///   }
/// }
/// ```
///
/// Also known as `serve_file`, `send_file`.
fn file(
  request: Request,
  folder: String,
  steps: Array[String],
) -> Response does Files, HttpStream, Fail[Refusal], Fail[FileError]
```

## `std/net/http/upload`
Forms with files, as a page sends them (`multipart/form-data`).

```ml
import std/encoding (Decode)
import std/net/http (HttpStream, Refusal, Request, Response, path)
import std/observe/log
import std/net/http/upload
import std/system/files (FileError, Files)
import std/system/random (Random)

type About = { title: String } deriving (Decode)

fn add(
  request: Request,
) -> Response does HttpStream, Files, Random, Fail[Refusal], Fail[FileError] {
  let { fields, files } = upload.save(request, "photos")?
  let about: About = fields
  http.text("${files.len()} photos for ${about.title}", status: 201)
}

fn answer(
  request: Request,
) -> Response does HttpStream, Files, Random, Fail[Refusal], Fail[FileError] {
  match (request.method, request.path()?) {
    (Post, path"/photos") => add(request)?
    _ => http.not_found()
  }
}

fn main() {
  with log.to_standard_error
  http.serve("127.0.0.1:8080", answer, most_bytes: 67108864)?
}
```

Works only in native programs.

```ml
/// A form whose files are in a folder.
pub type SavedForm[T] = {
  /// The other fields, as the record that is asked for.
  fields: T,
  files: Array[SavedFile],
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// A file of a form that is on the disk now.
pub type SavedFile = {
  /// The name of the field.
  field: String,
  /// The name that the sender gave the file, for showing it. Folders, characters that change a terminal, and dots at its
  /// start are taken out, and it has at most 100 characters.
  name: String,
  /// What the sender says it is, such as `image/png`. Nobody checked it.
  content_type: Option[String],
  /// Where it is: a name of its own in the folder, which nobody can guess.
  path: String,
  size: usize,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// What a form says about one part before its content.
pub type FormPart = {
  name: String,
  /// The name of the file, for a part that is one, as in `SavedFile`.
  file: Option[String],
  content_type: Option[String],
} deriving (Eq, Debug)
// Traits: Eq, Debug
```

```ml
/// Reads the form of a request, and puts its files into `folder`, each under a new name, without having one in memory. The
/// other fields become the record that is asked for. If something is wrong, none of the files stays.
///
/// A field for a file in which nobody chose one gives no file.
///
/// It takes `most` parts at most, `most_text_bytes` for a field, `most_file_bytes` for a file, and `most_bytes` for all of
/// them. A form with more gives 413, one that cannot be read 400, one of another kind 415, and fields that do not fit 422.
/// The server lets no more through than `most_bytes` of `http.serve`, which are 2 MiB unless it says another number.
///
/// Also known as `multer`, `form_data`.
fn save[T: Decode](
  request: Request,
  folder: String,
  most: usize = 100,
  most_text_bytes: usize = 65536,
  most_file_bytes: usize = 16777216,
  most_bytes: usize = 67108864,
) -> SavedForm[T] does HttpStream, Files, Random, Fail[Refusal], Fail[FileError]

/// The parts of the form of a request, each with its content, for a program that does something else with them than
/// `save`, such as sending them on. What nobody reads of a part is left out when the next one is asked for, and reading it
/// after that is a panic. A field for a file in which nobody chose one is no part. The limits are those of `save`.
///
/// Also known as `multipart`, `iter_parts`.
fn parts[E](
  request: Request,
  most: usize = 100,
  most_text_bytes: usize = 65536,
  most_file_bytes: usize = 16777216,
  most_bytes: usize = 67108864,
) -> Stream[
  (FormPart, Stream[Array[u8], (HttpStream, Fail[Refusal])]),
  (HttpStream, Fail[Refusal], E),
]

/// A field with a text, for `with_files`: `FormPart.text("title", "Dune")`.
fn text(name: String, content: String) -> (FormPart, Array[u8])

/// A field with a file, for `with_files`.
fn file(
  name: String,
  file: String,
  content_type: String,
  content: Array[u8],
) -> (FormPart, Array[u8])

/// The request with a form with files as its body, as a page would send it. All of it is in memory.
fn with_files(request: Request, parts: Array[(FormPart, Array[u8])]) -> Request does Random
```

## `std/net/kafka`
Kafka: messages that servers keep in topics, so that other programs can read them, each at its
own pace.

```ml
import std/async (Async)
import std/encoding (Codec, DecodeError)
import std/net/kafka (Kafka, KafkaError)
import std/observe/log

type Order = { id: i64, sum: i64 } deriving (Codec)

fn place(order: Order) -> Unit does Kafka, Fail[KafkaError] {
  kafka.send(kafka.json("orders", order).with_key("${order.id}"))?
}

fn bill() -> Unit does Kafka, Async, Console, Fail[KafkaError], Fail[DecodeError] {
  with received = kafka.consume("billing", ["orders"], set_aside: Some("broken"))?
  let order: Order = received.decode()?
  print_line("order ${order.id} from ${received.place}")
}

fn main() {
  with log.to_standard_error
  with kafka.client("localhost:9092")?
  place(Order { id: 7, sum: 1200 })?
  bill()?
}
```

Works only in native programs.

### Connecting

- `KafkaConnection`, an opaque type. For a handler of `KafkaClient`: connections that are open.

```ml
/// The client of Kafka, which only native programs have. `client` performs its operations, which
/// are those of `Kafka` but for the connections themselves. Its operations are for a handler, and can change.
pub effect KafkaClient {
  fn open(
    servers: String,
    login: Login,
    roots: Option[String],
    within: Duration,
    notices: Notices,
  ) -> KafkaConnection does Fail[KafkaError]

  fn keep(connection: KafkaConnection, messages: Array[Message]) -> Unit does Fail[KafkaError]

  fn join(
    connection: KafkaConnection,
    membership: KafkaMembership,
  ) -> KafkaMember does Fail[KafkaError]

  fn next(member: KafkaMember) -> Option[(Received, usize)] does Fail[KafkaError]

  fn next_batch(
    member: KafkaMember,
    most: usize,
    wait: Duration,
  ) -> Option[(Array[Received], usize)] does Fail[KafkaError]

  fn done(member: KafkaMember, place: KafkaPlace) -> Duration
  fn again(member: KafkaMember, messages: Array[Received], wait: Duration) -> Unit
  fn age(member: KafkaMember, place: KafkaPlace) -> Option[Duration]
  fn leave(member: KafkaMember) -> Unit

  fn open_reader(
    connection: KafkaConnection,
    topic: String,
    from: KafkaStart,
    is_endless: Bool,
  ) -> KafkaReader does Fail[KafkaError]

  fn next_read(reader: KafkaReader) -> Option[Followed] does Fail[KafkaError]
  fn close_reader(reader: KafkaReader) -> Unit
  fn trouble(connection: KafkaConnection) -> Array[String]
  fn lag(connection: KafkaConnection) -> Array[(String, String, i32, i64)]
  fn changes(connection: KafkaConnection) -> Array[(String, i64)]
  fn close(connection: KafkaConnection) -> Unit
}

/// How a program says who it is.
pub type Login =
  /// It does not.
  | Nobody

  /// SASL `PLAIN`, which gives the server the password.
  | Plain { user: String, password: Secret[String] }

  /// SASL `SCRAM-SHA-256`.
  | Scram256 { user: String, password: Secret[String] }

  /// SASL `SCRAM-SHA-512`.
  | Scram512 { user: String, password: Secret[String] }

  /// A certificate with those that signed it, and its key: texts in the format PEM, not the names of
  /// files.
  | Certificate { chain: String, key: Secret[String] }
  deriving (Debug)
// Traits: Debug
```

```ml
/// Runs `body` with connections to `servers`, such as `one.example.com:9093,two.example.com:9093`,
/// which name the others, and closes them however `body` ends. Servers that are not there yet are
/// tried again for `within`, and a wrong password fails at once. `within` is also how long a message
/// can take until it is kept.
///
/// Connections are encrypted, and the certificates of the servers checked, unless `plaintext://`
/// stands in front. `roots` is a PEM file with the roots to trust instead of those of the system.
///
/// What happens with Kafka is in the log while `body` runs: servers that go away, members that come, messages that are
/// tried again. So `with log.to_standard_error` stands before it, or `with log.ignored`. A slow log holds up no message.
///
/// ```ml
/// import std/net/kafka
/// import std/core/secret (Secret)
/// import std/observe/log
/// import std/system/env (Env)
///
/// fn main() {
///   with log.to_standard_error
///   let password = Secret.new(Env.variable("KAFKA_PASSWORD")?)
///   with kafka.client("one.example.com:9093", login: Scram512 { user: "billing", password })?
///   kafka.send(kafka.text("greetings", "hello"))?
/// }
/// ```
///
/// Also known as `connect`.
fn client[T, E](
  servers: String,
  login: Login = Nobody,
  roots: Option[String] = None,
  within: Duration = duration"30s",
  body: fn() -> T does (Kafka, E),
) -> T does KafkaClient, Async, Log, Fail[KafkaError], E
```

### Sending

```ml
/// A message to send. Messages of a topic with the same key stay in order. A topic that keeps only
/// the last message of each key forgets a key whose `value` is `None`.
pub type Message = {
  topic: String,
  key: Option[Array[u8]],
  value: Option[Array[u8]],
  headers: Array[KafkaHeader],
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// A name and a value that go with a message, next to its key and its value.
pub type KafkaHeader = { name: String, value: Array[u8] } deriving (Eq, Debug)
// Traits: Eq, Debug
```

```ml
/// Sends a message, and waits until every replica that is in step keeps it. A name that no topic can have is `Rejected`,
/// and no server hears of it.
///
/// Also known as `produce`, `publish`.
fn send(message: Message) -> Unit does Kafka, Fail[KafkaError]

/// Sends messages in their order, and waits until every replica that is in step keeps them. If it
/// fails, some may be kept: send all of them again.
fn send_all(messages: Array[Message]) -> Unit does Kafka, Fail[KafkaError]

/// A message with a text.
fn text(topic: String, value: local String) -> Message

/// A message with a value as JSON. Without `with_key`, a later message can overtake it.
///
/// ```ml
/// import std/encoding (Encode)
/// import std/net/kafka (Message)
///
/// type Order = { id: i64, customer: String } deriving (Encode)
///
/// fn placed(order: Order) -> Message {
///   kafka.json("orders", order).with_key(order.customer)
/// }
/// ```
fn json[T: Encode](topic: String, value: T) -> Message

/// A message with bytes, such as those of Protocol Buffers.
fn bytes(topic: String, value: Array[u8]) -> Message

/// A message that removes `key` from a topic that keeps only the last message of each key.
///
/// Also known as `tombstone`, `delete`.
fn removal(topic: String, key: local String) -> Message
```

### Reading as a group, whose members share the work

```ml
/// Where Kafka keeps a message: its topic, one of the partitions of the topic, and its number there.
/// It is no name for a message in a database: a cluster that was made anew counts from 0 again.
pub type KafkaPlace = {
  topic: String,
  partition: i32,
  offset: i64,
} deriving (Eq, Ord, Debug)
// Traits: Eq, Ord, Display, Debug

/// A message that came.
pub type Received = {
  place: KafkaPlace,
  /// When it was sent, or kept, as the topic is set.
  time: Time,
  key: Option[Array[u8]],
  value: Option[Array[u8]],
  headers: Array[KafkaHeader],
} deriving (Eq, Debug)
// Traits: Eq, Debug
```

```ml
/// Runs `each` with every message that the group gives this member, until it is cancelled or fails.
/// The messages of one partition come in order, and those of `parallel` partitions at the same time.
///
/// A message is done when `each` has ended for it. After a crash, or when partitions move, one comes
/// twice, so `each` has to be safe to repeat, as with `on conflict do nothing` in a database.
///
/// If `each` fails because of something that can go away (`is_temporary`), or takes longer than
/// `within`, the message is tried again for `retry_for`. A message that is wrong goes to the topic
/// `set_aside` with the reason in its headers, but at most ten in a row. Without `set_aside`, `consume`
/// ends with the failure of `each`, and the message is read again after the next start.
///
/// ```ml
/// import std/async (Async)
/// import std/database (Database, DatabaseError, sql)
/// import std/encoding (Decode, DecodeError)
/// import std/net/kafka (Kafka, KafkaError)
///
/// type Order = { id: i64, sum: i64 } deriving (Decode)
///
/// fn bill_all() -> Unit does Kafka, Async, Database, Fail[KafkaError], Fail[DecodeError], Fail[DatabaseError] {
///   with received = kafka.consume("billing", ["orders"], set_aside: Some("billing-failed"))?
///   let order: Order = received.decode()?
///   database.execute(
///     sql"insert into bills (id, sum) values (${order.id}, ${order.sum}) on conflict do nothing",
///   )?
/// }
/// ```
///
/// Also known as `subscribe`, `consumer`, `worker`.
fn consume[X: Display + CanRetry, Y: Display + CanRetry, Z: Display + CanRetry, E](
  group: String,
  topics: Array[String],
  start: KafkaStart = Oldest,
  parallel: usize = 10,
  within: Duration = duration"1m",
  retry_for: Duration = duration"15m",
  set_aside: Option[String] = None,
  each: kept fn(Received) -> Unit does (Async, Fail[X], Fail[Y], Fail[Z], E),
) -> Unit does Kafka, Async, Fail[KafkaError], Fail[X], Fail[Y], Fail[Z], E

/// Runs `each` with one batch of messages after the other: up to `most` of all partitions, with up to
/// 16 MiB, or what came within `wait` after the first one. They are all done when `each` has ended.
///
/// What fails is tried again and set aside as by `consume`. A batch in which something is wrong is
/// halved until the messages are alone that are wrong.
///
/// ```ml
/// import std/async (Async)
/// import std/crypto
/// import std/encoding/hex
/// import std/encoding (DecodeError)
/// import std/net/kafka (Kafka, KafkaError)
/// import std/system/files (FileError, Files)
/// import std/time (duration)
///
/// fn archive() -> Unit does Kafka, Async, Files, Fail[KafkaError], Fail[FileError], Fail[DecodeError] {
///   with batch = kafka.consume_batches("archive", ["orders"], most: 10000, wait: duration"1m")?
///   let lines = batch.map(fn(received) String.from_bytes(received.content()?).unwrap_or("?"))?
///   let text = lines.join("\n")
///   // The name is made of what is in the file, so a batch that comes twice is one file.
///   files.write_text("orders/${hex.encode(crypto.digest(Sha256, text.to_bytes()))}.jsonl", text)?
/// }
/// ```
///
/// Also known as `bulk`.
fn consume_batches[X: Display + CanRetry, Y: Display + CanRetry, Z: Display + CanRetry, E](
  group: String,
  topics: Array[String],
  most: usize,
  wait: Duration = duration"1s",
  start: KafkaStart = Oldest,
  within: Duration = duration"1m",
  retry_for: Duration = duration"15m",
  set_aside: Option[String] = None,
  each: fn(Array[Received]) -> Unit does (Async, Fail[X], Fail[Y], Fail[Z], E),
) -> Unit does Kafka, Async, Fail[KafkaError], Fail[X], Fail[Y], Fail[Z], E
```

### Reading everything that a topic keeps

```ml
/// Every message of a topic that is kept when the first one is asked for. Every program that reads
/// gets all of them, and nothing is noted.
///
/// ```ml
/// import std/net/kafka (Kafka, KafkaError)
/// import std/time (Clock, duration)
///
/// fn last_day() -> i64 does Kafka, Clock, Fail[KafkaError] {
///   let mut count = 0
///   let start = Clock.now().minus(duration"24h")
///   for _ in kafka.read("orders", from: Since(start))? { count += 1 }
///   count
/// }
/// ```
fn read[E](
  topic: String,
  from: KafkaStart = Oldest,
) -> Stream[Received, (Kafka, Fail[KafkaError], E)]

/// Every message of a topic that is kept, `CaughtUp`, and then each new one, without an end. For a
/// table in memory from a topic that keeps the last message of each key.
///
/// ```ml
/// import std/net/kafka (Kafka, KafkaError, Received)
///
/// fn keep_prices(change: fn(Received) -> Unit, ready: fn() -> Unit) -> Unit does Kafka, Fail[KafkaError] {
///   for step in kafka.follow("prices")? {
///     match step {
///       Came(received) => change(received)
///       CaughtUp => ready()
///     }
///   }
/// }
/// ```
///
/// Also known as `tail`, `subscribe`.
fn follow[E](
  topic: String,
  from: KafkaStart = Oldest,
) -> Stream[Followed, (Kafka, Fail[KafkaError], E)]
```

### Seeing what happens, and what goes wrong

```ml
/// Why Kafka did not do what was asked.
pub type KafkaError =
  /// No server could be reached, or it refused the login, with the reason.
  | NotConnected(String)

  /// A time limit ran out. The text says whether a message may have been kept.
  | TimedOut(String)

  /// There is no topic with this name.
  | NoTopic(String)

  /// The topic takes no message of this size.
  | TooLarge { topic: String, bytes: usize }

  /// A message that the servers keep cannot be read, nor any later one of its partition.
  | Damaged { place: KafkaPlace, problem: String }

  /// The server refused for another reason, with the name that Kafka gives it, such as
  /// `TOPIC_AUTHORIZATION_FAILED`. The name is empty if the client refused already.
  | Rejected { code: String, message: String }
  deriving (Eq, Debug)
// Traits: Eq, Display, Debug, CanRetry
```

```ml
/// Counts in `Metrics` what `body` does with Kafka: how many messages are not done, how long each
/// took, how many were tried again, set aside, and sent. All names begin with `kafka_`.
fn measured[T, E](
  body: fn() -> T does (Kafka, E),
) -> T does Kafka, Async, Metrics, Clock, E

/// What is wrong now, in words: servers that are away, messages that are tried again and again. Empty:
/// all is well. It is for alarms, and not for deciding whether to start the program again, which
/// brings no server back.
///
/// ```ml
/// import std/net/http (Response)
/// import std/net/kafka (Kafka)
///
/// fn state() -> Response does Kafka {
///   let problems = kafka.problems()
///   http.json(problems, status: if problems.is_empty() { 200 } else { 503 })
/// }
/// ```
///
/// Also known as `health`, `healthy`, `status`.
fn problems() -> Array[String] does Kafka
```

### Tests

```ml
/// Runs `body` with topics that are only in memory, in which `given` are the first messages. Gives
/// its result and what it sent. `consume` and `follow` end when nothing is left to do. In
/// `async.simulated`, no time passes for tries and limits.
///
/// Topics have three partitions, as on real servers messages without the same key are in no order.
/// With `twice`, every message comes a second time after it is done, as after a crash.
///
/// What `client` writes into the log about messages is there too, such as why one is set aside: `log.collected` gives
/// it to a test, and `log.ignored` is for one that is not about it.
///
/// ```ml
/// import std/async
/// import std/net/kafka (Received)
/// import std/observe/log
///
/// let shout = fn(received: Received) {
///   let text = String.from_bytes(received.content()?).unwrap_or("")
///   kafka.send(kafka.text("loud", text.to_upper()))?
/// }
/// let (_, sent) = async.simulated {
///   with log.ignored
///   with kafka.collected(given: [kafka.text("quiet", "hello")])
///   kafka.consume("shouting", ["quiet"], each: shout)?
/// }?
/// assert(sent == [kafka.text("loud", "HELLO")])
/// ```
fn collected[T, E](
  given: Array[Message] = [],
  twice: Bool = false,
  body: fn() -> T does (Kafka, E),
) -> (T, Array[Message]) does Async, Clock, Log, E
```

### The effect, and what the functions take

- `KafkaMember`, an opaque type. For a handler of `Kafka`: a member of a group.
- `KafkaReader`, an opaque type. For a handler of `Kafka`: someone who reads a topic without a group.

```ml
/// What `follow` gives.
pub type Followed =
  | Came(Received)
  /// Everything came that was there when it began. It comes once.
  | CaughtUp
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// Topics of messages: call `kafka.send(message)` and the others. Its operations are for a handler, and can
/// change.
pub effect Kafka {
  /// Sends messages in their order, and waits until every one is kept.
  fn keep(messages: Array[Message]) -> Unit does Fail[KafkaError]
  fn join(membership: KafkaMembership) -> KafkaMember does Fail[KafkaError]

  /// Waits for a message of a partition of which none is in work, and says how often it was tried
  /// before. `None` says that no more will come, which servers never say, but tests do.
  fn next(member: KafkaMember) -> Option[(Received, usize)] does Fail[KafkaError]

  /// Waits for up to `most` messages of all partitions, or what comes within `wait` after the first.
  fn next_batch(
    member: KafkaMember,
    most: usize,
    wait: Duration,
  ) -> Option[(Array[Received], usize)] does Fail[KafkaError]

  /// Says that a message is done, with those before it in the same partition that came with it, which
  /// are `count` together. Gives back for how long they were in work.
  fn done(member: KafkaMember, place: KafkaPlace, count: usize, is_handled: Bool) -> Duration

  /// Ends the work on messages that are not done. They come again after `wait`, before every other
  /// one of their partitions.
  fn again(member: KafkaMember, messages: Array[Received], wait: Duration) -> Unit

  /// How long ago the first try of a message began, or `None` if its partition belongs to somebody
  /// else by now.
  fn age(member: KafkaMember, place: KafkaPlace) -> Option[Duration]

  /// Ends the membership, and waits until the servers know what is done.
  fn leave(member: KafkaMember) -> Unit

  /// Begins to read a topic without a group. With `is_endless`, new messages come after the old ones.
  fn open_reader(
    topic: String,
    from: KafkaStart,
    is_endless: Bool,
  ) -> KafkaReader does Fail[KafkaError]

  fn next_read(reader: KafkaReader) -> Option[Followed] does Fail[KafkaError]
  fn close_reader(reader: KafkaReader) -> Unit

  /// Says something that is for the log. The same `about` is said once a minute at most.
  fn say(about: String, entry: LogEntry) -> Unit

  fn trouble() -> Array[String]

  /// How many messages of each partition are not done: the group, the topic, the partition, and the
  /// number.
  fn lag() -> Array[(String, String, i32, i64)]

  /// How often the partitions of each member changed, with its group.
  fn changes() -> Array[(String, i64)]
}

/// For a handler of `Kafka`: what a member of a group wants to read, and how it works.
pub type KafkaMembership = {
  group: String,
  topics: Array[String],
  start: KafkaStart,
  /// How long the work on a message may take, after which somebody should hear of it.
  within: Duration,
  /// Another topic that has to be there.
  set_aside: Option[String],
}

/// Where a group begins that the servers do not know, and where `read` and `follow` begin.
pub type KafkaStart =
  /// With the first messages that are still kept.
  | Oldest
  /// With those that are sent from now on.
  | Newest
  /// With the first message of each partition that has this time or a later one.
  | Since(Time)
  deriving (Eq, Debug)
// Traits: Eq, Debug
```

### Functions of `Message`

```ml
/// The message with a key.
fn with_key(message: Message, key: local String) -> Message

/// The message with one more header.
fn with_header(message: Message, name: String, value: local String) -> Message
```

### Functions of `Received`

```ml
/// Reads the value as JSON, with or without the number of a schema in front. A message that removes
/// its key has no value, and fails.
fn decode[T: Decode](received: local Received) -> T does Fail[DecodeError]

/// The value without what programs with a schema registry put in front of it: a zero and the number
/// of the schema, and for Protocol Buffers which message of the schema it is. For Avro, take `value` and leave out
/// five bytes, because its data can look like the numbers of Protocol Buffers. Take `value` as well for bytes of a form of
/// your own, which can begin with a zero, such as a number of eight bytes.
///
/// Also known as `value`, `payload`.
fn content(received: local Received) -> Array[u8] does Fail[DecodeError]

/// The CloudEvent in the message as the text of one JSON object, whichever of the two forms it came
/// in: all in the value, or with its attributes in headers.
///
/// ```ml
/// import std/encoding (Decode, DecodeError)
/// import std/encoding/json
/// import std/net/kafka (Received)
///
/// type AppEvent =
///   | Created as "app.created" { source: String, data: Map[String, String] }
///   | Removed as "app.removed" { source: String }
///   deriving (Decode(tag: "type", unknown: Ignored))
///
/// fn event(received: Received) -> AppEvent does Fail[DecodeError] {
///   json.decode(received.cloud_event()?)?
/// }
/// ```
fn cloud_event(received: local Received) -> String does Fail[DecodeError]

/// The key, if it is a text.
fn key_text(received: local Received) -> Option[String]

/// The last header with this name, if it is a text.
fn header(received: local Received, name: local String) -> Option[String]

/// A message for another topic with the same key, value, and headers.
fn forward(received: Received, topic: String) -> Message
```

## `std/net/remote`
An API that is an effect: one program performs it, and another one answers it, over HTTP with JSON.

Both have the package that declares the effect. Every operation says that a call can fail, and beside the effect
stands where a service answers:

```ml
import std/net/remote (Api, CallProblem)

pub effect Notes {
  fn add(text: String) -> u32 does Fail[CallProblem]
}

/// Another version when older callers cannot use the effect any more.
pub let api: Api = remote.api("/api/notes", version: "1")
```

If this is the file `notes.ast`, `asterion api write` writes two functions into `notes_remote.ast` beside it, which
everybody can read. This module is what they are made of:

```ml
import std/net/http (Http, Request, Response)
import std/net/remote (Api, CallProblem)

effect Notes { fn add(text: String) -> u32 does Fail[CallProblem] }

fn api() -> Api { remote.api("/api/notes", version: "1") }

/// `Notes`, answered by the service at `address`: `with notes_api.at("https://notes.example.com")` in a `main`.
fn at[T, E](address: String, body: fn() -> T does (Notes, E)) -> T does Http, E {
  let service = remote.service(api(), address)
  handle body() {
    Notes.add(text) => service.call("add").argument("text", text).send()?
  }
}

/// The answer to a request that calls `Notes`: `Route.all(notes_api.answer)` in a service.
fn answer(request: Request) -> Response does Notes {
  with call = remote.answer(api(), request)
  match call.operation() {
    "add" => call.reply(Notes.add(call.argument("text")?))
    _ => call.unknown()
  }
}
```

### The API

- `Api`, an opaque type. Where a service answers the calls of an API, and what both programs have to know of it. It stands beside the effect: `let api: Api = remote.api("/api/notes", version: "1", reads: ["list"])`. Traits: `Eq`, `Debug`.

```ml
/// Why a call gave no result that the caller can use. The failures that an operation declares are
/// not here: they are part of its result.
pub type CallProblem =
  /// No answer came, as when the service is not running. `repeatable` says whether making the call again is safe:
  /// the service did not get it, or the operation only reads.
  | Unreachable { address: String, reason: String, repeatable: Bool }

  /// The caller and the service were built with different versions of the API.
  | OtherVersion { caller: String, service: String }

  /// The operation is only for people who are signed in, and nobody is.
  | SignedOut

  /// The service does not let this caller make the call. The text is the reason that it gave.
  | Denied(String)

  /// The functions that check opaque types refused values of the arguments. The `path` of each begins
  /// with the name of the parameter, such as `["input", "title"]`, and `problem` is the text of the
  /// error of the function, so a page can show it beside the field.
  | Invalid(Array[Mistake])

  /// The service did not accept the call for another reason, or failed while it answered it.
  | Refused { status: u16, message: String }

  /// The answer is not the result that the operation gives.
  | Unreadable(String)
  deriving (Eq, Debug)
// Traits: Eq, Display, Debug, CanRetry

/// A value with the version of the service when it was made: the number of changes that the
/// service had made then, so that each change has the version one higher than the one before. A
/// page that loads a value and listens to its changes puts them together with `std/web/page`, because the
/// answer and the changes come on two connections.
pub type Versioned[T] = {
  version: u64,
  value: T,
} deriving (Eq, Debug, Codec(unknown: Ignored))
// Traits: Eq, Debug, Encode, Decode
```

```ml
/// An API whose calls have paths below `path`, such as `/api/notes`.
///
/// - `version` is a text that changes when the effect changes in a way that older callers cannot use:
///   `asterion api write` says when.
/// - `reads` are the operations that only read. They are sent with `GET`, so that anybody can send them
///   again, and no other operation is ever answered to a link.
/// - `most_bytes` is how large the arguments of a call may be together.
fn api(
  path: String,
  version: String,
  reads: Array[String] = [],
  most_bytes: usize = 1048576,
) -> Api
```

### Values over time

- `Feed[T]`, an opaque type. What an operation gives that has many values over time, as `fn changes() -> Feed[Change] does Fail[CallProblem]`. The service makes one with `Feed.new(channel.stream())`, and the caller goes through its values with `for change in Notes.changes()?.values()? { .. }`. Also known as `Subscription`, `EventSource`. Traits: `Debug`.

### The side that calls

- `CalledService`, an opaque type. A service that answers the calls of an API.
- `OutgoingCall`, an opaque type. A call before it is sent.
- `here: String`, a value. The address of the service that a page came from: `with notes_api.at(remote.here)`.

```ml
/// The service at `address`, such as `https://notes.example.com`, which answers the calls of `api`.
fn service(api: Api, address: String) -> CalledService
```

### The side that answers

- `IncomingCall`, an opaque type. A call that came to the service and may run.

```ml
/// `request` as if it came from a page of this service, if it comes from one of `origins`, such as
/// `https://app.example.com`: `notes_api.answer(remote.allowing(request, origins: [app]))`. Without it, a page of another
/// site can call only what reads.
///
/// Also known as `cors`, `csrf`, `trusted`.
fn allowing(request: Request, origins: Array[String]) -> Request

/// The answer to `request`, if it is a call of `api` that the service may take: `body` runs the operation of the call and
/// gives its answer with `reply`. Every other request is refused before `body` runs, with a reason in
/// `{"problem": ".."}`: one that is no call of `api`, comes from a caller with another version or from a page of another
/// site, or has more bytes than `api` allows.
fn answer[E](
  api: Api,
  request: Request,
  body: fn(IncomingCall) -> Response does (Fail[CallProblem], E),
) -> Response does E
```

### Functions of `Api`

```ml
/// What the path of every call begins with, without a `/` at its end.
fn path(api: Api) -> String

fn version(api: Api) -> String
```

### Functions of `CallProblem`

```ml
/// What the log of a service should have of the problem: with the address of the other service, which the text for a
/// person leaves out, as in `http.refusal(503, "try again in a moment").with_cause(problem.cause())`.
fn cause(problem: CallProblem) -> String
```

### Functions of `Feed`

```ml
/// The feed of the values of a stream, for the handler of an operation that gives a `Feed`. When the
/// caller goes away, the stream is closed: that of a channel closes the channel, so a task that
/// sends to it gets `Closed`, and a subscription of a `Publisher` ends.
fn new[T](values: Stream[T, Async]) -> Feed[T]

/// The values as a stream, which waits for each. Those of another service come once: a second loop after the end of the
/// first one is a panic. Whoever reads by hand goes on with the stream that `next` gives beside each value. Reading fails
/// with `Unreachable` when the connection breaks, and with `Unreadable` for a value that the API does not know. When the
/// loop ends, the service sees the caller go away.
fn values[T, E](feed: Feed[T]) -> Stream[T, (Http, Async, Fail[CallProblem], E)]
```

### Functions of `CalledService`

```ml
/// A call of `operation`. Its arguments follow with `argument`, and `send` sends it.
fn call(service: CalledService, operation: String) -> OutgoingCall
```

### Functions of `OutgoingCall`

```ml
/// The call with one more argument.
fn argument[T: Encode](call: OutgoingCall, name: String, value: T) -> OutgoingCall

/// Sends the call, and gives the result of the operation. The whole answer has 30 seconds and 16 MiB.
fn send[T: Decode](call: OutgoingCall) -> T does Http, Fail[CallProblem]

/// Sends a call of an operation whose result is a `Result`: what the service says is `Ok` or `Err`, and a call that did
/// not work is the failure of this function.
fn send_result[T: Decode, X: Decode](
  call: OutgoingCall,
) -> Result[T, X] does Http, Fail[CallProblem]

/// Sends a call of an operation that gives a `Feed`, whose values are read as they come. The service has 30 seconds to
/// begin, and then has to be heard of every 30 seconds.
fn send_feed[T: Decode](call: OutgoingCall) -> Feed[T] does Http, Fail[CallProblem]
```

### Functions of `IncomingCall`

```ml
/// The name of the operation.
fn operation(call: IncomingCall) -> String

/// The argument `name`. One that is missing is `None` for an `Option`.
fn argument[T: Decode](call: IncomingCall, name: String) -> T does Fail[CallProblem]

/// The answer with the result of the operation, or that the service cannot give one now.
fn reply[T: Encode](_call: IncomingCall, result: Result[T, CallProblem]) -> Response

/// The answer with the result of an operation whose result is a `Result`.
fn reply_result[T: Encode, X: Encode](
  _call: IncomingCall,
  result: Result[Result[T, X], CallProblem],
) -> Response

/// Sends the values of the feed as they come, until it ends or the caller goes away.
fn reply_feed[T: Encode](
  call: IncomingCall,
  result: Result[Feed[T], CallProblem],
) -> Response does Http, HttpStream, Async

/// The answer to a call of an operation that the service does not have.
fn unknown(call: IncomingCall) -> Response
```

## `std/net/tcp`
Connections to other programs (TCP), also with TLS: for a protocol that the library does not have.

```ml
import std/net/tcp (Connection, Tcp, TcpError)
import std/observe/log

fn echo(connection: Connection) -> Unit does Tcp, Fail[TcpError] {
  while let Some(line) = connection.read_line()? { connection.write_text("${line}\n")? }
}

fn main() {
  with log.to_standard_error
  with address = tcp.served(echo)?
  with connection = tcp.connect(address)?
  connection.write_text("hello\n")?
  assert(connection.read_line()? == Some("hello"))
}
```

Works only in native programs.

- `Listener`, an opaque type. What takes connections at an address.
- `Connection`, an opaque type. A connection to another program. Several tasks can share it: one reads, and others write. Also known as `Socket`, `Stream`.
- `TcpOpen`, an opaque type. For a handler of `Tcp`: what the system knows of a connection.

```ml
/// Why something with a connection did not work.
pub type TcpError = { address: String, problem: TcpProblem } deriving (Eq, Debug)
// Traits: Eq, Display, Debug, CanRetry

/// What went wrong, in a `TcpError`.
pub type TcpProblem =
  /// The address cannot be read, or its name was not found.
  | BadAddress

  /// The port is used by another program.
  | InUse

  /// Nobody listens at the address.
  | Refused

  /// The program may not use this address or the network.
  | NotAllowed

  /// The connection was not made in time.
  | TimedOut

  /// The connection was lost.
  | Closed

  /// A line has more bytes than it may have.
  | TooLong

  /// A line is not UTF-8.
  | NotText

  /// Another problem, with the message of the system.
  | Other(String)
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// Connections: call `tcp.connect` and the others. Its operations are for a handler, and can change.
///
/// Also known as `Net`, `Socket`.
pub effect Tcp {
  /// Starts to take connections at `address`. Port 0 lets the system choose. `notices` is where it says that the
  /// system gives it no more of them.
  fn listen(address: String, notices: Option[Notices]) -> Listener does Fail[TcpError]

  /// Waits for the next connection.
  fn accept_next(listener: local Listener) -> TcpOpen does Fail[TcpError]

  /// Opens a connection, for at most `millis`.
  fn open_plain(address: String, millis: u64) -> TcpOpen does Fail[TcpError]

  /// The same with TLS: the certificate of the server has to be for the host in the address.
  fn open_tls(address: String, millis: u64) -> TcpOpen does Fail[TcpError]

  /// The next bytes, at most `count`, and none if the other side has ended.
  fn read_some(open: local TcpOpen, count: usize) -> Array[u8] does Fail[TcpError]

  /// Writes all bytes, and returns when the system has taken them.
  fn write_all(open: local TcpOpen, bytes: Array[u8]) -> Unit does Fail[TcpError]
  fn close_open(open: TcpOpen) -> Unit
  fn stop(listener: Listener) -> Unit
}
```

```ml
/// Listens at `address`, such as `0.0.0.0:7000`, and runs `handler` for each connection in a task of its
/// own, at most `most` at once. A connection that fails ends only itself: the reason goes to the log, unless
/// the other side went away. So does that the server `listens`. A panic ends the program, as everywhere but in a web server. While the
/// program has as many files open as the system allows, new connections wait. Panics if `most` is zero.
fn serve[X: Display, E](
  address: String,
  most: usize = 10000,
  handler: kept fn(Connection) -> Unit does (Tcp, Async, Fail[TcpError], Fail[X], E),
) -> Unit does Tcp, Async, Log, Fail[TcpError], E

/// For a test: runs `body` with the address of a server on this machine that treats its connections with
/// `handler`, and stops it then.
fn served[T, X: Display, E](
  handler: kept fn(Connection) -> Unit does (Tcp, Async, Fail[TcpError], Fail[X], E),
  body: fn(String) -> T does (Tcp, Async, E),
) -> T does Tcp, Async, Log, Fail[TcpError], E

/// For a test without a network: runs `body`, in which every connection that it opens is treated by `handler`, whatever its
/// address. `peer` is that address on both sides. A `handler` that fails closes its connection, and one that still runs
/// when `body` ends is cancelled, as by `served`.
///
/// ```ml
/// import std/async
/// import std/net/tcp (Tcp, TcpError)
///
/// fn ask(address: String) -> Option[String] does Tcp, Fail[TcpError] {
///   with connection = tcp.connect(address)?
///   connection.write_text("ping\n")?
///   connection.read_line()?
/// }
///
/// let answer = async.simulated {
///   with tcp.answered(fn(connection) {
///     while let Some(line) = connection.read_line()? { connection.write_text("${line} pong\n")? }
///   })
///   ask("cache.example.com:7000")
/// }
/// assert(answer == Ok(Some("ping pong")))
/// ```
///
/// Also known as `mock`, `fake`.
fn answered[T, X: Display, E](
  handler: kept fn(Connection) -> Unit does (Tcp, Async, Fail[TcpError], Fail[X], E),
  body: fn() -> T does (Tcp, Async, E),
) -> T does Async, E

/// Connects to `address`, such as `db.example.com:5432`, runs `body` with the connection, and closes it
/// however `body` ends. With `tls`, the certificate of the server has to be for the host in the address and
/// lead to a root certificate of the system, or of the file that `SSL_CERT_FILE` names.
///
/// Also known as `connected`, `dial`.
fn connect[T, E](
  address: String,
  tls: Bool = false,
  within: Duration = duration"30s",
  body: fn(Connection) -> T does (Tcp, E),
) -> T does Tcp, Fail[TcpError], E

/// `connect` for a connection that outlives a block, such as one of a pool. `close` ends it.
fn open(
  address: String,
  tls: Bool = false,
  within: Duration = duration"30s",
) -> Connection does Tcp, Fail[TcpError]

/// Closes a connection of `open`. Reading and writing fail from then on.
fn close(connection: Connection) -> Unit does Tcp

/// The next bytes, at least one and at most `most_bytes`, or none if the other side has ended. An `async.timeout`
/// around it loses nothing: what came is there for the next one. Panics if `most_bytes` is zero.
///
/// Also known as `receive`, `recv`.
fn read(
  connection: Connection,
  most_bytes: usize = 65536,
) -> Array[u8] does Tcp, Fail[TcpError]

/// The next line without its end, which is `\n` or `\r\n`, or `None` if the other side has ended. A line of
/// more than `most_bytes` fails with `TooLong`, so that nobody can fill the memory. An `async.timeout` around it loses
/// nothing: the beginning of a line that came is there for the next one.
fn read_line(
  connection: Connection,
  most_bytes: usize = 65536,
) -> Option[String] does Tcp, Fail[TcpError]

/// Writes all bytes, and returns when the system has taken them. If the task is cancelled meanwhile, as by
/// `async.timeout`, a part of them can be on its way, so nothing that follows makes sense to the other side: close it.
///
/// Also known as `send`.
fn write(connection: Connection, bytes: Array[u8]) -> Unit does Tcp, Fail[TcpError]

/// Writes a text in UTF-8.
fn write_text(connection: Connection, text: String) -> Unit does Tcp, Fail[TcpError]

/// The address and the port of the other side.
///
/// Also known as `remote_address`.
fn peer(connection: Connection) -> String

/// The address of a listener with the port that the system chose.
fn address(listener: local Listener) -> String
```

## `std/net/urls`
URLs: read, put together, and written with everything escaped that has to be.

```ml
import std/net/urls (Url)

fn main() {
  let page = Url.parse("https://shop.example.com/books/?page=2")?
  assert(page.host() == "shop.example.com")
  assert("${page.join("../news")?}" == "https://shop.example.com/news")
  assert("${page.below(["a/b"])?}" == "https://shop.example.com/books/a%2Fb?page=2")
  assert("/books/${urls.encode("tea & cake")}" == "/books/tea%20%26%20cake")
}
```

- `Url`, an opaque type. The address of something on a server. Its text is `"${url}"`. It is read as browsers read it, so `url.host()` is the server that they go to, and two texts for the same address are equal. Traits: `Eq`, `Display`, `Debug`, `Encode`, `Decode`, `Shaped`.

```ml
/// Why a text is not a URL, or cannot be put into one.
pub type UrlError =
  /// It does not start with a scheme and `://`, as in `https://`.
  | NoScheme

  /// It names no server, or a file.
  | NoHost

  /// What it names is no server: a name has a character that no name has, or an address is wrong. A
  /// name with letters outside of English has to be in its form for the network, as `xn--bcher-kva.de`.
  | BadHost

  /// Its port is not a number from 0 to 65535.
  | BadPort

  /// It has a user or a password before the server. Logs and messages would show them.
  | HasPassword

  /// It has a space, or a character that changes a line.
  | BadCharacter

  /// A step of a path is empty, `.`, or `..`, and would lead to another place.
  | BadStep
  deriving (Eq, Debug)
// Traits: Eq, Display, Debug, CanRetry
```

```ml
/// Reads a whole URL.
fn parse(text: String) -> Url does Fail[UrlError]

/// The URL that a link `to` on the page `url` leads to: a whole URL, a path that starts with `/`, a path
/// next to that of the page, or only `?` and a query or `#` and a fragment.
///
/// Also known as `resolve`, `relative`.
fn join(url: local Url, to: String) -> Url does Fail[UrlError]

/// `http`, `https`, or another scheme, in small letters.
fn scheme(url: local Url) -> String

/// The name of the server, or its address, such as `10.0.0.1` or `[::1]`. A name is in small letters, except in a URL
/// with a scheme that browsers do not know.
///
/// Also known as `hostname`, `domain`.
fn host(url: local Url) -> String

/// The port, if it is another one than the usual one of the scheme.
fn port(url: local Url) -> Option[u16]

/// The scheme, the server, and the port, as in `https://shop.example.com:8080`. Two pages with the same
/// origin trust each other.
fn origin(url: local Url) -> String

/// The texts between the `/` of the path, without `%` codes. `/a/b%20c/` has `["a", "b c", ""]`, and `/`
/// has `[""]`.
///
/// Also known as `segments`.
fn path(url: local Url) -> Array[String]

/// The names and values of the query, without `%` codes. `"${url}"` keeps the query as it came.
///
/// Also known as `params`, `search`.
fn query(url: local Url) -> Array[(String, String)]

/// What comes after `#`, without `%` codes. It is never sent to the server.
///
/// Also known as `hash`, `anchor`.
fn fragment(url: local Url) -> Option[String]

/// The URL with more steps at the end of its path. Each is one step, whatever is in it, so a text from
/// outside cannot lead elsewhere.
///
/// Also known as `push`, `append`.
fn below(url: Url, steps: Array[String]) -> Url does Fail[UrlError]

/// The URL with this query in place of the one it has. `urls.pairs` makes one of a record.
fn with_query(url: local Url, query: Array[(String, String)]) -> Url

/// A text as one step of a path or as one value of a query: everything but letters of English, digits,
/// `-`, `_`, `.`, and `~` becomes `%` codes. The texts `.` and `..` stay, and lead elsewhere in a path;
/// `below` and a `Client` of `std/net/http` refuse them.
///
/// Also known as `escape`, `quote`, `percent_encode`, `encodeURIComponent`.
fn encode(text: local String) -> String

/// The text that `%` codes stand for. Bytes that are no UTF-8 become `U+FFFD`.
///
/// Also known as `unescape`, `unquote`, `percent_decode`, `decodeURIComponent`.
fn decode(text: local String) -> String

/// A query without its `?`, as in `q=tea%20%26%20cake&page=2`. Forms of a page are written the same way.
///
/// Also known as `urlencode`, `stringify`.
fn encode_query(pairs: Array[(String, String)]) -> String

/// The names and values of a query without its `?`, or of a form. A `+` is a space, and a name without a
/// `=` has an empty value.
fn decode_query(text: String) -> Array[(String, String)]

/// The fields of a record as a query: `None` is left out, and an array is its name several times. Panics for a
/// value that is no record and no map, and for one with a record in a field, which has no text.
fn pairs[T: Encode](value: T) -> Array[(String, String)]

/// The text of a URL for a message or a log, with `***` in place of a name and a password before the server. It may be
/// wrong in other ways, because a message is about one that nobody could read. A password with a `/`, a `?`, or a `#`
/// that is not written as a `%` code ends the server too early, as in `http://ada:a/b@example.com`, and is left out too.
/// A line end, or another sign that changes a terminal, is a space, so that a message stays in its line.
fn without_password(text: String) -> String
```

## `std/observe/inspect`
Looking into a program while it runs: what every task does, where the time of the processor goes,
and which objects fill the memory.

```ml
import std/observe/inspect (Inspect)

fn main() -> Unit does Inspect, Console {
  let usage = Inspect.usage()
  print_line("${usage.tasks} task, and ${usage.memory / 1048576} MiB of memory")
  print(Inspect.tasks())
}
```

What it gives shows the insides of a program: its functions, its files, and how much it has to do.
The library has no route for it. A service that answers with it listens for that at an address of
its own that only this machine can reach, such as `127.0.0.1:6060`, or asks for a key. A program
that hangs says what its tasks do without any of this, when it gets the signal `SIGQUIT`.

Works only in native programs.

```ml
/// Looking into the program itself. Only a native program can.
pub effect Inspect {
  /// Every task with what it waits for, for how long, and its calls, as text for a person. Tasks
  /// that do the same at the same place are written once.
  fn tasks() -> String

  /// Waits for `time`, and gives a profile of what the program used the processor for meanwhile. It
  /// is a file in the format of pprof.
  fn cpu_profile(time: Duration) -> Array[u8] does Fail[InspectError]

  /// A profile of the objects that live, by their types and by the code that made them, as a file
  /// in the format of pprof. It is made from samples, so the numbers are estimates.
  fn memory_profile() -> Array[u8]

  /// How much of the machine the program uses now.
  fn usage() -> Usage
}

/// Why there is no profile of the processor.
pub type InspectError =
  /// Another one is being made. There can only be one at a time.
  | Busy
  /// The system does not give the timers for it.
  | NoTimer
  deriving (Eq, Debug)
// Traits: Eq, Display, Debug, CanRetry

/// How much of the machine a program uses.
pub type Usage = {
  /// The memory that the program has from the system, in bytes.
  memory: u64,

  /// The tasks that have not ended.
  tasks: usize,

  /// The threads that run tasks, and those of them that run one now.
  threads: usize,
  busy: usize,

  /// Everything that counts for the limit of open files of the system, and the part of it that are
  /// connections of the network, also those that wait for others.
  files: usize,
  connections: usize,

  /// The databases that the program is connected to, except those in memory.
  databases: Array[DatabaseUsage],
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// How much of the connections to a database a program uses.
pub type DatabaseUsage = {
  /// The host, the port, and the name of the database, such as `localhost:5432/shop`, or
  /// the path of the file of SQLite.
  address: String,
  /// The connections that are open, and those of them that are used now.
  connections: usize,
  busy: usize,
  /// The tasks that wait for a connection.
  waiting: usize,
  /// How many connections can be open.
  most: usize,
} deriving (Eq, Debug)
// Traits: Eq, Debug
```

```ml
/// Sets gauges whose names start with `asterion_` to the numbers of now. Called right before
/// `Metrics.text()`, it puts them on the page for Prometheus. What a program has several times open, such as one
/// database, counts together, and a database that is closed is not there any more.
fn measure() -> Unit does Inspect, Metrics
```

## `std/observe/jobs`
Work that a program does again and again beside everything else, such as an export each minute.

```ml
import std/async
import std/observe/jobs
import std/observe/log
import std/time (duration)

fn main() {
  with log.to_standard_error
  let ended = async.timeout(duration"50ms") {
    with jobs.repeated("export", each: duration"10ms")
    print_line("exported")
  }
  assert(ended == None)
}
```

```ml
/// Runs `body` again and again, for as long as the task is not cancelled, with about the time `each` after a run, so that
/// several machines do not all begin at once. For one of them only, there is `locks.alone` of
/// `std/database/redis/locks` inside of it.
///
/// A run that fails is no end: the log gets a warning `a job failed` with the `name` and the text of the failure,
/// and the pause doubles with each one after the other, up to `longest`, so that a service that is away is not asked
/// all the time and does not fill the log. The first run that works again gives the entry `a job works again`. `body`
/// can fail in up to four ways. A panic goes on, as everywhere.
///
/// Also known as `schedule`, `interval`, `cron`, `every`, `periodic`, `ticker`.
fn repeated[W: Display, X: Display, Y: Display, Z: Display, E](
  name: String,
  each: Duration,
  longest: Duration = duration"1m",
  body: fn() -> Unit does (Async, Log, Fail[W], Fail[X], Fail[Y], Fail[Z], E),
) -> Never does Async, Log, E
```

## `std/observe/log`
What a program says about its work: entries with a level, a message, and fields. A person reads
them as text, and a program as JSON.

```ml
import std/observe/log (Field, Log)

fn place(item: String, count: i32) -> Unit does Log {
  log.info("order placed", fields: [Field.new("item", item), Field.new("count", count)])
}

fn main() {
  with log.to_standard_error
  place("tea", 2)
}
```

An entry goes to the standard error and nowhere else: whoever runs the program sends it on, into a
file, to `journald`, or to a collector.

- `Field`, an opaque type. A name and a value that belong to an entry. Also known as `attribute`, `tag`, `kv`. Traits: `Eq`, `Debug`.
- `Notices`, an opaque type. For a handler of an effect such as `HttpServer`: where a server or a client says what is for the log. It comes from threads that must not wait for one, so a task of `http.serve` writes it.

```ml
/// How much an entry matters. A later one matters more.
pub type LogLevel =
  /// Only for somebody who looks for a mistake in the program.
  | Debug
  /// What the program did, as expected.
  | Info
  /// Something is wrong, and the program goes on with its work.
  | Warning
  /// Something could not be done.
  | Error
  deriving (Eq, Ord, Debug)
// Traits: Eq, Ord, Display, Debug, Encode, Decode, Shaped

/// One entry of a log.
///
/// Also known as `Record`, `Event`.
pub type LogEntry = {
  level: LogLevel,
  message: String,
  fields: Array[Field],
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// Writing entries into a log, wherever its handler puts them: call `log.info(text)` and the others. Its
/// operations are for a handler.
///
/// Also known as `Logger`.
pub effect Log {
  /// Writes one entry. `log.info` and the others make it.
  fn write(entry: LogEntry) -> Unit
}

/// How `to_standard_error` writes an entry.
pub type LogStyle =
  /// For a person: `2026-12-18T19:31:52.004000Z INFO order placed order=7 customer="Ada B"`.
  | Readable
  /// For a program: a JSON object with `time`, `level`, `message`, and `fields`.
  | JsonLines
  /// `Readable` if the standard error is a terminal, and `JsonLines` otherwise.
  | ByTerminal
  deriving (Eq, Debug)
// Traits: Eq, Debug
```

```ml
/// The level with this name, in small or capital letters. `warn` is one too.
///
/// Also known as `from_string`.
fn parse(name: local String) -> LogLevel does Fail[String]

/// A field with a name and a value, which can be a whole record. What the `Debug` of the value hides,
/// such as a `Secret`, is hidden in the log too. Nothing looks at the value unless the entry is written.
fn new[T: Debug](name: String, value: T) -> Field

/// The name of a field.
fn name(field: local Field) -> String

/// The value of a field as data.
fn value(field: local Field) -> DebugParts

/// Writes an entry with the level `Debug`.
///
/// Also known as `trace`, `verbose`.
fn debug(message: String, fields: Array[Field] = []) -> Unit does Log

/// Writes an entry with the level `Info`.
fn info(message: String, fields: Array[Field] = []) -> Unit does Log

/// Writes an entry with the level `Warning`.
///
/// Also known as `warn`.
fn warning(message: String, fields: Array[Field] = []) -> Unit does Log

/// Writes an entry with the level `Error`.
fn error(message: String, fields: Array[Field] = []) -> Unit does Log

/// Runs `body`, and puts `fields` in front of those of every entry that it writes, also in tasks
/// that it starts: `with log.fields([Field.new("order", id)])`.
///
/// Also known as `with_fields`, `context`, `bind`.
fn fields[T, E](fields: Array[Field], body: fn() -> T does (Log, E)) -> T does Log, E

/// Runs `body` and writes each of its entries that has at least the level `least` as one line to
/// the standard error. Lines of several tasks do not mix. If two fields of an entry have the same
/// name, the last one counts.
///
/// A mistake that comes thousands of times in a second would hide everything else. So of warnings and
/// errors with the same message, `most` are written in a second, and one more entry says how many were
/// left out. Of the others, only an entry that is the same as the one before it is left out like this.
///
/// If nobody reads the standard error, or its disk is full, lines are lost and the program goes on.
///
/// Also known as `init`, `start`, `stderr`.
fn to_standard_error[T, E](
  least: LogLevel = Info,
  style: LogStyle = ByTerminal,
  most: usize = 100,
  body: fn() -> T does (Log, E),
) -> T does Console, Clock, E

/// Runs `body` and writes none of its entries, for a test that is not about them, and for a program without a
/// log.
///
/// Also known as `disabled`, `noop`, `discard`.
fn ignored[T, E](body: fn() -> T does (Log, E)) -> T does E

/// Runs `body` and gives its result with the entries that it wrote, for a test.
fn collected[T, E](body: fn() -> T does (Log, E)) -> (T, Array[LogEntry]) does E
```

## `std/observe/metrics`
Numbers about a program, for Prometheus: counters, gauges, and histograms, which are kept in memory,
and the text in which it reads them.

```ml
import std/observe/metrics (Counter, Metrics)

let orders = Counter.new("orders_total", "Orders placed.", labels: ["item"])

with metrics.in_memory
orders.count(labels: ["tea"])
orders.count(labels: ["bread"], by: 2.0)
assert(Metrics.text().contains("orders_total{item=\"bread\"} 2.0"))
```

A metric stands at the top level of a module, so that all of it can count. A service answers
`GET /metrics` with `Metrics.text()`. A name ends with its unit, which is one without a prefix, such
as `_seconds` and `_bytes`, and that of a counter with `_total` after it.

Numbers are not sent anywhere: Prometheus asks for them, and so can a collector of OpenTelemetry.

### Functions of `Counter`

```ml
/// A counter. `name` ends with `_total`, `help` says what it counts, and `labels` are the names of its
/// labels, in the order in which `count` gives their values. Panics if a name is not allowed.
fn new(name: String, help: String, labels: Array[String] = []) -> Counter

/// Adds `by` to the number with these values of the labels. Panics if `by` is negative, infinite, or `NaN`, or if
/// there are more or fewer values than labels.
///
/// Also known as `inc`, `increment`, `add`.
fn count(counter: Counter, by: f64 = 1.0, labels: Array[String] = []) -> Unit does Metrics
```

### Functions of `Gauge`

```ml
/// A gauge. `help` says what it measures, and `labels` are the names of its labels, in the order in
/// which `set` gives their values. Panics if a name is not allowed.
fn new(name: String, help: String, labels: Array[String] = []) -> Gauge

/// Sets the number with these values of the labels. Panics if there are more or fewer values than
/// labels.
fn set(gauge: Gauge, number: f64, labels: Array[String] = []) -> Unit does Metrics

/// Adds `amount`, which can be negative, to the number. Panics as `set` does.
///
/// Also known as `inc`, `dec`, `add`.
fn move_by(gauge: Gauge, amount: f64, labels: Array[String] = []) -> Unit does Metrics
```

### Functions of `Histogram`

```ml
/// A histogram, with the upper ends of its ranges, such as `[0.1, 0.5, 1.0]`. One more range has all
/// larger values. The ends of other programs that measure the same are the ones to take, because only
/// then can the numbers be added. Panics if a name is not allowed, or if the ends do not grow.
fn new(name: String, help: String, ends: Array[f64], labels: Array[String] = []) -> Histogram

/// Puts `number` into its range. Panics if there are more or fewer values than labels.
///
/// Also known as `record`.
fn observe(histogram: Histogram, number: f64, labels: Array[String] = []) -> Unit does Metrics
```

### Functions of `Metric`

```ml
/// The name of a metric.
fn name(metric: local Metric) -> String

/// The names of its labels.
fn labels(metric: local Metric) -> Array[String]
```

### More

- `Counter`, an opaque type. A number that only grows, such as the orders since the program started.
- `Gauge`, an opaque type. A number that goes up and down, such as the open connections. Also known as `UpDownCounter`.
- `Histogram`, an opaque type. How often values were in each of several ranges, such as the times of requests, so that Prometheus can say how long the slowest hundredth took. Also known as `Summary`, `Timer`, `Distribution`.
- `Metric`, an opaque type. What is measured, as Prometheus describes it. Traits: `Eq`.

```ml
/// For a handler of `Metrics`: a change of a number.
pub type MetricChange =
  /// The number is this much larger, or smaller if it is negative.
  | Added(f64)

  /// The number is this one now.
  | Set(f64)

  /// A histogram has one value more.
  | Observed(f64)

  /// The metric has these numbers now, each with the values of its labels, and no others. The labels of the change
  /// are empty.
  | Replaced(Array[(Array[String], f64)])
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// The numbers of a program, wherever its handler keeps them.
///
/// Also known as `Registry`, `Meter`.
pub effect Metrics {
  /// Changes the number of `metric` that has these values as its labels. `counter.count()` and the
  /// functions like it call it.
  fn change(metric: Metric, labels: Array[String], change: MetricChange) -> Unit

  /// All numbers so far in the text format of Prometheus, for `GET /metrics`. A number is there from
  /// its first change on, so one that should be there as 0 is counted once with `by: 0.0`.
  fn text() -> String
}
```

```ml
/// Runs `body`, and keeps its numbers in memory as long as it runs. Panics if two metrics that are not
/// the same have one name.
///
/// Each metric has a number for at most `most` different values of its labels. All others are counted
/// together, with the one label `otel_metric_overflow="true"`, as OpenTelemetry does it. So labels that
/// come from outside, such as a path, cannot fill the memory; they are a mistake all the same.
///
/// Also known as `registry`.
fn in_memory[T, E](most: usize = 2000, body: fn() -> T does (Metrics, E)) -> T does E
```

## `std/observe/trace`
Traces: which parts the work for a request has, how long each took, and which program did it.

```ml
import std/observe/log (Field)
import std/observe/trace (Trace)

fn total(items: Array[i32]) -> i32 does Trace {
  with trace.span("add up", fields: [Field.new("items", items.len())])
  items.fold(0, fn(sum, item) sum + item)
}

fn main() {
  let (sum, spans) = trace.collected { total([3, 4]) }
  assert(sum == 7 && spans[0].name == "add up" && !spans[0].has_failed)
}
```

In a service, `std/net/http/observed` makes a span for each request and for each call to another
service, passes the trace on, and sends the spans to a collector of OpenTelemetry.

```ml
/// A place in a trace, which is also what one program tells another one about it (W3C Trace Context).
///
/// Also known as `TraceContext`, `traceparent`.
pub type SpanContext = {
  /// The ID of the trace, with 32 hexadecimal digits.
  trace: String,
  /// The ID of the span, with 16.
  span: String,
  /// Whether the spans of the trace are kept.
  is_kept: Bool,
  /// What other programs say to each other about the trace, which is passed on as it is
  /// (`tracestate`), and is empty in most programs.
  state: String,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// What a span stands for, for the programs that show it.
pub type SpanKind =
  /// A part of the work of a program.
  | Internal

  /// The answer to a request.
  | Server

  /// A request to another program, such as a database.
  | Client

  /// A message that is sent.
  | Producer

  /// The work on a message that came.
  | Consumer
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// A piece of work that ended.
pub type Span = {
  name: String,
  kind: SpanKind,
  context: SpanContext,

  /// The ID of the span that it is a part of.
  parent: Option[String],
  fields: Array[Field],
  start: Time,

  /// What `Clock.elapsed()` was at its start, from which its length is measured, because the clock
  /// of `start` can be set.
  begun: Duration,

  /// Whether it was left by a failure or stopped, or says itself that it failed.
  has_failed: Bool,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// Following the work of a program, wherever its handler sends the spans. Code uses `trace.span`.
/// Its operations are for a handler, and can change.
///
/// Also known as `Tracer`.
pub effect Trace {
  /// The place in the trace that the code runs in.
  fn current() -> Option[SpanContext]

  /// Starts a span below `parent`, or a new trace, and says when that was on both clocks. `None` if
  /// nobody keeps any.
  fn begin(parent: Option[SpanContext]) -> Option[(SpanContext, Time, Duration)]

  /// Gives a span that ended now to the handler.
  fn end(span: Span) -> Unit
}
```

```ml
/// Runs `body` as a span with this name and these fields, a part of the span around it, also in
/// tasks that `body` starts. The name is the same for all work of a kind, such as `load order`, and
/// what differs is a field. Nothing looks at the values of the fields unless the span is kept.
///
/// Also known as `start_span`, `instrument`.
fn span[T, E](
  name: String,
  fields: Array[Field] = [],
  kind: SpanKind = Internal,
  body: fn() -> T does (Trace, E),
) -> T does Trace, E

/// Runs `body` and keeps none of its spans, for a program that sends them nowhere. The trace of a
/// caller still goes on to the programs that it asks.
///
/// Also known as `disabled`, `noop`.
fn ignored[T, E](body: fn() -> T does (Trace, E)) -> T does E

/// Runs `body` and gives its result with its spans in the order in which they ended, for a test.
/// Their IDs are numbers from 1 on, and each starts at the start of 1970.
fn collected[T, E](body: fn() -> T does (Trace, E)) -> (T, Array[Span]) does E

/// The place as the header `traceparent` has it. `state` is a header of its own, `tracestate`.
///
/// Also known as `traceparent`, `inject`.
fn to_text(context: SpanContext) -> String

/// The place in the text of the header `traceparent`, with that of `tracestate`, of which the first
/// entries count that have 512 bytes together, and none if it is not plain text. It has the form of W3C
/// Trace Context, whose later versions may have more parts.
///
/// Also known as `extract`, `from_text`.
fn parse(text: String, state: String = "") -> SpanContext does Fail[String]
```

## `std/system/args`
The options, arguments, and commands of a program, read into a type of its own, and their help.
`std/system/settings` is for a service, which has a file as well.

```ml
import std/system/args (Arguments, Program)
import std/system/env (Env)

/// Greets people.
type Options = {
  /// Writes in capital letters.
  loud: Bool,
  /// How often to greet.
  times: u32,
  /// Who to greet.
  names: Array[String],
} deriving (Arguments)

fn main() -> ExitCode does Env, Console {
  let program = Program.new("greet").short(.loud, 'l').default(.times, 1).positional(.names)
  with options: Options = args.run(program)
  for name in options.names {
    let greeting = "Hello, ${name}! ".repeat(options.times.to_usize()).trim()
    print_line(if options.loud { greeting.to_upper() } else { greeting })
  }
}
```

Works only in native programs.

### Functions of `Program`

```ml
/// A program with the name that its help shows. The type of its options follows from what `run` or
/// `parse` gives.
fn new[T](name: String) -> Program[T]

/// Adds the options `--version` and `-V`, which show the name and this version.
fn version[T](program: Program[T], version: String) -> Program[T]

/// Adds the option `--completions`, which prints what bash, zsh, or fish needs to complete the
/// commands, options, and values of the program with the Tab key.
///
/// Also known as `autocomplete`, `tab_completion`.
fn completions[T](program: Program[T]) -> Program[T]

/// Lets a letter stand for a field: `short(.loud, 'l')` for `-l`.
fn short[T, V](program: Program[T], field: FieldOf[T, V], letter: Char) -> Program[T]

/// The value of a field if nothing is given, which the help shows: `default(.times, 1)`, or
/// `default(.color, Auto)`.
fn default[T, V: Arguments](program: Program[T], field: FieldOf[T, V], value: V) -> Program[T]

/// The environment variable that a field is read from if the arguments do not have it.
///
/// Also known as `env`.
fn variable[T, V](program: Program[T], field: FieldOf[T, V], name: String) -> Program[T]

/// Lets the values of a field be given without its name, as the files of `cat a.txt b.txt`.
fn positional[T, V](program: Program[T], field: FieldOf[T, V]) -> Program[T]

/// Says something about the options of a command, which are a record of their own. It holds for each
/// command with this record:
///
/// ```ml
/// import std/system/args (Arguments, Program)
///
/// type Command = Add(NewNote) | List deriving (Arguments, Debug, Eq)
///
/// type NewNote = { words: Array[String] } deriving (Arguments, Debug, Eq)
///
/// let program = Program.new("notes").command(fn(add: Program[NewNote]) add.positional(.words))
/// assert(args.parse(program, ["add", "buy", "tea"]) == Ok(Add(NewNote { words: ["buy", "tea"] })))
/// ```
///
/// Also known as `subcommand`.
fn command[T, R: Arguments](
  program: Program[T],
  describe: fn(Program[R]) -> Program[R],
) -> Program[T]
```

### More

- `Program[T]`, an opaque type. A program whose options are a `T`: its name, and what the type of its options does not say. Also known as `ArgumentParser`, `Command`, `App`.
- `Reader[T]`, an opaque type. How a value is read. `args.value` makes one from a function that reads text.

```ml
/// Why the arguments give no options.
pub type Stop =
  /// Somebody asked for help, which this is.
  | Help(String)

  /// Somebody asked for the version, which this is.
  | Version(String)

  /// Somebody asked for what a shell needs to complete the program, which this is.
  | Completions(String)

  /// The one thing that is wrong, and how to get help.
  | Wrong(String)
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// Types that arguments can be read as. `deriving (Arguments)` writes it for a record, whose fields
/// are the options, and for a sum type, whose variants are commands or the choices of an option. A
/// type that is read from one text needs only one line: `value(parse)`.
pub trait Arguments {
  /// How a value is read, and what the help says about it.
  fn reader() -> Reader[Self]
}

/// What a program can end with: `Unit`, which is the exit code 0, or an `ExitCode`.
pub trait ToExitCode {
  fn to_exit_code(self) -> ExitCode
}
```

```ml
/// Reads a value with a function that takes one text, such as `i32.parse`. The `Display` of the type is
/// what the help shows for a default, so it is a text that `read` reads.
fn value[T: Display, X: Display](read: kept fn(String) -> T does Fail[X]) -> Reader[T]

/// Reads arguments as `run` does, without any effect, for a test. `variables` are those of the
/// environment.
fn parse[T: Arguments](
  program: Program[T],
  arguments: Array[String],
  variables: Array[(String, String)] = [],
) -> T does Fail[Stop]

/// Reads the arguments that the program was started with, and runs `body` with what they say. If
/// they are wrong, it writes why to the standard error and gives the exit code 2, and for `--help`
/// and `--version` it writes the text to the standard output and gives 0. `body` gives nothing, or
/// an exit code.
///
/// Also known as `main`, `parse_args`.
fn run[T: Arguments, R: ToExitCode, E](
  program: Program[T],
  body: fn(T) -> R does E,
) -> ExitCode does Env, Console, E
```

## `std/system/console`
What a program writes and reads: its standard output, its standard error, and its standard
input. Every module knows `Console`, `print`, and `print_line` without an import.

```ml
import std/system/console

// The words of the input, each once: `words < letter.txt | wc -l`
fn main() {
  let mut words: Set[String] = Set.new()
  for line in console.input().lines() {
    for word in line.split(" ") { words = words.insert(word) }
  }
  for word in words { print_line(word) }
  console.print_error("${words.len()} words")
}
```

In a test, `console.collected` gives what a function reads, and has what it wrote:

```ml
import std/system/console

fn greet() -> Unit does Console {
  let name = console.ask("Who are you?").unwrap_or("nobody")
  print_line("Hello, ${name}!")
}

test "a person is greeted" {
  let (_, written) = console.collected(input: "Ada\n") { greet() }
  assert(written.output == "Hello, Ada!\n" && written.errors == "Who are you? ")
}
```

### Reading and writing

```ml
/// The standard output, the standard error, and the standard input. In a test, `console.collected`
/// of `std/system/console` has what was written.
///
/// Also known as `stdout`, `stderr`, `stdin`, `Terminal`.
pub effect Console {
  /// Writes text to the standard output, without a line end.
  fn write(text: String) -> Unit

  /// Writes bytes to the standard output, for another program that reads them.
  fn write_bytes(bytes: Array[u8]) -> Unit

  /// Writes text to the standard error at once: what is about the work of a program and not its
  /// result, such as a log or a number that goes up in one place, as
  /// `Console.write_error("\r40%")`.
  fn write_error(text: String) -> Unit

  /// The next line of the standard input, without its line end. `None` at the end of the input.
  /// also: readline, input, prompt
  fn read_line() -> Option[String]

  /// The next bytes of the standard input, at most `count`, and at least one unless it has ended.
  /// At the end, the array is empty.
  fn read_bytes(count: usize) -> Array[u8]

  /// The next line, which nobody sees while it is typed.
  /// also: getpass, read_password
  fn read_secret() -> Option[String]

  /// The terminal that a person sits at, or `None` if this part leads to a file or another program.
  /// also: isatty, is_terminal
  fn terminal(part: ConsolePart) -> Option[Terminal]
}

/// What is known about a terminal.
pub type Terminal = {
  /// How many characters fit into a line.
  columns: usize,

  /// Whether it shows colors, and nobody asked for none with the variable `NO_COLOR`.
  has_colors: Bool,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// How a text looks in a terminal.
///
/// Also known as `Color`, `ansi`, `chalk`.
pub type TextStyle =
  | Bold
  | Dim
  | Red
  | Green
  | Yellow
  | Blue
  | Magenta
  | Cyan
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// A part of `Console`.
pub type ConsolePart = Input | Output | Errors deriving (Eq, Debug)
// Traits: Eq, Debug
```

```ml
/// Writes the text of a value for people, its `Display`, to the standard output.
fn print[T: Display](value: local T) -> Unit does Console

/// Writes the text of a value for people, its `Display`, and a line end after it. For a value with
/// only `Debug`, such as an array, write `print_line(items.debug())`.
///
/// Also known as `println`, `printf`, `puts`, `writeln`.
fn print_line[T: Display](value: local T) -> Unit does Console

/// Asks a person, and gives the answer. The question goes to the standard error, so that the output
/// has only the result. `None` if the input has ended.
///
/// Also known as `prompt`, `confirm`, `question`.
fn ask(question: String) -> Option[String] does Console

/// `ask` for a password, which nobody sees while it is typed.
///
/// Also known as `getpass`, `prompt_password`.
fn ask_secret(question: String) -> Option[String] does Console

/// The bytes of the standard input, one part after the other: `console.input().lines()`.
///
/// Also known as `stdin`.
fn input[E]() -> Stream[Array[u8], (Console, E)]

/// A `Writer` to the standard output, for what writes in parts, such as `tar.create`.
///
/// Also known as `stdout`.
fn output[E]() -> Writer[(Console, E)]

/// Writes a line to the standard error, in one piece, so that lines of several tasks do not mix.
///
/// Also known as `eprintln`, `warn`.
fn print_error[T: Display](value: local T) -> Unit does Console

/// The rest of the standard input as text. Bytes that are no UTF-8 become `U+FFFD`.
///
/// Also known as `read_to_end`, `read_to_string`.
fn read_all() -> String does Console

/// `text` with the signs that make a terminal show it in a style, and only `text` if the output
/// leads elsewhere or shows no colors: `print_line("${console.styled("wrong", Red)}: ${why}")`
///
/// Also known as `colored`, `color`, `paint`.
fn styled(
  text: String,
  style: TextStyle,
  part: ConsolePart = Output,
) -> String does Console
```

### More

```ml
/// What a function wrote to the standard output and to the standard error. Bytes that are no UTF-8
/// are `U+FFFD` here.
pub type Written = { output: String, errors: String } deriving (Eq, Debug)
// Traits: Eq, Debug
```

```ml
/// Runs `body` for a test, and gives its result and what it wrote. It reads `input` as its standard
/// input. Nothing leads to a terminal, or with `columns: Some(80)` all of it to one that has this
/// many and shows colors.
///
/// Also known as `capture`, `capsys`.
fn collected[T, E](
  input: String = "",
  columns: Option[usize] = None,
  body: fn() -> T does (Console, E),
) -> (T, Written) does E
```

## `std/system/embed`
Files that are read when a program is built, and that the program then carries inside itself. A
path starts at the folder of the modules of the package, `src`, and is written out, so that the
code says which files the program has.

```ml no_run
import std/system/embed

let schema: String = embed.text("schema.sql")

fn page(name: String) -> Option[Array[u8]] {
  embed.folder("pages").find(fn(file) file.0 == name).map(fn(file) file.1)
}
```

```ml
/// The content of a file as text, as in `embed.text("schema.sql")`. A file that is missing or not
/// UTF-8 is an error when the program is built.
///
/// The compiler puts the content of the file in the place of its path.
///
/// Also known as `include_str`, `read`.
fn text(path: String) -> String

/// The content of a file as bytes, as in `embed.bytes("logo.png")`. A file that is missing is an
/// error when the program is built. Each call makes the array again, so a top-level `let` keeps it.
///
/// The compiler puts text in the place of the path: one character for each byte, with its number.
///
/// Also known as `include_bytes`.
fn bytes(path: String) -> Array[u8]

/// All files in a folder and below it, each with its path from there and its bytes, in the order of
/// the paths. Files and folders whose name begins with a dot are left out. Each call makes the
/// array again.
///
/// The compiler puts the text of `bytes` in the place of the path. It has for each file its path, a
/// zero, the number of its bytes, a zero, and the bytes.
///
/// Also known as `include_dir`, `embed_dir`, `static_files`.
fn folder(path: String) -> Array[(String, Array[u8])]
```

## `std/system/env`
What a program is started with: its arguments and the variables of its environment.
`std/system/args` reads options, and `std/system/settings` the settings of a service.

```ml
import std/system/env (Env)

fn greeting() -> String does Env {
  let name = Env.arguments().first().or(Env.variable("USER").ok()).unwrap_or("stranger")
  "Hello, ${name}!"
}

test "the first argument is the name" {
  with env.in_memory(arguments: ["Ada"], variables: [("USER", "grace")])
  assert(greeting() == "Hello, Ada!")
}
```

Works only in native programs.

```ml
/// Why a variable of the environment could not be read.
pub type EnvError = | Missing(String) deriving (Eq, Debug)
// Traits: Eq, Display, Debug, CanRetry

/// Arguments and environment variables. Bytes of them that are no UTF-8 are written as in the paths
/// of `Files`, so the name of a file stays that of the same file, also for another program.
///
/// Also known as `Environment`.
pub effect Env {
  /// The arguments of the program, without the name of the program itself.
  /// also: argv, args
  fn arguments() -> Array[String]

  /// The value of an environment variable.
  /// also: get, getenv, get_env, var
  fn variable(name: String) -> String does Fail[EnvError]

  /// The names and values of all variables, in the order of the names.
  /// also: environ, all, list, vars
  fn variables() -> Array[(String, String)]
}
```

```ml
/// Runs `body` with these variables and arguments and no others, for a test.
///
/// Also known as `with_vars`, `set_var`, `mock`.
fn in_memory[T, E](
  variables: Array[(String, String)] = [],
  arguments: Array[String] = [],
  body: fn() -> T does (Env, E),
) -> T does E
```

## `std/system/files`
Files and folders: whole files with `files.read_text`, folders with `files.find`, and what one does with
an open file behind its dot. What handlers answer is an operation of `Files`, such as `Files.remove`.
`std/system/paths` changes paths as text.

```ml
import std/system/files (Files, FileError)

fn main() {
  files.write_text("tea.txt", "green\nblack\n")?
  print_line(files.read_text("tea.txt")?)
  Files.remove("tea.txt")?
}

fn count_words(folder: String) -> usize does Files, Fail[FileError] {
  let mut words: usize = 0
  for path in files.find("${folder}/**/*.txt")? {
    for line in files.lines(path)? { words += line.split(" ").len() }
  }
  words
}

test "the words of all texts are counted" {
  with files.in_memory(contents: [("notes/a.txt", "one two"), ("notes/old/b.txt", "three")])
  assert(count_words("notes") == Ok(3))
  files.write_text("notes/c.txt", "four five")?
  assert(count_words("notes") == Ok(5))
}
```

Works only in native programs.

### Whole files

```ml
/// The whole content of a file. Fails with `NotText` if it is not UTF-8.
///
/// Also known as `read`, `read_file`, `read_to_string`, `slurp`.
fn read_text(path: String) -> String does Files, Fail[FileError]

/// The lines of a file without their line ends, for a file of any size:
/// `for line in files.lines("server.log")? { ... }`
///
/// Also known as `read_lines`, `readlines`.
fn lines[E](path: String) -> Stream[String, (Files, Fail[FileError], E)]

/// Replaces the whole file at `path` with text in UTF-8, or creates it. With `private: true`, only
/// the user can ever read it. See `files.write`.
fn write_text(
  path: String,
  text: local String,
  private: Bool = false,
) -> Unit does Files, Fail[FileError]

/// Writes text in UTF-8 at the end of the file at `path`, and creates the file if needed. With
/// `private: true`, only the user can read and write the file, also one that is there already.
///
/// Also known as `append`.
fn append_text(
  path: String,
  text: local String,
  private: Bool = false,
) -> Unit does Files, Fail[FileError]

/// Copies the file at `from` to `to`, and replaces a file there, whose permissions stay. A new file
/// has the permissions of the one at `from`. As with `write`, a crash or a failure leaves the whole
/// old file or the whole new one. With `keep_dates: true`, the copy is as old as the file.
///
/// Also known as `cp`, `copy2`.
fn copy(
  from: String,
  to: String,
  keep_dates: Bool = false,
) -> Unit does Files, Fail[FileError]

/// The whole content of a file.
///
/// Also known as `read`, `read_file`.
fn read_bytes(path: String) -> Array[u8] does Files, Fail[FileError]

/// Replaces the whole file at `path` with bytes, or creates it. With `private: true`, only the user
/// can ever read it. See `files.write`.
fn write_bytes(
  path: String,
  bytes: Array[u8],
  private: Bool = false,
) -> Unit does Files, Fail[FileError]

/// The bytes of a file in parts of at most `size` bytes, for a file of any size. Panics if `size` is 0.
///
/// Also known as `chunks`, `read_chunks`.
fn parts[E](
  path: String,
  size: usize = 65536,
) -> Stream[Array[u8], (Files, Fail[FileError], E)]

/// Replaces the whole file at `path`, or creates it, with what `body` writes to the file that it
/// gets. A crash, or a failure of `body`, leaves the whole old file, and nobody ever sees a part of
/// the new one. So small pieces are written together, and many of them take no longer than a few
/// large ones. The new file has the permissions of the old one. With `private: true`, only the user
/// can read and write it, as a file with a key or a token needs it.
fn write[T, E](
  path: String,
  private: Bool = false,
  body: fn(File) -> T does (Files, E),
) -> T does Files, Fail[FileError], E
```

### Folders

```ml
/// The names in a folder, without the path, in the order of `Ord` for `String`.
///
/// Also known as `read_dir`, `readdir`, `list_files`, `listdir`.
fn list(folder: String) -> Array[String] does Files, Fail[FileError]

/// The paths of the files that fit a pattern of `paths.matches`, in their order:
/// `files.find("src/**/*.md")`. Names that fit a pattern in `leave_out` are left out with all that
/// is in them. A link counts if it leads to a file, and no folder is in the result. As with
/// `walk`, a folder that cannot be read is a failure.
///
/// Also known as `glob`, `search`.
fn find(
  pattern: String,
  leave_out: Array[String] = [],
) -> Array[String] does Files, Fail[FileError]

/// Everything below a folder, a folder before what is in it, and otherwise in the order of
/// `entries`. Links are in it and are not followed, so the walk always ends and stays in the
/// folder. Names that fit a pattern in `leave_out`, such as `.git` or `*.tmp`, are left out with
/// all that is in them. With `depth: Some(1)`, it is only what is directly in the folder. Fails
/// when it comes to a folder that cannot be read: `walk_results` goes on.
///
/// Also known as `walk_dir`, `list_recursive`, `rglob`.
fn walk[E](
  folder: String,
  leave_out: Array[String] = [],
  depth: Option[usize] = None,
) -> Stream[FileEntry, (Files, Fail[FileError], E)]

/// `walk` that does not stop at a folder that cannot be read: after the entry of the folder comes
/// its error, and then what is behind it. If `folder` itself cannot be read, its error is all there
/// is.
///
/// Also known as `each`, `onerror`.
fn walk_results[E](
  folder: String,
  leave_out: Array[String] = [],
  depth: Option[usize] = None,
) -> Stream[Result[FileEntry, FileError], (Files, E)]

/// Copies a folder with everything in it to `to`, with permissions and dates. If `to` is there
/// already, it gets what is missing, and its files are replaced. Names that fit a pattern in
/// `leave_out`, such as `.git` or `*.tmp`, are left out, and so are pipes, sockets, and devices. Fails
/// for more than 400 folders inside each other.
///
/// Also known as `copytree`, `cp_r`, `copy_dir`.
fn copy_folder(
  from: String,
  to: String,
  links: LinkRule = Kept,
  leave_out: Array[String] = [],
) -> Unit does Files, Fail[FileError]

/// The bytes in all files below a folder. A file with several paths counts once.
///
/// Also known as `du`, `dir_size`.
fn folder_size(folder: String) -> u64 does Files, Fail[FileError]

/// What changes in a folder and everything below it, or in a file. Each value has the changes that
/// came soon after each other, so a program that saves a file is one value:
/// `for changes in files.watch("src", leave_out: ["*.tmp"])? { build() }`
///
/// It begins with this call and not with the loop, so that no change before the loop is lost, and
/// ends when the folder is removed, or when nothing in the program has the stream any more. If it cannot begin, that is the failure of the first value. A
/// task that waits for the next changes can be cancelled. Links are not followed, so for a file at a
/// link give `Files.real_path(path)`, and what the program changes itself counts too.
///
/// Also known as `notify`, `on_change`.
fn watch[E](
  path: String,
  leave_out: Array[String] = [],
) -> Stream[Array[FileChange], (Files, Fail[FileError], E)] does Files
```

### Paths, dates, locks, and places for a while

```ml
/// Whether there is something at a path. Fails if that cannot be known, as in a folder that the
/// program may not open.
fn exists(path: String) -> Bool does Files, Fail[FileError]

/// `path` in `folder`, for a path that comes from outside, such as a name in a request or an
/// archive. `None` if it leads out of the folder: from the root, with `..`, or through a link.
///
/// Whoever can make links in the folder can still do so after this. `paths.inside` looks at the
/// text only.
///
/// Also known as `safe_join`, `secure_join`.
fn inside(folder: String, path: String) -> Option[String] does Files, Fail[FileError]

/// The path from the root on, as text: links and `..` stay. `Files.real_path` finds where they
/// lead.
///
/// Also known as `abspath`.
fn absolute(path: String) -> String does Files, Fail[FileError]

/// Whether two paths lead to the same file or folder.
///
/// Also known as `samefile`, `same_file`.
fn is_same(path: String, other: String) -> Bool does Files, Fail[FileError]

/// Changes when a file or folder was changed and read. `None` keeps a date.
/// `files.set_dates(path, changed: Some(Clock.now()))`
///
/// Also known as `utime`, `set_times`, `touch`.
fn set_dates(
  path: String,
  changed: Option[Time] = None,
  read: Option[Time] = None,
) -> Unit does Files, Fail[FileError]

/// Runs `body` while no other program that asks can have the lock of the file at `path`, and first
/// waits for it. The file is created if needed, and stays. The lock ends however `body` or the
/// program ends.
///
/// Also known as `filelock`, `mutex`.
fn locked[T, E](
  path: String,
  body: fn() -> T does (Files, E),
) -> T does Files, Fail[FileError], E

/// `locked` that never waits: `None` if somebody else has the lock.
fn locked_now[T, E](
  path: String,
  body: fn() -> T does (Files, E),
) -> Option[T] does Files, Fail[FileError], E

/// Runs `body` with the path of a new empty file that only the user can open, and removes the file
/// however `body` ends.
///
/// Also known as `tempfile`, `mkstemp`.
fn temporary_file[T, E](
  body: fn(String) -> T does (Files, E),
) -> T does Files, Fail[FileError], E

/// Runs `body` with the path of a new empty folder that only the user can open, and removes the
/// folder with everything in it however `body` ends.
///
/// Also known as `temp_dir`, `tempdir`, `mkdtemp`.
fn temporary_folder[T, E](
  body: fn(String) -> T does (Files, E),
) -> T does Files, Fail[FileError], E
```

### Open files

- `File`, an opaque type. A file that is open. It is closed when nothing in the program has it any more, or by `close`. Also known as `FileHandle`, `fd`. Traits: `Debug`.

```ml
/// Opens a file. A new one has the permissions of the files of other programs, so usually
/// everybody can read it, unless the mode is `Private`. A named pipe is not opened, because that
/// would wait for another program.
///
/// Also known as `fopen`, `OpenOptions`.
fn open(path: String, mode: FileMode) -> File does Files, Fail[FileError]
```

### Tests, and limits for code of others

```ml
/// Runs `body` with files in memory instead of a disk, for a test: `contents` has the path and the
/// text of each one, and their folders are there too. They behave as files on a disk do, except
/// that permissions forbid nothing, that a file is open until `close`, and that nothing waits: a
/// watch ends when nothing changed since the last look, and `lock` fails if another open file has
/// the lock. Each change is one second later than the one before.
///
/// What `body` does with a path of `failing`, or with something below it, fails with the problem
/// that is there, so that a test sees what happens then: `failing: [("/work/out", NoSpace)]`.
///
/// Also known as `mock`, `fake`, `memfs`.
fn in_memory[T, E](
  contents: Array[(String, String)] = [],
  failing: Array[(String, FileProblem)] = [],
  body: fn() -> T does (Files, E),
) -> T does E

/// Runs `body`, and asks `check` before each use of a file or folder in it: `Err(problem)` makes
/// the operation fail with this problem. `check` can also note the use, or wait. Everything that it
/// lets through reaches the files outside, on the disk or `in_memory`. What is done with an open
/// file counts as a use of the path that it was opened with. What is done with a whole folder, as by
/// `copy_folder`, `move`, and `remove_all`, is one use of its path, and `check` does not hear of what is
/// in it.
///
/// Also known as `spy`, `mock`, `intercept`.
fn checked[T, E](
  check: fn(FileUse) -> Result[Unit, FileProblem] does E,
  body: fn() -> T does (Files, E),
) -> T does Files, E

/// Runs `body`, which can read all that the program can read and change nothing: every change fails
/// with `NotAllowed`. For code of others, and for a program that should show at one place that it
/// only reads.
///
/// Also known as `read_only`, `readonly`.
fn only_reading[T, E](body: fn() -> T does (Files, E)) -> T does Files, E
```

### What these take and give

- `OpenFile`, an opaque type. For a handler of `Files`: a file that it opened. A program has a `File` around it.
- `FileWalk`, an opaque type. For a handler of `Files`: a walk through a folder that it goes on with. `files.walk` uses it.
- `FileWatch`, an opaque type. For a handler of `Files`: a folder that it watches. `files.watch` uses it.

```ml
/// The file system. A path is text with `/` between folders. If it does not start at the root, it
/// starts at the folder that the program was started in. A link is followed, except where an
/// operation says something else.
pub effect Files {
  /// Opens a file. A new one has the permissions of the files of other programs, so usually
  /// everybody can read it, unless the mode is `Private`. A named pipe is not opened, because that
  /// would wait for another program.
  fn open_file(path: String, mode: FileMode) -> OpenFile does Fail[FileError]

  /// Opens a new file, which takes the place of the one at the path with `keep_file`. Until then
  /// the path is as before, and a file that is not kept leaves no trace. `files.write` does both.
  fn replace_file(path: String, private: Bool) -> OpenFile does Fail[FileError]

  /// The next bytes, at most `count`, and at least one unless the file has ended. At the end, the
  /// array is empty.
  fn read_part(file: local OpenFile, count: usize) -> Array[u8] does Fail[FileError]

  /// The next line without its line end, and `None` at the end. Fails with `NotText` if the line
  /// is not UTF-8.
  fn next_line(file: local OpenFile) -> Option[String] does Fail[FileError]

  /// The bytes from `position` on, as `read` gives them. The place of the next `read` stays.
  /// also: pread
  fn read_part_at(
    file: local OpenFile,
    position: u64,
    count: usize,
  ) -> Array[u8] does Fail[FileError]

  /// Writes all bytes.
  fn write_part(file: local OpenFile, bytes: Array[u8]) -> Unit does Fail[FileError]

  /// Writes all bytes from `position` on. The place of the next `write` stays. Not for `Append`.
  /// also: pwrite
  fn write_part_at(
    file: local OpenFile,
    position: u64,
    bytes: Array[u8],
  ) -> Unit does Fail[FileError]

  /// Sets the place of the next `read` or `write`, counted in bytes from the start of the file.
  fn go_to(file: local OpenFile, position: u64) -> Unit does Fail[FileError]

  /// The place of the next `read` or `write`.
  /// also: tell
  fn place_in(file: local OpenFile) -> u64 does Fail[FileError]

  /// Cuts the file after `size` bytes, or makes it longer with zeros.
  /// also: truncate, set_len
  fn resize(file: local OpenFile, size: u64) -> Unit does Fail[FileError]

  /// Waits until everything that was written is on the disk, where it survives a power failure.
  /// also: fsync, flush, sync_all
  fn sync_file(file: local OpenFile) -> Unit does Fail[FileError]

  /// Waits until this file can have a lock, and takes it. Only programs that ask for locks notice
  /// it. It ends with `unlock`, `close`, and the program, however that ends. While a file that has a
  /// lock waits for one of the other kind, it has none.
  /// also: flock
  fn lock_file(file: local OpenFile, kind: LockKind) -> Unit does Fail[FileError]

  /// Takes a lock if nobody has one that is in the way, and says whether it did. It never waits. If
  /// it did not, a lock that the file has stays.
  fn lock_file_now(file: local OpenFile, kind: LockKind) -> Bool does Fail[FileError]

  /// Lets go of the lock of this file.
  fn unlock_file(file: local OpenFile) -> Unit does Fail[FileError]

  /// Describes a file that is open, whatever is at its path now.
  /// also: fstat, len, size
  fn file_info(file: local OpenFile) -> FileInfo does Fail[FileError]

  /// Puts a file of `replace_file` at its path, in one step, so that a crash leaves the whole old
  /// file or the whole new one. It gets the permissions of the old one, unless its mode is
  /// `Private`. A link stays, and the file that it leads to is replaced. With `is_lasting`, its
  /// content is on the disk before, where it survives a power failure.
  fn keep_file(file: local OpenFile, is_lasting: Bool) -> Unit does Fail[FileError]

  /// Ends the use of the file. Using it afterwards, or closing it twice, is a panic.
  fn close_file(file: OpenFile) -> Unit

  /// Describes a file or folder.
  /// also: stat, metadata
  fn info(path: String) -> FileInfo does Fail[FileError]

  /// Describes a link itself, and everything else as `info` does.
  /// also: lstat, symlink_metadata
  fn link_info(path: String) -> FileInfo does Fail[FileError]

  /// What is directly in a folder, in the order of `Ord` for `String`. Each path has the path of
  /// the folder before its name.
  /// also: read_dir, readdir, scandir
  fn entries(path: String) -> Array[FileEntry] does Fail[FileError]

  /// Creates a folder, and the folders above it that are missing. Does nothing if it exists.
  /// also: mkdir, create_dir, make_dir, make_folder
  fn create_folder(path: String) -> Unit does Fail[FileError]

  /// Creates a symbolic link at `path` that leads to `to`, whether something is there or not. If
  /// `to` does not start at the root, it starts at the folder of the link.
  /// also: symlink
  fn create_link(path: String, to: String) -> Unit does Fail[FileError]

  /// Gives the file at `to` a second path. Both are the same file then.
  /// also: link
  fn create_hard_link(path: String, to: String) -> Unit does Fail[FileError]

  /// Where the link at `path` leads, as it is written in it.
  /// also: readlink
  fn read_link(path: String) -> String does Fail[FileError]

  /// The path of something from the root, without links and `..`.
  /// also: realpath, canonicalize, resolve
  fn real_path(path: String) -> String does Fail[FileError]

  /// Gives a file or folder a new path, also on another disk, and replaces a file that has this
  /// path. It keeps its permissions and its date. A link is moved itself.
  /// also: rename, mv
  fn move(from: String, to: String) -> Unit does Fail[FileError]

  /// `files.copy` with all of its parameters.
  fn copy_file(from: String, to: String, keep_dates: Bool) -> Unit does Fail[FileError]

  /// `files.copy_folder` with all of its parameters.
  fn copy_tree(
    from: String,
    to: String,
    links: LinkRule,
    leave_out: Array[String],
  ) -> Unit does Fail[FileError]

  /// Deletes a file, a link, or a folder that is empty.
  /// also: delete, unlink, rmdir
  fn remove(path: String) -> Unit does Fail[FileError]

  /// Removes a file, or a folder with everything in it. A link is removed, also as `link/`, and what it points to
  /// stays. Does nothing if there is nothing at the path. Fails for `/`.
  /// also: remove_dir_all, delete_all, rmtree
  fn remove_all(path: String) -> Unit does Fail[FileError]

  /// Changes who may do what with a file or folder: `0o644` lets everybody read a file, and `0o755`
  /// lets everybody run a program or open a folder. Fails for more than `0o777`.
  /// also: chmod
  fn set_permissions(path: String, permissions: u32) -> Unit does Fail[FileError]

  /// Gives a file or folder to a user and a group, by their numbers. Most users may not do this. Fails
  /// for 4294967295, which means nobody.
  /// also: chown
  fn set_owner(path: String, user: u32, group: u32) -> Unit does Fail[FileError]

  /// `files.set_dates` with all of its parameters.
  fn change_dates(
    path: String,
    changed: Option[Time],
    read: Option[Time],
  ) -> Unit does Fail[FileError]

  /// Makes an empty folder that only the user can open, in the folder of the system for temporary
  /// files, and gives its path. Nothing removes it: `temporary_folder` does.
  /// also: mkdtemp
  fn create_temporary_folder() -> String does Fail[FileError]

  /// The path of a folder that every system has for its users, which may not exist yet:
  /// `paths.join(Files.folder(Settings), "my_program")`.
  /// also: home_dir, current_dir, getcwd, config_dir, cache_dir, temp_dir
  fn folder(place: UserFolder) -> String does Fail[FileError]

  /// The room on the disk that has the file or folder.
  /// also: disk_usage, statvfs, free_space
  fn space(path: String) -> DiskSpace does Fail[FileError]

  /// `files.walk` with all of its parameters, which `next_entry` goes on with.
  fn start_walk(
    folder: String,
    leave_out: Array[String],
    depth: Option[usize],
  ) -> FileWalk does Fail[FileError]

  /// What a walk finds next, or why a folder could not be read. `None` at the end.
  fn next_entry(walk: local FileWalk) -> Option[Result[FileEntry, FileError]]

  /// `files.watch` with all of its parameters, which `next_changes` goes on with.
  fn start_watch(path: String, leave_out: Array[String]) -> FileWatch does Fail[FileError]

  /// Waits until something changes. `None` when nothing is left to watch.
  fn next_changes(watch: local FileWatch) -> Option[Array[FileChange]] does Fail[FileError]
}

/// Why something could not be done with a file or folder: `cannot open "a.txt": it does not exist`.
pub type FileError = {
  path: String,

  /// What the program wanted to do with `path`, in words that go before it, such as `open`.
  tried: String,
  problem: FileProblem,
} deriving (Eq, Debug)
// Traits: Eq, Display, Debug, CanRetry

/// The kind of problem that a file or folder operation can have.
pub type FileProblem =
  /// There is nothing at the path.
  | NotFound

  /// The folder in which something should be made does not exist.
  | NoFolder

  /// The system does not give the program permission for this.
  | NotAllowed

  /// The file was not opened for this: it is read after `Write`, or written after `Read`.
  | WrongMode

  /// The path is a folder, where a file was needed.
  | IsFolder

  /// The path is no folder, where one was needed.
  | NotFolder

  /// Something is already at the path.
  | Exists

  /// There is something in the folder.
  | NotEmpty

  /// The content is not UTF-8.
  | NotText

  /// There is no room on the disk, or none for this user.
  | NoSpace

  /// Another problem, in words.
  | Other(String)
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// What is known about a file or folder.
///
/// Also known as `Stat`, `Metadata`.
pub type FileInfo = {
  kind: FileKind,

  /// The bytes in the file, and 0 for everything else.
  size: u64,

  /// When its content changed.
  changed: Time,

  /// When it was read. Many systems note this only once a day.
  read: Time,

  /// When it was created, if the disk knows it.
  created: Option[Time],

  /// Who may do what with it, as Unix has it: `0o644` if everybody reads it and its user writes it.
  permissions: u32,

  /// The numbers of its user and its group.
  user: u32,
  group: u32,

  /// How many paths the file has: more than 1 with hard links.
  links: u64,

  /// What tells it from every other file: two paths with the same `id` lead to the same one. It says
  /// nothing after the file was removed.
  /// also: inode
  id: String,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// What something in a folder is.
pub type FileKind =
  /// A file with content.
  | PlainFile
  | Folder

  /// A symbolic link to something else, whatever that is.
  | Link

  /// A named pipe, through which two programs talk.
  | Pipe

  /// A socket, at which a program answers others.
  | Socket

  /// A device, such as a disk or a terminal.
  | Device
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// What is directly in a folder.
pub type FileEntry = { path: String, kind: FileKind } deriving (Eq, Debug)
// Traits: Eq, Debug

/// What a file is opened for.
pub type FileMode =
  /// Reads a file that exists.
  | Read

  /// Creates the file, or empties it.
  | Write

  /// Creates the file if needed, and writes everything at its end.
  | Append

  /// Creates the file, and fails with `Exists` if it is there.
  | CreateNew

  /// Reads and writes the file, and creates it if needed. What is in it stays, as a database needs it.
  | ReadWrite

  /// As the mode in it, and only the user can read and write the file from the moment it exists:
  /// `Private(Append)`. A file that is there already becomes private first. With `Read` it changes
  /// nothing.
  | Private(FileMode)
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// Something that is different in a watched folder. A new name for a file is `Removed` for the old
/// path and `Created` for the new one.
pub type FileChange = { path: String, kind: ChangeKind } deriving (Eq, Debug)
// Traits: Eq, Debug

/// How something in a watched folder is different.
pub type ChangeKind = Created | Changed | Removed deriving (Eq, Debug)
// Traits: Eq, Debug

/// What `checked` is asked about: a path, and whether something there is written, made, or removed.
pub type FileUse = { path: String, writes: Bool } deriving (Eq, Debug)
// Traits: Eq, Debug

/// What a copy of a folder does with the links in it.
pub type LinkRule =
  /// The copy has the same links.
  | Kept

  /// The copy has what they lead to, wherever that is.
  | Followed
  | LeftOut
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// Who else can have a lock on a file at the same time.
pub type LockKind =
  /// Others that share it too, for reading.
  | Shared

  /// Nobody, for writing.
  | Alone
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// The room on a disk, in bytes.
pub type DiskSpace = {
  /// What this user can still fill.
  free: u64,

  /// The size of the disk.
  whole: u64,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// A folder that a system has for its users.
pub type UserFolder =
  /// The one that the program was started in.
  | Current

  /// The one of the user: `/home/ada`.
  | Home

  /// For settings of programs: `/home/ada/.config`.
  | Settings

  /// For what programs keep: `/home/ada/.local/share`.
  | Data

  /// For what a program can make again: `/home/ada/.cache`.
  | Caches

  /// For files that nobody needs for long: `/tmp`.
  | Temporary
  deriving (Eq, Debug)
// Traits: Eq, Debug
```

### Functions of `File`

```ml
/// The next bytes, at most `count`, and at least one unless the file has ended. At the end, the
/// array is empty.
fn read(file: local File, count: usize) -> Array[u8] does Files, Fail[FileError]

/// The next line without its line end, and `None` at the end. Fails with `NotText` if the line is
/// not UTF-8.
///
/// Also known as `readline`, `gets`.
fn read_line(file: local File) -> Option[String] does Files, Fail[FileError]

/// The bytes from `position` on, as `read` gives them. The place of the next `read` stays.
///
/// Also known as `pread`.
fn read_at(
  file: local File,
  position: u64,
  count: usize,
) -> Array[u8] does Files, Fail[FileError]

/// Writes all bytes.
fn write(file: local File, bytes: Array[u8]) -> Unit does Files, Fail[FileError]

/// Writes text as UTF-8.
fn write_text(file: local File, text: local String) -> Unit does Files, Fail[FileError]

/// Writes all bytes from `position` on. The place of the next `write` stays. Not for `Append`.
///
/// Also known as `pwrite`.
fn write_at(
  file: local File,
  position: u64,
  bytes: Array[u8],
) -> Unit does Files, Fail[FileError]

/// A `Writer` to the file, for what writes in parts, such as `zip.create`.
///
/// Also known as `BufWriter`, `stream`.
fn writer[E](file: File) -> Writer[(Files, Fail[FileError], E)]

/// Sets the place of the next `read` or `write`, counted in bytes from the start of the file.
fn seek(file: local File, position: u64) -> Unit does Files, Fail[FileError]

/// The place of the next `read` or `write`.
///
/// Also known as `tell`.
fn position(file: local File) -> u64 does Files, Fail[FileError]

/// Cuts the file after `size` bytes, or makes it longer with zeros.
///
/// Also known as `truncate`, `set_len`.
fn set_size(file: local File, size: u64) -> Unit does Files, Fail[FileError]

/// Describes the file that is open, whatever is at its path now.
///
/// Also known as `fstat`, `len`, `size`, `metadata`.
fn info(file: local File) -> FileInfo does Files, Fail[FileError]

/// Waits until everything that was written is on the disk, where it survives a power failure.
///
/// Also known as `fsync`, `flush`, `sync_all`.
fn sync(file: local File) -> Unit does Files, Fail[FileError]

/// Waits until this file can have a lock, and takes it. Only programs that ask for locks notice it.
/// It ends with `unlock`, `close`, and the program, however that ends. While a file that has a lock
/// waits for one of the other kind, it has none. `files.locked` is for a block.
///
/// Also known as `flock`.
fn lock(file: local File, kind: LockKind) -> Unit does Files, Fail[FileError]

/// Takes a lock if nobody has one that is in the way, and says whether it did. It never waits. If it
/// did not, a lock that the file has stays.
///
/// Also known as `try_lock`.
fn lock_now(file: local File, kind: LockKind) -> Bool does Files, Fail[FileError]

/// Lets go of the lock of this file.
fn unlock(file: local File) -> Unit does Files, Fail[FileError]

/// Ends the use of the file now, and not when nothing has it any more. Using it afterwards, or
/// closing it twice, is a panic.
fn close(file: File) -> Unit does Files
```

## `std/system/paths`
Paths of files as text, with `/` between folders. Nothing here looks at the disk, so it works in
a page as well.

A name on a disk of Linux can have bytes that are not UTF-8. In a path, each of them is a zero
character and two digits, which no name has, so such a path works as every other one. `shown` is
for people.

```ml
import std/system/paths

fn main() {
  let page = paths.join("site", "news/today.md")
  assert(paths.with_extension(page, "html") == "site/news/today.html")
  assert(paths.matches(page, "site/**/*.{md,txt}"))
  // A name from outside, which cannot lead out of the folder.
  assert(paths.inside("site", "../secrets") == None)
}
```

```ml
/// The folder that all of the paths are in or are: `/a` for `/a/b` and `/a/c/d`. `None` if there is
/// none, or no path.
///
/// Also known as `common_path`, `common_prefix`.
fn common(paths: Array[String]) -> Option[String]

/// What comes after the last `.` of the name: `Some("gz")` for `a.tar.gz`. `None` for a name without
/// one, and for one that only begins or ends with it, such as `.profile`.
///
/// Also known as `extname`, `ext`.
fn extension(path: String) -> Option[String]

/// `path` in `folder`, for a path that comes from outside, such as a name in an archive. `None` if it
/// starts at the root or goes out of the folder with `..`. `files.inside` also
/// looks where links lead.
///
/// Also known as `safe_join`, `secure_join`.
fn inside(folder: String, path: String) -> Option[String]

/// Whether the path starts at the root.
///
/// Also known as `is_rooted`.
fn is_absolute(path: String) -> Bool

/// Whether a path is a folder or in it, as text: `a/b` and `a` are in `a`, and `a/../b` is not.
///
/// Also known as `is_relative_to`, `starts_with`.
fn is_inside(path: String, folder: String) -> Bool

/// `path` below `folder`, also if `path` starts at the root: `/srv/etc` for `/srv` and `/etc`. A
/// `..` stays, so a path from outside needs `inside`.
fn join(folder: String, path: String) -> String

/// Whether a path fits a pattern: `*` stands for any characters in one name, `?` for one of them,
/// `[a-z]` and `[!a-z]` for one that is or is not in a set, `**` for any number of folders, and
/// `{md,txt}` for one of several texts. Names that start with a dot need a pattern that does so too.
/// The time is at most the product of the lengths of both.
/// `paths.matches("src/a/b.md", "src/**/*.md")`
///
/// Also known as `glob`, `fnmatch`.
fn matches(path: String, pattern: String) -> Bool

/// The last name of the path: `b.txt` for `a/b.txt`, and `""` for `/`.
///
/// Also known as `basename`, `file_name`, `filename`.
fn name(path: String) -> String

/// The path without `.`, `//`, and a `/` at its end, and without `..` where a name comes before it.
/// `.` if nothing is left. Only the text is read, so it is wrong if the name before a `..` is a link.
///
/// Also known as `clean`.
fn normalize(path: String) -> String

/// The path without its last name: `Some("a")` for `a/b`, and `None` for `a` and `/`.
///
/// Also known as `dirname`, `directory`.
fn parent(path: String) -> Option[String]

/// The names in a path, without `.` and empty ones: `["a", "b"]` for `a//b`. That of a path that
/// starts at the root has `/` first.
///
/// Also known as `components`, `split`.
fn parts(path: String) -> Array[String]

/// The way from `folder` to `path`: `../c` for `a/c` from `a/b`. `None` if only one of them starts
/// at the root, or if `folder` goes up further than `path`, so that the way has a name that the
/// text does not say.
///
/// Also known as `relative_to`.
fn relative(path: String, folder: String) -> Option[String]

/// The path as text for people: `r\xe9` for a name with the byte `e9`, which is not UTF-8.
fn shown(path: String) -> String

/// The name without its extension: `b` for `a/b.txt`, and `.profile` for `.profile`.
///
/// Also known as `file_stem`, `without_extension`.
fn stem(path: String) -> String

/// The path with another extension: `a/b.md` for `a/b.txt` and `md`. With `""`, it has none.
///
/// Also known as `with_suffix`, `set_extension`, `replace_extension`.
fn with_extension(path: String, extension: String) -> String

/// The path with another last name: `a/c` for `a/b` and `c`.
fn with_name(path: String, name: String) -> String
```

## `std/system/processes`
Other programs: running them, reading what they write, and stopping them. No shell is between,
so an argument reaches the program as it is, with its spaces, quotes, and `*`.

```ml
import std/system/processes (Command, ProcessError, Processes)

fn main() -> Unit does Processes, Console, Fail[ProcessError] {
  print_line(processes.output(Command.new("uname", ["-s"]))?)

  // `printf .. | sort | uniq -c` in a shell.
  let words = Command.new("printf", ["pear\\napple\\npear\\n"])
  let sorted = words.pipe(Command.new("sort", [])).pipe(Command.new("uniq", ["-c"]))
  assert(processes.output(sorted)?.contains("2 pear"))

  // A program that runs beside this one, and is stopped at the end of the block.
  with clock = processes.started(Command.new("sh", ["-c", "while true; do date; sleep 1; done"]))?
  for part in clock.output_stream().take(1)? { assert(part.len() > 0) }
}
```

Works only in native programs.

### Running a program

- `Process`, an opaque type. A program that was started, or a pipe of several. Also known as `Child`, `Popen`.
- `Command`, an opaque type. A program to run, with its arguments and what it gets. `Command.new` makes one. Also known as `Popen`, `ProcessBuilder`. Traits: `Eq`.

```ml
/// What a program can be told with a signal. What it does then is its own decision.
pub type ProcessSignal =
  /// `SIGTERM`: please end.
  | Terminate

  /// `SIGINT`, as Ctrl-C sends it.
  | Interrupt

  /// `SIGHUP`, at which many servers read their settings again.
  | HangUp
  | User1
  | User2

  /// `SIGKILL`, which ends the program at once, without asking it.
  | Kill
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// Other programs: call `processes.run(command)` and the others. A test answers for them with
/// `processes.answered`. Its operations are for a handler, and can change.
///
/// Also known as `subprocess`, `exec`, `shell`.
pub effect Processes {
  /// Runs all programs of a command to their ends. `processes.finish` puts together what they gave.
  fn run_to_end(command: Command) -> Array[Finished] does Fail[ProcessError]

  /// Starts a program, or all of a pipe. `processes.started` also stops it.
  fn start(command: Command) -> Process does Fail[ProcessError]

  /// The next bytes of the output, or of the errors, at most `count`. At the end, the array is
  /// empty.
  fn read_part(process: Process, errors: Bool, count: usize) -> Array[u8] does Fail[ProcessError]

  /// Writes to the input, after what the command has for it.
  fn write_part(process: Process, bytes: Array[u8]) -> Unit does Fail[ProcessError]

  /// Ends the input, and does nothing if it has ended.
  fn close_input(process: Process) -> Unit

  /// How each program of a process ended. It waits for them, and keeps what nobody read yet.
  fn wait_for_end(process: Process) -> Array[Exit] does Fail[ProcessError]

  /// Sends a signal to a program and all that it started.
  fn send_signal(process: Process, signal: ProcessSignal) -> Unit

  /// Stops a program with everything that it started, and waits until it is gone. Using the process
  /// afterwards, or stopping it twice, is a panic. `processes.started` does it at the end.
  fn stop(process: Process) -> Unit
}

/// What a program reads from its standard input.
pub type ProcessInput =
  /// Nothing. What `process.input()` writes comes after it, as after `Bytes`.
  | Empty
  | Bytes(Array[u8])

  /// What this program itself reads. If that is a terminal, the other program has it until it ends,
  /// with Ctrl-C and all, as an editor or a program that asks for a password needs it.
  | Terminal
  deriving (Eq)
// Traits: Eq

/// Where an output of a program goes.
pub type Destination =
  /// This program reads it.
  | Kept

  /// Where this program writes its own, such as a terminal.
  | Shown

  /// Nowhere.
  | Dropped
  deriving (Eq, Debug)
// Traits: Eq, Debug
```

```ml
/// Runs a program as `run` does, and gives its output as text.
///
/// Also known as `check_output`, `capture`.
fn output(command: Command) -> String does Processes, Fail[ProcessError]

/// Runs a program, and waits until it has ended. Fails with `Failed` unless its exit code is 0. In
/// a pipe, each program has to end well.
///
/// Also known as `check_call`, `exec`.
fn run(command: Command) -> Unit does Processes, Fail[ProcessError]

/// Runs a program, and gives how it ended and what it wrote. Every exit code is a result here, and
/// only a program that could not run, or that was stopped for a limit, is a failure.
fn finish(command: Command) -> Finished does Processes, Fail[ProcessError]

/// Starts a program, runs `body` with it, and stops it with everything that it started, however
/// `body` ends. `with server = processes.started(command)?`
fn started[T, E](
  command: Command,
  body: fn(Process) -> T does (Processes, E),
) -> T does Processes, Fail[ProcessError], E
```

### How it ended, and what went wrong

```ml
/// A program that has ended, and what it wrote. For a pipe of several programs, `exit` is that of
/// the last one that failed, and `errors` has what all of them wrote there.
pub type Finished = { exit: Exit, output: Array[u8], errors: Array[u8] } deriving (Eq, Debug)
// Traits: Eq, Debug

/// How a program ended.
pub type Exit =
  /// On its own, with an exit code. 0 means that all went well.
  | Code(i32)

  /// By a signal, such as 9 for `SIGKILL`.
  | Signal(i32)
  deriving (Eq, Debug)
// Traits: Eq, Display, Debug

/// Why a program could not be run or used.
pub type ProcessError = { program: String, problem: ProcessProblem } deriving (Eq, Debug)
// Traits: Eq, Display, Debug, CanRetry

/// What went wrong with a program.
pub type ProcessProblem =
  /// There is no such program.
  | NotFound

  /// This program may not run it.
  | NotAllowed

  /// The folder to start in is not there.
  | NoFolder(String)

  /// It did not end with the exit code 0. `errors` is what it wrote to its error output,
  /// with `U+FFFD` for bytes that are no UTF-8.
  | Failed { exit: Exit, errors: String }

  /// It wrote more bytes than `most_bytes` of its command.
  | TooMuchOutput(usize)

  /// It ran longer than `within` of its command.
  | TimedOut(Duration)

  /// It reads no more input.
  | InputEnded

  /// Its output is not UTF-8.
  | NotText

  /// Another problem, with the message of the system.
  | Other(String)
  deriving (Eq, Debug)
// Traits: Eq, Debug
```

### Tests

```ml
/// Runs `body` without running any program, for a test. `answer` gets each command, also each one
/// of a pipe, and says how it ended and what it wrote, or why it does not run. It answers for one
/// program after the other, also if several tasks ask. A program that is started has written
/// everything at once, and what is written to it goes nowhere. As with a real one, only an output
/// that is `Kept` can be read, more than `most_bytes` of it is a failure, and so is writing after the
/// end of the input.
///
/// ```ml
/// import std/system/processes (Command)
///
/// test "the branch is read from Git" {
///   with processes.answered(fn(command) {
///     assert(command.arguments() == ["branch"])
///     Ok(processes.prints("main\n"))
///   })
///   assert(processes.output(Command.new("git", ["branch"])) == Ok("main\n"))
/// }
/// ```
///
/// Also known as `mock`, `fake`.
fn answered[T, E](
  answer: fn(Command) -> Result[Finished, ProcessProblem] does E,
  body: fn() -> T does (Processes, E),
) -> T does E

/// A program that ended with the exit code 0 and wrote this text, as an answer for `answered`.
fn prints(text: String) -> Finished
```

### Functions of `Process`

```ml
/// What the program writes to its standard output, as it comes: `for line in
/// process.output_stream().lines()? { }`. A program waits when nobody reads the last 64 KiB.
///
/// Also known as `stdout`.
fn output_stream[E](process: Process) -> Stream[Array[u8], (Processes, Fail[ProcessError], E)]

/// What the program writes to its standard error.
///
/// Also known as `stderr`.
fn error_stream[E](process: Process) -> Stream[Array[u8], (Processes, Fail[ProcessError], E)]

/// The input of the program, after what its command has for it:
/// `process.input().write_text("yes\n")?`. Writing waits while the program reads nothing.
/// `end_input` ends it.
///
/// Also known as `stdin`.
fn input[E](process: Process) -> Writer[(Processes, Fail[ProcessError], E)]

/// Ends the input of the program, for which programs such as `sort` wait.
///
/// Also known as `close_stdin`.
fn end_input(process: Process) -> Unit does Processes

/// Ends the input of the program, and waits until it has ended. What it writes meanwhile and nobody
/// reads is kept, up to `most_bytes` of its command, so it does not wait for somebody who reads it.
/// Fails if the program had to be stopped for a limit; every exit code is a result.
fn wait(process: Process) -> Exit does Processes, Fail[ProcessError]

/// Tells the program something with a signal: `server.signal(HangUp)`.
///
/// Also known as `kill`, `send_signal`.
fn signal(process: Process, signal: ProcessSignal) -> Unit does Processes
```

### Functions of `Command`

```ml
/// A program and its arguments. `program` is a name, which is looked for in the folders of `PATH`,
/// or a path with a `/`, which starts at `folder` as well, unless it starts at the root. It starts in
/// `folder`, or in that of this program, and gets the
/// environment variables of this program and `variables`, or `only_these_variables`. With more than
/// `most_bytes` in one of its outputs that are `Kept`, or after `within`, it is stopped, and that
/// is a failure. `Command.new("git", ["status"], folder: Some("shop"), within:
/// Some(duration"10s"))`
///
/// Also known as `exec`, `spawn`, `system`, `subprocess`.
fn new(
  program: String,
  arguments: Array[String],
  folder: Option[String] = None,
  variables: Array[(String, String)] = [],
  only_these_variables: Bool = false,
  input: ProcessInput = Empty,
  output: Destination = Kept,
  errors: Destination = Kept,
  most_bytes: usize = 16777216,
  within: Option[Duration] = None,
) -> Command

/// `next`, which reads what `command` writes, as `command | next` in a shell. The system passes the
/// bytes on, so none of them come through this program. `next` says what is done with the output
/// and how long all of them may take. The `input` is that of the first one, so `next` has none of its
/// own.
///
/// Also known as `pipeline`, `chain`.
fn pipe(command: Command, next: Command) -> Command

/// The program that is asked for, for `processes.answered`.
fn program(command: Command) -> String

/// Its arguments, for `processes.answered`.
fn arguments(command: Command) -> Array[String]

/// The folder that it starts in, or `None` for that of this program, for `processes.answered`.
fn folder(command: Command) -> Option[String]
```

## `std/system/random`
Random values that nobody can guess: they come from the secure source of the system, so they are
good for a password or a key as well as for a game.

```ml
import std/system/random

fn main() {
  let dice = random.between(1, 6)
  let greeting = random.pick(["Hello", "Hi", "Hey"]).unwrap_or("Hello")
  let code = random.text(8, "ABCDEFGHJKLMNPQRSTUVWXYZ23456789")
  assert(dice >= 1 && dice <= 6 && greeting.starts_with("H") && code.char_len() == 8)
}
```

```ml
/// Secure random values.
pub effect Random {
  /// Bytes, each of which has every value with the same chance.
  fn bytes(count: usize) -> Array[u8]
}
```

```ml
/// 64 random bits: a number that has every value of its type with the same chance.
///
/// Also known as `next_u64`, `int63`.
fn number() -> u64 does Random

/// A number from `low` to `high`, both included, each with the same chance. Panics if `low` is
/// larger than `high`.
///
/// Also known as `range`, `int`, `integer`, `next_int`, `randint`, `gen_range`.
fn between[N: Integer](low: N, high: N) -> N does Random

/// A number that is at least 0 and less than 1.
///
/// Also known as `next_float`, `random`.
fn float() -> f64 does Random

/// One of the elements, each with the same chance. `None` for an empty array.
///
/// Also known as `choice`, `choose`, `sample`.
fn pick[T](items: local Array[T]) -> Option[T] does Random

/// The elements in another order, each order with the same chance.
///
/// Also known as `permutation`, `randomize`.
fn shuffle[T](items: Array[T]) -> Array[T] does Random

/// Text with `length` characters, each one picked from `characters`. Panics if `characters` is
/// empty.
///
/// Also known as `string`, `token`, `alphanumeric`.
fn text(length: usize, characters: local String) -> String does Random

/// Runs `body` with values that follow from `seed` and are the same every time, on every target.
/// Only a test can call it: whoever knows the seed knows every value, so a password or a key made
/// with it would be no secret.
///
/// Also known as `with_seed`, `reproducible`.
fn seeded[T, E](seed: u64, body: fn() -> T does (Random, E)) -> T does Test, E
```

## `std/system/settings`
The settings of a service, read into a record: default values, a file, environment variables, and
the command line. What comes later replaces what an earlier one says. `std/system/args` is for a
command that people type.

```ml
import std/core/secret (Secret)
import std/encoding (Decode)
import std/system/env
import std/system/files
import std/system/settings (Settings)

type Config = { host: String, port: u16, token: Secret[String], log_file: Option[String] }
  deriving (Decode)

test "variables come after a file" {
  with env.in_memory(variables: [("SHOP_TOKEN", "x7f"), ("SHOP_LOG_FILE", "shop.log")])
  with files.in_memory(contents: [("shop.toml", "port = 80")])
  let config: Config = Settings.new()
    .default(.host, "localhost")
    .file("shop.toml", optional: true)
    .env("SHOP")
    .arguments()
    .read()?
  assert(config.port == 80 && config.log_file == Some("shop.log"))
}
```

`SHOP_LOG_FILE` and `--log-file` both fill `log_file`. All that is wrong is told at once, with its
place: a setting that is missing, a value that does not fit, and a name that no field has. What
is wrong with a `Secret` is told without its text.

Works only in native programs.

### Functions of `Settings`

```ml
/// No sources yet. The type of the record follows from what `read` gives.
fn new[T: Decode]() -> Settings[T]

/// The value of a setting that no later source has: `default(.port, 8080)`. `.pool.size` is the field
/// `size` of the record `pool`. A setting without a default has to come from another source, unless its
/// field is an `Option`.
fn default[T: Decode, V: Encode](
  settings: Settings[T],
  field: FieldOf[T, V],
  value: V,
) -> Settings[T]

/// The value of a secret that no later source has: `default_secret(.database_url, "postgres://localhost/shop")`.
/// Whoever sees the code knows it, so it is only for one that protects nothing, such as that of a
/// database on the own machine.
fn default_secret[T: Decode, V: Encode](
  settings: Settings[T],
  field: FieldOf[T, Secret[V]],
  value: V,
) -> Settings[T]

/// Adds a file in TOML, YAML, or JSON, as the end of its name says. With `optional: true`, one that is
/// not there says nothing, and so does an empty one. A record and a map have what all sources say about them, and a list
/// only what the last one says.
///
/// Also known as `from_file`, `with_file`, `load`.
fn file[T: Decode](
  settings: Settings[T],
  path: String,
  optional: Bool = false,
) -> Settings[T] does Files

/// The same as `file`, for the text of a file with this name.
fn text[T: Decode](settings: Settings[T], name: String, text: local String) -> Settings[T]

/// Adds environment variables. The field `database_url` is `SHOP_DATABASE_URL` with the prefix
/// `SHOP`, also if files call it `databaseUrl`, and so is the field `url` of the record `database`.
/// Text is taken as it is. A `Bool` is `true` or `false`, and a variant that holds nothing its name as
/// `std/system/args` writes it. The values of a list have a `,` between them, as in
/// `SHOP_HOSTS=a.example,b.example`, so none of them can have one in it. A map and a list of records can
/// only come from a file. An empty variable is `None` for an `Option`, and an empty list.
///
/// Also known as `from_env`, `environment`.
fn env[T](settings: Settings[T], prefix: String) -> Settings[T] does Env

/// Adds the arguments that the program was started with: `--database-url x` or `--database-url=x` for
/// `database_url`, with values as in the environment. A `Bool` without a value is `true`. A value that
/// begins with `--` needs the `=`.
///
/// Also known as `command_line`, `flags`, `args`.
fn arguments[T](settings: Settings[T]) -> Settings[T] does Env

/// The record that the sources make together, or everything that is wrong with them.
fn read[T: Decode](settings: Settings[T]) -> T does Fail[SettingsError]
```

### More

- `Settings[T]`, an opaque type. The sources so far, for a record of type `T`. Also known as `Config`, `Sources`.

```ml
/// Everything that is wrong with the settings. Its text has a line for each problem, and never the
/// text of a `Secret`.
pub type SettingsError = { problems: Array[SettingsProblem] } deriving (Eq, Debug)
// Traits: Eq, Display, Debug, CanRetry

/// One thing that is wrong with a setting, and where the value came from: `defaults`, the path of a
/// file, `environment variable SHOP_PORT`, or `command line --port`. For a setting that is missing
/// it is `settings`.
pub type SettingsProblem = {
  source: String,
  place: String,
  problem: String,
} deriving (Eq, Debug)
// Traits: Eq, Display, Debug
```

## `std/system/tar`
Tar files: many files one after the other, as `tar` writes them, in a form that is read and
written from front to back. `std/system/zip` has the same names for the same things.

A `.tar.gz` is a tar file in `Gzip`: `tar.read(compress.unpack_stream(Gzip, bytes))`, and
`compress.writer(Gzip, out)` before `tar.create`.

```ml
import std/encoding/compress
import std/system/files (FileError, Files)
import std/system/tar (TarError)

fn back_up(folder: String, to: String) -> Unit does Files, Fail[FileError], Fail[TarError] {
  with file = files.write(to)?
  with packed = compress.writer(Gzip, file.writer())
  with archive = tar.create(packed)?
  archive.add_folder("backup", folder, leave_out: ["*.tmp"])?
}

test "a folder is there again" {
  with files.in_memory(contents: [("notes/a.txt", "Buy milk"), ("notes/b.tmp", "")])
  back_up("notes", "notes.tar.gz")?
  tar.extract(compress.unpack_stream(Gzip, files.parts("notes.tar.gz")), "again")?
  assert(files.read_text("again/backup/a.txt") == Ok("Buy milk"))
  assert(files.exists("again/backup/b.tmp") == Ok(false))
}
```

Works only in native programs.

### Functions of `TarWriter`

```ml
/// Adds a file. A name that ends with `/` is a folder, which needs one only if nothing is in it.
/// Without `changed`, the date is the start of 1970.
fn add[E](
  archive: TarWriter[E],
  name: String,
  bytes: Array[u8],
  changed: Option[Time] = None,
  executable: Bool = false,
) -> Unit does Fail[TarError], E

/// Adds a file of `size` bytes, which come one part after the other. The size stands before them,
/// so other than `size` bytes are a failure.
fn add_stream[E](
  archive: TarWriter[E],
  name: String,
  size: u64,
  bytes: Stream[Array[u8], E],
  changed: Option[Time] = None,
  executable: Bool = false,
) -> Unit does Fail[TarError], E

/// Adds the file at `path`, with its date and its permissions. It has to stay as it is meanwhile, because its size
/// stands before its bytes. So one of `/proc`, whose size the system does not say, is empty here.
fn add_file[E](
  archive: TarWriter[E],
  name: String,
  path: String,
) -> Unit does Files, Fail[TarError], Fail[FileError], E

/// Adds everything in the folder at `path`, with `name/` before each name, or nothing if `name` is
/// empty. Names that fit a pattern in `leave_out`, such as `.git` or `*.tmp`, are left out with all
/// that is in them. A link stays a link. A pipe, a socket, or a device is a failure: leave it out.
///
/// Also known as `recursive`.
fn add_folder[E](
  archive: TarWriter[E],
  name: String,
  path: String,
  leave_out: Array[String] = [],
) -> Unit does Files, Fail[TarError], Fail[FileError], E
```

### More

- `TarWriter[E]`, an opaque type. A tar file that is written, one file after the other. `tar.create` makes one. `E` is what writing its bytes needs. One task at a time adds to it, because the bytes of two would be mixed: two at once are a panic, and a `Lock` of `std/async` around `archive.add(..)` lets them take turns. Also known as `TarOutputStream`.

```ml
/// One file, folder, or link in a tar file.
pub type TarEntry = {
  /// The path, with `/` between folders. That of a folder has no `/` at its end.
  name: String,
  kind: TarKind,

  /// Who may do what with it, as `Files.info` has it: `0o644`.
  permissions: u32,

  /// The bytes of a file, and 0 for everything else.
  size: u64,
  changed: Time,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// Why a tar file could not be read or written.
pub type TarError =
  /// The bytes are not a tar file, or not a whole one, with the reason.
  | NotTar(String)

  /// The name leads out of the folder, or is one that no file can have.
  | BadName(String)

  /// There is something in this form that is not known.
  | Unsupported { name: String, reason: String }

  /// The file with this name is broken.
  | Damaged { name: String, reason: String }

  /// The files have more bytes than the limit.
  | TooLarge { most_bytes: usize }
  deriving (Eq, Debug)
// Traits: Eq, Display, Debug, CanRetry

/// What something in a tar file is.
pub type TarKind =
  | PlainFile
  | Folder

  /// A symbolic link, and where it leads, seen from its folder.
  | Link(String)

  /// Another name for a file that came before, whose name is here.
  | HardLink(String)

  /// A device or a named pipe, which `extract` refuses.
  | Special
  deriving (Eq, Debug)
// Traits: Eq, Debug
```

```ml
/// Unpacks every file into `folder`, which is created if it is missing, with its date and its
/// permissions, except that others than the user may write nothing. A file that is there already is
/// replaced, and one of the archive is never there by half. Fails with `TooLarge` before the files
/// have more than `most_bytes` together. After a failure, the files before it are there.
///
/// Nothing leads out of the folder: such a name is a failure, and so is a link to something
/// outside. Links are made at the end, so that no file is written through one of them. A device is
/// a failure.
///
/// Also known as `untar`, `extractall`, `unpack`.
fn extract[E](
  bytes: Stream[Array[u8], E],
  folder: String,
  most_bytes: usize = 1073741824,
) -> Unit does Files, Fail[TarError], Fail[FileError], E

/// The files of a tar file, one after the other, each with the stream of its bytes. The bytes can
/// only be read before the next file; what nobody reads of them is passed over. Only one part of
/// them is in memory at a time.
///
/// ```ml
/// import std/system/files
/// import std/system/tar
///
/// fn main() {
///   for (entry, _) in tar.read(files.parts("backup.tar"))? {
///     print_line("${entry.name}: ${entry.size} bytes")
///   }
/// }
/// ```
///
/// Also known as `open`, `untar`, `TarInputStream`.
fn read[E](
  bytes: Stream[Array[u8], E],
) -> Stream[(TarEntry, Stream[Array[u8], (Fail[TarError], E)]), (Fail[TarError], E)]

/// Writes a tar file to `out`, without the whole of it in memory: `body` adds the files.
/// `with archive = tar.create(file.writer())?`, or, for an answer with files of the disk in it,
/// `tar.create(Writer.new(fn(bytes) out.write(bytes)))?`.
///
/// If adding a file fails in the middle of its bytes, so does everything after it, also the end.
///
/// It says nothing about the user of a file, so that two archives with the same files are the same.
///
/// Also known as `TarFile`, `make`.
fn create[T, E](
  out: Writer[E],
  body: fn(TarWriter[E]) -> T does (Fail[TarError], E),
) -> T does Fail[TarError], E

/// A tar file with these files, each with its name, for what fits into the memory.
fn pack(files: Array[(String, Array[u8])]) -> Array[u8] does Fail[TarError]
```

## `std/system/uuid`
UUIDs: 128 bits that name something, such as the row of a table, so that nobody has to ask which
names are taken.

```ml
import std/encoding (Decode, Encode)
import std/encoding/json
import std/system/uuid (Uuid)

type Note = { id: Uuid, text: String } deriving (Eq, Encode, Decode)

fn main() {
  let note = Note { id: Uuid.v7(), text: "Buy milk" }
  let written = json.encode(note)
  assert(json.decode(written) == Ok(note))
  assert(note.id != Uuid.v7())
}
```

- `Uuid`, an opaque type. A UUID, such as `0192f3c1-7c4e-7b0a-9d53-0c6a2b1e4f88`. The order is that of its text. Also known as `UUID`, `Guid`. Traits: `Eq`, `Ord`, `Display`, `Debug`, `FromColumn`, `ToSql`, `FromRow`, `Encode`, `Decode`, `Shaped`, `Arguments`, `ToHtml`.

```ml
/// Text that is not a UUID.
pub type UuidError = { text: String } deriving (Eq, Debug)
// Traits: Eq, Display, Debug, CanRetry
```

```ml
/// A new UUID of random bits (version 4), which says nothing about when it was made.
///
/// Also known as `v4`, `new_v4`, `random`, `generate`.
fn new() -> Uuid does Random

/// A new UUID that begins with the time (version 7). One that is made in a later millisecond is
/// larger, so new rows of a table are next to each other on the disk. Whoever sees it can read when
/// it was made.
///
/// Also known as `new_v7`, `sortable`, `ulid`.
fn v7() -> Uuid does Clock, Random

/// The UUID in which every bit is 0, for a place where one has to stand.
///
/// Also known as `empty`, `zero`.
fn nil() -> Uuid

/// Reads a UUID of any version: 32 digits and letters from `a` to `f`, large or small, in groups of
/// 8, 4, 4, 4, and 12 with `-` between them.
///
/// Also known as `from_string`, `from_str`.
fn parse(text: String) -> Uuid does Fail[UuidError]

/// Its 16 bytes, the first one of the text first.
///
/// Also known as `as_bytes`.
fn to_bytes(uuid: Uuid) -> Array[u8]

/// The UUID with these bytes, as `to_bytes` gives them. `None` for other than 16.
fn from_bytes(bytes: Array[u8]) -> Option[Uuid]
```

## `std/system/zip`
Zip files: what is in them, reading and writing one file of them after the other, and unpacking
them into a folder. `std/system/tar` has the same names for the same things.

A zip file can come from somebody who means harm: a name that leads out of the folder, two files
with one name or in the same bytes, and more bytes than a limit are failures.

```ml
import std/system/files (FileError, Files)
import std/system/zip (ZipError)

fn save_notes(path: String) -> Unit does Files, Fail[FileError], Fail[ZipError] {
  with file = files.write(path)?
  with archive = zip.create(file.writer())?
  archive.add("notes/today.txt", "Buy milk".to_bytes())?
}

test "a note is there again" {
  with files.in_memory
  save_notes("notes.zip")?
  let archive = zip.open_file("notes.zip")?
  assert(archive.entries().map(fn(entry) entry.name) == ["notes/today.txt"])
  archive.extract("unpacked")?
  assert(files.read_text("unpacked/notes/today.txt") == Ok("Buy milk"))
}
```

Works only in native programs.

### Functions of `ZipArchive`

```ml
/// The files and folders, in the order of the zip file.
///
/// Also known as `infolist`, `namelist`, `files`.
fn entries[E](archive: local ZipArchive[E]) -> Array[ZipEntry]

/// The bytes of the file `name`. Fails with `TooLarge` if it has more than `most_bytes`.
fn read[E](
  archive: ZipArchive[E],
  name: String,
  most_bytes: usize = 16777216,
) -> Array[u8] does Fail[ZipError], E

/// The bytes of the file `name` in parts of at most 64 KiB. Only the end says whether they are
/// those that were packed, so `Damaged` can come after all of them.
fn read_stream[E](
  archive: ZipArchive[E],
  name: String,
  most_bytes: usize = 1073741824,
) -> Stream[Array[u8], (Fail[ZipError], E)]

/// Unpacks every file into `folder`, which is created if it is missing, with its date, and with its permissions if the
/// zip file has them, except that others than the user may write nothing. A file that is there already is replaced, and one of the zip file is never
/// there by half. Fails with `TooLarge` before the files have more than `most_bytes` together. After a
/// failure, the files before it are there.
///
/// Links are made at the end, so that no file is written through one of them. One that leads out of the
/// folder is a failure.
///
/// Also known as `unzip`, `extractall`, `unpack`.
fn extract[E](
  archive: ZipArchive[E],
  folder: String,
  most_bytes: usize = 1073741824,
) -> Unit does Files, Fail[FileError], Fail[ZipError], E
```

### Functions of `ZipWriter`

```ml
/// Adds a file. A name that ends with `/` is a folder, which needs one only if nothing is in it.
/// Without `changed`, the date is the first one that a zip file can have.
///
/// Also known as `write`, `writestr`.
fn add[E](
  archive: ZipWriter[E],
  name: String,
  bytes: Array[u8],
  changed: Option[Time] = None,
  executable: Bool = false,
) -> Unit does Fail[ZipError], E

/// Adds a file whose bytes come one part after the other, for one of any size.
fn add_stream[E](
  archive: ZipWriter[E],
  name: String,
  bytes: Stream[Array[u8], E],
  changed: Option[Time] = None,
  executable: Bool = false,
) -> Unit does Fail[ZipError], E

/// Adds the file at `path`, with its date and its permissions.
///
/// Also known as `write`.
fn add_file[E](
  archive: ZipWriter[E],
  name: String,
  path: String,
) -> Unit does Files, Fail[ZipError], Fail[FileError], E

/// Adds everything in the folder at `path`, with `name/` before each name, or nothing if `name` is
/// empty. A name that is no UTF-8 is a failure, while a tar file takes it. Names that fit a pattern in `leave_out`, such as `.git` or `*.tmp`, are left out with all
/// that is in them. A link is a failure, and so is a pipe, a socket, or a device: leave them out,
/// or add what they lead to with `add_file`.
///
/// Also known as `write_dir`, `zip_folder`, `recursive`.
fn add_folder[E](
  archive: ZipWriter[E],
  name: String,
  path: String,
  leave_out: Array[String] = [],
) -> Unit does Files, Fail[ZipError], Fail[FileError], E
```

### More

- `ZipArchive[E]`, an opaque type. A zip file that is read. `E` is what reading its bytes needs. Also known as `ZipFile`, `ZipReader`.
- `ZipWriter[E]`, an opaque type. A zip file that is written, one file after the other. `zip.create` makes one. `E` is what writing its bytes needs. One task at a time adds to it, because the bytes of two would be mixed: two at once are a panic, and a `Lock` of `std/async` around `archive.add(..)` lets them take turns. Also known as `ZipOutputStream`.

```ml
/// One file in a zip file, or a folder.
pub type ZipEntry = {
  /// The path, with `/` between folders. That of a folder ends with `/`.
  name: String,
  is_folder: Bool,

  /// Whether it is a program, on a system that says so with permissions.
  is_executable: Bool,
  size: u64,

  /// How many bytes it takes in the zip file.
  packed_size: u64,

  /// When it was changed last, if the zip file says so. Old programs write their local time.
  changed: Option[Time],
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// Why a zip file could not be read or written.
pub type ZipError =
  /// The bytes are not a whole zip file, with the reason.
  | NotZip(String)

  /// The name leads out of the folder, or is one that no file can have.
  | BadName(String)

  /// The name is there twice.
  | Repeated(String)

  /// There is no file with this name.
  | Missing(String)

  /// The file with this name is kept in a way that this module does not read.
  | Unsupported { name: String, reason: String }

  /// The bytes of the file with this name are broken.
  | Damaged { name: String, reason: String }

  /// The files have more bytes than the limit.
  | TooLarge { most_bytes: usize }
  deriving (Eq, Debug)
// Traits: Eq, Display, Debug, CanRetry
```

```ml
/// Opens a zip file that is in memory.
///
/// Also known as `from_bytes`, `parse`.
fn open(bytes: Array[u8]) -> ZipArchive[()] does Fail[ZipError]

/// Opens a zip file on the disk. Only its list is read now, and each file when it is asked for.
fn open_file(
  path: String,
) -> ZipArchive[(Files, Fail[FileError])] does Files, Fail[FileError], Fail[ZipError]

/// Opens a zip file of `size` bytes that is somewhere else, such as in an object storage. `read_at`
/// gives as many bytes of it as it is asked for, from a position on, and is never asked for bytes
/// behind the end.
fn open_with[E](
  size: u64,
  read_at: kept fn(u64, usize) -> Array[u8] does E,
) -> ZipArchive[E] does Fail[ZipError], E

/// Writes a zip file to `out`, without the whole of it in memory: `body` adds the files, and the
/// list of them comes after it. `with archive = zip.create(file.writer())?`
///
/// For an answer that has files of the disk or rows of a table in it, the writer needs room for them:
/// `zip.create(Writer.new(fn(bytes) out.write(bytes)))?`.
///
/// Also known as `ZipFile`, `make`, `compress`.
fn create[T, E](
  out: Writer[E],
  body: fn(ZipWriter[E]) -> T does (Fail[ZipError], E),
) -> T does Fail[ZipError], E

/// A zip file with these files, each with its name, for what fits into the memory.
fn pack(files: Array[(String, Array[u8])]) -> Array[u8] does Fail[ZipError]
```

## `std/testing`
What only tests can do: try a block with many values, and expect a panic.

```ml
import std/testing (any, assert_panics, every_case, one_of, random_cases)

fn half(number: i32) -> i32 {
  if number % 2 != 0 { panic("${number} is odd") }
  number / 2
}

test "an odd number has no half" {
  assert(assert_panics { half(3) }.contains("3 is odd"))
}

test "a half and a half is the whole, for each small pair" {
  every_case {
    let left = one_of([0, 2, 4])
    let right = one_of([0, 2, 4])
    assert(half(left) + half(right) == half(left + right))
  }
}

test "twice the half is the number, for many numbers" {
  random_cases(1000) {
    let number: i16 = any()
    let even = number.to_i32() * 2
    assert(half(even) * 2 == even)
  }
}
```

`every_case` runs its block for every way in which its choices can go, and `random_cases` for many ways by
chance. In both, `one_of`, `any`, and `array_of` choose a value, a function of your own that calls them has
`does Choices`, and a failure shows the values in the order in which they were chosen. A package can write
more of this kind: it handles `Choices`, and has `panic_of`, `seed`, `note`, and `remark`.

```ml
/// Marks functions that only a test can call. It has no operations, so nothing can handle it, and it
/// stays visible in every caller up to a `test`, which has it. `main` cannot have it.
pub effect Test {}

/// Types whose values can be made up. `deriving (Arbitrary)` writes it for records and sum types.
pub trait Arbitrary {
  /// Makes a value of this type from `Choices`. With only zeros, it should be the simplest one.
  fn arbitrary() -> Self does Choices
}

/// The choices that a case of a test is made of. A test and its helpers choose with `one_of`, `any`, and
/// `array_of`. The operations are for functions like these, and for whoever handles them, as
/// `every_case` does.
pub effect Choices {
  /// A number from 0 to `most`. 0 should stand for what is simplest: `every_case` begins with it,
  /// and after a failure `random_cases` looks for smaller numbers.
  fn choose(most: u64) -> u64

  /// Says that all choices up to the `made` that belongs to it are for one value.
  fn begin(part: Part) -> Unit

  /// Says that the value of the last `begin` is there. A failure shows the text of each value that is no
  /// part of another one.
  fn made(text: kept fn() -> String) -> Unit

  /// Ends this case, which does not count.
  fn give_up() -> Never
}

/// What some choices that belong together are for.
pub type Part =
  /// A value.
  | Whole
  /// An element of an array whose length is the first choice of the value around it. After a failure,
  /// arrays become shorter one element at a time. By chance, an element is as varied as a value that
  /// stands alone, however many come before it.
  | Element
  deriving (Eq)
// Traits: Eq

/// What `one_of` can choose from: arrays, and ranges of whole numbers.
pub trait Choosable {
  type Item

  /// How many there are.
  fn choosable_count(local self) -> usize

  /// The one at a place, which counts from 0 and is smaller than the count.
  fn choosable_at(local self, place: usize) -> Self.Item
}
```

```ml
/// Runs `body`, which has to panic, and gives the message of the panic.
///
/// The `defer` expressions that are pending in `body` do not run, as in a program that panics.
///
/// Also known as `assert_throws`, `expect_panic`, `should_panic`.
fn assert_panics[T, E](body: fn() -> T does E) -> String does Test, E

/// Says what the test does now. Whoever looks at a test that did not end in time sees the last text,
/// after `it did not end within 60 seconds`. An empty text takes it away.
///
/// Also known as `progress`.
fn note(text: local String) -> Unit does Test

/// Runs `body`, and gives the message of the panic that ended it, or `None` if there was none. It is
/// for functions that try many inputs, as `every_case` does; a test that expects a panic has
/// `assert_panics`.
///
/// Also known as `catch_unwind`.
fn panic_of[T, E](body: fn() -> T does E) -> Option[String] does Test, E

/// Adds a line below the result of the test, also if it passes.
///
/// Also known as `warn`, `log`.
fn remark(text: local String) -> Unit does Test

/// The number of `asterion test --seed`, or 0 without it. What a test makes up follows from it.
fn seed() -> u64 does Test

/// Any value of a type with `Arbitrary`, which the place of the call says, as in `let events: Array[Event] = any()`.
/// By chance, values at the edges, such as the largest number and an empty text, come more often than others.
///
/// Also known as `arbitrary`, `generate`.
fn any[T: Arbitrary + Debug]() -> T does Choices

/// An array of what `make` gives. Its length is one of `lengths`, an array or a range, so a test
/// says how large its arrays are: `array_of(0..=3) { any() }`, or `array_of([0, 1, 5000]) { one_of(kinds) }`.
///
/// Also known as `vec`, `list_of`, `sized`.
fn array_of[C: Choosable[Item = usize], T: Debug, E](
  lengths: C,
  make: fn() -> T does (Choices, E),
) -> Array[T] does Choices, E

/// Goes on only if `condition` is true. Otherwise this case ends here and does not count: it did not
/// pass and did not fail. If few cases of a test count, its result says how many, and a test without any fails.
///
/// Also known as `precondition`, `given`, `discard`, `filter`.
fn assume(condition: Bool) -> Unit does Choices

/// One of `items`, an array or a range, such as `one_of([Owner, Guest])` and `one_of(0..=100)`. Put what is
/// simplest first: a failing case is made simpler towards it. By chance, one that is there twice comes twice as often,
/// and of a large range the first and the last ones and those near the beginning come most. Panics if there is none.
///
/// ```ml
/// import std/testing (Choices, every_case, one_of)
///
/// type Order = { cents: i64, coupon: i64 } deriving (Debug)
///
/// fn order() -> Order does Choices {
///   let cents = one_of([1, 99, 10000])
///   Order { cents, coupon: one_of(0..=cents.min(5)) }
/// }
///
/// test "a coupon is never more than the price" {
///   every_case {
///     let Order { cents, coupon } = order()
///     assert(coupon <= cents)
///   }
/// }
/// ```
///
/// Also known as `pick`, `element`, `sampled_from`, `frequency`, `between`.
fn one_of[C: Choosable[Item = T], T: Debug](items: C) -> T does Choices

/// Runs `body` once for every way in which its choices can go, in the order of the values: the last
/// choice changes first. A choice can depend on the ones before it. There are no random numbers.
/// The block can fail in up to four ways.
///
/// ```ml
/// import std/testing (any, every_case, one_of)
///
/// fn may_write(role: String, is_retired: Bool) -> Bool { role != "guest" && !is_retired }
///
/// test "nobody writes to a retired app" {
///   every_case {
///     let role = one_of(["owner", "editor", "guest"])
///     let is_retired: Bool = any()
///     if is_retired { assert(!may_write(role, is_retired)) }
///   }
/// }
/// ```
///
/// If there are more than `most` cases, the test fails and says how many there are at least. `only`
/// is for looking at one case, and comes from the message of a failure. A variable outside of the block keeps what
/// earlier cases did to it, so what has to be new for each case, such as a database, is made inside of the block.
///
/// Also known as `parametrize`, `table_test`, `cartesian`, `product`, `combinations`.
fn every_case[W: Display, X: Display, Y: Display, Z: Display, E](
  most: usize = 10000,
  only: Array[u64] = [],
  body: fn() -> Unit does (Choices, Fail[W], Fail[X], Fail[Y], Fail[Z], E),
) -> Unit does Test, E

/// Runs `body` with choices by chance until `count` cases counted, and fails with a simple case for which it
/// panics or fails. They are the same ones every time, unless `asterion test --seed` gives another
/// seed. In the first case, each value is the simplest one.
/// The block can fail in up to four ways.
///
/// ```ml
/// import std/testing (any, random_cases)
///
/// test "the order of a sum" {
///   random_cases(1000) {
///     let a: i16 = any()
///     let b: i16 = any()
///     assert(a.wrapping_add(b) == b.wrapping_add(a))
///   }
/// }
/// ```
///
/// After a failure, up to `most_tries` simpler cases are tried, and one with thousands of choices counts as several. A case that chooses more than `most_choices` numbers
/// is a failure, because its values may have no end. `only` is for looking at one case, and comes from the message
/// of a failure. A variable outside of the block keeps what earlier cases did to it, so what has to be new for each
/// case, such as a database, is made inside of the block.
///
/// Also known as `property`, `forall`, `quickcheck`, `proptest`, `fuzz`.
fn random_cases[W: Display, X: Display, Y: Display, Z: Display, E](
  count: usize,
  most_tries: usize = 5000,
  most_choices: usize = 100000,
  only: Array[u64] = [],
  body: fn() -> Unit does (Choices, Fail[W], Fail[X], Fail[Y], Fail[Z], E),
) -> Unit does Test, E
```

## `std/text/encodings`
Text in the encodings of old programs. Everything new is UTF-8, which `String.from_bytes` reads.

```ml
import std/text/encodings

// A line of a file that may be in either.
fn line(bytes: Array[u8]) -> String {
  String.from_bytes(bytes).unwrap_or_else(fn() encodings.from_windows_1252(bytes))
}

assert(line([84, 101, 101, 58, 32, 53, 32, 128]) == "Tee: 5 €")
```

```ml
/// The text of bytes in Windows-1252, which old programs of Windows write in Western Europe, and Excel when it is
/// asked for a plain CSV. Text in Latin-1 (ISO 8859-1) is the same but for control characters that nobody uses,
/// so this is for both, as in browsers. Each byte is a character of its own, so bytes that come in parts
/// can be read part by part. Nothing in the bytes says that they are in this encoding: `String.from_bytes` gives
/// `None` for most of them, and somebody has to know the rest.
///
/// ```ml
/// import std/text/encodings
///
/// let bytes: Array[u8] = [74, 252, 114, 103, 101, 110, 58, 32, 53, 32, 128]
/// assert(String.from_bytes(bytes) == None)
/// assert(encodings.from_windows_1252(bytes) == "Jürgen: 5 €")
/// ```
///
/// Also known as `latin1`, `iso_8859_1`, `cp1252`.
fn from_windows_1252(bytes: local Array[u8]) -> String
```

## `std/text/html`
HTML that a service writes itself. No value can change what stands around it: `<` in a value is shown
as `<`, and begins nothing.

```ml
import std/text/html

let guests = ["Ada", "<script>"]
let rows = guests.map(fn(name) html"<li>${name}</li>")
let page = html"<ul class=\"guests\">${rows}</ul>"
assert("${page}" == "<ul class=\"guests\"><li>Ada</li><li>&lt;script&gt;</li></ul>")
```

A page that does something in the browser is made with `std/web/page`.

### Functions of `Html`

```ml
/// Pieces one after the other. An array of them can also stand in a `${}`.
///
/// ```ml
/// import std/text/html (Html)
///
/// assert("${Html.join([html"<br>", html"<hr>"])}" == "<br><hr>")
/// ```
///
/// Also known as `concat`.
fn join(pieces: Array[Html]) -> Html
```

### More

- `Html`, an opaque type. HTML. `html"..."` makes it, and `"${page}"` is its text. Traits: `Eq`, `Display`, `Debug`, `ToHtml`.
- `HtmlPart`, an opaque type. What stands in a `${}` of `html"..."`.

```ml
/// Types whose values can stand in a `${}` of `html"..."`. An own type says so with
/// `impl ToHtml for Price { fn to_html(self) -> HtmlPart { html"<b>${self.cents} ct</b>".to_html() } }`.
pub trait ToHtml {
  /// What `self` is in HTML.
  fn to_html(self) -> HtmlPart
}
```

```ml
/// Makes HTML of a template such as `html"<p class=\"note\">${text}</p>"`. A value can stand where an
/// element has text, and in an attribute between quotes. Anywhere else it would be a part of the
/// language of the page, so the template is a panic there, whatever the value is: in a tag, in an
/// attribute without quotes, in `script`, `style`, and comments, and in an attribute whose value is
/// code, such as `onclick`. A script reads a value from an attribute, such as `data-price`.
///
/// A value cannot make an address, such as that of `href`, lead anywhere but to the web, to `mailto:`,
/// or to `tel:`. If it begins with another scheme, such as `javascript:`, it becomes `about:invalid`.
/// In `style`, a value is a word or a number, such as `red` or `12`. One with other characters, such as
/// `;` or `(`, could add a rule, and becomes `invalid`.
///
/// A template ends where text can go on, so that it can stand in another one.
fn html(fragments: Array[String], values: Array[HtmlPart] from ToHtml) -> Html

/// Text that is HTML already, such as what another library made. Nothing of it is changed, so it
/// must not have anything in it that somebody else could write.
fn trusted(text: String) -> Html
```

## `std/text/regex`
Regular expressions: patterns for parts of a text.

```ml
import std/text/regex

let log = "2026-12-24 start, 2027-01-31 stop"
let date = regex"(?<year>\d{4})-(?<month>\d\d)-\d\d"
assert(date.find(log).map(fn(found) found.text()) == Some("2026-12-24"))
assert(date.find_all(log).filter_map(fn(found) found.named("year")) == ["2026", "2027"])
assert(date.replace(log, fn(found) found.group(2).unwrap_or("")) == "12 start, 01 stop")
```

`${text}` stands for the characters of a text, whatever they mean in a pattern. A `*` after it repeats only the last
of them, so all of it is repeated with `(?:${text})*`. A pattern in `${}` is repeated whole.

The syntax is that of the Rust crate `regex`. A search takes a time that grows with the length of the
text and never faster, whatever the pattern and the text are. `find_all`, `replace`, and `split` search
again after each match, so for a few unusual patterns, such as `.*[^A-Z]|[A-Z]`, their time grows with
the square of it.

In a browser, only patterns work that have to fit a whole text, as for checking a field: they start
with `^`, end with `$`, and have between them characters, classes such as `[0-9]`, `.`, groups, and one
`*`, `+`, or `?` at most. A `\` stands only before a sign, as in `\.`. Another pattern stops the program when it is
made, and says so.

- `Regex`, an opaque type. A pattern. `regex"..."` makes one, and `Regex.parse` makes one of a text that is not in the code. Also known as `Pattern`, `RegExp`, `Re`. Traits: `Eq`, `Debug`, `ToRegex`.
- `RegexPart`, an opaque type. What stands in a `${}` of `regex"..."`.
- `Match`, an opaque type. A part of a text that a pattern fits, with its groups. A group is a part of the pattern between `(` and `)`, and has a name if it begins with `?<name>`. Traits: `Eq`, `Debug`.

```ml
/// Why a text is not a pattern.
pub type RegexError = { pattern: String, problem: String } deriving (Eq, Debug)
// Traits: Eq, Display, Debug, CanRetry

/// Types whose values can stand in a `${}` of `regex"..."`.
pub trait ToRegex {
  /// What the value is in a pattern.
  fn to_regex(self) -> RegexPart
}
```

```ml
/// The pattern that a text is, or what is wrong with it.
///
/// ```ml
/// import std/text/regex (Regex)
///
/// assert(Regex.parse("(").is_err())
/// ```
///
/// Also known as `compile`, `new`.
fn parse(pattern: String) -> Regex does Fail[RegexError]

/// The pattern in a template such as `regex"\w+@\w+\.com"`. A backslash needs no second one, but
/// `\\$` is a dollar sign, because `\$` is only `$`. A text in `${}` stands for itself, whatever
/// is in it, and a pattern in `${}` stays a pattern. The compiler checks a pattern without `${}`;
/// another one that is wrong stops the program.
///
/// ```ml
/// import std/text/regex
///
/// let name = "a.b"
/// let number = regex"[0-9]+"
/// assert(regex"^${name}:${number}$".is_match("a.b:42"))
/// assert(!regex"^${name}:${number}$".is_match("axb:42"))
/// ```
fn regex(fragments: Array[String], values: Array[RegexPart] from ToRegex) -> Regex

/// The part of the text.
fn text(found: local Match) -> String

/// How many characters come before the match, as `String.take` counts them.
fn start(found: local Match) -> usize

/// How many characters come before the end of the match.
fn end(found: local Match) -> usize

/// What the group with a number stands for, counted from 1 by the `(` in the pattern; 0 is the whole
/// match. `None` if it stands for nothing, as `(b)` in `a|(b)` for the text `a`, or if there is no such
/// group.
///
/// Also known as `capture`, `captures`.
fn group(found: local Match, number: usize) -> Option[String]

/// What the group with a name stands for. `None` if it stands for nothing, or if there is no such group.
fn named(found: local Match, name: local String) -> Option[String]

/// Whether some part of the text fits. A pattern between `^` and `$` has to fit all of it.
///
/// ```ml
/// import std/text/regex
///
/// assert(regex"^[0-9]+$".is_match("42"))
/// ```
///
/// Also known as `matches`, `test`, `match`.
fn is_match(pattern: local Regex, text: local String) -> Bool

/// The first match, or `None`.
///
/// Also known as `search`, `exec`, `captures`, `match`.
fn find(pattern: local Regex, text: local String) -> Option[Match]

/// All matches from the left. They never overlap.
///
/// Also known as `match_all`, `scan`, `captures_iter`, `findall`, `finditer`.
fn find_all(pattern: local Regex, text: local String) -> Array[Match]

/// The text with what `change` gives in place of each match.
///
/// ```ml
/// import std/text/regex
///
/// assert(regex"(\w+) (\w+)".replace("Ada Lovelace", fn(name) {
///   "${name.group(2).unwrap_or("")}, ${name.group(1).unwrap_or("")}"
/// }) == "Lovelace, Ada")
/// ```
///
/// Also known as `replace_all`, `gsub`, `sub`.
fn replace[E](
  pattern: local Regex,
  text: local String,
  change: fn(Match) -> String does E,
) -> String does E

/// The pieces of the text between the matches, also empty ones.
///
/// ```ml
/// import std/text/regex
///
/// assert(regex"[,;] *".split("a, b;c") == ["a", "b", "c"])
/// ```
fn split(pattern: local Regex, text: local String) -> Array[String]
```

## `std/time`
Moments, dates, times of day, time zones, and lengths of time.

```ml
import std/time (Clock, TimeOfDay, Zone, duration, pattern)

/// When to remind somebody of an invoice: at 9 in the morning of the last day of the next month.
fn reminder(zone: Zone) -> String does Clock {
  let day = time.today(zone).plus_months(1).last_of_month()
  let moment = day.at(TimeOfDay.new(9, 0).expect("a time of day")).to_time(zone)
  let hours = moment.since(Clock.now()).round(duration"1h")
  "${day.format(pattern"${DayNumber} ${MonthName}")}, in ${hours}"
}
```

| Type | What it is | How to get to the others |
|---|---|---|
| `Time` | A moment, the same everywhere on earth | `time.to_local(zone)`, `later.since(earlier)` |
| `Duration` | A length of time | `time.plus(duration)`, `duration.times(3)` |
| `Date` | A day in a calendar | `date.at(time_of_day)`, `date.start_of_day(zone)` |
| `TimeOfDay` | What a clock shows | `time_of_day.to_duration()` |
| `LocalDateTime` | Both together, as they are shown somewhere | `shown.date`, `shown.time`, `shown.to_time(zone)` |
| `Zone` | What the clocks of a region show at each moment | `zone.offset_seconds(time)` |

### Functions of `Date`

```ml
/// The date with these numbers, the month from 1 to 12.
///
/// ```ml
/// import std/time (Date)
///
/// assert("${Date.new(2028, 2, 29)?}" == "2028-02-29")
/// assert(Date.new(2027, 2, 29).is_err())
/// ```
fn new(year: i32, month: i32, day: i32) -> Date does Fail[TimeError]

/// The date in a week of ISO 8601.
///
/// ```ml
/// import std/time (Date, Week, date)
///
/// assert(Date.from_week(Week { year: 2027, number: 5 }, day: Friday)? == date"2027-02-05")
/// ```
fn from_week(week: Week, day: Weekday = Monday) -> Date does Fail[TimeError]

/// Reads a date such as `2027-01-31`.
fn parse(text: String) -> Date does Fail[TimeError]

/// Reads a date in the form of a pattern. Panics if the pattern has no year, month, or day. Parts of the
/// time of day are read and left out.
///
/// ```ml
/// import std/time (Date, date, pattern)
///
/// let form = pattern"${DayNumber}.${MonthNumber}.${Year}"
/// assert(Date.parse_as("31.1.2027", form)? == date"2027-01-31")
/// ```
fn parse_as(text: String, pattern: local Pattern) -> Date does Fail[TimeError]

/// The text in the form of a pattern. Panics if the pattern has a part of the time of day or the offset,
/// which a date does not have.
fn format(date: local Date, pattern: local Pattern) -> String

/// The year. The year before 1 is 0.
fn year(date: local Date) -> i32

/// The month, from 1 to 12.
fn month(date: local Date) -> i32

/// The day of the month, from 1 to 31.
fn day(date: local Date) -> i32

/// The quarter of the year, from 1 to 4.
fn quarter(date: local Date) -> i32

/// The day of the week.
///
/// Also known as `day_of_week`.
fn weekday(date: local Date) -> Weekday

/// The week of ISO 8601.
///
/// ```ml
/// import std/time (date)
///
/// assert("${date"2027-01-01".week()}" == "2026-W53")
/// ```
///
/// Also known as `iso_week`, `week_of_year`.
fn week(date: local Date) -> Week

/// The date this many days later, or earlier if the number is negative. Panics if it is more than
/// 292,277 years from 1970.
///
/// Also known as `add_days`, `add`.
fn plus_days(date: local Date, count: i64) -> Date

/// The same day this many months later, or earlier if the number is negative. A month without that day
/// gives its last one: one month after the 31st of January is the 28th or 29th of February. So count
/// from the first date each time: `start.plus_months(2)` keeps the 31st, and going one month twice does
/// not. Panics if the date is out of range, as `plus_days` does.
///
/// ```ml
/// import std/time (date)
///
/// let start = date"2027-01-31"
/// let due = (1..=3).map(fn(count) start.plus_months(count)).to_array()
/// assert(due == [date"2027-02-28", date"2027-03-31", date"2027-04-30"])
/// ```
///
/// Also known as `add_months`.
fn plus_months(date: local Date, count: i32) -> Date

/// The same day this many years later, or earlier if the number is negative. The 29th of February
/// becomes the 28th in a year without one. Panics if the date is out of range, as `plus_days` does.
///
/// Also known as `add_years`.
fn plus_years(date: local Date, count: i32) -> Date

/// The Monday of the same week.
///
/// Also known as `start_of_week`.
fn first_of_week(date: local Date) -> Date

/// The first day of the same month.
///
/// Also known as `start_of_month`.
fn first_of_month(date: local Date) -> Date

/// The last day of the same month, from the 28th to the 31st.
///
/// Also known as `end_of_month`.
fn last_of_month(date: local Date) -> Date

/// The first day of the same quarter.
///
/// Also known as `start_of_quarter`.
fn first_of_quarter(date: local Date) -> Date

/// The date itself if it is this day of the week, or the next one that is.
///
/// ```ml
/// import std/time (date)
///
/// // The first Monday of a month, and the Monday after today.
/// assert(date"2027-05-20".first_of_month().on_or_after(Monday) == date"2027-05-03")
/// assert(date"2027-05-03".plus_days(1).on_or_after(Monday) == date"2027-05-10")
/// ```
///
/// Also known as `next`, `next_weekday`.
fn on_or_after(date: local Date, day: Weekday) -> Date

/// The date itself if it is this day of the week, or the last one before it that is.
///
/// ```ml
/// import std/time (date)
///
/// // The last Friday of a month.
/// assert(date"2027-05-20".last_of_month().on_or_before(Friday) == date"2027-05-28")
/// ```
///
/// Also known as `previous`, `last_weekday`.
fn on_or_before(date: local Date, day: Weekday) -> Date

/// The number of days from `earlier` to `later`, which is negative if `earlier` is the later one.
///
/// Also known as `days_between`, `days_until`, `sub`.
fn days_since(later: local Date, earlier: local Date) -> i64

/// The number of whole years from `earlier` to `later`, such as the age of a person, which is negative
/// if `earlier` is the later one. Who was born on the 29th of February is one year older on the 1st of
/// March of a year without it.
///
/// ```ml
/// import std/time (date)
///
/// let born = date"2000-05-20"
/// assert(date"2027-05-19".years_since(born) == 26 && date"2027-05-20".years_since(born) == 27)
/// ```
///
/// Also known as `age`, `years_between`.
fn years_since(later: local Date, earlier: local Date) -> i32
```

### Functions of `Duration`

```ml
/// This many microseconds. Panics if the number is negative, or so large that the result does not fit,
/// as the functions for the other units do. `duration"1s".try_times(count)` is for a number from
/// outside.
fn micros(count: i64) -> Duration

/// This many milliseconds. Panics as `micros` does.
fn millis(count: i64) -> Duration

/// This many seconds. Panics as `micros` does.
fn seconds(count: i64) -> Duration

/// This many minutes. Panics as `micros` does.
fn minutes(count: i64) -> Duration

/// This many hours of 60 minutes. Panics as `micros` does.
fn hours(count: i64) -> Duration

/// This many days of 24 hours. The day after some date is `date.plus_days(1)`, because a day can have
/// 23 or 25 hours where the clocks change. Panics as `micros` does.
fn days(count: i64) -> Duration

/// The length of time in microseconds.
///
/// Also known as `as_micros`.
fn to_micros(duration: local Duration) -> i64

/// The length of time in milliseconds, without the rest of the last one.
///
/// Also known as `as_millis`, `total_millis`.
fn to_millis(duration: local Duration) -> i64

/// The length of time in seconds, without the rest of the last one.
///
/// Also known as `as_seconds`, `total_seconds`.
fn to_seconds(duration: local Duration) -> i64

/// The length of time in seconds with their fraction, as metrics want it.
///
/// Also known as `as_secs_f64`.
fn to_seconds_f64(duration: local Duration) -> f64

/// The units of a length of time.
///
/// ```ml
/// import std/time (duration)
///
/// let left = duration"26h 5m".parts()
/// assert((left.days, left.hours, left.minutes) == (1, 2, 5))
/// ```
fn parts(duration: local Duration) -> DurationParts

/// `+`, or `None` if the sum does not fit.
fn try_add(duration: local Duration, other: local Duration) -> Option[Duration]

/// `-`, or `None` if the second one is longer.
///
/// ```ml
/// import std/time (Duration, duration)
///
/// let (limit, took) = (duration"5s", duration"8s")
/// assert(limit.try_sub(took).unwrap_or(Duration.zero()) == duration"0s")
/// ```
fn try_sub(duration: local Duration, other: local Duration) -> Option[Duration]

/// The length of time this many times. Panics if the number is negative or the result does not fit;
/// `try_times` gives `None` instead.
///
/// Also known as `mul`.
fn times(duration: local Duration, count: i64) -> Duration

/// `times`, or `None` if the number is negative or the result does not fit.
///
/// ```ml
/// import std/time (duration)
///
/// // A number that somebody else sent.
/// let seconds: i64 = 9223372036854775807
/// assert(duration"1s".try_times(seconds) == None)
/// ```
fn try_times(duration: local Duration, count: i64) -> Option[Duration]

/// One of `count` equal parts, without the rest of the last microsecond. Panics if `count` is not
/// positive.
///
/// ```ml
/// import std/time (duration)
///
/// assert(duration"1h".divided_by(8) == duration"7m 30s")
/// ```
///
/// Also known as `div`, `split`.
fn divided_by(duration: local Duration, count: i64) -> Duration

/// The nearest multiple of `to`, and the larger one of two that are equally near. Panics if `to` is
/// 0, or if the multiple does not fit. So a person does not see the microseconds of what was measured.
///
/// ```ml
/// import std/time (duration)
///
/// assert(duration"2m 31.468203s".round(duration"1s") == duration"2m 31s")
/// assert(duration"2m 31.468203s".round(duration"1m") == duration"3m")
/// ```
fn round(duration: local Duration, to: local Duration) -> Duration

/// The form of ISO 8601 with hours, minutes, and seconds, such as `PT1H30M`. It is what `Encode` writes and
/// what other programs know. There are no days in it, because a day of a calendar is not always 24 hours
/// long.
///
/// ```ml
/// import std/time (duration)
///
/// assert(duration"1d 90m".to_iso() == "PT25H30M")
/// ```
///
/// Also known as `to_iso8601`.
fn to_iso(duration: local Duration) -> String

/// Reads a length of time in the form of ISO 8601, such as `PT1H30M`, `PT0.25S`, or `P2W`: `P`, weeks and
/// days, `T`, and hours, minutes, and seconds. Seconds can have digits after a point, and those after the
/// microseconds are dropped. It has no years and months, which have no fixed length:
/// `date.plus_months(1)` counts those.
///
/// ```ml
/// import std/time (Duration, duration)
///
/// assert(Duration.parse("PT1H30M")? == duration"1h 30m")
/// assert("${Duration.parse("PT90M")?}" == "1h 30m")
/// ```
///
/// Also known as `from_iso`, `parse_iso`.
fn parse(text: String) -> Duration does Fail[TimeError]
```

### Functions of `LocalDateTime`

```ml
/// Reads a date and a time of day such as `2027-01-31T09:30:00`, also without the seconds, as a form in a
/// page sends it, and with digits after a point.
fn parse(text: String) -> LocalDateTime does Fail[TimeError]

/// Reads a date and a time of day in the form of a pattern. Panics if the pattern has no year, month, or
/// day. Parts of the time of day that are not in it are 0, and the offset is read and left out.
fn parse_as(text: String, pattern: local Pattern) -> LocalDateTime does Fail[TimeError]

/// The text in the form of a pattern. Panics if the pattern has the offset, which there is none of
/// without a zone.
fn format(shown: local LocalDateTime, pattern: local Pattern) -> String

/// The moment at which the calendars and clocks of a zone show this. Almost always there is one. If the
/// clocks show it twice, as in an hour in autumn, or jump over it, as in one in spring, `at_change`
/// says which moment it is. `to_times` is for a program that wants to ask.
///
/// ```ml
/// import std/time (LocalDateTime, Zone)
///
/// let stockholm = Zone.parse("Europe/Stockholm")?
/// let twice = LocalDateTime.parse("2027-10-31T02:30:00")?
/// assert("${twice.to_time(stockholm)}" == "2027-10-31T00:30:00.000000Z")
/// assert("${twice.to_time(stockholm, at_change: Later)}" == "2027-10-31T01:30:00.000000Z")
/// ```
fn to_time(shown: local LocalDateTime, zone: local Zone, at_change: AtChange = Usual) -> Time

/// The moments at which the calendars and clocks of a zone show this, the earliest first. Almost always
/// there is one. There is none in the hour that the clocks jump over in spring, and there are two in the
/// hour that they show twice in autumn.
///
/// ```ml
/// import std/time (LocalDateTime, Zone)
///
/// let missing = LocalDateTime.parse("2027-03-28T02:30:00")?
/// assert(missing.to_times(Zone.parse("Europe/Stockholm")?) == [])
/// ```
fn to_times(shown: local LocalDateTime, zone: local Zone) -> Array[Time]
```

### Functions of `Pattern`

```ml
/// RFC 3339 without a fraction and with the offset of the zone, such as `2027-01-31T09:30:00+01:00`.
/// `Time.parse` reads it, but for a time from before there were zones, whose offset has seconds.
fn rfc3339() -> Pattern
```

### Functions of `Time`

```ml
/// The microseconds from the start of 1970 in UTC to a moment.
///
/// Also known as `epoch_micros`.
fn to_unix_micros(time: local Time) -> i64

/// The moment this many microseconds after the start of 1970 in UTC.
fn from_unix_micros(micros: i64) -> Time

/// The whole milliseconds from the start of 1970 in UTC to a moment, rounded down.
///
/// Also known as `epoch_millis`, `get_time`.
fn to_unix_millis(time: local Time) -> i64

/// The moment this many milliseconds after the start of 1970 in UTC. Panics if it is more than
/// 292,277 years away; `try_from_unix_millis` is for a number from outside.
fn from_unix_millis(millis: i64) -> Time

/// `from_unix_millis`, or `None` if the moment is out of range.
fn try_from_unix_millis(millis: i64) -> Option[Time]

/// The whole seconds from the start of 1970 in UTC to a moment, rounded down.
///
/// Also known as `epoch_seconds`, `timestamp`.
fn to_unix_seconds(time: local Time) -> i64

/// The moment this many seconds after the start of 1970 in UTC, as in the `exp` of a token. Panics if
/// it is more than 292,277 years away; `try_from_unix_seconds` is for a number from outside.
fn from_unix_seconds(seconds: i64) -> Time

/// `from_unix_seconds`, or `None` if the moment is out of range.
fn try_from_unix_seconds(seconds: i64) -> Option[Time]

/// The moment that is `duration` later. Panics if it is out of range; `try_plus` gives `None` instead.
///
/// Also known as `add`.
fn plus(time: local Time, duration: local Duration) -> Time

/// `plus`, or `None` if the moment is out of range.
fn try_plus(time: local Time, duration: local Duration) -> Option[Time]

/// The moment that is `duration` earlier. Panics if it is out of range; `try_minus` gives `None`
/// instead.
///
/// Also known as `subtract`, `sub`.
fn minus(time: local Time, duration: local Duration) -> Time

/// `minus`, or `None` if the moment is out of range.
fn try_minus(time: local Time, duration: local Duration) -> Option[Time]

/// The length of time from `earlier` to `later`, and 0 if `earlier` is the later one.
///
/// This is for moments that mean something outside of the program, such as when an order came. How long
/// some code takes is `Clock.elapsed() - start`, because somebody can set the clock of the machine
/// meanwhile.
///
/// Also known as `duration_since`, `sub`.
fn since(later: local Time, earlier: local Time) -> Duration

/// The text of a moment in the form of a pattern, as the calendars and clocks of a zone show it.
///
/// Also known as `strftime`, `to_string`.
fn format(time: local Time, pattern: local Pattern, zone: local Zone) -> String

/// Reads a moment in the form of a pattern. If the pattern has `Offset`, the text says itself how far it
/// is from UTC. Otherwise it is what the clocks of `zone` show, and `at_change` is for an hour that they
/// show twice or not at all, as in `shown.to_time(zone)`. Panics if the pattern has no year, month, or
/// day. Parts of the time of day that are not in it are 0.
///
/// ```ml
/// import std/time (Time, Zone, pattern)
///
/// let form = pattern"${Day}/${Month}/${Year} ${Hour}:${Minute}"
/// let sent = Time.parse_as("31/01/2027 09:30", form, Zone.parse("Europe/London")?)?
/// assert("${sent}" == "2027-01-31T09:30:00.000000Z")
/// ```
///
/// Also known as `strptime`.
fn parse_as(
  text: String,
  pattern: local Pattern,
  zone: local Zone,
  at_change: AtChange = Usual,
) -> Time does Fail[TimeError]

/// Reads a moment in the form of RFC 3339, such as `2027-01-31T08:30:00.25Z` or
/// `2027-01-31T09:30:00+01:00`. Digits after the microseconds are dropped, and the second 60 is the
/// first one of the next minute.
///
/// ```ml
/// import std/time (Time)
///
/// assert(Time.parse("2027-01-31T09:30:00+01:00") == Time.parse("2027-01-31T08:30:00Z"))
/// assert(Time.parse("2027-01-31T08:30:00").is_err())
/// ```
fn parse(text: String) -> Time does Fail[TimeError]

/// The form of dates in the headers of HTTP, such as `Sun, 31 Jan 2027 08:30:00 GMT`, which has no parts
/// of a second.
fn to_http_date(time: local Time) -> String

/// Reads a date of HTTP in each of the three forms that RFC 9110 asks for: `Sun, 06 Nov 1994 08:49:37
/// GMT`, and from old programs `Sunday, 06-Nov-94 08:49:37 GMT` and `Sun Nov  6 08:49:37 1994`. The year
/// of two digits is the one in which the day of the week is right.
fn parse_http_date(text: String) -> Time does Fail[TimeError]
```

### Functions of `TimeOfDay`

```ml
/// The time of day with these numbers.
fn new(hour: i32, minute: i32, second: i32 = 0) -> TimeOfDay does Fail[TimeError]

/// Reads a time of day such as `09:30`, `09:30:00`, or `09:30:00.25`. Digits after the microseconds
/// are dropped, and the second 60 of a leap second is out of range.
fn parse(text: String) -> TimeOfDay does Fail[TimeError]

/// The start of a day on the clocks, `00:00:00`.
fn midnight() -> TimeOfDay

/// The hour, from 0 to 23.
fn hour(time: local TimeOfDay) -> i32

/// The minute, from 0 to 59.
fn minute(time: local TimeOfDay) -> i32

/// The second, from 0 to 59.
fn second(time: local TimeOfDay) -> i32

/// The microseconds of the second, from 0 to 999999.
fn micros(time: local TimeOfDay) -> i32

/// The length of time from midnight, on a day without a change of the clocks.
fn to_duration(time: local TimeOfDay) -> Duration

/// The time of day this long after midnight, or `None` if that is a day or more.
///
/// ```ml
/// import std/time (TimeOfDay, duration)
///
/// assert("${TimeOfDay.from_duration(duration"570m").expect("less than a day")}" == "09:30:00")
/// ```
fn from_duration(duration: local Duration) -> Option[TimeOfDay]
```

### Functions of `Weekday`

```ml
/// The number of the day in ISO 8601, from 1 for Monday to 7 for Sunday. Cron and some databases count Sunday as
/// 0, which is `day.number() % 7`.
///
/// Also known as `isoweekday`, `iso_weekday`, `to_number`, `getDay`.
fn number(day: local Weekday) -> i32

/// The day with a number from 1 for Monday to 7 for Sunday, or `None` for another number.
fn from_number(number: i32) -> Option[Weekday]
```

### Functions of `Zone`

```ml
/// The zone with a name such as `Europe/Stockholm`, written as the database writes it.
///
/// Also known as `named`, `of`, `get`, `find`.
fn parse(name: String) -> Zone does Fail[TimeError]

/// The zone of UTC, whose clocks never change.
fn utc() -> Zone

/// UTC and the zones of all places, in the order of their names, for a list to choose from. Some places
/// have an older name as well. A page has the zones that the browser lists.
///
/// Also known as `available`, `supported`, `list`.
fn all() -> Array[Zone]
```

### More

- `Date`, an opaque type. A day in the Gregorian calendar, such as a birthday or the day of an invoice. It is no moment: it starts at another one in each zone. `..` makes a range of days, which a `for` goes through and `to_array` makes a list of. ```ml import std/time (date) let days = date"2027-01-30"..=date"2027-02-02" assert(days.map(fn(day) day.day()).to_array() == [30, 31, 1, 2]) ``` Also known as `LocalDate`, `PlainDate`, `Day`. Traits: `Eq`, `Ord`, `Step`, `Display`, `Debug`, `FromColumn`, `ToSql`, `FromRow`, `Encode`, `Decode`, `Shaped`, `Arguments`, `Arbitrary`, `ToHtml`.
- `Duration`, an opaque type. A length of time, in microseconds and never negative. The longest one has 292,277 years. Two of them are added with `+` and subtracted with `-`, which is a panic if the second one is longer. ```ml import std/time (duration) let lesson = duration"45m" assert("${lesson.times(3) + duration"30s"}" == "2h 15m 30s") ``` Also known as `TimeDelta`, `TimeSpan`, `Interval`. Traits: `Eq`, `Ord`, `Add`, `Sub`, `Zero`, `Display`, `Debug`, `FromColumn`, `ToSql`, `FromRow`, `ToParts`, `Encode`, `Decode`, `Shaped`, `Arguments`, `Arbitrary`, `ToHtml`.
- `Pattern`, an opaque type. How the text of a date or a time looks, for people and for programs that want a form of their own. The tag `pattern` makes one: its parts are variants of `DatePart`, so the compiler finds one that does not exist, and everything between them stays as it is. ```ml import std/time (Time, Zone, pattern) let start = Time.parse("2027-01-31T08:30:00Z")? let shown = pattern"${WeekdayName}, ${DayNumber} ${MonthName} ${Year}, ${Hour}:${Minute}" assert(start.format(shown, Zone.parse("Europe/Stockholm")?) == "Sunday, 31 January 2027, 09:30") ``` Names are in English. What people of other countries write with numbers is a pattern as well, such as `pattern"${Day}.${Month}.${Year}"` or `pattern"${Month}/${Day}/${Year}"`. The library has no names of months in other languages: a program that needs them has an array of twelve, and takes the one at `day.month() - 1`. Also known as `DateFormat`, `DateTimeFormatter`, `strftime`. Traits: `Eq`, `Debug`.
- `Time`, an opaque type. A moment, counted in microseconds from the start of 1970 in UTC, up to 292,277 years before and after it. It has no hour and no date: these depend on the zone, as in `time.to_local(zone).time`. ```ml import std/time (Time, duration) let start = Time.parse("2027-01-31T09:30:00+01:00")? assert("${start.plus(duration"90m")}" == "2027-01-31T10:00:00.000000Z") ``` Also known as `Instant`, `Timestamp`, `DateTime`. Traits: `Eq`, `Ord`, `Display`, `Debug`, `FromColumn`, `ToSql`, `FromRow`, `ToParts`, `Encode`, `Decode`, `Shaped`, `Arguments`, `Arbitrary`, `ToHtml`.
- `TimeOfDay`, an opaque type. What a clock shows, from `00:00:00` to `23:59:59.999999`: the hours at which a shop opens, or the time in a calendar. It is no moment and no length of time. ```ml import std/time (TimeOfDay) let opens = TimeOfDay.new(9, 30)? assert(TimeOfDay.parse("08:15")? < opens && "${opens}" == "09:30:00") ``` Also known as `LocalTime`, `PlainTime`, `WallTime`. Traits: `Eq`, `Ord`, `Display`, `Debug`, `FromColumn`, `ToSql`, `FromRow`, `Encode`, `Decode`, `Shaped`, `Arguments`, `ToHtml`.
- `Zone`, an opaque type. A time zone of the database of the IANA. A native program brings the database along, so it needs no files of the system, and a page has that of the browser. A file or a table that keeps a time in the future keeps the date, the time, and the name of the zone, because a country can change its clocks until then. ```ml import std/time (Time, Zone) let stockholm = Zone.parse("Europe/Stockholm")? let moment = Time.parse("2027-07-01T08:30:00Z")? assert("${moment.to_local(stockholm)}" == "2027-07-01T10:30:00") ``` Also known as `TimeZone`, `Timezone`, `ZoneId`, `Tz`. Traits: `Eq`, `Ord`, `Display`, `Debug`, `FromColumn`, `ToSql`, `FromRow`, `Encode`, `Decode`, `Shaped`, `Arguments`.

```ml
/// The clocks of the machine.
///
/// ```ml
/// import std/time (Clock, Duration)
///
/// /// How long some work takes.
/// fn measured(work: fn() -> Unit) -> Duration does Clock {
///   let start = Clock.elapsed()
///   work()
///   Clock.elapsed() - start
/// }
/// ```
pub effect Clock {
  /// The moment of the call. Somebody can set the clock of the machine, so a later call can give an
  /// earlier moment: `Clock.elapsed` measures how long something takes. In a page it is as exact as the
  /// browser allows.
  /// also: utc_now
  fn now() -> Time

  /// The time since the program started, for measuring: it never goes back, and it goes on while the
  /// machine sleeps.
  /// also: monotonic, steady, performance, instant
  fn elapsed() -> Duration

  /// The zone of the machine, or of the browser, to show times as the clock of its user does: the one
  /// that the variable `TZ` names, or else the one that the system is set to, or UTC if there is none.
  /// Fails if that is no name of a zone, such as `CET-1CEST`, or if the browser does not know it.
  /// also: local_zone, system_default
  fn zone() -> Zone does Fail[TimeError]
}

/// A length of time in units, each as large as it can be: 90 minutes are 1 hour and 30 minutes.
pub type DurationParts = {
  days: i64,
  hours: i64,
  minutes: i64,
  seconds: i64,
  millis: i64,
  micros: i64,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// Why a text or numbers are not what a function of `std/time` reads.
///
/// ```ml
/// import std/time (Date)
///
/// assert(Date.parse("2027-02-30").map_err(fn(error) error.problem) == Err(OutOfRange))
/// ```
pub type TimeError = {
  text: String,
  /// What was asked for, with an example, such as "a date such as `2027-01-31`".
  form: String,
  problem: TimeProblem,
} deriving (Eq, Debug)
// Traits: Eq, Display, Debug, CanRetry

/// The kind of a `TimeError`.
pub type TimeProblem =
  /// The text has another form.
  | NotRead
  /// The form is right, but there is no such time, as with the 30th of February, the parts do not
  /// fit each other, as with a wrong day of the week, or it is too far away.
  | OutOfRange
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// What a calendar and a clock on the wall show together, such as the start of a meeting. Which moment it
/// is depends on the zone: `shown.to_time(zone)`.
///
/// ```ml
/// import std/time (TimeOfDay, Zone, date)
///
/// let meeting = date"2027-07-01".at(TimeOfDay.new(9, 30)?)
/// let moment = meeting.to_time(Zone.parse("Europe/Stockholm")?)
/// assert("${meeting}" == "2027-07-01T09:30:00" && "${moment}" == "2027-07-01T07:30:00.000000Z")
/// ```
///
/// Also known as `PlainDateTime`, `NaiveDateTime`, `DateTime`.
pub type LocalDateTime = { date: Date, time: TimeOfDay } deriving (Eq, Ord)
// Traits: Eq, Ord, Display, Debug, FromColumn, ToSql, FromRow, Encode, Decode, Shaped, Arguments, ToHtml

/// A piece of a date or a time in a pattern.
pub type DatePart =
  /// Four digits, such as `2027`, or a sign and at least six.
  | Year

  /// `07`
  | Month

  /// `7`
  | MonthNumber

  /// `July`
  | MonthName

  /// `Jul`
  | MonthShort

  /// `05`
  | Day

  /// `5`
  | DayNumber

  /// `Sunday`
  | WeekdayName

  /// `Sun`
  | WeekdayShort

  /// The week of ISO 8601, `27`.
  | WeekOfYear

  /// The year that the week belongs to, `2027`.
  | WeekYear

  /// From `00` to `23`.
  | Hour

  /// From `0` to `23`.
  | HourNumber

  /// From `1` to `12`, which needs `AmPm` as well.
  | Hour12

  /// `AM` or `PM`
  | AmPm
  | Minute
  | Second

  /// The three digits after the second.
  | Millis

  /// The six digits after the second.
  | Micros

  /// How far the clocks are ahead of UTC, such as `+01:00`, or `Z` if they are not.
  | Offset
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// A week of ISO 8601. The first week of a year is the one with the first Thursday, so the first days
/// of January can be in the last week of the year before.
pub type Week = { year: i32, number: i32 } deriving (Eq, Ord, Debug)
// Traits: Eq, Ord, Display, Debug

/// A day of the week. The week starts with Monday, as in ISO 8601.
///
/// Also known as `DayOfWeek`.
pub type Weekday =
  | Monday
  | Tuesday
  | Wednesday
  | Thursday
  | Friday
  | Saturday
  | Sunday
  deriving (Eq, Ord, Debug)
// Traits: Eq, Ord, Display, Debug

/// Which moment is meant where the clocks of a zone change.
pub type AtChange =
  /// The first of the two moments that show the same, and for a time that the clocks jump over, as much
  /// later as they jump: 02:30 becomes 03:30. Calendars do it like this.
  | Usual
  /// The first of the two moments, and as much earlier: 02:30 becomes 01:30.
  | Earlier
  /// The second of the two moments, and as much later.
  | Later
  deriving (Eq, Debug)
// Traits: Eq, Debug
```

```ml
/// Runs `body` while the clock stands still at `time`, for a test. `async.simulated` is for code that
/// waits: there, the clock goes on with everything that sleeps.
///
/// ```ml
/// import std/time (Time, Zone)
///
/// let start = Time.parse("2027-01-31T23:30:00Z")?
/// let zone = Zone.parse("Asia/Tokyo")?
/// assert("${time.clock_at(start) { time.today(zone) }}" == "2027-02-01")
/// ```
fn clock_at[T, E](
  time: Time,
  zone: Option[Zone] = None,
  body: fn() -> T does (Clock, E),
) -> T does E

/// The date of today in a zone. It is not the same day everywhere.
///
/// ```ml
/// import std/time (Clock, Date, Zone)
///
/// fn due(zone: Zone) -> Date does Clock {
///   time.today(zone).plus_months(1).last_of_month()
/// }
/// ```
fn today(zone: local Zone) -> Date does Clock

/// The date in a text of the program, such as `date"2027-01-31"`. The compiler checks it, so it cannot
/// fail. `Date.parse` reads a date from outside, and `Date.new` makes one from numbers.
fn date(text: Array[String], _values: Array[Never]) -> Date

/// The length of time in a text of the program, such as `duration"5s"` or `duration"1h 30m"`: whole numbers
/// with the units `d`, `h`, `m`, `s`, `ms`, and `us`, the largest first and each at most once. Seconds and
/// milliseconds can have digits after a point. The compiler checks it, so it cannot fail. Outside of the code,
/// a length of time has the form that `Duration.parse` reads.
///
/// ```ml
/// import std/time (duration)
///
/// assert(duration"1h 30m" == duration"90m")
/// ```
fn duration(text: Array[String], _values: Array[Never]) -> Duration

/// The date with a time of day.
///
/// Also known as `at_time`, `combine`.
fn at(date: Date, time: TimeOfDay) -> LocalDateTime

/// The first moment of a date in a zone. That is midnight, or the end of the jump where the clocks jump
/// over midnight. The day ends at `date.plus_days(1).start_of_day(zone)`, which can be 23 or 25 hours
/// later.
///
/// Also known as `at_start_of_day`.
fn start_of_day(date: local Date, zone: local Zone) -> Time

/// What the calendars and clocks of a zone show at a moment.
///
/// ```ml
/// import std/time (Time, Zone)
///
/// let shown = Time.parse("2027-01-31T23:30:00Z")?.to_local(Zone.parse("Asia/Tokyo")?)
/// assert("${shown.date}" == "2027-02-01" && shown.time.hour() == 8)
/// ```
///
/// Also known as `in_zone`, `at_zone`, `to_zone`, `in_utc`, `to_utc`.
fn to_local(time: local Time, zone: local Zone) -> LocalDateTime

/// Makes a pattern, as in `pattern"${Year}-${Month}-${Day}"`.
fn pattern(text: Array[String], parts: Array[DatePart]) -> Pattern

/// The seconds that the clocks of a zone are ahead of UTC at a moment: 3600 in Stockholm in winter, and
/// -18000 in New York.
fn offset_seconds(zone: local Zone, time: local Time) -> i64

/// The moment in a text of the program, such as `time"2027-01-31T08:30:00Z"`. The compiler checks it, so
/// it cannot fail. `Time.parse` reads a moment from outside.
///
/// ```ml
/// import std/time (Time)
///
/// /// The import of the module brings the tag, because both have the same name.
/// fn is_open(now: Time, end: Time = time"2027-02-01T00:00:00+01:00") -> Bool { now < end }
///
/// assert(is_open(time"2027-01-31T22:59:59Z") && !is_open(time"2027-01-31T23:00:00Z"))
/// ```
fn time(text: Array[String], _values: Array[Never]) -> Time
```

## `std/web/oauth`
OAuth 2 and OpenID Connect: signing in with an account elsewhere, taking tokens as an API, and asking other services
in the name of a program or of a person.

This module has what the ones below it share: a `Provider`, which has the accounts, an `App`, which is this program as
the provider knows it, and `client`, which asks providers and keeps what they say.

| Module | For |
|---|---|
| `std/web/oauth/sign_in` | People who sign in with an account at Google, Microsoft, or a Keycloak of your own |
| `std/web/oauth/bearer` | An API whose requests bring a token |
| `std/web/oauth/tokens` | Requests to other services that want a token |
| `std/web/oauth/pretend` | Tests, with a provider in memory |

```ml
import std/core/secret (Secret)
import std/crypto (Key)
import std/net/http (path)
import std/observe/log
import std/web/oauth (App, Provider)
import std/web/oauth/sign_in (SignIn)

fn main() {
  with log.to_standard_error
  let app = App.new(Provider.google(), "id", secret: Some(Secret.new("from Google")))
  let google = SignIn.new(app, "https://shop.example.com/sign-in/back", Key.new())
  with oauth.client
  http.serve("127.0.0.1:8080", fn(request) match (request.method, request.path()?) {
    (Get, path"/sign-in") => sign_in.start(google, request)?
    (Get, path"/sign-in/back") => {
      with found = sign_in.finish(google, request)
      let person = found.map_err(sign_in.refusal)?.person
      http.text("hello ${person.name.unwrap_or("you")}")
    }
    _ => http.not_found()
  })?
}
```

Works only in native programs.

### Functions of `Provider`

```ml
/// A provider that follows OpenID Connect, by its issuer: the address below which it has
/// `.well-known/openid-configuration`, written as the provider itself writes it. For an API that only checks
/// tokens, a provider of OAuth 2 that tells its addresses is enough (RFC 8414). Panics for what is no address, such as
/// an empty variable of the environment, so that a service does not start and then refuse everybody who signs in.
///
/// Also known as `oidc`, `discover`.
fn openid(issuer: String) -> Provider

/// Accounts of Google. The claim `hd` of a person is the domain of their organization: compare it if only one
/// organization may sign in, because everybody has an account at Google.
fn google() -> Provider

/// Accounts of Microsoft in the organization `tenant`, which is its id or its domain. `common` is every account,
/// `organizations` those of every organization, and `consumers` those of private people. With one of these three,
/// anybody can make an account that says any address for e-mail, so `has_checked_email` is false, and only
/// `person.key()` says who somebody is.
/// Panics for an empty `tenant`.
///
/// Also known as `azure`, `entra`.
fn microsoft(tenant: String) -> Provider

/// Accounts of GitHub, which has OAuth 2 and no OpenID Connect: the person comes from its API. The tokens of an app
/// of the kind `OAuth App` have no end.
fn github() -> Provider

/// Accounts of Apple. It says the name of a person only the first time that they sign in, and `App.apple_app` makes
/// its app. Its browser comes back with a form, so if `around.same_site` is around the routes,
/// `https://appleid.apple.com` has to be in its list. With such a form, browsers send no cookie of a session, so what a
/// visitor kept there does not go along when they sign in.
fn apple() -> Provider

/// The accounts of `realm` on a server with Keycloak, such as `https://id.example.com`. Its tokens for an API name
/// the API in `aud` only if the client has a mapper for its audience. Panics for an address that is none, and for an
/// empty `realm`.
fn keycloak(address: String, realm: String) -> Provider

/// The accounts of a tenant of Auth0, by its domain, such as `shop.eu.auth0.com`. Its tokens are for an API only if
/// the sign-in asks for one, with `more: [("audience", api)]`. Panics for a domain that is none.
fn auth0(domain: String) -> Provider

/// A provider with OAuth 2 that has no OpenID Connect and does not tell its addresses: `start` is where people sign
/// in, `tokens` where tokens come from, `keys` where its public keys are, and `user` where it says who has a token, as
/// `sub` or `id` beside `name`, `email`, and `picture`. `name` stands for its issuer, so it stays the same for ever:
/// `person.key()` has it. Panics if one of the first three is empty.
fn new(
  name: String,
  start: String,
  tokens: String,
  keys: Option[String] = None,
  user: Option[String] = None,
  scopes: Array[String] = [],
  secret_in_form: Bool = false,
) -> Provider
```

### Functions of `App`

```ml
/// The app with the id and the secret that the provider gave it. Without a secret it is one that people have on
/// their machines, as for the command line. White space around the two, as the line end of a file, is no part of them.
/// Panics if one is empty.
fn new(provider: Provider, id: String, secret: Option[Secret[String]] = None) -> App

/// The app that signs with its own key in place of a secret, whose public half the provider has: nobody can take it
/// from the provider, and it is never sent. `key` is `TokenKey.signing(key, id)` of `std/crypto/jwt`, with the id of the
/// app as the issuer and with the name that the provider knows the key by. Panics for another issuer, and for a key that
/// only checks tokens.
///
/// Also known as `private_key_jwt`.
fn with_key(app: App, key: TokenKey) -> App

/// The app with this id (`Services ID`) of a team at Apple, which has no secret but a key: the file that Apple gives
/// once, read with `PrivateKey.from_pem`, and its id. `None` if it is a key of another kind than Apple has.
fn apple_app(id: String, team: String, key: PrivateKey, key_id: String) -> Option[App]
```

### More

- `Provider`, an opaque type. A service that has the accounts of people or of programs and gives tokens for them. What each does in its own way is inside. Also known as `IdentityProvider`, `Issuer`, `AuthorizationServer`. Traits: `Eq`, `Debug`.
- `App`, an opaque type. This program as a provider knows it. It never shows its secret. Also known as `Client`, `ClientCredentials`. Traits: `Debug`.
- `ProviderAnswer`, an opaque type. For a handler of `OAuth`: what a provider says.
- `ProviderQuestion`, an opaque type. For a handler of `OAuth`: what a provider is asked.

```ml
/// Why something with a provider did not work. No text of it has a secret or a token.
pub type OAuthError =
  /// The person said no, or went back.
  | Cancelled

  /// The browser came back without having started here, or too late, or twice.
  | NotStarted

  /// The browser came back from another provider than the one that it was sent to: this one was expected, and that one
  /// came.
  | WrongIssuer(String, String)

  /// The provider refused, with a code such as `invalid_grant` and its words.
  | Refused(String, String)

  /// The ID token does not hold.
  | BadToken(TokenError)

  /// The ID token belongs to another attempt, or the answers of the provider are about two people.
  | WrongPerson

  /// The person signed in at the provider longer ago than `max_age` allows.
  | TooLongAgo

  /// The provider was not reached, or answered with something that is no answer.
  | NoAnswer(HttpError)

  /// The provider answered, but this is missing or wrong.
  | Unreadable(String)

  /// The provider has no address for this.
  | NotOffered(String)

  /// This address does not start with `https://`, so others could read what goes there, or it has a password in it.
  | NotSecure(String)

  /// The person did not say yes in time.
  | TooLate
  deriving (Eq, Debug)
// Traits: Eq, Display, Debug, CanRetry

/// Asking providers. `oauth.client` is its handler, and `pretend.oauth` of `std/web/oauth/pretend` in a test. Programs
/// use `sign_in`, `bearer`, and `tokens`, which ask. Its operations are for a handler, and can change.
pub effect OAuth {
  fn ask_provider(question: ProviderQuestion) -> ProviderAnswer does Fail[OAuthError]
}
```

```ml
/// Runs `body`, which can ask providers. It stands in `main`, around the whole program, so that all share what it keeps:
/// addresses, keys, and tokens, at most 10,000 answers. A request takes at most 10 seconds, and its answer has at most
/// 1 MiB. Tasks that ask the same at the same time share one request, which goes on if one of them is cancelled.
///
/// What is old is renewed behind the requests that use it, so none of them waits for a provider that is slow, and one
/// that is away is not noticed for hours.
///
/// ```ml
/// import std/net/http (Request, Response)
/// import std/observe/log
/// import std/web/oauth (OAuth)
///
/// fn answer(_request: Request) -> Response does OAuth { http.text("hello") }
///
/// fn main() {
///   with log.to_standard_error
///   with oauth.client
///   http.serve("127.0.0.1:8080", answer)?
/// }
/// ```
///
/// Also known as `connect`.
fn client[T, E](body: fn() -> T does (OAuth, E)) -> T does Http, Async, Clock, Random, E
```

## `std/web/oauth/bearer`
Taking tokens as an API: a function that checks the token of each request, and that answers those without
a good one as RFC 6750 says.

```ml
import std/net/http (Refusal, Request, Response, path)
import std/time (Clock)
import std/web/oauth (OAuth, Provider)
import std/web/oauth/bearer (Bearer, Guard)

fn orders() -> Response does Bearer, Fail[Refusal] {
  bearer.needs("orders:read")?
  http.text("none for ${Bearer.access().subject.unwrap_or("nobody")}")
}

fn guard() -> Guard {
  Guard.new(Provider.openid("https://id.example.com"), "https://orders.example.com")
}

fn answer(request: Request) -> Response does OAuth, Clock, Fail[Refusal] {
  with bearer.required(guard(), request)?
  match (request.method, request.path()?) {
    (Get, path"/orders") => orders()?
    _ => http.not_found()
  }
}
```

Works only in native programs.

- `Guard`, an opaque type. How an API checks tokens. Traits: `Debug`.

```ml
/// Who asks, and what they may do.
pub type TokenAccess = {
  /// The person, by the id at the provider. In a token that a program has in its own name it is the program, and most
  /// providers then write the same as in `client`: compare the two where only a person may do something.
  subject: Option[String],
  /// The app that asks.
  client: Option[String],
  /// What the token is good for.
  scopes: Array[String],
  /// Everything else that the token says, by the names of the claims.
  more: Array[(String, Value)],
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// The token of the request that is answered. `required` is its handler, and a test can have its own.
pub effect Bearer {
  /// Who asks, and what they may do.
  fn access() -> TokenAccess
}
```

```ml
/// Checks tokens of `provider` with its keys: signed ones (JWT, RFC 9068), which need no request for each. A token holds
/// until its end, also if the provider ended it before.
///
/// `audience` is the name that the provider has for this API (`aud`), so that no token for another service counts here. It
/// is not the id of an app that signs people in. `leeway` is how much the clock of the provider may differ. Panics for an
/// empty `audience`.
///
/// Also known as `verifier`, `jwt`.
fn new(provider: Provider, audience: String, leeway: Duration = duration"60s") -> Guard

/// Checks tokens by asking the provider about each as `app` (RFC 7662), for tokens that only it can read, or whose end
/// has to count soon. It is asked about the same token again after `lives`. Its answer has to name `audience`, as a token
/// of `new` has to.
///
/// Also known as `introspection`.
fn asking(app: App, audience: String, lives: Duration = duration"30s") -> Guard

/// Runs `body` for a request whose token holds, and refuses every other one: with 401 without a token or with one that
/// does not hold, with 400 for two of them, and with 503 while the provider cannot be asked. The header
/// `www-authenticate` says why.
///
/// Also known as `authenticate`, `protect`.
fn required[E](
  guard: Guard,
  request: Request,
  body: fn() -> Response does (Bearer, E),
) -> Response does OAuth, Clock, Fail[Refusal], E

/// Refuses with 403 unless the token of the request is good for `scope`.
///
/// Also known as `has_scope`, `authorize`.
fn needs(scope: String) -> Unit does Bearer, Fail[Refusal]

/// The access that the token in the header `authorization` gives, for a web socket or where `required` does not fit. A
/// token in the address of a request is not taken, because addresses are written down in many places.
fn access_of(guard: Guard, request: Request) -> TokenAccess does OAuth, Clock, Fail[Refusal]
```

## `std/web/oauth/pretend`
A provider for tests, which runs in the test and needs no network: it signs in whoever the test says, and checks what a
real one checks. It takes the place of any `Provider`, at the same addresses.

```ml
import std/async
import std/core/secret (Secret)
import std/crypto (Key)
import std/net/http (Request, path)
import std/system/random
import std/web/oauth (App, Provider)
import std/web/oauth/pretend (Pretend)
import std/web/oauth/sign_in (SignIn)

test "somebody signs in" {
  with random.seeded(7)
  with async.simulated

  let app = App.new(Provider.google(), "id", secret: Some(Secret.new("a secret")))
  let back = "https://shop.test/in/back"
  let google = SignIn.new(app, back, Key.new())
  let service = fn(request: Request) match (request.method, request.path()?) {
    (Get, path"/in") => sign_in.start(google, request)?
    (Get, path"/in/back") => {
      with found = sign_in.finish(google, request)
      let person = found.map_err(sign_in.refusal)?.person
      http.text("hello ${person.name.unwrap_or("you")}")
    }
    _ => http.not_found()
  }

  let ada = pretend.person("7", "Ada", "ada@shop.test")
  with pretend.oauth([Pretend.new(app, [back], [ada])])
  let started = http.answer(service, Request.new(Get, "/in"))
  let answer = http.answer(service, pretend.agree(started, "7"))
  assert(answer.read_text()? == "hello Ada")
}
```

Works only in native programs.

### Functions of `Pretend`

```ml
/// The provider of `app`, which sends browsers back to the addresses `backs` and nowhere else after they signed in. After
/// they signed out it sends them to any address, for which a real one has a list as well. Its tokens are good for `lives`.
fn new(
  app: App,
  backs: Array[String],
  people: Array[Person],
  lives: Duration = duration"10m",
) -> Pretend

/// The key of `there`, for tokens that a test makes itself.
fn signing_key(there: Pretend) -> TokenKey
```

### More

- `Pretend`, an opaque type. A provider that knows one app and some people. Traits: `Debug`.

```ml
/// Somebody with an account, whose address for e-mail was checked. At GitHub, `subject` is a number.
fn person(subject: String, name: String, email: String) -> Person

/// A token of `there` for an API, as `bearer.required` takes it: for `subject`, for the API with the name `audience`, and
/// good for `scopes`.
fn token_for(
  there: Pretend,
  subject: String,
  audience: String,
  scopes: Array[String],
) -> String does Clock, Random

/// Runs `body` with the providers `there` as the only thing that can be reached, and with `oauth.client` around it. Two
/// with the same `Provider` are one provider that knows two apps.
///
/// `main` can have it as well, in place of `oauth.client` while a service is developed: `pretend.agree` then answers
/// for the browser in a route that only such a program has. All that the service asks others is answered here.
///
/// `instead` is asked first about each request, and its answer counts if it gives one: for another service that the
/// program asks, and for a provider that is away, as in
/// `instead: Some(fn(_) Some(http.empty(status: 503)))`.
///
/// Also known as `mock`, `fake`.
fn oauth[T, E](
  there: Array[Pretend],
  instead: Option[fn(Request) -> Option[Response] does E] = None,
  body: fn() -> T does (OAuth, Http, E),
) -> T does Async, Clock, Random, E

/// What the browser of `subject` sends to the service after they signed in at the provider: the request that the second
/// route of `sign_in.routes` waits for, with the cookies of `started`, the answer that sent them there. Panics if the
/// provider does not send them back, as for an address that it does not have in its list.
fn agree(started: Response, subject: String) -> Request does Http

/// The same for somebody who said no.
fn decline(started: Response) -> Request does Http

/// The request with the cookies that `answer` sets, beside those that it has, and without those that it ends, as a browser
/// sends it next.
///
/// Also known as `cookie_jar`, `follow`.
fn with_cookies_of(request: Request, answer: Response) -> Request
```

## `std/web/oauth/sign_in`
Signing people in with their account at a provider (OpenID Connect, and OAuth 2 for GitHub), with the code flow, PKCE,
`state`, and `nonce`, as RFC 9700 asks for.

```ml
import std/core/secret (Secret)
import std/crypto (Key)
import std/net/http (Refusal, Request, Response, path)
import std/system/random (Random)
import std/time (Clock)
import std/web/oauth (App, OAuth, Provider)
import std/web/oauth/sign_in (SignIn)
import std/web/sessions (Session)

fn google(key: Key, secret: Secret[String]) -> SignIn {
  let app = App.new(Provider.google(), "id", secret: Some(secret))
  SignIn.new(app, "https://shop.example.com/sign-in/google/back", key)
}

fn answer(
  request: Request,
  google: SignIn,
) -> Response does OAuth, Clock, Random, Session[Unit], Fail[Refusal] {
  match request.path()? {
    path"/sign-in/google" => sign_in.start(google, request).map_err(sign_in.refusal)?
    path"/sign-in/google/back" => {
      with found = sign_in.finish(google, request)
      match found {
        Ok(found) => {
          Session.start(found.person.key())
          http.redirect(found.to)
        }
        Err(Cancelled) => http.redirect("/")
        Err(problem) => Fail.raise(sign_in.refusal(problem))
      }
    }
    _ => http.not_found()
  }
}
```

What has to be known between the two requests is sealed in a cookie, so that a service needs no store for it.

Works only in native programs.

### Functions of `SignIn`

```ml
/// Signing in with `app`, whose browser comes back to the address `back`, such as
/// `https://shop.example.com/sign-in/google/back`, which the provider has to have in its list. Each provider needs one of
/// its own. `key` is the secret of the service, as `Key.parse` reads it.
///
/// - `scopes` are asked for besides those that say who somebody is.
/// - `more` are names and values for the start, such as `("prompt", "select_account")`, or `("max_age", "300")` for
///   something that only who signed in at the provider a moment ago may do. That is checked when the browser comes back.
///   Panics if `max_age` is no whole number, or if the provider has no ID token, as GitHub, because then nothing would be
///   checked.
/// - `renewing` asks for tokens that `tokens.renewed` renews while the person is away.
/// - `lives` is how long a person has time.
/// - `pushed` sends the start to the provider before the browser goes there (RFC 9126), so that nobody at the browser
///   sees or changes it. Where the provider says that it wants this, it is done without asking.
fn new(
  app: App,
  back: String,
  key: Key,
  scopes: Array[String] = [],
  more: Array[(String, String)] = [],
  renewing: Bool = false,
  lives: Duration = duration"10m",
  pushed: Bool = false,
) -> SignIn
```

### Functions of `Person`

```ml
/// The text by which a program knows this person: the subject and the issuer, which stay the same for ever.
fn key(person: Person) -> String

/// What the provider says under this name, such as `hd` of Google.
fn claim(person: Person, name: String) -> Option[Value]
```

### More

- `SignIn`, an opaque type. How people sign in at one provider. Traits: `Debug`.

```ml
/// Somebody with an account at a provider.
///
/// Also known as `User`, `Profile`, `UserInfo`.
pub type Person = {
  /// The provider, by its issuer.
  issuer: String,

  /// Who it is there. It stays the same, while a name and an address can change or go to somebody else.
  subject: String,
  name: Option[String],
  email: Option[String],

  /// Whether the provider says that it checked that the address belongs to the person. An address that nobody checked
  /// says nothing, and must not lead to an account that is there already.
  has_checked_email: Bool,

  /// The address of a picture.
  picture: Option[String],

  /// Everything that the provider says, by the names of its claims.
  more: Array[(String, Value)],
} deriving (Eq, Debug, Codec)
// Traits: Eq, Debug, Encode, Decode

/// Somebody who came back from the provider.
pub type Returned = {
  person: Person,
  /// For requests to the services of the provider. Most programs need none.
  tokens: Tokens,
  /// The path of this service that the person wanted to go to.
  to: String,
} deriving (Eq, Debug)
// Traits: Eq, Debug
```

```ml
/// The person in an ID token that somebody else asked for, as a program on a phone or a button of the provider does, after
/// its signature, its issuer, its audience, and its times were checked, with a minute for clocks that differ. The token has
/// to be for `app`. `nonce` is what it was asked for with: without one, whoever sees a token can use it until it ends.
/// `asked_by` are the ids of your other apps that ask for tokens for this one, as the one for Android at Google, which
/// the token names (`azp`).
///
/// Also known as `verify_id_token`, `one_tap`.
fn check(
  app: App,
  token: Secret[String],
  nonce: Option[String] = None,
  asked_by: Array[String] = [],
) -> Person does OAuth, Clock, Fail[OAuthError]

/// Who has these tokens, as the provider says when it is asked: for tokens of `tokens.on_device`, and for a name that can
/// have changed. A sign-in has the person already.
///
/// Also known as `user_info`, `me`.
fn person_of(app: App, tokens: Tokens) -> Person does OAuth, Fail[OAuthError]

/// Answers the browser that comes back from the provider with `body`, which gets the person, or why there is none. It is for
/// the path of the address that `SignIn.new` has, and for the method that the provider uses: `Post` for Apple, and `Get` for
/// all others. Another method gets 405.
fn finish[E](
  sign_in: SignIn,
  request: Request,
  body: fn(Result[Returned, OAuthError]) -> Response does (OAuth, Clock, Random, Fail[Refusal], E),
) -> Response does OAuth, Clock, Random, E

/// What the browser of somebody gets for a failed sign-in: 502 if nobody can sign in at the moment, and otherwise 403, or
/// 400 for `NotStarted`. Nothing in it is from the provider: what went wrong is for the log of the service, as
/// `Refusal.with_cause` says.
fn refusal(error: OAuthError) -> Refusal

/// The two routes of a sign-in. `Get` at `path` starts it: a link to `/sign-in/google?to=/orders` leads to the provider,
/// and after it to `body`, with the person or why there is none, and with `to`, which is only ever a path of this
/// service. `body` also hears why nobody could be sent there.
fn routes[X: Display + CanRetry, E](
  sign_in: SignIn,
  path: String,
  body: kept fn(Request, Result[Returned, OAuthError]) -> Response does (
    OAuth,
    Clock,
    Random,
    Fail[Refusal],
    Fail[X],
    E,
  ),
) -> Array[Route[(OAuth, Clock, Random, E)]]

/// Sends the browser to the provider to sign out there as well, and from there to `to`, a whole address that the provider
/// has in its list. `id` is the ID token of the sign-in, without which some providers ask the person first. Where a
/// provider offers no signing out, as Google, the browser goes to `to` at once. The own session of the service ends with
/// `Session.stop`.
///
/// Also known as `end_session`, `logout`.
fn sign_out(
  app: App,
  id: Option[Secret[String]],
  to: String,
) -> Response does OAuth, Fail[OAuthError]

/// Sends the browser to the provider, from where it comes back to the address of the sign-in, which `finish` answers. Where
/// the person wanted to go is `to` in the query of the request, as in a link to `/sign-in/google?to=/orders`.
///
/// ```ml
/// import std/net/http (Refusal, Request, Response, path)
/// import std/system/random (Random)
/// import std/time (Clock)
/// import std/web/oauth (OAuth)
/// import std/web/oauth/sign_in (SignIn)
/// import std/web/sessions (Session)
///
/// fn answer(
///   request: Request,
///   google: SignIn,
/// ) -> Response does OAuth, Clock, Random, Session[Unit], Fail[Refusal] {
///   match request.path()? {
///     path"/sign-in" => sign_in.start(google, request).map_err(sign_in.refusal)?
///     path"/sign-in/back" => {
///       with found = sign_in.finish(google, request)
///       let found = found.map_err(sign_in.refusal)?
///       Session.start(found.person.key())
///       http.redirect(found.to)
///     }
///     _ => http.not_found()
///   }
/// }
/// ```
fn start(
  sign_in: SignIn,
  request: Request,
) -> Response does OAuth, Clock, Random, Fail[OAuthError]
```

## `std/web/oauth/tokens`
Tokens for requests to other services: in the name of this program, in that of a person who signed in, and for a
program that has no browser.

```ml
import std/async (Async)
import std/net/http (Client, Http, HttpError)
import std/time (Clock)
import std/web/oauth (App, OAuth)
import std/web/oauth/tokens (TokenService)

fn waiting(app: App) -> Array[String] does Http, OAuth, Clock, Async, Fail[HttpError] {
  let address = "https://parcels.example.com"
  with tokens.sent_to(TokenService.new(app, address, scopes: ["parcels:read"]))
  Client.new(address).get("/waiting")?.read_json()?
}
```

A provider says which service a token is for if it is asked in its own way: `more: [("resource", address)]` by
RFC 8707, and `more: [("audience", name)]` for Auth0 and Keycloak.

Works only in native programs.

- `TokenService`, an opaque type. Another service that this program asks in its own name. Also known as `ClientCredentials`, `ServiceAccount`. Traits: `Debug`.

```ml
/// What a provider gives for an account. The tokens are secrets: `tokens.access.reveal()` is for the one header that
/// needs it, and `seal` makes a text to keep.
pub type Tokens = {
  /// What requests to an API have in their header `authorization`. Only the API can read it.
  access: Secret[String],
  /// When `access` ends, if the provider says it.
  expires: Option[Time],
  /// What new tokens are asked for with, if the provider gave it.
  refresh: Option[Secret[String]],
  /// The ID token of OpenID Connect, which signing out at the provider needs.
  id: Option[Secret[String]],
  /// What the tokens are good for.
  scopes: Array[String],
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// What a person needs to say yes on another machine.
pub type DeviceCode = {
  /// What they type there.
  code: String,
  /// Where they go.
  address: String,
  /// An address that has the code already, for a QR code or a link.
  link: Option[String],
  /// Until when.
  expires: Time,
} deriving (Eq, Debug)
// Traits: Eq, Debug
```

```ml
/// The tokens as a text for a session in a store or for a column of a table, which only `Tokens.open` with the same key
/// reads.
///
/// Also known as `encrypt`, `serialize`.
fn seal(tokens: Tokens, key: Key) -> String does Random

/// The tokens in a text of `seal`, or `None` if another key sealed it or somebody changed it.
///
/// Also known as `decrypt`, `deserialize`.
fn open(text: String, key: Key) -> Option[Tokens]

/// The service at `address`, for which `app` gets tokens with `scopes`. Requests to this address and below it get one,
/// and nobody else. `more` are names and values that the provider wants besides.
fn new(
  app: App,
  address: String,
  scopes: Array[String] = [],
  more: Array[(String, String)] = [],
) -> TokenService

/// A token for a service in the name of this program (`client_credentials`). It is kept, and the next one comes a little
/// before its end, while the old one still works. All tasks that need one share one request.
fn token(service: TokenService) -> Tokens does OAuth, Fail[OAuthError]

/// Runs `body`, in which each request to the service has a token of `token`, unless it has the header `authorization`
/// already. If the service does not take a token that was good for a while, the request is sent once more with a new one.
/// A request that gets no token is not sent, and fails with `Other`.
///
/// Also known as `with_client_credentials`, `authorized`.
fn sent_to[T, E](
  service: TokenService,
  body: fn() -> T does (Http, E),
) -> T does Http, OAuth, Clock, E

/// The tokens of a person, renewed if they end within half a minute. Tasks of this program that do this at the same time
/// share one request and get the same tokens, also for providers that take each `refresh` only once. Keep what comes
/// back in place of the old ones. `Refused("invalid_grant", _)` says that the person has to sign in again.
///
/// If a service has several machines, two of them can renew the same tokens, and some providers then end all tokens of
/// the person, because one of the two could be a thief. A lock that they share is around this then, as
/// `locks.run` of `std/database/redis/locks`, with reading the tokens inside of it.
///
/// Also known as `refresh`.
fn renewed(tokens: Tokens, app: App) -> Tokens does OAuth, Clock, Fail[OAuthError]

/// Ends tokens before their time at the provider (RFC 7009), as when somebody takes a connection away. Those that are over
/// already are no failure.
fn revoke(tokens: Tokens, app: App) -> Unit does OAuth, Fail[OAuthError]

/// Tokens of a person for a program without a browser, as one for the command line (RFC 8628). `show` tells them where to
/// go and which code to type, and then the provider is asked until they agreed. Fails with `Cancelled` if they say no,
/// and with `TooLate`.
///
/// Also known as `device_flow`.
fn on_device[E](
  app: App,
  scopes: Array[String],
  show: fn(DeviceCode) -> Unit does E,
) -> Tokens does OAuth, Async, Clock, Fail[OAuthError], E
```

## `std/web/sessions`
What a service remembers of a browser: who is signed in, and what belongs to the visit, such as a basket.

```ml
import std/crypto (Key)
import std/net/http (Refusal, Request, Response, path)
import std/system/random (Random)
import std/time (Clock)
import std/web/sessions (Session, SessionSettings)

fn me() -> Response does Session[Unit] {
  match Session.current() {
    Some(found) => http.text("you are ${found.person}")
    None => http.redirect("/sign-in")
  }
}

fn answer(request: Request, key: Key) -> Response does Clock, Random, Fail[Refusal] {
  with sessions.in_cookie(SessionSettings.new(key), request)
  match (request.method, request.path()?) {
    (Get, path"/me") => me()
    _ => http.not_found()
  }
}
```

`in_cookie` needs nothing else. `in_store` keeps sessions where the program says, with one of these in
`main`, and the rest of the service stays as it is:

| In `main` | Where they are |
|---|---|
| `with sessions.in_database` | A table, which `sessions.postgres_migration()` or `sessions.sqlite_migration()` makes |
| `with sessions.in_redis` | Redis or Valkey |
| `with sessions.in_memory` | This process, for a test and for a service with one machine |

| | `in_cookie` | `in_store` |
|---|---|---|
| Room | About 2.8 kB of JSON | 64 KiB of JSON |
| Signing out | The browser forgets it, and a copy counts until its end | Over at once |
| Signing out everywhere | `since`, with a time in the account | `SessionStore.remove_all(person)` |
| Two requests at the same time | The answer that comes last wins | `update` loses nothing |

Works only in native programs.

### Around the answers

- `SessionSettings`, an opaque type. How long sessions live, and what their cookie is like. Traits: `Debug`.

```ml
/// Runs `body` with the session in the cookie, sealed so that nobody can read or change it. It needs no store. If a
/// session does not fit into a cookie, the request gets 500, and the log says how large it is.
///
/// Signing out makes the browser forget it, but whoever took a copy can use that until its end. `since` ends such
/// copies too: a session that began before the moment that it gives for its person does not count. So a program signs
/// somebody out everywhere when it writes `Clock.now()` into their account.
///
/// Of two requests at the same time, the answer that comes last says what is in the session. Where that loses
/// something, as with a basket in two tabs, `in_store` is right.
fn in_cookie[T: Codec, E](
  settings: SessionSettings,
  request: Request,
  since: Option[fn(String) -> Option[Time] does E] = None,
  body: fn() -> Response does (Session[T], E),
) -> Response does Clock, Random, E

/// Runs `body` with the session in the `SessionStore` of the program, by 32 random bytes in the cookie. A session
/// that is removed there is over at once.
///
/// If the store does not answer, the request gets 503, which is neither the answer to somebody who is not signed in, nor
/// the end of the service. If a session has more than 64 KiB, it gets 500. The log says why.
///
/// What a request keeps in a session that another one ended meanwhile is gone with it.
///
/// With `in_database`, code in `database.transaction` does nothing with `Session`: the store needs a connection of its own,
/// and in SQLite it waits for the end of that transaction, which waits for it, until the request gets 503.
fn in_store[T: Codec, E](
  settings: SessionSettings,
  request: Request,
  body: fn() -> Response does (Session[T], E),
) -> Response does SessionStore, Clock, Random, E
```

### In the code that answers

```ml
/// The session of the browser that sent the request. `T` is what the program keeps with it, such as a basket, or
/// `Unit` for nothing. A visitor who is not signed in has a session too, from the moment when something is kept
/// in it.
///
/// What it does is in the cookies of the answer, so an answer in parts has to begin after it.
pub effect Session[T] {
  /// Who is signed in.
  fn current() -> Option[SignedIn]

  /// Signs `person` in, who is always the same text for the same account. The session gets a new name, so that
  /// nobody who knew the old one gets in with it. What was kept for the visitor stays, and what belonged to
  /// another person goes.
  /// also: login
  fn start(person: String) -> Unit

  /// Ends the session in this browser, with all that is kept in it.
  /// also: logout, destroy
  fn stop() -> Unit

  /// What is kept. A value that does not fit `T` any more, as after an update of the program, is `None`.
  fn data() -> Option[T]

  /// Keeps `data` in place of what was there. If two requests do this at the same time, the later one counts.
  /// also: set, save, put
  fn keep(data: T) -> Unit

  /// Keeps what `next` makes of what is there at this moment, as `Session.update(fn(basket) ..)`. In a store,
  /// two requests at the same time both count, and `next` runs once more for one of them.
  fn update(next: kept fn(Option[T]) -> T) -> Unit

  /// Keeps a message for the next page that asks for it, such as `your order is on its way`. The last ten are
  /// kept.
  fn flash(message: String) -> Unit

  /// The messages for this page. The next one does not get them again.
  fn take_flash() -> Array[String]

  /// A text for a hidden field `form_token` of a form, which only a page of this service can have. It is
  /// another one each time.
  /// also: csrf_token
  fn form_token() -> String

  /// Whether `text` is one of `form_token` for this browser. `sessions.check_form` asks this.
  fn is_form_token(text: String) -> Bool
}

/// Somebody who is signed in.
pub type SignedIn = {
  /// Who it is: the text that `Session.start` was given.
  person: String,
  /// When they signed in.
  started: Time,
  /// The name of the session, which is no secret and which a store has for it. A program can end with it what
  /// belongs to a session, such as a stream.
  id: String,
} deriving (Eq, Debug)
// Traits: Eq, Debug
```

```ml
/// Refuses with 403 a form that does not come from a page of this service, which has the text of
/// `Session.form_token` in its field `form_token`, or a script in the header `x-form-token`.
/// `around.same_site` does the same with what browsers say of where a request comes from, and needs no field.
/// This one also works where a proxy takes those headers away.
///
/// Also known as `csrf`, `verify_csrf`.
fn check_form[T](request: Request) -> Unit does Session[T], Fail[Refusal]
```

### Where `in_store` keeps them

```ml
/// Where `in_store` keeps sessions. `in_database`, `in_redis`, and `in_memory` are its handlers, and a program can
/// have its own. It stands in `main`: each operation can fail, so a store that is away ends one request, and
/// not the service.
///
/// `id` is a digest of what the browser has, so that whoever reads the store cannot sign in with it.
pub effect SessionStore {
  fn find(id: String) -> Option[StoredSession] does Fail[SessionError]

  fn add(id: String, session: StoredSession) -> Unit does Fail[SessionError]

  /// Puts `after` in place of the value, if that is `before`, and says whether it was. So nobody writes over
  /// what somebody else wrote meanwhile. It is `false` for a session that is not there.
  fn change(id: String, before: String, after: String) -> Bool does Fail[SessionError]

  /// Notes that a session was used, if it is still there. It does not change the value.
  fn renew(id: String, used: Time, ends: Time) -> Unit does Fail[SessionError]

  /// Ends one session, as when a person signs out. Does nothing if it is not there.
  fn remove(id: String) -> Unit does Fail[SessionError]

  /// Signs a person out everywhere, as after a new password.
  fn remove_all(person: String) -> Unit does Fail[SessionError]
}

/// Why a session was not kept or not found.
pub type SessionError =
  /// The store does not answer, for this reason.
  | NoStore(String)
  deriving (Eq, Debug)
// Traits: Eq, Display, Debug, CanRetry

/// For a handler of `SessionStore`: a session as a store keeps it.
pub type StoredSession = {
  /// Who is signed in, or `None` for a visitor.
  person: Option[String],
  /// What the program and this module keep in it, as JSON.
  value: String,
  started: Time,
  used: Time,
  /// From when on it does not count and can be removed.
  ends: Time,
} deriving (Eq, Debug, Codec(unknown: Ignored))
// Traits: Eq, Debug, Encode, Decode
```

```ml
/// Handles `SessionStore` with the table of `migration`, so that every machine of a service knows who is signed in.
/// Each new session removes some that are over. What it asks is never a part of a transaction of the program.
///
/// ```ml
/// import std/database (Database, DatabaseError)
/// import std/web/sessions (SessionStore)
///
/// fn ready(service: fn() -> Unit does (SessionStore, Database)) -> Unit
///   does (Database, Fail[DatabaseError])
/// {
///   database.migrate([sessions.postgres_migration()])?
///   with sessions.in_database
///   service()
/// }
/// ```
fn in_database[T, E](body: fn() -> T does (SessionStore, E)) -> T does Database, E

/// The migration that makes the table of `in_database` in Postgres. It goes into the list of the program, as in
/// `database.migrate([sessions.postgres_migration(), ..own])?`, and stays at its place there. Its times are texts
/// such as `2027-01-15T08:10:00.000000Z`, because the two databases have no type for a time in common.
fn postgres_migration() -> Migration

/// The same for SQLite.
fn sqlite_migration() -> Migration

/// Handles `SessionStore` with Redis, so that every machine of a service knows who is signed in. A session is
/// gone by itself when it ends.
///
/// ```ml
/// import std/database/redis (Redis)
/// import std/web/sessions (SessionStore)
///
/// fn ready(service: fn() -> Unit does (SessionStore, Redis)) -> Unit does Redis {
///   with sessions.in_redis
///   service()
/// }
/// ```
fn in_redis[T, E](body: fn() -> T does (SessionStore, E)) -> T does Redis, E

/// Runs `body` with a store of at most `most` sessions in memory, for a test and for a service with one
/// machine. When it is full, one of a visitor makes room before one of a person. They are gone when the
/// program ends. Panics if `most` is zero.
fn in_memory[T, E](
  most: usize = 10000,
  body: fn() -> T does (SessionStore, E),
) -> T does E
```

### Functions of `SessionSettings`

```ml
/// Sessions that end when nobody used them for `idle`, and `longest` after somebody signed in, however often
/// they are used. Panics if one of the two is no time at all, or if no cookie can have the name.
///
/// - `key` is the secret of the service, as `Key.parse` reads it. With an old one behind a new one in its text,
///   everybody stays signed in while it is changed.
/// - `name` is that of the cookie. Over `https` it has `__Host-` in front, with which a browser takes it only
///   from this host.
/// - `https_only: false` is for a service that people reach with `http`, as during development.
/// - With `same_site: Strict`, somebody who follows a link from another site, or comes back from signing in
///   there, is not signed in on the first page.
fn new(
  key: Key,
  name: String = "session",
  idle: Duration = duration"7d",
  longest: Duration = duration"30d",
  https_only: Bool = true,
  same_site: SameSite = Lax,
) -> SessionSettings
```
