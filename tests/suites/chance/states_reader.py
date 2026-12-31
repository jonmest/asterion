"""Calculates what a program of `states.py` prints. It knows nothing of arrays that change: each value stays as it is, and a
variable gets another one. Every kind of node that `states_maker.py` makes has a function here."""
import threading

from states_shapes import OPERATIONS, ORDERS

# How many steps a program may take, and how large a value may get.
STEPS, LARGEST = 1500, 40


class TooLong(Exception):
    """The program would run for too long or panic, so it is left out."""


class Leave(Exception):
    """`break`, `continue`, or `return` on its way out."""

    def __init__(self, how, value=None):
        self.how, self.value = how, value


class Raised(Exception):
    """A failure on its way to the `attempt` around it."""


class Stopped(Exception):
    """A clause ended its `handle`, so the code under it ends where it is."""


class Ended(Exception):
    """`stop` on its way out of a clause, with the value of the `handle`."""

    def __init__(self, value):
        self.value = value


class Answered(Exception):
    """`return` on its way out of a clause, with the answer. That of the code under the `handle` is a `Leave`, which
    goes through a clause that waits for it."""

    def __init__(self, value):
        self.value = value


class Around:
    """The variables of a block, and the handler of the code in it. A closure keeps those of its time."""

    def __init__(self, outer=None, handler=None):
        self.outer, self.values = outer, {}
        self.handler = handler or (outer and outer.handler)

    def find(self, name):
        around = self
        while around is not None and name not in around.values:
            around = around.outer
        if around is None:
            raise TooLong
        return around.values


class Handler:
    """A `handle` whose clause answers, ends it with `stop`, or does something after `resume`. Its code runs in a thread, so that it can
    wait in the middle. Only one of the two runs at a time."""

    def __init__(self, reader, outside, number, clause):
        self.reader, self.outside, self.number, self.clause = reader, outside, number, clause
        self.told, self.answered = threading.Semaphore(0), threading.Semaphore(0)
        self.news, self.answer, self.thread = None, None, None

    def run(self, body, around):
        def work():
            try:
                self.news = ("done", self.reader.run(body, Around(around, self)))
            except BaseException as problem:
                self.news = ("left", problem)
            self.told.release()

        self.thread = threading.Thread(target=work, daemon=True)
        self.thread.start()
        try:
            return self.wait()
        finally:
            self.stop()

    def stop(self):
        """Ends the code where it waits. What it deferred runs before anybody gets the value of the clause [EFF-13]."""
        if self.thread.is_alive():
            self.answer = Stopped()
            self.answered.release()
            self.thread.join()

    def wait(self):
        """Goes on until the code ends, and gives the value of the whole `handle`."""
        self.told.acquire()
        kind, value = self.news
        if kind == "done":
            return value
        if kind == "left":
            raise value
        inside, goes_on = Around(self.outside), []

        def resume(answer):
            goes_on.append(True)
            return self.resume(answer)

        inside.values.update({self.number: value, "resume": resume})
        try:
            value = self.reader.run(self.clause, inside)
        except Answered as answered:
            value = answered.value
        except Ended as ended:
            self.stop()
            return ended.value
        return value if goes_on else self.resume(value)

    def resume(self, value):
        self.answer = value
        self.answered.release()
        return self.wait()

    def perform(self, value):
        self.news = ("asks", value)
        self.told.release()
        self.answered.acquire()
        if isinstance(self.answer, Stopped):
            raise self.answer
        return self.answer


