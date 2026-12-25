"""Compares programs that change arrays, tuples, records, and maps with a simple reader of the same programs.

python3 states.py <asterion> <folder> <seed> <programs>

The compiler changes values in place where nobody can tell the difference [EXP-07], makes loops of functions that end
by calling themselves [EXP-30], and gives the parts of a tuple variables of their own. Both targets get their code
after that, so a mistake there is the same on both. Here, each program is made at random, run on both targets, and
calculated by a reader in this file, whose values never change: it copies everything.
"""
import os
import random
import subprocess
import sys

HEAD = """type State = { items: Array[i32], count: i32, pair: (Array[i32], i32) } deriving (Debug, Eq)

let no_items: Array[i32] = []
let no_rows: Array[Array[i32]] = []
let no_table: Map[i32, Array[i32]] = Map.new()
let no_text: String = ""

fn say(number: i32) -> i32 does Console {
  print_line("say ${number}")
  number
}

fn mix(a: i32, b: i32) -> i32 = (a * 3 + b + 1) % 997

fn risky(number: i32) -> i32 does Console, Fail[i32] {
  if number % 4 == 1 { Fail.raise(number) }
  number
}

effect Tick {
  fn tick(number: i32) -> i32
}
"""
# How many programs are in one file, how long one is at most, how many steps the reader makes in it, and how long a
# list can get.
TOGETHER = 12
SIZE = 9000
STEPS = 4000
LONGEST = 60
# How many values a program calculates, about: what comes after that is only a name or a number.
MOST_VALUES = 150

INT, ITEMS, GRID, STATE, TABLE, TEXT = "Int", "Items", "Grid", "State", "Table", "Text"
NAMES = {INT: "i32", ITEMS: "Array[i32]", GRID: "Array[Array[i32]]", STATE: "State",
         TABLE: "Map[i32, Array[i32]]", TEXT: "String"}


def written_type(ty):
    if isinstance(ty, tuple):
        return "(" + ", ".join(map(written_type, ty)) + ")"
    return NAMES[ty]


class TooLong(Exception):
    """The program would run for too long, so it is left out."""


class Leave(Exception):
    """`break`, `continue`, or `return` on its way out."""

    def __init__(self, how, value=None):
        self.how, self.value = how, value


class Raised(Exception):
    """A failure on its way to the `attempt` around it."""


class Around:
    """The variables of a block. A closure keeps those of its time."""

    def __init__(self, outer=None):
        self.outer, self.values = outer, {}

    def find(self, name):
        around = self
        while name not in around.values:
            around = around.outer
        return around.values


