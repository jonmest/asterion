"""Writes a program of `states.py` in Asterion. Every kind of node that `states_maker.py` makes has a function here."""
from states_shapes import OPERATIONS, RECORDS, written_type


class Writer:
    def __init__(self, functions, mark):
        self.functions, self.mark = functions, mark

    def of(self, node):
        return getattr(self, node[0] + "_")(*node[1:])

    def value_(self, _value, text):
        return text

    def path_(self, name, ways):
        return name + "".join(text for _, text in ways)

    def less_(self, name):
        return name + " - 1"

    def later_(self, node):
        return "fn() %s" % self.of(node)

    def say_(self, node):
        return "say(%s)" % self.of(node)

    def op_(self, name, arguments):
        written = OPERATIONS[name][3]
        texts = [self.of(node) for node in arguments]
        if written.startswith("{0}.") and arguments[0][0] in ("less", "perform", "risky"):
            texts[0] = "(%s)" % texts[0]
        return written.format(*texts)

    def tuple_(self, parts):
        return "(%s)" % ", ".join(map(self.of, parts))

    def fields(self, ty, fields):
        return ", ".join("%s: %s" % (RECORDS[ty][at][0], self.of(node)) for at, node in fields)

    def record_(self, ty, fields):
        return "%s { %s }" % (ty, self.fields(ty, fields))

    def with_(self, ty, whole, fields):
        return "{ ..%s, %s }" % (self.of(whole), self.fields(ty, fields))

    def holds(self, condition):
        node, by, wanted = condition
        return "(%s) %% %d == %d" % (self.of(node), by, wanted)

    def if_(self, condition, then, otherwise):
        text = "if %s { %s }" % (self.holds(condition), self.inside(then))
        if otherwise == ("block", [], None):
            return text
        return "(%s else { %s })" % (text, self.inside(otherwise))

    def stop_(self, name, node):
        return "if %s <= 0 { return %s }" % (name, self.of(node))

    def inside(self, node):
        if node[0] != "block":
            return self.of(node)
        steps, value = node[1:]
        return "\n%s\n" % "\n".join([*map(self.of, steps), self.of(value) if value else "()"])

    def block_(self, steps, value):
        return "{ %s }" % self.inside(("block", steps, value))

    def let_(self, is_mut, name, ty, node):
        return "let %s%s: %s = %s" % ("mut " if is_mut else "", name, written_type(ty), self.of(node))

    def apart_(self, names, node):
        return "let (%s) = %s" % (", ".join(names), self.of(node))

    def guarded(self, name, ways, change, more=()):
        """A change of a place, if everything on the way to it is there."""
        path, checks = name, []
        for _, text in ways:
            if text[0] == "[":
                checks.append("%s.len() > %s" % (path, text[1:-1]))
            path += text
        checks += ["%s.len() > %d" % (path, place) for place in more]
        return "if %s { %s }" % (" && ".join(checks), change) if checks else change

    def put_(self, name, ways, node, adds, is_named):
        path, value = self.path_(name, ways), self.of(node)
        change = "%s = (%s + %s) %% 997" % (path, path, value) if adds else "%s = %s" % (path, value)
        text = self.guarded(name, ways, change)
        first = next((at for at, (place, text) in enumerate(ways) if text[0] == "[" and isinstance(place, int)), None)
        if is_named and first is not None:
            # The place is in a variable, and not written out.
            before, place = self.path_(name, ways[:first]), ways[first][0]
            text = text.replace("%s[%d]" % (before, place), "%s[at%d]" % (before, place))
            text = text.replace("%s.len() > %d" % (before, place), "%s.len() > at%d" % (before, place), 1)
            text = "{\nlet at%d: usize = %d\n%s\n}" % (place, place, text)
        return text

    def at_(self, name, ways, how, place, node):
        path = self.path_(name, ways)
        value = "" if how == "remove" else ", " + self.of(node)
        return self.guarded(name, ways, "%s = %s.%s(%d%s)" % (path, path, how, place, value), [place])

    def for_(self, name, count, body):
        return "for %s in 0..%d { %s }" % (name, count, self.inside(body))

    def each_(self, name, items, body):
        return "for %s in %s { %s }" % (name, self.of(items), self.inside(body))

    def pairs_(self, key, name, table, body):
        return "for (%s, %s) in %s { %s }" % (key, name, self.of(table), self.inside(body))

    def while_(self, name, count, condition, body):
        return "let mut %s: i32 = 0\nwhile %s < %d && %s {\n%s += 1\n%s }" % (
            name, name, count, self.holds(condition), name, self.inside(body))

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

    def defer_(self, node):
        return "defer { %s }" % self.of(node)

    def risky_(self, node):
        return "risky(%s)?" % self.of(node)

    def attempt_(self, body, other):
        return "(match (attempt { %s }) { Ok(value) => value\n Err(_) => %s })" % (self.inside(body), self.of(other))

    def choice_(self, maybe, name, some, none):
        return "(match (%s) { Some(%s) => %s\n None => %s })" % (self.of(maybe), name, self.of(some), self.of(none))

    def taken_(self, names, node, body):
        return "match %s {\n[%s, ..] => { %s }\n_ => ()\n}" % (self.of(node), ", ".join(names), self.inside(body))

    def handle_(self, body, number, clause):
        return "(handle { %s } { Tick.tick(%s) => { %s } })" % (self.inside(body), number, self.inside(clause))

    def perform_(self, node):
        return "Tick.tick(%s)" % self.of(node)

    def end_(self, node):
        return "stop %s" % self.of(node)

    def answer_(self, node):
        return "return %s" % self.of(node)

    def resume_(self, node):
        return "resume(%s)" % self.of(node)

    def function(self, number):
        parameters, result, body = self.functions[number]
        parameters = ", ".join("%s%s: %s" % ("mut " if is_mut else "", name, written_type(ty)) for name, ty, is_mut in parameters)
        return "fn %s_%d(%s) -> %s does Console { %s }" % (self.mark, number, parameters, written_type(result), self.inside(body))
