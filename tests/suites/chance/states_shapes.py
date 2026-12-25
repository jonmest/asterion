"""The types that the programs of `states.py` have, and the operations on them, each once for the reader and the writer.

A value is made of tuples, numbers, and texts, so nobody can change one. A map is a tuple of pairs in the order of the
keys, and an `Option` a tuple with nothing or one value in it.
"""

INT, TEXT, ITEMS, GRID, STATE, STATES, SHELF, TABLE, SHELVES, SET, MAYBE = (
    "i32", "String", "Array[i32]", "Array[Array[i32]]", "State", "Array[State]", "Shelf", "Map[i32, Array[i32]]",
    "Map[i32, State]", "Set[i32]", "Option[Array[i32]]")
NAMED = [INT, TEXT, ITEMS, ITEMS, GRID, STATE, STATE, STATES, STATES, SHELF, TABLE, SHELVES, SET, MAYBE]
RECORDS = {
    STATE: [("items", ITEMS), ("count", INT), ("text", TEXT), ("pair", (ITEMS, INT))],
    SHELF: [("state", STATE), ("all", STATES), ("grid", GRID)],
}
# Functions that read an array when they are called, and an array that keeps them for longer than the code around them.
READ, KEPT = "fn() -> Array[i32]", "Array[fn() -> Array[i32]]"
# What is in an array.
INSIDE = {ITEMS: INT, GRID: ITEMS, STATES: STATE}
EMPTY = {INT: (0, "0"), TEXT: ("", "no_text"), ITEMS: ((), "no_items"), GRID: ((), "no_rows"), STATES: ((), "no_states"),
         STATE: (((), 0, "", ((), 0)), "no_state"), TABLE: ((), "no_table"), SHELVES: ((), "no_shelves"),
         KEPT: ((), "no_kept"), SET: ((), "no_set"), MAYBE: ((), "no_maybe"), SHELF: ((((), 0, "", ((), 0)), (), ()), "no_shelf")}

HEAD = """type State = { items: Array[i32], count: i32, text: String, pair: (Array[i32], i32) } deriving (Debug)
type Shelf = { state: State, all: Array[State], grid: Array[Array[i32]] } deriving (Debug)

let no_text: String = ""
let no_items: Array[i32] = []
let no_rows: Array[Array[i32]] = []
let no_states: Array[State] = []
let no_state: State = State { items: [], count: 0, text: "", pair: ([], 0) }
let no_shelf: Shelf = Shelf { state: no_state, all: [], grid: [] }
let no_table: Map[i32, Array[i32]] = Map.new()
let no_shelves: Map[i32, State] = Map.new()
let no_set: Set[i32] = Set.new()
let no_maybe: Option[Array[i32]] = None
let no_kept: Array[fn() -> Array[i32]] = []

fn read_all(kept: Array[fn() -> Array[i32]]) -> Array[Array[i32]] = kept.map(fn(read) read())

fn read_last(kept: Array[fn() -> Array[i32]], other: Array[i32]) -> Array[i32] {
  match kept.last() {
    Some(read) => read()
    None => other
  }
}

fn say(number: i32) -> i32 does Console {
  print_line("say ${number}")
  number
}

fn mix(a: i32, b: i32) -> i32 = (a * 3 + b + 1) % 997

fn grown(old: Option[State], number: i32) -> State {
  let state = old.unwrap_or(no_state)
  { state with items: state.items.push(number), count: state.count + 1 }
}

fn risky(number: i32) -> i32 does Console, Fail[i32] {
  if number % 4 == 1 { Fail.raise(number) }
  number
}

effect Tick {
  fn tick(number: i32) -> i32
}
"""


def put(table, key, value):
    return tuple(sorted({**dict(table), key % 5: value}.items()))


def grown(old, number):
    items, count, text, pair = old
    return items + (number,), count + 1, text, pair