class Reader:
    """Calculates what a program prints. Values are tuples, so nobody can change one."""

    def __init__(self, functions):
        self.functions, self.said, self.steps = functions, [], 0
        self.clauses = []

    def run(self, node, around):
        self.steps += 1
        if self.steps > STEPS:
            raise TooLong
        return getattr(self, "do_" + node[0])(around, *node[1:])

    def all(self, nodes, around):
        return [self.run(node, around) for node in nodes]

    def do_value(self, _around, value, _text):
        return value

    def do_variable(self, around, name):
        return around.find(name)[name]

    def do_less(self, around, name):
        return self.do_variable(around, name) - 1

    def do_stop(self, around, node, leave):
        if self.run(node, around) <= 0:
            self.run(leave, around)

    def do_say(self, around, node):
        value = self.run(node, around)
        self.said.append("say %d" % value)
        return value

    def do_mix(self, around, one, other):
        one, other = self.all([one, other], around)
        return (one * 3 + other + 1) % 997

    def do_push(self, around, items, item):
        items, item = self.all([items, item], around)
        if len(items) >= LONGEST:
            raise TooLong
        return items + (item,)

    def do_concat(self, around, one, other):
        one, other = self.all([one, other], around)
        if len(one) + len(other) > LONGEST:
            raise TooLong
        return one + other

    def do_take(self, around, items, count):
        return self.run(items, around)[:count]

    def do_len(self, around, items):
        return len(self.run(items, around))

    def do_at(self, around, items, at, other):
        items = self.run(items, around)
        return items[at] if at < len(items) else self.run(other, around)

    def do_join(self, around, text, number):
        text, number = self.all([text, number], around)
        if len(text) > LONGEST:
            raise TooLong
        return "%s%d." % (text, number)

    def do_tuple(self, around, parts):
        return tuple(self.all(parts, around))

    def do_part(self, around, whole, at, _text):
        return self.run(whole, around)[at]

    def do_record(self, around, items, count, pair):
        return tuple(self.all([items, count, pair], around))

    def do_with(self, around, whole, fields):
        whole = list(self.run(whole, around))
        for at, node in fields:
            whole[at] = self.run(node, around)
        return tuple(whole)

    def do_insert(self, around, table, key, items):
        table, key, items = self.all([table, key, items], around)
        return tuple(sorted({**dict(table), key % 5: items}.items()))

    def do_remove(self, around, table, key):
        table, key = self.all([table, key], around)
        return tuple(pair for pair in table if pair[0] != key % 5)

    def do_look(self, around, table, key):
        table, key = self.all([table, key], around)
        return dict(table).get(key % 5, ())

    def do_if(self, around, condition, then, otherwise):
        return self.run(then if self.holds(condition, around) else otherwise, around)

    def holds(self, condition, around):
        node, by, wanted = condition
        return self.run(node, around) % by == wanted

    def do_block(self, around, steps, value):
        inside, later = Around(around), []
        try:
            for step in steps:
                if step[0] == "defer":
                    later.append(step[1])
                else:
                    self.run(step, inside)
            return self.run(value, inside) if value else None
        finally:
            for step in reversed(later):
                self.run(step, inside)

    def do_risky(self, around, node):
        number = self.run(node, around)
        if number % 4 == 1:
            raise Raised
        return number

    def do_attempt(self, around, body, other):
        try:
            return self.run(body, around)
        except Raised:
            return self.run(other, around)

    def do_handle(self, around, body, number, clause):
        self.clauses.append((around, number, clause))
        try:
            return self.run(body, around)
        finally:
            self.clauses.pop()

    def do_perform(self, around, node):
        given = self.run(node, around)
        outside, number, clause = self.clauses[-1]
        inside = Around(outside)
        inside.values[number] = given
        # The clause runs outside of its `handle`.
        kept, self.clauses = self.clauses, self.clauses[:-1]
        try:
            return self.run(clause, inside)
        finally:
            self.clauses = kept

    def do_let(self, around, _is_mut, name, _ty, node):
        around.values[name] = self.run(node, around)

    def do_apart(self, around, names, node):
        for name, value in zip(names, self.run(node, around)):
            around.values[name] = value

    def do_assign(self, around, name, node):
        value = self.run(node, around)
        around.find(name)[name] = value

    def do_put(self, around, name, places, node, adds, _texts):
        """`name.items[1] = node`, where `places` are the ways in, and nothing happens if one is not there."""
        old = whole = self.do_variable(around, name)
        for place in places:
            if place >= len(old):
                return
            old = old[place]
        value = self.run(node, around)
        value = (old + value) % 997 if adds else value
        around.find(name)[name] = self.changed(whole, places, value)

    def changed(self, whole, places, value):
        if not places:
            return value
        if places[0] >= len(whole):
            raise TooLong
        inner = self.changed(whole[places[0]], places[1:], value)
        return whole[:places[0]] + (inner,) + whole[places[0] + 1:]

    def do_for(self, around, name, count, body):
        for number in range(count):
            inside = Around(around)
            inside.values[name] = number
            try:
                self.run(body, inside)
            except Leave as leave:
                if leave.how == "break":
                    return
                if leave.how == "return":
                    raise

    def do_leave(self, around, how, node):
        raise Leave(how, self.run(node, around) if node else None)

    def do_closure(self, around, name, parameter, _ty, body):
        def call(value):
            inside = Around(around)
            inside.values[parameter] = value
            try:
                return self.run(body, inside)
            except Leave as leave:
                return leave.value
        around.values[name] = call

    def do_apply(self, around, name, argument):
        call = self.do_variable(around, name)
        return call(self.run(argument, around))

    def do_fold(self, around, count, start, state, item, _ty, body):
        value = self.run(start, around)
        for number in range(count):
            inside = Around(around)
            inside.values.update({state: value, item: number})
            try:
                value = self.run(body, inside)
            except Leave as leave:
                value = leave.value
        return value

    def do_call(self, around, number, arguments):
        arguments = self.all(arguments, around)
        parameters, _result, body = self.functions[number]
        inside = Around()
        for (name, _ty, _is_mut), value in zip(parameters, arguments):
            inside.values[name] = value
        try:
            return self.run(body, inside)
        except Leave as leave:
            return leave.value


