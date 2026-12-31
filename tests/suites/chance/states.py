"""Compares programs that change arrays, tuples, records, maps, and texts with a simple reader of the same programs.

python3 states.py <asterion> <folder> <seed> <programs> [native|browser|both]

The compiler changes values in place where nobody can tell the difference [EXP-07], makes loops of functions that end
by calling themselves [EXP-30], and gives the parts of a tuple variables of their own. Both targets get their code
after that, so a mistake there is the same on both. Here, each program is made at random (`states_maker.py`), calculated
by a reader whose values never change (`states_reader.py`), and run. Natively, `ASTERION_CHECK_OBJECTS` also counts the
references to every object. A program that does something else is made smaller before it is shown.
"""
import os
import subprocess
import sys

from states_maker import Maker
from states_reader import Around, Leave, Raised, Reader, TooLong
from states_shapes import HEAD, KEPT, OPERATIONS, shown
from states_writer import Writer

# How many programs are in one file, how long one is at most, and how often one that is wrong is tried while it is made
# smaller.
TOGETHER, SIZE, TRIES = 400, 4000, 400


def written(number, functions, steps):
    """A program as a function, and what it prints. `None` if it takes too long or has no meaning."""
    reader, around = Reader(functions), Around()
    names = [(step[2], step[3]) for step in steps if step[0] == "let"]
    lines = ["== %d" % number]
    try:
        for step in steps:
            reader.run(step, around)
        lines += reader.said
        lines += [shown(around.values[name], ty) for name, ty in names]
    except (TooLong, Leave, Raised, RecursionError):
        return None
    writer = Writer(functions, "f%d" % number)
    text = [writer.function(position) for position in range(len(functions))]
    body = [writer.of(step) for step in steps] + ["print_line(%s.debug())" % ("read_all(%s)" % name if ty == KEPT else name) for name, ty in names]
    text.append('fn f%d() -> Unit does Console {\nprint_line("== %d")\n%s\n}' % (number, number, "\n".join(body)))
    whole = "\n\n".join(text)
    return (whole, lines) if len(whole) < SIZE else None


class Runner:
    def __init__(self, asterion, folder):
        self.asterion, self.folder = asterion, folder

    def run(self, target, programs, name):
        """What each program printed, by its number, and what else was said."""
        path = os.path.join(self.folder, name + ".ast")
        with open(path, "w", encoding="utf-8") as file:
            file.write(HEAD + "\n" + "\n\n".join(text for text, _ in programs.values()))
            file.write("\n\nfn main() -> Unit does Console {\n%s\n}\n" % "\n".join("f%d()" % number for number in programs))
        environment = {**os.environ, "ASTERION_CHECK_OBJECTS": "2"}
        try:
            done = subprocess.run([self.asterion, "run", "--target", target, path], capture_output=True, text=True,
                                  errors="replace", timeout=300, env=environment)
        except subprocess.TimeoutExpired:
            return {}, "it did not end"
        found, now = {}, []
        for line in done.stdout.split("\n")[:-1]:
            if line.startswith("== "):
                now = found.setdefault(int(line[3:]), [])
            now.append(line)
        return found, "" if done.returncode == 0 else mistakes(done.stderr) or "exit code %d" % done.returncode

    def problem(self, target, number, program):
        """What is wrong with one program alone, or nothing."""
        found, said = self.run(target, {number: program}, "one-%s" % target)
        got, wanted = found.get(number, []), program[1]
        if got == wanted and not said:
            return None
        if said:
            return said
        both = next((both for both in zip(wanted + ["nothing"], got + ["nothing"]) if both[0] != both[1]), ("", ""))
        return "wanted %s\n  got    %s" % both


def mistakes(said):
    """What was said about errors, and not about names that nobody uses."""
    parts = [part for part in said.split("\n\n") if not part.lstrip().startswith("warning")]
    return "\n".join("\n".join(parts).split("\n")[:8]).strip()


