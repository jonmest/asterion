"""Makes the programs of `states.py`: small ones, in which variables get values that are made from their old ones."""
import random

from states_shapes import (CHANGES, EMPTY, GIVES, GRID, INSIDE, INT, ITEMS, KEPT, MAYBE, NAMED, OPERATIONS, READ, RECORDS,
                           SHELVES, STATES, TABLE, parts)


class Scope:
    """What code can use at some place: the variables, each with its type and whether it can change, and where it can go."""

    def __init__(self, function, result):
        self.names, self.closures, self.function, self.result = [], [], function, result
        self.in_loop, self.can_leave, self.can_fail, self.can_ask, self.can_resume = False, True, False, False, None

    def inner(self, **changes):
        scope = Scope(self.function, self.result)
        scope.__dict__.update(self.__dict__)
        scope.__dict__.update(names=list(self.names), closures=list(self.closures))
        scope.__dict__.update(changes)
        return scope

    def closed(self, result):
        """The scope of a closure, which leaves only itself."""
        return self.inner(in_loop=False, can_leave=True, can_fail=False, can_ask=False, can_resume=None, result=result)

    def later(self):
        """The scope of code that runs somewhere else, or that nothing may leave."""
        return self.inner(in_loop=False, can_leave=False, can_fail=False, can_ask=False, can_resume=None)