def shown(value, ty):
    """The text that `debug` gives."""
    if ty == INT:
        return str(value)
    if ty == TEXT:
        return '"%s"' % value
    if isinstance(ty, tuple):
        return "(" + ", ".join(shown(*both) for both in zip(value, ty)) + ")"
    if ty == ITEMS:
        return "[" + ", ".join(map(str, value)) + "]"
    if ty == GRID:
        return "[" + ", ".join(shown(items, ITEMS) for items in value) + "]"
    if ty == TABLE:
        return "Map.from_array([" + ", ".join("(%d, %s)" % (k, shown(v, ITEMS)) for k, v in value) + "])"
    return "State { items: %s, count: %d, pair: %s }" % (
        shown(value[0], ITEMS), value[1], shown(value[2], (ITEMS, INT)))


FIELDS = {0: ("items", ITEMS), 1: ("count", INT), 2: ("pair", (ITEMS, INT))}


class Scope:
    def __init__(self, function, result, in_loop=False, in_closure=False):
        self.names, self.function, self.result = [], function, result
        self.in_loop, self.in_closure, self.closures = in_loop, in_closure, []
        # Whether code can leave the function here, whether an `attempt` is around it, and whether a `handle` is.
        self.can_leave, self.can_fail, self.can_ask = True, False, False

    def inner(self, **changes):
        scope = Scope(self.function, self.result, self.in_loop, self.in_closure)
        scope.names, scope.closures = list(self.names), list(self.closures)
        scope.can_leave, scope.can_fail, scope.can_ask = self.can_leave, self.can_fail, self.can_ask
        for name, value in changes.items():
            setattr(scope, name, value)
        return scope