# The result, the arguments, what it gives, and how it is written. All arguments are calculated before, in the order in
# which they stand there.
OPERATIONS = {
    "push": (ITEMS, [ITEMS, INT], lambda a, b: a + (b,), "{0}.push({1})"),
    "push row": (GRID, [GRID, ITEMS], lambda a, b: a + (b,), "{0}.push({1})"),
    "push state": (STATES, [STATES, STATE], lambda a, b: a + (b,), "{0}.push({1})"),
    "concat": (ITEMS, [ITEMS, ITEMS], lambda a, b: a + b, "{0}.concat({1})"),
    "concat rows": (GRID, [GRID, GRID], lambda a, b: a + b, "{0}.concat({1})"),
    "concat states": (STATES, [STATES, STATES], lambda a, b: a + b, "{0}.concat({1})"),
    "take": (ITEMS, [ITEMS], lambda a: a[:2], "{0}.take(2)"),
    "take and push": (ITEMS, [ITEMS, INT], lambda a, b: a[:3] + (b,), "{0}.take(3).push({1})"),
    "take states": (STATES, [STATES], lambda a: a[:2], "{0}.take(2)"),
    "skip": (ITEMS, [ITEMS], lambda a: a[1:], "{0}.skip(1)"),
    "insert": (ITEMS, [ITEMS, INT], lambda a, b: (b,) + a, "{0}.insert(0, {1})"),
    "insert state": (STATES, [STATES, STATE], lambda a, b: (b,) + a, "{0}.insert(0, {1})"),
    "sort": (ITEMS, [ITEMS], lambda a: tuple(sorted(a)), "{0}.sort()"),
    "reverse": (ITEMS, [ITEMS], lambda a: a[::-1], "{0}.reverse()"),
    "double": (ITEMS, [ITEMS], lambda a: tuple(one * 2 % 997 for one in a), "{0}.map(fn(one) one * 2 % 997)"),
    "even": (ITEMS, [ITEMS], lambda a: tuple(one for one in a if one % 2 == 0), "{0}.filter(fn(one) one % 2 == 0)"),
    "get row": (ITEMS, [GRID, ITEMS], lambda a, b: a[1] if len(a) > 1 else b, "{0}.get(1).unwrap_or({1})"),
    "get state": (STATE, [STATES, STATE], lambda a, b: a[0] if a else b, "{0}.get(0).unwrap_or({1})"),
    "get": (INT, [ITEMS, INT], lambda a, b: a[1] if len(a) > 1 else b, "{0}.get(1).unwrap_or({1})"),
    "length": (INT, [ITEMS], len, "{0}.len().to_i32()"),
    "count states": (INT, [STATES], len, "{0}.len().to_i32()"),
    "sum": (INT, [ITEMS], lambda a: sum(a) % 997, "({0}.sum() % 997)"),
    "mix": (INT, [INT, INT], lambda a, b: (a * 3 + b + 1) % 997, "mix({0}, {1})"),
    "bytes": (INT, [TEXT], len, "{0}.byte_len().to_i32()"),
    "join": (TEXT, [TEXT, INT], lambda a, b: "%s%d." % (a, b), '"${{{0}}}${{{1}}}."'),
    "join before": (TEXT, [TEXT, INT], lambda a, b: "%d.%s" % (b, a), '"${{{1}}}.${{{0}}}"'),
    "join texts": (TEXT, [TEXT, TEXT], lambda a, b: a + b, '"${{{0}}}${{{1}}}"'),
    "insert row": (TABLE, [TABLE, INT, ITEMS], put, "{0}.insert(({1}) % 5, {2})"),
    "update row": (TABLE, [TABLE, INT], lambda a, b: put(a, b, dict(a).get(b % 5, ()) + (7,)),
                   "{0}.update(({1}) % 5, fn(old) old.unwrap_or(no_items).push(7))"),
    "remove row": (TABLE, [TABLE, INT], lambda a, b: tuple(one for one in a if one[0] != b % 5), "{0}.remove(({1}) % 5)"),
    "look": (ITEMS, [TABLE, INT, ITEMS], lambda a, b, c: dict(a).get(b % 5, c), "{0}.get_or(({1}) % 5, {2})"),
    "insert shelf": (SHELVES, [SHELVES, INT, STATE], put, "{0}.insert(({1}) % 5, {2})"),
    "update shelf": (SHELVES, [SHELVES, INT],
                     lambda a, b: put(a, b, grown(dict(a).get(b % 5, EMPTY[STATE][0]), 7)),
                     "{0}.update(({1}) % 5, fn(old) grown(old, 7))"),
    "look at shelf": (STATE, [SHELVES, INT, STATE], lambda a, b, c: dict(a).get(b % 5, c), "{0}.get_or(({1}) % 5, {2})"),
    "insert in set": (SET, [SET, INT], lambda a, b: tuple(sorted({*a, b % 9})), "{0}.insert(({1}) % 9)"),
    "remove from set": (SET, [SET, INT], lambda a, b: tuple(one for one in a if one != b % 9), "{0}.remove(({1}) % 9)"),
    "set of": (SET, [ITEMS], lambda a: tuple(sorted(set(a))), "Set.from_array({0})"),
    "array of set": (ITEMS, [SET], lambda a: a, "{0}.to_array()"),
    "keep": (KEPT, [KEPT, READ], lambda a, b: a + (b,), "{0}.push({1})"),
    "take kept": (KEPT, [KEPT], lambda a: a[:2], "{0}.take(2)"),
    "read": (ITEMS, [KEPT, ITEMS], lambda a, b: a[-1]() if a else b, "read_last({0}, {1})"),
    "some": (MAYBE, [ITEMS], lambda a: (a,), "Some({0})"),
    "push in maybe": (MAYBE, [MAYBE], lambda a: tuple(one + (7,) for one in a), "{0}.map(fn(old) old.push(7))"),
    "of maybe": (ITEMS, [MAYBE, ITEMS], lambda a, b: a[0] if a else b, "{0}.unwrap_or({1})"),
}
ORDERS = {name: sorted(range(len(given)), key=lambda at: written.index("{%d}" % at))
          for name, (_, given, _, written) in OPERATIONS.items()}