def smaller(node):
    """Every way to leave out one part of a node."""
    if isinstance(node, list):
        for at in range(len(node) - 1, -1, -1):
            if isinstance(node[at], tuple) and node[at] and isinstance(node[at][0], str):
                yield node[:at] + node[at + 1:]
        for at, part in enumerate(node):
            for other in smaller(part):
                yield node[:at] + [other] + node[at + 1:]
    elif isinstance(node, tuple) and node:
        if node[0] == "if":
            yield node[3]
            yield node[2]
        elif node[0] == "block" and not node[1] and node[2]:
            yield node[2]
        elif node[0] == "op" and OPERATIONS[node[1]][0] == OPERATIONS[node[1]][1][0]:
            yield node[2][0]
        elif node[0] in ("with", "say", "risky", "perform", "end", "answer"):
            yield node[2 if node[0] == "with" else 1]
        elif node[0] in ("attempt", "handle", "choice", "fold"):
            yield node[{"attempt": 2, "handle": 1, "choice": 4, "fold": 2}[node[0]]]
        for at, part in enumerate(node):
            if isinstance(part, (tuple, list)):
                for other in smaller(part):
                    yield node[:at] + (other,) + node[at + 1:]


def smaller_programs(functions, steps):
    for new in smaller(steps):
        yield functions, new
    for at, (parameters, result, body) in enumerate(functions):
        for new in smaller(body):
            yield functions[:at] + [(parameters, result, new)] + functions[at + 1:], steps


def reduced(runner, target, number, functions, steps, problem):
    """The smallest program that is found with a problem of the same kind."""
    kind = "wanted" if problem.startswith("wanted") else problem.split("\n")[0][:30]
    left, has_less = TRIES, True
    while has_less and left > 0:
        has_less = False
        for new_functions, new_steps in smaller_programs(functions, steps):
            try:
                program = written(number, new_functions, new_steps)
            except (KeyError, IndexError, TypeError, AttributeError, ValueError):
                continue
            if program is None:
                continue
            left -= 1
            again = runner.problem(target, number, program)
            if again and again.startswith(kind):
                functions, steps, problem, has_less = new_functions, new_steps, again, True
                break
            if left <= 0:
                break
    return written(number, functions, steps), problem


def main():
    asterion, folder, seed, count = os.path.realpath(sys.argv[1]), sys.argv[2], int(sys.argv[3]), int(sys.argv[4])
    asked = sys.argv[5] if len(sys.argv) > 5 else "both"
    targets = ["native", "browser"] if asked == "both" else [asked]
    os.makedirs(folder, exist_ok=True)
    runner = Runner(asterion, folder)
    number, tried, wrong = seed * 10_000_000, 0, 0
    while tried < count and wrong < 10:
        programs, made = {}, {}
        while len(programs) < min(TOGETHER, count - tried):
            number += 1
            made[number] = Maker(number).program()
            program = written(number, *made[number])
            if program:
                programs[number] = program
        tried += len(programs)
        for target in targets:
            found, said = runner.run(target, programs, "together-%s" % target)
            if not said and all(found.get(one) == lines for one, (_, lines) in programs.items()):
                continue
            # One that stops the others, or leaves objects behind, is found alone.
            suspects = {one: program for one, program in programs.items() if said or found.get(one) != program[1]}
            bad = [(one, runner.problem(target, one, program)) for one, program in suspects.items()]
            bad = [(one, problem) for one, problem in bad if problem]
            if not bad:
                wrong += 1
                print("only together, on %s, from %d: %s" % (target, min(programs), said), flush=True)
            for one, problem in bad[:3]:
                (text, _), problem = reduced(runner, target, one, *made[one], problem)
                print("program %d on %s:\n  %s\n%s\n" % (one, target, problem, text), flush=True)
            wrong += len(bad)
    print("%d programs on %s, %d wrong" % (tried, " and ".join(targets), wrong))
    sys.exit(1 if wrong else 0)


if __name__ == "__main__":
    main()
