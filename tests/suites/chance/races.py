"""Writes programs by chance in which tasks, handlers, and the code around them use the same variables, and compares what
the compiler says with what is right (EFF-33): it refuses each program in which two of them can use one variable at the
same time, and each with a function where the language cannot say that it changes a variable (EFF-59). It takes every
other one. What it takes runs natively with the objects checked, and prints the right numbers.

What is right follows from how the program is made: a handler takes turns with itself, so there is a race if tasks run
and two others use the variable, the clauses of two handlers, or those of one and the code beside the tasks.

python3 races.py <asterion> <folder> [seed] [seconds]
"""
import os, random, re, resource, subprocess, sys, time
from collections import Counter

from memory import limited

limited()
asterion, folder = os.path.realpath(sys.argv[1]), sys.argv[2]
seed = int(sys.argv[3]) if len(sys.argv) > 3 else 1
seconds = int(sys.argv[4]) if len(sys.argv) > 4 else 100
chance = random.Random(seed)
os.makedirs(folder, exist_ok=True)

EACH = 4000
TASKS = 4


def head(name):
    """An effect, and every way to handle it with a function that somebody gives."""
    low = name.lower()
    clause = "%s.add(n) => { note(n); resume(()) }" % name
    row = "fn() -> T does (%s, E)" % name
    return f"""
effect {name} {{ fn add(n: i32) -> Unit }}
effect Hook{name} {{ fn run(note: fn(i32) -> Unit, body: fn() -> Unit does (Others, Async)) -> Unit }}
trait Around{name} {{ fn around_{low}[T, E](self, note: fn(i32) -> Unit does E, body: {row}) -> T does E }}
type Way{name}[E] = {{ run: fn(fn(i32) -> Unit does E, fn() -> Unit does (Others, Async, E)) -> Unit does ({"B" if name == "A" else "A"}, Async, E) }}

fn with_{low}[T, E](note: fn(i32) -> Unit does E, body: {row}) -> T does E {{ handle body() {{ {clause} }} }}
fn through_{low}[T, E](body: {row}, note: fn(i32) -> Unit does E) -> T does E {{
  let again = fn(n: i32) note(n)
  with_{low}(again, fn() body())
}}
fn known_{low}[N: Note, T, E](note: local N, body: {row}) -> T does E {{
  handle body() {{ {name}.add(n) => {{ note.note(n); resume(()) }} }}
}}
impl Around{name} for One {{
  fn around_{low}[T, E](self, note: fn(i32) -> Unit does E, body: {row}) -> T does E {{ with_{low}(note, body) }}
}}
fn hooks_{low}[T](body: fn() -> T does (Hook{name}, {"B" if name == "A" else "A"}, Async)) -> T does {"B" if name == "A" else "A"}, Async {{
  handle body() {{ Hook{name}.run(note, body) => {{ with_{low}(note, body); resume(()) }} }}
}}
"""


HEAD = f"""import std/async (Async)

effect Others = A, B
type One = {{ n: i32 }}
type Job = {{ run: fn() -> Unit does (Console, Async) }}
trait Note {{ fn note(local self, n: i32) -> Unit }}
impl Note for fn(i32) -> Unit {{ fn note(local self, n: i32) -> Unit {{ self(n) }} }}
fn job(run: kept fn() -> Unit does (Console, Async)) -> Job {{ Job {{ run }} }}
fn many[E](add: fn(i32) -> Unit does E) -> Unit does E {{ for n in 0..{EACH} {{ add(n) }} }}
{head("A")}{head("B")}"""


def inner(effects, has_tasks, beside):
    """The code under the handlers: it performs all effects, in tasks or itself, and may use a variable itself."""
    adds = "for n in 0..%d { %s }" % (EACH, "; ".join("%s.add(n)" % name for name in effects))
    own = "many(%s)" % beside if beside else ""
    if has_tasks:
        return "async.scope(fn(scope) { for _ in 0..%d { scope.spawn { %s } }\n%s })" % (TASKS, adds, own or "()")
    return "%s\n%s" % (adds, own)


def handled(way, name, note, code, is_last):
    low = name.lower()
    if way == "inline":
        return "handle {\n%s\n} { %s.add(n) => { (%s)(n); resume(()) } }" % (code, name, note)
    if way == "call":
        return "with_%s(%s) {\n%s\n}" % (low, note, code)
    if way == "swapped":
        return "through_%s(fn() {\n%s\n}, %s)" % (low, code, note)
    if way == "chosen":
        return "with_%s(if is_chosen { %s } else { fn(_) () }) {\n%s\n}" % (low, note, code)
    if way == "pipe":
        return "(%s) |> with_%s(_, fn() {\n%s\n})" % (note, low, code)
    if way == "with":
        return "{\nwith with_%s(%s)\n%s\n}" % (low, note, code)
    if way == "trait":
        return "One { n: 1 }.around_%s(%s) {\n%s\n}" % (low, note, code)
    if way == "known":
        return "known_%s(%s) {\n%s\n}" % (low, note, code)
    if way == "operation":
        return "hooks_%s { Hook%s.run(%s, fn() {\n%s\n}) }" % (low, name, note, code)
    return "(way_%s.run)(%s, fn() {\n%s\n})" % (low, note, code)