class Reader:
    def __init__(self, functions):
        self.functions, self.said, self.steps = functions, [], 0

    def run(self, node, around):
        self.steps += 1
        if self.steps > STEPS:
            raise TooLong
        return getattr(self, "do_" + node[0])(around, *node[1:])

    def all(self, nodes, around):
        return [self.run(node, around) for node in nodes]

    def do_value(self, _around, value, _text):
        return value

    def do_path(self, around, name, ways):
        value = around.find(name)[name]
        for at in self.places(around, ways):
            if at >= len(value):
                raise TooLong
            value = value[at]
        return value

    def places(self, around, ways):
        return [at if isinstance(at, int) else self.run(at, around) for at, _ in ways]

    def do_less(self, around, name):
        return around.find(name)[name] - 1

    def do_later(self, around, node):
        return lambda: self.run(node, around)

    def do_say(self, around, node):
        value = self.run(node, around)
        self.said.append("say %d" % value)
        return value

    def do_op(self, around, name, arguments):
        values = {at: self.run(arguments[at], around) for at in ORDERS[name]}
        value = OPERATIONS[name][2](*(values[at] for at in range(len(arguments))))
        if not isinstance(value, int) and len(value) > LARGEST:
            raise TooLong
        return value

    def do_tuple(self, around, parts):
        return tuple(self.all(parts, around))

    def do_record(self, around, _ty, fields):
        """The fields are calculated in the order in which they are written, and can stand in any."""
        values = {at: self.run(node, around) for at, node in fields}
        return tuple(values[at] for at in range(len(values)))

    def do_with(self, around, _ty, whole, fields):
        whole = list(self.run(whole, around))
        for at, node in fields:
            whole[at] = self.run(node, around)
        return tuple(whole)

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

    def do_let(self, around, _is_mut, name, _ty, node):
        around.values[name] = self.run(node, around)

    def do_apart(self, around, names, node):
        around.values.update(zip(names, self.run(node, around)))

    def do_put(self, around, name, ways, node, adds, _is_named):
        """`name.items[1] = node`. Nothing happens if there is no such place."""
        places = self.places(around, ways)
        old = whole = around.find(name)[name]
        for at in places:
            if at >= len(old):
                return
            old = old[at]
        value = self.run(node, around)
        around.find(name)[name] = self.replaced(whole, places, (old + value) % 997 if adds else value)

    def replaced(self, whole, places, value):
        if not places:
            return value
        at = places[0]
        return whole[:at] + (self.replaced(whole[at], places[1:], value),) + whole[at + 1:]

    def do_at(self, around, name, ways, how, place, node):
        """`set`, `insert`, or `remove` at a place that is there."""
        items = self.do_path(around, name, ways)
        if place >= len(items):
            return
        whole = around.find(name)[name]
        value = (self.run(node, around),) if how != "remove" else ()
        new = items[:place] + value + items[place + (how != "insert"):]
        around.find(name)[name] = self.replaced(whole, self.places(around, ways), new)

    def rounds(self, around, all_values, body):
        for values in all_values:
            inside = Around(around)
            inside.values.update(values)
            try:
                self.run(body, inside)
            except Leave as leave:
                if leave.how == "break":
                    return
                if leave.how == "return":
                    raise

    def do_for(self, around, name, count, body):
        self.rounds(around, [{name: number} for number in range(count)], body)

    def do_each(self, around, name, items, body):
        self.rounds(around, [{name: one} for one in self.run(items, around)], body)

    def do_pairs(self, around, key, name, table, body):
        self.rounds(around, [{key: one, name: value} for one, value in self.run(table, around)], body)

    def do_while(self, around, name, count, condition, body):
        def values():
            around.values[name] = 0
            while around.values[name] < count and self.holds(condition, around):
                around.values[name] += 1
                yield {}
        self.rounds(around, values(), body)

    def do_leave(self, around, how, node):
        raise Leave(how, self.run(node, around) if node else None)

    def called(self, body, inside):
        try:
            return self.run(body, inside)
        except Leave as leave:
            return leave.value

    def do_closure(self, around, name, parameter, _ty, body):
        def call(value):
            inside = Around(around)
            inside.values[parameter] = value
            return self.called(body, inside)
        around.values[name] = call

    def do_apply(self, around, name, argument):
        call = around.find(name)[name]
        return call(self.run(argument, around))

    def do_fold(self, around, count, start, state, item, _ty, body):
        value = self.run(start, around)
        for number in range(count):
            inside = Around(around)
            inside.values.update({state: value, item: number})
            value = self.called(body, inside)
        return value

    def do_call(self, around, number, arguments):
        arguments = self.all(arguments, around)
        parameters, _result, body = self.functions[number]
        inside = Around()
        for (name, _ty, _is_mut), value in zip(parameters, arguments):
            inside.values[name] = value
        return self.called(body, inside)

    def do_stop(self, around, name, node):
        if around.find(name)[name] <= 0:
            raise Leave("return", self.run(node, around))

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

    def do_choice(self, around, maybe, name, some, none):
        found = self.run(maybe, around)
        inside = Around(around)
        if found:
            inside.values[name] = found[0]
        return self.run(some if found else none, inside)

    def do_taken(self, around, names, node, body):
        """`match` with a pattern for the first elements of an array."""
        items = self.run(node, around)
        if len(items) >= len(names):
            inside = Around(around)
            inside.values.update(zip(names, items))
            self.run(body, inside)

    def do_handle(self, around, body, number, clause):
        return Handler(self, around, number, clause).run(body, around)

    def do_perform(self, around, node):
        return around.handler.perform(self.run(node, around))

    def do_end(self, around, node):
        raise Ended(self.run(node, around))

    def do_answer(self, around, node):
        raise Answered(self.run(node, around))

    def do_resume(self, around, node):
        return around.find("resume")["resume"](self.run(node, around))