class Maker:
    """Makes programs. Each kind of node is one that `Reader` and `Writer` know."""

    def __init__(self, seed):
        self.random, self.count, self.functions = random.Random(seed), 0, []
        # How many values are made that are more than a name.
        self.values = 0

    def name(self, start):
        self.count += 1
        return "%s%d" % (start, self.count)

    def often(self, chance):
        return self.random.random() < chance

    def type(self, depth=2):
        kinds = [INT, ITEMS, ITEMS, GRID, STATE, TABLE, TEXT]
        if depth and self.often(0.45):
            return tuple(self.type(depth - 1) for _ in range(self.random.randint(2, 3)))
        return self.random.choice(kinds)

    def condition(self, scope):
        by = self.random.randint(2, 4)
        return self.value(scope, INT, 1), by, self.random.randrange(by)

    def leaf(self, scope, ty):
        found = [name for name, own, _ in scope.names if own == ty]
        if found and self.often(0.85):
            return ("variable", self.random.choice(found[-4:]))
        parts = [(name, at) for name, own, _ in scope.names if isinstance(own, tuple)
                 for at, part in enumerate(own) if part == ty]
        if parts and self.often(0.7):
            name, at = self.random.choice(parts)
            return ("part", ("variable", name), at, ".%d" % at)
        states = [name for name, own, _ in scope.names if own == STATE]
        fields = [at for at, (_, own) in FIELDS.items() if own == ty]
        if states and fields and self.often(0.7):
            return ("part", ("variable", self.random.choice(states)), fields[0], "." + FIELDS[fields[0]][0])
        if ty == INT:
            number = self.random.randint(0, 9)
            return ("value", number, str(number))
        if isinstance(ty, tuple):
            return ("tuple", [self.leaf(scope, part) for part in ty])
        if ty == STATE:
            return ("record", *(self.leaf(scope, FIELDS[at][1]) for at in range(3)))
        return ("value", *{ITEMS: ((), "no_items"), GRID: ((), "no_rows"), TABLE: ((), "no_table"), TEXT: ("", "no_text")}[ty])

    def value(self, scope, ty, depth=3):
        if depth <= 0 or self.values > MOST_VALUES or self.often(0.12):
            return self.leaf(scope, ty)
        self.values += 1
        less = depth - 1
        choice = self.random.random()
        if choice < 0.10:
            return ("if", self.condition(scope), self.value(scope, ty, less), self.value(scope, ty, less))
        if choice < 0.14 and scope.can_leave:
            ways = ["break", "continue"] if scope.in_loop else ["return"]
            how = self.random.choice(ways + ["return"])
            node = self.value(scope, scope.result, 1) if how == "return" else None
            return ("if", self.condition(scope), ("leave", how, node), self.value(scope, ty, less))
        if choice < 0.20:
            inside = scope.inner()
            steps = [self.step(inside, 1) for _ in range(self.random.randint(1, 2))]
            return ("block", [step for step in steps if step], self.value(inside, ty, less))
        if choice < 0.25:
            found = [name for name, _, given in scope.closures if given == ty]
            if found:
                return ("apply", self.random.choice(found), self.value(scope, INT, 1))
        if choice < 0.31:
            state, item = self.name("s"), self.name("i")
            inside = scope.inner(in_loop=False, in_closure=True, result=ty, can_leave=True, can_fail=False, can_ask=False)
            inside.names += [(state, ty, False), (item, INT, False)]
            body = self.body(inside, ty, 1)
            return ("fold", self.random.randint(0, 4), self.value(scope, ty, less), state, item, ty, body)
        if choice < 0.36:
            found = [number for number, (_, result, _) in enumerate(self.functions) if result == ty]
            if found and scope.function is None or found and self.often(0.3):
                number = self.random.choice(found)
                return self.call(scope, number, ("value", 2, "2"), 1)
        if choice < 0.39:
            # Neither the block of an `attempt` nor that of a `handle` is left by `break`; `return` may.
            inside = scope.inner(in_loop=False, can_leave=False, can_fail=True)
            return ("attempt", self.body_with("risky", inside, ty), self.value(scope, ty, less))
        if choice < 0.42:
            number = self.name("t")
            clause = scope.inner(in_loop=False, can_leave=False, can_fail=False, can_ask=False)
            clause.names.append((number, INT, False))
            inside = scope.inner(in_loop=False, can_leave=False, can_ask=True)
            return ("handle", self.body_with("perform", inside, ty), number, self.body(clause, INT, 0))
        return self.made(scope, ty, less)

    def made(self, scope, ty, less):
        if ty == INT and scope.can_fail and self.often(0.4):
            return ("risky", self.value(scope, INT, less))
        if ty == INT and scope.can_ask and self.often(0.5):
            return ("perform", self.value(scope, INT, less))
        if ty == INT:
            kind = self.random.randrange(4)
            if kind == 0:
                return ("say", self.value(scope, INT, less))
            if kind == 1:
                return ("len", self.value(scope, ITEMS, less))
            if kind == 2:
                return ("at", self.leaf(scope, ITEMS), self.random.randrange(3), self.value(scope, INT, less))
            return ("mix", self.value(scope, INT, less), self.value(scope, INT, less))
        if ty == ITEMS:
            kind = self.random.randrange(8)
            if kind == 0:
                return ("concat", self.value(scope, ITEMS, less), self.value(scope, ITEMS, less))
            if kind == 1:
                return ("take", self.value(scope, ITEMS, less), self.random.randrange(5))
            if kind == 2:
                return ("look", self.leaf(scope, TABLE), self.value(scope, INT, less))
            return ("push", self.value(scope, ITEMS, less), self.value(scope, INT, less))
        if ty == GRID:
            return ("push", self.value(scope, GRID, less), self.value(scope, ITEMS, less))
        if ty == TEXT:
            return ("join", self.value(scope, TEXT, less), self.value(scope, INT, less))
        if ty == TABLE:
            if self.often(0.2):
                return ("remove", self.value(scope, TABLE, less), self.value(scope, INT, less))
            return ("insert", self.value(scope, TABLE, less), self.value(scope, INT, less),
                    self.value(scope, ITEMS, less))
        if ty == STATE and self.often(0.75):
            places = self.random.sample(range(3), self.random.randint(1, 3))
            return ("with", self.value(scope, STATE, less),
                    [(at, self.value(scope, FIELDS[at][1], less)) for at in places])
        if ty == STATE:
            return ("record", *(self.value(scope, FIELDS[at][1], less) for at in range(3)))
        return ("tuple", [self.value(scope, part, less) for part in ty])

    def call(self, scope, number, left, depth):
        parameters = self.functions[number][0]
        rest = [self.value(scope, ty, depth) for _, ty, _ in parameters[1:]]
        return ("call", number, [left, *rest])

    def again(self, scope, depth):
        """A call of the function itself."""
        number, parameters = scope.function
        left = ("less", parameters[0][0])
        return ("call", number, [left, *(self.value(scope, ty, depth) for _, ty, _ in parameters[1:])])

    def step(self, scope, depth):
        """A step of a block, whose names the rest of the block knows. `None` if there is nothing to change."""
        choice = self.random.random()
        changing = [(name, ty) for name, ty, is_mut in scope.names if is_mut]
        if choice < 0.16 or not changing:
            ty, name = self.type(), self.name("v")
            is_mut = self.often(0.7)
            node = ("let", is_mut, name, ty, self.value(scope, ty, depth))
            scope.names.append((name, ty, is_mut))
            return node
        name, ty = self.random.choice(changing)
        if choice < 0.55:
            return ("assign", name, self.value(scope, ty, depth + 1))
        if choice < 0.68:
            return self.put(scope, name, ty, depth)
        if choice < 0.76:
            wholes = [(name, own) for name, own, _ in scope.names if isinstance(own, tuple)]
            if not wholes:
                return None
            whole, own = self.random.choice(wholes)
            names = [self.name("p") for _ in own]
            scope.names += [(name, part, False) for name, part in zip(names, own)]
            return ("apart", names, ("variable", whole))
        if depth <= 0 or self.values > MOST_VALUES:
            return None
        if choice < 0.88:
            item = self.name("i")
            inside = scope.inner(in_loop=True)
            inside.names.append((item, INT, False))
            return ("for", item, self.random.randint(1, 4), self.body(inside, None, depth - 1))
        if choice < 0.94:
            return ("if", self.condition(scope), self.body(scope.inner(), None, depth - 1), ("block", [], None))
        if choice < 0.96:
            inside = scope.inner(in_loop=False, can_leave=False, can_fail=False, can_ask=False)
            return ("defer", ("assign", name, self.value(inside, ty, 1)))
        own, parameter = self.name("c"), self.name("a")
        inside = scope.inner(in_loop=False, in_closure=True, result=ty, can_leave=True, can_fail=False, can_ask=False)
        inside.names.append((parameter, INT, False))
        node = ("closure", own, parameter, ty, self.body(inside, ty, 0))
        scope.closures.append((own, parameter, ty))
        return node

    def put(self, scope, name, ty, depth):
        """A change of one place inside of a variable."""
        places, texts = [], []
        while True:
            if ty == STATE:
                at = self.random.randrange(2)
                places, texts, ty = places + [at], texts + ["." + FIELDS[at][0]], FIELDS[at][1]
            elif ty in (ITEMS, GRID):
                at = self.random.randrange(3)
                places, texts, ty = places + [at], texts + ["[%d]" % at], INT if ty == ITEMS else ITEMS
            else:
                break
            if self.often(0.4):
                break
        if not places:
            return None
        adds = ty == INT and self.often(0.4)
        return ("put", name, places, self.value(scope, ty, depth), adds, texts)

    def body(self, scope, ty, depth):
        steps = [self.step(scope, depth) for _ in range(self.random.randint(1, 4))]
        steps = [step for step in steps if step]
        if ty is None:
            return ("block", steps, None)
        return ("block", steps, self.value(scope, ty, 2))

    def body_with(self, kind, scope, ty):
        """A body that surely does this, because an `attempt` or a `handle` around nothing is a mistake."""
        name = self.name("v")
        first = ("let", False, name, INT, (kind, self.leaf(scope, INT)))
        scope.names.append((name, INT, False))
        _, steps, value = self.body(scope, ty, 1)
        return ("block", [first, *steps], value)

    def function(self):
        number = len(self.functions)
        result = self.type()
        parameters = [(self.name("n"), INT, False)]
        types = [self.type() for _ in range(self.random.randint(1, 3))]
        if self.often(0.8):
            types[0] = result
        parameters += [(self.name("m"), ty, self.often(0.25)) for ty in types]
        scope = Scope((number, parameters), result)
        scope.names = list(parameters)
        steps = [("stop", ("variable", parameters[0][0]), ("leave", "return", self.value(scope, result, 1)))]
        for _ in range(self.random.randint(0, 3)):
            step = self.step(scope, 2)
            if step:
                steps.append(step)
            if self.often(0.25):
                steps.append(("if", self.condition(scope), ("leave", "return", self.again(scope, 2)),
                              ("block", [], None)))
        last = self.again(scope, 2)
        if self.often(0.3):
            last = ("if", self.condition(scope), last, self.value(scope, result, 2))
        elif self.often(0.2):
            name = self.name("v")
            steps.append(("let", True, name, result, last))
            scope.names.append((name, result, True))
            last = self.value(scope, result, 3)
        self.functions.append((parameters, result, ("block", steps, last)))

    def program(self):
        for _ in range(self.random.randint(1, 2)):
            self.function()
        scope = Scope(None, INT)
        steps = [self.step(scope, 2) for _ in range(self.random.randint(2, 6))]
        for number, (_, ty, _) in enumerate(self.functions):
            name = self.name("v")
            steps.append(("let", True, name, ty, self.call(scope, number, ("value", 3, "3"), 1)))
            scope.names.append((name, ty, True))
        steps += [self.step(scope, 2) for _ in range(self.random.randint(0, 3))]
        return [step for step in steps if step and step[0] != "defer"], list(scope.names)