class Maker:
    def __init__(self, seed):
        self.random, self.count, self.functions = random.Random(seed), 0, []
        # How many values it still makes: what comes after that is only a name or a constant.
        self.left = self.random.choice([10, 20, 35, 60])
        # Each program is made of a few things that it has often. If all had the same mixture, two rare things would
        # hardly ever meet.
        pick = self.random.choice
        self.keeps = pick([0, 0, 0.3])  # functions that see their variables
        self.tuples = pick([0.3, 0.3, 0.9])
        self.disturbs = pick([0.1, 0.2, 0.5])  # changes that are disturbed
        self.changes = pick([0.75, 0.75, 0.97])  # new values that are made from the old ones
        self.named_often, self.loops_often, self.deferred_often = pick([1, 1, 5]), pick([1, 1, 6]), pick([1, 1, 8])
        self.caught_often, self.handled_often, self.applied_often = pick([1, 1, 6]), pick([1, 1, 6]), pick([1, 1, 4])
        # Most programs are about one or two types, so that their variables meet.
        self.types = [self.type() for _ in range(self.random.randint(1, 3))]

    def name(self, start):
        self.count += 1
        return "%s%d" % (start, self.count)

    def often(self, chance):
        return self.random.random() < chance

    def type(self, depth=2):
        if depth and self.often(self.tuples):
            return tuple(self.type(depth - 1) for _ in range(self.random.randint(2, 3)))
        return self.random.choice(NAMED)

    def some_type(self):
        if self.often(self.keeps):
            return KEPT
        return self.random.choice(self.types) if self.often(0.75) else self.type()

    def condition(self, scope):
        by = self.random.randint(2, 3)
        return self.value(scope, INT, 1), by, self.random.randrange(by)

    # Names, and what is in them.

    def paths(self, name, ty, depth=3):
        """Every place inside of a variable that is surely there, with its type."""
        found, left = [], [((), ty)]
        while left:
            ways, now = left.pop()
            found.append((ways, now))
            if len(ways) < depth:
                left += [((*ways, (at, text)), part) for at, text, part in parts(now)]
        return [("path", name, list(ways)) for ways, _ in found], [now for _, now in found]

    def leaf(self, scope, ty):
        found = []
        for name, own, _ in scope.names[-6:]:
            nodes, types = self.paths(name, own)
            found += [node for node, one in zip(nodes, types) if one == ty]
        if found and self.often(0.88):
            return self.random.choice(found)
        if ty == INT:
            number = self.random.randint(0, 9)
            return ("value", number, str(number))
        if isinstance(ty, tuple):
            return ("tuple", [self.leaf(scope, part) for part in ty])
        return ("value", *EMPTY[ty])

    # Values.

    def value(self, scope, ty, depth=2):
        if ty == READ:
            # A function that is kept sees only variables that never change (MODE-20).
            return ("later", self.leaf(scope.inner(names=[one for one in scope.names if not one[2]]), ITEMS))
        if depth <= 0 or self.left <= 0 or self.often(0.15):
            return self.leaf(scope, ty)
        self.left -= 1
        less = depth - 1
        kinds = {self.choice: 10, self.leaving: 7, self.steps_first: 9, self.applied: 6 * self.applied_often, self.folded: 5,
                 self.caught: 3 * self.caught_often, self.handled: 4 * self.handled_often, self.called: 4, self.looked_into: 2, self.made: 50}
        kind = self.random.choices(list(kinds), list(kinds.values()))[0]
        return kind(scope, ty, less) or self.made(scope, ty, less)

    def choice(self, scope, ty, less):
        return ("if", self.condition(scope), self.value(scope, ty, less), self.value(scope, ty, less))

    def leaving(self, scope, ty, less):
        if not scope.can_leave and not scope.in_loop:
            return None
        ways = (["break", "continue"] * 2 if scope.in_loop else []) + (["return"] if scope.can_leave else [])
        how = self.random.choice(ways)
        node = self.value(scope, scope.result, 1) if how == "return" else None
        return ("if", self.condition(scope), ("leave", how, node), self.value(scope, ty, less))

    def steps_first(self, scope, ty, less):
        inside = scope.inner()
        steps = self.steps(inside, self.random.randint(1, 2), less)
        return ("block", steps, self.value(inside, ty, less))

    def applied(self, scope, ty, _less):
        found = [name for name, given in scope.closures if given == ty]
        return ("apply", self.random.choice(found), self.value(scope, INT, 1)) if found else None

    def folded(self, scope, ty, less):
        state, item = self.name("s"), self.name("i")
        start = self.value(scope, ty, less)
        inside = scope.closed(ty)
        inside.names += [(state, ty, False), (item, INT, False)]
        steps = self.steps(inside, self.random.randint(0, 2), less)
        last = self.changed(inside, ("path", state, []), ty, 2) if self.often(0.7) else self.value(inside, ty, less)
        return ("fold", self.random.randint(1, 3), start, state, item, ty, ("block", steps, last))

    def caught(self, scope, ty, less):
        inside = scope.inner(in_loop=False, can_leave=False, can_fail=True)
        return ("attempt", self.surely("risky", inside, ty, less), self.value(scope, ty, less))

    def handled(self, scope, ty, less):
        number = self.name("t")
        body = self.surely("perform", scope.inner(can_ask=True), ty, less)
        inside = scope.later()
        inside.names.append((number, INT, False))
        steps = self.steps(inside, self.random.randint(0, 2), less)
        answer = self.value(inside, INT, 1)
        kind = self.random.randrange(6)
        if kind == 0:
            answer = ("if", self.condition(inside), ("end", self.value(inside, ty, 1)), answer)
        elif kind in (1, 2):
            # Leaves the clause in its middle, maybe out of a loop: it ends the `handle`, or gives the answer.
            early = ("end", self.value(inside, ty, 1)) if kind == 1 else ("leave", "return", self.value(inside, INT, 1))
            leaves = ("if", self.condition(inside), early, ("block", [], None))
            if self.often(0.4):
                leaves = ("for", self.name("i"), self.random.randint(1, 2), ("block", [leaves], None))
            steps.append(leaves)
            steps += self.steps(inside, self.random.randint(0, 1), less)
        elif kind == 3:
            rest = self.name("r")
            steps.append(("let", self.often(0.5), rest, ty, ("resume", answer)))
            inside.names.append((rest, ty, steps[-1][1]))
            steps += self.steps(inside, self.random.randint(0, 2), less)
            answer = self.value(inside, ty, less)
        return ("handle", body, number, ("block", steps, answer))

    def surely(self, kind, scope, ty, less):
        """A body that does this once at least, because an `attempt` or a `handle` around nothing is a mistake."""
        name = self.name("v")
        steps = [("let", False, name, INT, (kind, self.leaf(scope, INT)))]
        scope.names.append((name, INT, False))
        steps += self.steps(scope, self.random.randint(1, 2), less)
        return ("block", steps, self.value(scope, ty, less))

    def called(self, scope, ty, _less):
        found = [number for number, (_, result, _) in enumerate(self.functions) if result == ty]
        if not found:
            return None
        number = self.random.choice(found)
        return ("call", number, [("value", 2, "2"), *self.arguments(scope, number)])

    def looked_into(self, scope, ty, less):
        name = self.name("m")
        inside = scope.inner()
        inside.names.append((name, ITEMS, False))
        return ("choice", self.value(scope, MAYBE, less), name, self.value(inside, ty, less), self.value(scope, ty, less))

    def made(self, scope, ty, less):
        if ty == INT:
            for kind, can, chance in (("risky", scope.can_fail, 0.3), ("perform", scope.can_ask, 0.4), ("say", True, 0.2)):
                if can and self.often(chance):
                    return (kind, self.value(scope, INT, less))
        if isinstance(ty, tuple):
            return ("tuple", [self.value(scope, part, less) for part in ty])
        if ty in RECORDS:
            fields = [(at, self.value(scope, part, less)) for at, (_, part) in enumerate(RECORDS[ty])]
            self.random.shuffle(fields)
            if self.often(0.4):
                return ("record", ty, fields)
            return ("with", ty, self.value(scope, ty, less), fields[:self.random.randint(1, 2)])
        return self.operation(scope, self.random.choice(GIVES[ty]), None, less)

    def operation(self, scope, name, first, less):
        arguments = OPERATIONS[name][1]
        if first:
            return ("op", name, [first] + [self.meanwhile(scope, first, ty, less) for ty in arguments[1:]])
        return ("op", name, [self.value(scope, ty, less) for ty in arguments])

    def meanwhile(self, scope, old, ty, depth):
        """A value that is calculated while a new one is made from an old one. Now and then it changes the variable of
        the old one, or leaves the code, so that the new one must not be there yet."""
        found = [(name, own) for name, own, can_change in scope.names if can_change and name == old[1]] if old[0] == "path" else []
        if not found or self.left <= 0 or not self.often(self.disturbs):
            return self.value(scope, ty, depth)
        self.left -= 1
        runs = [("risky", scope.can_fail), ("perform", scope.can_ask), ("apply", scope.closures)]
        runs = [kind for kind, can in runs if can]
        if runs and self.often(0.5):
            kind, name, argument = self.random.choice(runs), self.name("v"), self.value(scope, INT, 1)
            closure, given = self.random.choice(scope.closures or [(None, INT)])
            step = ("apply", closure, argument) if kind == "apply" else (kind, argument)
            step = ("let", False, name, given if kind == "apply" else INT, step)
            return ("block", [step], self.value(scope, ty, depth))
        if (scope.in_loop or scope.can_leave) and self.often(0.4):
            return self.leaving(scope, ty, 1)
        name, own = found[0]
        # Often only a part of it, which the new one replaces or keeps.
        steps = [self.placed(scope, found[0], 0) if self.often(0.4) else None]
        steps = [step for step in steps if step] or [("put", name, [], self.leaf(scope, own) if self.often(0.5) else self.value(scope, own, 1), False, False)]
        if self.often(0.3):
            steps = [("if", self.condition(scope), ("block", steps, None), ("block", [], None))]
        return ("block", steps, self.value(scope, ty, depth))

    def changed(self, scope, old, ty, depth):
        """A new value that is made from an old one, as the steps are that change in place."""
        self.left -= 1
        if depth <= 0 or ty == INT:
            return ("op", "mix", [old, self.meanwhile(scope, old, INT, 1)]) if ty == INT else old
        if self.often(0.08):
            return ("if", self.condition(scope), old, self.changed(scope, old, ty, depth))
        inside = lambda at, text: ("path", old[1], [*old[2], (at, text)])
        if parts(ty):
            ways = parts(ty)
            if ty in RECORDS and self.often(0.7):
                fields = []
                for at, text, part in self.random.sample(ways, self.random.randint(1, 2)):
                    own = inside(at, text)
                    new = self.changed(scope, own, part, depth - 1) if self.often(0.8) else self.meanwhile(scope, own, part, 1)
                    fields.append((at, new))
                return ("with", ty, old, fields)
            values = []
            for at, text, part in ways:
                own = inside(at, text)
                kind = self.random.random()
                new = own if kind < 0.3 else self.meanwhile(scope, old, part, 1) if kind < 0.55 else self.changed(scope, own, part, depth - 1)
                values.append(new)
            if not isinstance(ty, tuple):
                fields = list(enumerate(values))
                self.random.shuffle(fields)
                return ("record", ty, fields)
            return ("tuple", values)
        node = self.operation(scope, self.random.choice(CHANGES[ty]), old, 1)
        if self.often(0.25):
            node = self.operation(scope, self.random.choice(CHANGES[ty]), node, 1)
        return node

    # Steps.

    def steps(self, scope, count, depth):
        found = [self.step(scope, depth) for _ in range(count)]
        return [step for step in found if step]

    def step(self, scope, depth):
        """A step of a block, whose names the rest of the block knows. `None` if there is nothing to do it with."""
        changing = [(name, ty) for name, ty, can_change in scope.names if can_change]
        kinds = {self.new: 16, self.assigned: 40, self.placed: 24, self.apart: 6, self.other_name: 8,
                 self.named: 7 * self.named_often, self.taken: 5 * self.named_often}
        if depth > 0 and self.left > 0:
            kinds.update({self.loop: 16 * self.loops_often, self.condition_first: 6, self.deferred: 4 * self.deferred_often, self.closure: 7 * self.applied_often})
        if not changing:
            return self.new(scope, None, depth)
        kind = self.random.choices(list(kinds), list(kinds.values()))[0]
        return kind(scope, self.random.choice(changing[-4:]), depth)

    def new(self, scope, _one, depth):
        ty, name, is_mut = self.some_type(), self.name("v"), self.often(0.75)
        node = ("let", is_mut, name, ty, self.value(scope, ty, depth + 1))
        scope.names.append((name, ty, is_mut))
        return node

    def other_name(self, scope, one, _depth):
        name, is_mut = self.name("v"), self.often(0.5)
        scope.names.append((name, one[1], is_mut))
        return ("let", is_mut, name, one[1], ("path", one[0], []))

    def named(self, scope, one, depth):
        """A changed value that has a name of its own, until the old variable gets it, or not on every way."""
        (old, ty), inside = one, scope.inner()
        name, is_mut = self.name("v"), self.often(0.3)
        steps = [("let", is_mut, name, ty, self.changed(scope, ("path", old, []), ty, 2) if self.often(0.85) else ("path", old, []))]
        inside.names.append((name, ty, is_mut))
        if self.often(0.4):
            steps += self.steps(inside, self.random.randint(1, 2), self.random.randint(0, 1))

        def back(scope=inside):
            new = ("path", name, [])
            return ("put", old, [], new if self.often(0.6) else self.changed(scope, new, ty, 2), False, False)

        kind = self.random.random()
        if self.often(0.3):
            steps.append(self.read_first(inside, name, ty, back))
        if kind < 0.5:
            steps.append(back())
        elif kind < 0.6:
            # The code of an `attempt` can fail before the old variable gets the value, or after that.
            scope = inside.inner(in_loop=False, can_leave=False, can_fail=True)
            may_fail = ("let", False, self.name("v"), INT, ("risky", self.value(scope, INT, 1)))
            caught = back(scope)
            both = [may_fail, caught] if self.often(0.7) else [caught, may_fail]
            steps.append(("let", False, self.name("v"), INT, ("attempt", ("block", both, ("value", 1, "1")), ("value", 2, "2"))))
        elif kind < 0.8:
            other = back() if self.often(0.7) else self.assigned(inside, one, 0)
            steps.append(("if", self.condition(inside), ("block", [back()], None), ("block", [other], None)))
        elif scope.in_loop:
            leave = ("leave", self.random.choice(["break", "continue"]), None)
            first = [back(), leave] if self.often(0.7) else [leave]
            steps += [("if", self.condition(inside), ("block", first[:-1], None), ("block", [], None)), back()]
            if len(first) == 1 or self.often(0.5):
                steps[-2] = ("if", self.condition(inside), leave, ("block", [], None))
        else:
            steps.append(("if", self.condition(inside), ("block", [back()], None), ("block", [], None)))
        if self.often(0.3):
            steps += self.steps(inside, 1, 0)
        return ("block", steps, None)

    def read_first(self, scope, name, ty, back):
        """An argument, a part, or a field that has the new value, before a later one changes the old variable."""
        new, later = ("path", name, []), lambda ty: ("block", [back()], self.value(scope, ty, 1))
        calls = [(call, result, given) for call, (result, given, _, _) in OPERATIONS.items() if given[0] == ty and len(given) > 1]
        fields = [(record, at) for record, all_fields in RECORDS.items() for at, (_, part) in enumerate(all_fields) if part == ty]
        kind = self.random.random()
        if calls and kind < 0.4:
            call, result, given = self.random.choice(calls)
            made = ("op", call, [new, *(later(one) for one in given[1:])])
        elif fields and kind < 0.7:
            result, at = self.random.choice(fields)
            others = [other for other in range(len(RECORDS[result])) if other != at]
            changing = self.random.choice(others)
            made = [(at, new)] + [(other, (later if other == changing else lambda one: self.value(scope, one, 1))(RECORDS[result][other][1])) for other in others]
            made = ("record", result, made)
        else:
            result = (ty, INT)
            made = ("tuple", [new, later(INT)])
        kept = self.name("v")
        scope.names.append((kept, result, False))
        return ("let", False, kept, result, made)

    def taken(self, scope, one, _depth):
        """A pattern takes elements out of an array, and then the variable with it changes."""
        found = []
        for name, own, can_change in scope.names[-6:]:
            nodes, types = self.paths(name, own)
            found += [(node, ty, name, own, can_change) for node, ty in zip(nodes, types) if ty in INSIDE]
        if not found:
            return None
        node, ty, name, own, can_change = self.random.choice(found)
        names, inside = [self.name("p") for _ in range(self.random.randint(1, 2))], scope.inner()
        inside.names += [(part, INSIDE[ty], False) for part in names]
        steps = [self.assigned(inside, (name, own) if can_change else one, 0)] + self.steps(inside, self.random.randint(1, 2), 0)
        return ("taken", names, node, ("block", steps, None))

    def assigned(self, scope, one, depth):
        name, ty = one
        if self.often(self.changes):
            return ("put", name, [], self.changed(scope, ("path", name, []), ty, 2), False, False)
        return ("put", name, [], self.value(scope, ty, depth + 1), False, False)

    def ways(self, scope, ty):
        """The way to some place in a value, also through arrays, where it can be missing."""
        ways = []
        while self.often(0.75) and len(ways) < 4:
            if ty in INSIDE:
                numbers = [name for name, own, can_change in scope.names if own == INT and not can_change]
                if numbers and self.often(0.35):
                    name = self.random.choice(numbers)
                    ways.append((("path", name, []), "[%s.to_usize()]" % name))
                else:
                    at = self.random.randrange(2)
                    ways.append((at, "[%d]" % at))
                ty = INSIDE[ty]
            elif parts(ty) and not isinstance(ty, tuple):
                at, text, ty = self.random.choice(parts(ty))
                ways.append((at, text))
            else:
                break
        return ways, ty

    def placed(self, scope, one, depth):
        name, ty = one
        ways, inside = self.ways(scope, ty)
        if inside in (ITEMS, STATES, GRID) and self.often(0.25) and all(isinstance(at, int) and text[0] == "." for at, text in ways):
            how = self.random.choice(["set", "insert", "remove"])
            return ("at", name, ways, how, self.random.randrange(2), self.value(scope, INSIDE[inside], 1))
        if not ways:
            return None
        adds = inside == INT and self.often(0.4)
        own = self.changed(scope, ("path", name, ways), inside, 2) if not adds and self.often(0.7) else self.value(scope, inside, depth)
        return ("put", name, ways, own, adds, self.often(0.4))

    def apart(self, scope, _one, _depth):
        wholes = [(name, ty) for name, ty, _ in scope.names if isinstance(ty, tuple)]
        if not wholes:
            return None
        whole, ty = self.random.choice(wholes)
        names = [self.name("p") for _ in ty]
        scope.names += [(name, part, False) for name, part in zip(names, ty)]
        return ("apart", names, ("path", whole, []))

    def body(self, scope, one, depth):
        """The body of a loop, which is left early now and then."""
        early = ("if", self.condition(scope), ("leave", self.random.choice(["break", "continue"]), None), ("block", [], None))
        is_early = self.often(0.15)
        steps = self.steps(scope, self.random.randint(1, 3), depth - 1)
        if self.often(0.6):
            steps.append(self.assigned(scope, one, 0))
        if is_early:
            steps.insert(self.random.randint(0, len(steps)), early)
        return ("block", steps, None)

    def loop(self, scope, one, depth):
        inside, name, kind = scope.inner(in_loop=True), self.name("i"), self.random.random()
        if kind < 0.45:
            inside.names.append((name, INT, False))
            return ("for", name, self.random.randint(1, 3), self.body(inside, one, depth))
        if kind < 0.6:
            condition = self.condition(scope.later())
            inside.names.append((name, INT, False))
            return ("while", name, self.random.randint(1, 3), condition, self.body(inside, one, depth))
        if kind < 0.85:
            ty = self.random.choice([ITEMS, GRID, STATES])
            items = self.leaf(scope, ty)
            inside.names.append((name, INSIDE[ty], False))
            return ("each", name, items, self.body(inside, one, depth))
        ty, key = self.random.choice([TABLE, SHELVES]), self.name("k")
        table = self.leaf(scope, ty)
        inside.names += [(key, INT, False), (name, ITEMS if ty == TABLE else "State", False)]
        return ("pairs", key, name, table, self.body(inside, one, depth))

    def condition_first(self, scope, one, depth):
        inside = scope.inner()
        steps = self.steps(inside, 1, depth - 1) + [self.assigned(inside, one, 0)]
        return ("if", self.condition(scope), ("block", steps, None), ("block", [], None))

    def deferred(self, scope, one, _depth):
        return ("defer", self.assigned(scope.later(), one, 0))

    def closure(self, scope, one, depth):
        name, parameter = self.name("c"), self.name("a")
        ty = one[1] if self.often(0.5) else INT
        inside = scope.closed(ty)
        inside.names.append((parameter, INT, False))
        steps = self.steps(inside, self.random.randint(0, 1), depth - 1)
        if self.often(0.6):
            steps.append(self.assigned(inside, one, 0))
        node = ("closure", name, parameter, ty, ("block", steps, self.value(inside, ty, 1)))
        scope.closures.append((name, ty))
        return node

    # Functions.

    def arguments(self, scope, number):
        """Values for all parameters but the first. Those that the function has itself are often made from the old ones."""
        given = []
        own = scope.function == number
        for name, ty, _ in self.functions[number][0][1:]:
            # One of a step before, or one that is made here.
            named = [other for other, one, _ in scope.names[-4:] if own and one == ty and other != name]
            if named and self.often(0.5):
                given.append(("path", self.random.choice(named), []))
            elif own and self.often(0.7):
                given.append(self.changed(scope, ("path", name, []), ty, 2))
            else:
                given.append(self.value(scope, ty, 1))
        return given

    def function(self):
        """A function that calls itself, mostly at its end."""
        number, result = len(self.functions), self.some_type()
        types = [result, *(self.some_type() for _ in range(self.random.randint(0, 2)))]
        parameters = [(self.name("n"), INT, False)] + [(self.name("m"), ty, self.often(0.3)) for ty in types]
        self.functions.append((parameters, result, None))
        scope = Scope(number, result)
        scope.names = list(parameters)
        again = lambda: ("call", number, [("less", parameters[0][0]), *self.arguments(scope, number)])
        steps = [("stop", parameters[0][0], self.leaf(scope, result))]
        for name, ty, _ in parameters[1:]:
            if self.often(0.3):
                more = self.name("v")
                steps.append(("let", False, more, ty, self.changed(scope, ("path", name, []), ty, 2)))
                scope.names.append((more, ty, False))
        steps += self.steps(scope, self.random.randint(0, 2), 1)
        if self.often(0.25):
            steps.append(("if", self.condition(scope), ("leave", "return", again()), ("block", [], None)))
        last = again()
        kind = self.random.random()
        if kind < 0.2:
            last = ("if", self.condition(scope), last, self.value(scope, result, 1))
        elif kind < 0.35:
            name = self.name("v")
            steps.append(("let", True, name, result, last))
            scope.names.append((name, result, True))
            last = self.changed(scope, ("path", name, []), result, 2)
        self.functions[number] = (parameters, result, ("block", steps, last))

    def program(self):
        """The steps of a program, whose names are all printed at its end."""
        if self.often(0.4):
            self.function()
        scope = Scope(None, INT)
        scope.can_leave = False
        steps = [self.new(scope, None, 1) for _ in range(self.random.randint(1, 2))]
        for number, (_, ty, _) in enumerate(self.functions):
            name = self.name("v")
            steps.append(("let", True, name, ty, ("call", number, [("value", 3, "3"), *self.arguments(scope, number)])))
            scope.names.append((name, ty, True))
        steps += self.steps(scope, self.random.randint(2, 5), self.random.choice([2, 2, 3]))
        return self.functions, [step for step in steps if step[0] != "defer"]