WAYS = ["inline", "call", "swapped", "chosen", "pipe", "with", "trait", "known"]
# These have the effects of both handlers in the type of the code under them, so they stand inside of the other one.
OF_BOTH = ["operation", "field"]
# A function that changes a variable has an effect. The type of a value that implements a trait cannot say it, and neither
# can that of an argument of an operation. So the compiler refuses every program with one of these ways, with this code. If
# it took one, nobody would see a race in it.
NEVER = {"known": "TYP-20", "operation": "EFF-59"}


def program():
    effects = chance.choice([["A"], ["B"], ["A", "B"], ["A", "B"]])
    has_tasks = chance.random() < 0.75
    uses = [chance.choice(["seen", "seen", "other", "third"]) for _ in effects]
    beside = chance.choice([None, None, "seen", "other"])
    notes = lambda name: name + "_note" if chance.random() < 0.7 else "fn(n: i32) { %s = %s.push(n) }" % (name, name)
    code = inner(effects, has_tasks, notes(beside) if beside else None)
    ways = []
    order = list(zip(effects, uses))
    chance.shuffle(order)
    for depth, (name, used) in enumerate(order):
        of_both = OF_BOTH if depth == 0 and len(effects) == 2 and has_tasks else []
        way = chance.choice(WAYS + of_both)
        ways.append(way)
        code = handled(way, name, notes(used), code, depth == 0)
    amount = EACH * (TASKS if has_tasks else 1)
    counts = {name: amount * uses.count(name) + (EACH if beside == name else 0) for name in ("seen", "other", "third")}
    is_race = has_tasks and any(uses.count(name) + (beside == name) > 1 and name in uses for name in counts)
    start = "let is_chosen = async.check() == ()\n"
    for name in counts:
        start += "let mut %s: Array[i32] = []\nlet %s_note = fn(n: i32) { %s = %s.push(n) }\n" % (name, name, name, name)
    for way, (name, _) in zip(ways, order):
        if way == "field":
            start += "let way_%s = Way%s { run: fn(note, body) with_%s(note, body) }\n" % (name.lower(), name, name.lower())
    end = '\nprint_line("${seen.len()} ${other.len()} ${third.len()}")'
    is_kept = chance.random() < 0.3
    main = start + code + end
    if is_kept:
        main = "let one = job(fn() {\n%s\n})\n(one.run)()" % main
    text = HEAD + "\nfn main() -> Unit does Console, Async {\n%s\n}\n" % main
    wanted = " ".join(str(counts[name]) for name in ("seen", "other", "third"))
    never = {NEVER[way] for way in ways if way in NEVER}
    return text, is_race, never, wanted, " ".join(ways) + (" kept" if is_kept else "") + (" tasks" if has_tasks else "")


def limits():
    resource.setrlimit(resource.RLIMIT_CORE, (0, 0))


def run(path):
    env = dict(os.environ, ASTERION_CHECK_OBJECTS="2")
    try:
        done = subprocess.run([asterion, "run", path], capture_output=True, text=True, errors="replace", timeout=60, preexec_fn=limits, env=env)
    except subprocess.TimeoutExpired:
        return None, "", "it did not end"
    return done.returncode, done.stdout, done.stderr


count = Counter()
until = time.time() + seconds
number = 0
while time.time() < until:
    number += 1
    text, is_race, never, wanted, ways = program()
    path = os.path.join(folder, "races_%d.ast" % (number % 20))
    open(path, "w").write(text)
    code, out, err = run(path)
    refused = re.findall(r"error\[([A-Z]+-\d+)\]", err)
    problem = None
    if never:
        # It can also have a race, and a variable that goes through a second function.
        if not never <= set(refused) <= {*NEVER.values(), "EFF-59", "EFF-33"}:
            problem = "not refused with %s" % " and ".join(sorted(never))
    elif refused:
        if not is_race or set(refused) != {"EFF-33"}:
            problem = "refused, although nothing is shared at the same time"
    elif is_race:
        problem = "taken, although two can use one variable at the same time"
    elif code != 0 or out.strip() != wanted:
        problem = "wanted %s, but it said %s" % (wanted, out.strip() or code)
    count["wrong" if problem else "never" if never else "refused" if is_race else "taken"] += 1
    if problem:
        kept = os.path.join(folder, "found_%d_%d.ast" % (seed, number))
        open(kept, "w").write(text)
        said = " | ".join(re.findall(r"(?m)^(?:error|panic).*$", err))[:400]
        print("FOUND", problem, "(%s)" % ways, kept, said, flush=True)
print(seed, number, dict(count))
# If the language changes, the compiler can refuse most programs for a reason of its own, and then this compares nothing.
if count["taken"] * 3 < number:
    print("FOUND too few programs that the compiler takes: %d of %d" % (count["taken"], number))
    sys.exit(1)
sys.exit(1 if count["wrong"] or not count["refused"] or not count["never"] else 0)