class Writer:
    """Writes a program in Asterion."""

    def __init__(self, functions, mark):
        self.functions, self.mark = functions, mark

    def of(self, node):
        return getattr(self, node[0] + "_")(*node[1:])

    def value_(self, _value, text):
        return text

    def variable_(self, name):
        return name

    def less_(self, name):
        return name + " - 1"

    def say_(self, node):
        return "say(%s)" % self.of(node)

    def mix_(self, one, other):
        return "mix(%s, %s)" % (self.of(one), self.of(other))

    def before(self, node):
        """Something that a dot can stand behind."""
        text = self.of(node)
        return "(%s)" % text if node[0] in ("if", "less", "risky") else text

    def push_(self, items, item):
        return "%s.push(%s)" % (self.before(items), self.of(item))

    def concat_(self, one, other):
        return "%s.concat(%s)" % (self.before(one), self.of(other))

    def take_(self, items, count):
        return "%s.take(%d)" % (self.before(items), count)

    def len_(self, items):
        return "%s.len().to_i32()" % self.before(items)

    def at_(self, items, at, other):
        text = self.before(items)
        return "(if %s.len() > %d { %s[%d] } else { %s })" % (text, at, text, at, self.of(other))

    def join_(self, text, number):
        return '"${%s}${%s}."' % (self.of(text), self.of(number))

    def tuple_(self, parts):
        return "(%s)" % ", ".join(map(self.of, parts))

    def part_(self, whole, _at, text):
        return self.before(whole) + text

    def record_(self, items, count, pair):
        return "State { items: %s, count: %s, pair: %s }" % tuple(map(self.of, (items, count, pair)))

    def with_(self, whole, fields):
        fields = ", ".join("%s: %s" % (FIELDS[at][0], self.of(node)) for at, node in fields)
        return "{ %s with %s }" % (self.before(whole), fields)

    def insert_(self, table, key, items):
        return "%s.insert((%s) %% 5, %s)" % (self.before(table), self.of(key), self.of(items))

    def remove_(self, table, key):
        return "%s.remove((%s) %% 5)" % (self.before(table), self.of(key))

    def look_(self, table, key):
        return "%s.get_or((%s) %% 5, [])" % (self.before(table), self.of(key))

    def if_(self, condition, then, otherwise):
        node, by, wanted = condition
        text = "if (%s) %% %d == %d { %s }" % (self.of(node), by, wanted, self.inside(then))
        if otherwise == ("block", [], None):
            return text
        return "(%s else { %s })" % (text, self.inside(otherwise))

    def stop_(self, node, leave):
        return "if %s <= 0 { %s }" % (self.of(node), self.of(leave))

    def inside(self, node):
        if node[0] != "block":
            return self.of(node)
        steps, value = node[1:]
        lines = [self.of(step) for step in steps] + ([self.of(value)] if value else ["()"])
        return "\n" + "\n".join(lines) + "\n"

    def block_(self, steps, value):
        return "{ %s }" % self.inside(("block", steps, value))

    def let_(self, is_mut, name, ty, node):
        return "let %s%s: %s = %s" % ("mut " if is_mut else "", name, written_type(ty), self.of(node))

    def apart_(self, names, node):
        return "let (%s) = %s" % (", ".join(names), self.of(node))

    def assign_(self, name, node):
        return "%s = %s" % (name, self.of(node))

    def put_(self, name, places, node, adds, texts):
        path, checks = name, []
        for place, text in zip(places, texts):
            if text.startswith("["):
                checks.append("%s.len() > %d" % (path, place))
            path += text
        value = self.of(node)
        change = "%s = (%s + %s) %% 997" % (path, path, value) if adds else "%s = %s" % (path, value)
        return "if %s { %s }" % (" && ".join(checks), change) if checks else change

    def for_(self, name, count, body):
        return "for %s in 0..%d { %s }" % (name, count, self.inside(body))

    def defer_(self, node):
        return "defer { %s }" % self.of(node)

    def risky_(self, node):
        return "risky(%s)?" % self.of(node)

    def attempt_(self, body, other):
        return "(match (attempt { %s }) { Ok(value) => value\n Err(_) => %s })" % (self.inside(body), self.of(other))

    def handle_(self, body, number, clause):
        return "(handle { %s } { Tick.tick(%s) => resume(%s) })" % (self.inside(body), number, self.of(clause))

    def perform_(self, node):
        return "Tick.tick(%s)" % self.of(node)

    def leave_(self, how, node):
        return "%s %s" % (how, self.of(node)) if node else how

    def closure_(self, name, parameter, ty, body):
        return "let %s = fn(%s: i32) -> %s { %s }" % (name, parameter, written_type(ty), self.inside(body))

    def apply_(self, name, argument):
        return "%s(%s)" % (name, self.of(argument))

    def fold_(self, count, start, state, item, ty, body):
        return "(0..%d).fold(%s, fn(%s: %s, %s: i32) { %s })" % (
            count, self.of(start), state, written_type(ty), item, self.inside(body))

    def call_(self, number, arguments):
        return "%s_%d(%s)" % (self.mark, number, ", ".join(map(self.of, arguments)))

    def function(self, number):
        parameters, result, body = self.functions[number]
        parameters = ", ".join("%s%s: %s" % ("mut " if is_mut else "", name, written_type(ty))
                               for name, ty, is_mut in parameters)
        return "fn %s_%d(%s) -> %s does Console { %s }" % (
            self.mark, number, parameters, written_type(result), self.inside(body))