# Those whose first argument has the type of the result: they change what a variable has.
CHANGES, GIVES = {}, {}
for name, (result, arguments, _, _) in OPERATIONS.items():
    GIVES.setdefault(result, []).append(name)
    if arguments[0] == result:
        CHANGES.setdefault(result, []).append(name)


def written_type(ty):
    return "(" + ", ".join(map(written_type, ty)) + ")" if isinstance(ty, tuple) else ty


def parts(ty):
    """The ways one step into a value, each with how it is written and what is there. Arrays are left out."""
    if isinstance(ty, tuple):
        return [(at, ".%d" % at, part) for at, part in enumerate(ty)]
    return [(at, "." + name, part) for at, (name, part) in enumerate(RECORDS.get(ty, []))]


def shown(value, ty):
    """The text that `debug` gives."""
    if ty == INT:
        return str(value)
    if ty == TEXT:
        return '"%s"' % value
    if isinstance(ty, tuple):
        return "(" + ", ".join(shown(*both) for both in zip(value, ty)) + ")"
    if ty in INSIDE:
        return "[" + ", ".join(shown(one, INSIDE[ty]) for one in value) + "]"
    if ty in RECORDS:
        fields = zip(RECORDS[ty], value)
        return "%s { %s }" % (ty, ", ".join("%s: %s" % (name, shown(one, part)) for (name, part), one in fields))
    if ty == MAYBE:
        return "Some(%s)" % shown(value[0], ITEMS) if value else "None"
    if ty == KEPT:
        return shown([read() for read in value], GRID)
    if ty == SET:
        return "Set.from_array(%s)" % shown(value, ITEMS)
    inside = ITEMS if ty == TABLE else STATE
    return "Map.from_array([%s])" % ", ".join("(%d, %s)" % (key, shown(one, inside)) for key, one in value)