def made(seed):
    """A program with a function that runs it, and what it prints. `None` if it takes or is too long."""
    maker = Maker(seed)
    steps, names = maker.program()
    reader, around = Reader(maker.functions), Around()
    lines = ["== %d" % seed]
    try:
        for step in steps:
            reader.run(step, around)
        lines += reader.said
        for name, ty, _ in names:
            lines.append(shown(around.values[name], ty))
    except (TooLong, RecursionError):
        return None
    except Leave:
        return None
    mark = "f%d" % seed
    writer = Writer(maker.functions, mark)
    text = [writer.function(number) for number in range(len(maker.functions))]
    body = [writer.of(step) for step in steps] + ["print_line(%s.debug())" % name for name, _, _ in names]
    text.append('fn %s() -> i32 does Console {\nprint_line("== %d")\n%s\n0\n}' % (mark, seed, "\n".join(body)))
    whole = "\n\n".join(text)
    return (mark, whole, lines) if len(whole) < SIZE else None


def said_by(asterion, target, path):
    words = [asterion, "run", "--target", target, path]
    done = subprocess.run(words, capture_output=True, text=True, timeout=300)
    lines = done.stdout.split("\n")[:-1]
    return lines, done.stderr


def mistakes(problem):
    """The first lines about errors, and not those about names that nobody uses."""
    parts = [part for part in problem.split("\n\n") if not part.lstrip().startswith("warning")]
    return "\n".join(parts).split("\n")[:14]


def pieces(lines):
    """What each program printed, by its first line."""
    found, now = {}, []
    for line in lines:
        if line.startswith("== "):
            now = found.setdefault(line, [])
        now.append(line)
    return found


def main():
    asterion, folder, seed, count = os.path.realpath(sys.argv[1]), sys.argv[2], int(sys.argv[3]), int(sys.argv[4])
    sys.setrecursionlimit(20000)
    os.makedirs(folder, exist_ok=True)
    left, number, wrong, tried = count, seed * 1_000_000, 0, 0
    while left > 0:
        together = []
        while len(together) < min(TOGETHER, left):
            number += 1
            program = made(number)
            if program:
                together.append(program)
        left -= len(together)
        path = os.path.join(folder, "states%d.ast" % number)
        calls = "\n".join("  let _ = %s()" % mark for mark, _, _ in together)
        with open(path, "w", encoding="utf-8") as file:
            file.write(HEAD + "\n" + "\n\n".join(text for _, text, _ in together))
            file.write("\n\nfn main() -> Unit does Console {\n%s\n}\n" % calls)
        bad = False
        for target in ("native", "browser"):
            lines, problem = said_by(asterion, target, path)
            found = pieces(lines)
            for _, _, wanted in together:
                tried += 1
                got = found.get(wanted[0], [])
                if got != wanted:
                    wrong, bad = wrong + 1, True
                    first = next((at for at, both in enumerate(zip(got + [""], wanted + [""])) if both[0] != both[1]), -1)
                    print("%s, program %s, on %s" % (path, wanted[0][3:], target))
                    print("  wanted %s\n  got    %s" % ("".join(wanted[first:first + 1]), "".join(got[first:first + 1])))
                    if not got:
                        print("  " + "\n  ".join(mistakes(problem)))
                        break
        if not bad:
            os.remove(path)
    print("%d programs on both targets, %d wrong" % (tried // 2, wrong))
    sys.exit(1 if wrong else 0)


if __name__ == "__main__":
    main()
