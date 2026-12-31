"""Writes programs by chance that are trees of functions with handlers, scopes, and tasks, and knows what each has to print.
The tasks end in every way: somebody waits for them, or nobody does, they are cancelled, or one of them fails and the
others stop. Those that stop still run deferred code, which waits and uses the handlers. Functions go to other tasks
through channels. So a handler is used until the last moment at which something can use it (ARC-14, EFF-21, EFF-36).

The programs run natively with the objects checked. What they print does not depend on time: a task is cancelled only
after it said that it has come to its long wait.

python3 tasks.py <asterion> <folder> [seed] [programs] [target]
"""
import os, random, re, subprocess, sys
from collections import Counter
from concurrent.futures import ThreadPoolExecutor

from memory import limited

limited()
asterion, folder = os.path.realpath(sys.argv[1]), sys.argv[2]
seed = int(sys.argv[3]) if len(sys.argv) > 3 else 1
programs = int(sys.argv[4]) if len(sys.argv) > 4 else 100
target = sys.argv[5] if len(sys.argv) > 5 else "native"
os.makedirs(folder, exist_ok=True)

EFFECTS = ["A", "B", "C"]
HEAD = """import std/async (Async, Channel)
import std/time (Duration)

effect A { fn ask(number: i64) -> i64 }
effect B { fn ask(number: i64) -> i64 }
effect C { fn ask(number: i64) -> i64 }

type Item = { name: String, parts: Array[i64] }

/// Gives back the item itself out of the loop.
fn first(items: Array[Item], size: usize) -> Item {
  for item in items {
    if item.parts.len() == size { return item }
  }
  Item { name: "none", parts: [] }
}

/// Gives back a part of it, changed.
fn longer(items: Array[Item], size: usize, part: i64) -> Item {
  for item in items {
    if item.parts.len() == size { return { ..item, parts: item.parts.push(part) } }
  }
  Item { name: "none", parts: [part] }
}

/// Says that it has come this far, and waits until somebody stops it.
fn stay(ready: Channel[i64]) -> Unit does Async {
  let _ = attempt { ready.send(1)? }
  Async.sleep(Duration.hours(1))
}

"""


class Maker:
    """Makes the functions of one program. Each is a text and a function in Python that says what a call of it gives, and
    how often each effect was asked, if the handlers around it add these numbers."""

    def __init__(self, chance):
        self.chance = chance
        self.functions = []

    def add(self, row, text, means):
        name = "work_%d" % len(self.functions)
        self.functions.append("fn %s() -> i64 does (%s) {\n%s\n}\n" % (name, ", ".join([*sorted(row), "Async"]), text))
        return name, means

    def make(self, row, depth):
        ways = [self.scope, self.scope, self.scope, self.handler, self.handler, self.hand, self.pick]
        way = self.chance.choice(ways) if depth > 0 else self.leaf
        return way(row, depth - 1)

    def leaf(self, row, _):
        times, start = self.chance.randint(1, 3), self.chance.randint(0, 9)
        asks = "".join("; sum += %s.ask(number)" % effect for effect in sorted(row))
        pause = self.chance.choice(["", "", "\n  Async.sleep(Duration.millis(%d))" % self.chance.randint(0, 2)])
        text = "  let mut sum = %d%s\n  for number in 0..%d { sum += number%s }\n  sum" % (start, pause, times, asks)

        def means(adds):
            total = sum(range(times))
            value = start + total + sum(total + times * adds[effect] for effect in row)
            return value, Counter({effect: times for effect in row})

        return self.add(row, text, means)

    def handler(self, row, depth):
        """One more handler, or another one for an effect that has one. It keeps texts that it makes itself."""
        effect, add = self.chance.choice(EFFECTS), self.chance.randint(1, 50)
        inside, inner = self.make(row | {effect}, depth)
        outside = "".join(" + %s.ask(1)" % one for one in sorted(row))
        text = """  let mut seen: Array[String] = []
  let texts = [0, 1, 2].map(fn(number) "${number + %d}")
  let result = handle %s() {
    %s.ask(number) => {
      seen = seen.push(texts[(number %% 3).to_usize()])
      resume(number + %d)
    }
  }
  result + seen.len().to_i64()%s""" % (add, inside, effect, add, outside)

        def means(adds):
            value, asked = inner({**adds, effect: add})
            value += asked.pop(effect, 0) + sum(1 + adds[one] for one in row)
            return value, asked + Counter({one: 1 for one in row})

        return self.add(row, text, means)

    def stopped(self, row, depth):
        """What a task does that never ends by itself: its deferred code runs when it is stopped."""
        inside, inner = self.make(row, min(depth, 1))
        name = "stopped_%d" % len(self.functions)
        self.functions.append("""fn %s(ready: Channel[i64]) -> Unit does (%s) {
  defer {
    Async.sleep(Duration.millis(1))
    let _ = %s()
  }
  stay(ready)
}
""" % (name, ", ".join([*sorted(row), "Async"]), inside))
        return name, inner

    def scope(self, row, depth):
        stops = self.chance.choice([0, 0, 1, 2])
        # A failure stops all tasks of the scope, so in such a scope the others have ended when it comes.
        fails = stops > 0 and self.chance.random() < 0.5
        lines, waited, left = [], [], []
        for _ in range(self.chance.randint(1, 4)):
            inside, inner = self.make(row, depth)
            if fails or self.chance.random() < 0.5:
                lines.append("let task_%d = s.spawn { %s() }" % (len(waited), inside))
                waited.append(inner)
            else:
                lines.append("s.spawn { let _ = %s() }" % inside)
                left.append(inner)
        stopped = [self.stopped(row, depth) for _ in range(stops)]
        base = self.chance.randint(0, 9)
        if stopped:
            lines.append("let ready: Channel[i64] = s.channel(4)")
        begun = [("" if fails else "let stop_%d = " % number) + "s.spawn { %s(ready) }" % name for number, (name, _) in enumerate(stopped)]
        come = ["let _ = ready.receive()"] * len(stopped)
        sums = "%d%s" % (base, "".join(" + task_%d.wait()" % number for number in range(len(waited))))
        if fails:
            lines += ["let sum = " + sums, *begun, "s.spawn {", *come, 'Fail.raise("no more")', "}", "Async.sleep(Duration.hours(1))", "sum"]
        else:
            lines += [*begun, *come, *("stop_%d.cancel()" % number for number in range(len(stopped))), sums]
        text = "  let result = attempt {\n    with s = async.scope\n%s\n  }\n" if fails else "  with s = async.scope\n%s"
        text = text % "\n".join("    " + line for line in lines)
        if fails:
            text += "  match result {\n    Ok(sum) => sum\n    Err(message) => message.byte_len().to_i64()\n  }"

        def means(adds):
            value, asked = base, Counter()
            for inner in waited:
                more, others = inner(adds)
                value, asked = value + more, asked + others
            for inner in [*left, *(inner for _, inner in stopped)]:
                asked += inner(adds)[1]
            return len("no more") if fails else value, asked

        return self.add(row, text, means)

    def hand(self, row, depth):
        """Functions that go to other tasks of the scope through a channel."""
        inside, inner = self.make(row, min(depth, 1))
        works, readers, room = self.chance.randint(1, 5), self.chance.randint(1, 3), self.chance.randint(1, 2)
        text = """  with s = async.scope
  let works: Channel[fn() -> i64 does (%s)] = s.channel(%d)
  let sums = (0..%d).map(fn(_) s.spawn {
    let mut sum = 0
    for work in works { sum += work() }
    sum
  })
  let _ = attempt { for add in 0..%d { works.send(fn() %s() + add)? } }
  works.close()
  sums.map(fn(sum) sum.wait()).sum()""" % (", ".join([*sorted(row), "Async"]), room, readers, works, inside)

        def means(adds):
            value, asked = inner(adds)
            return value * works + sum(range(works)), Counter({effect: count * works for effect, count in asked.items()})

        return self.add(row, text, means)

    def pick(self, row, depth):
        """A loop that keeps one item of many, and one that changes the item that it found."""
        inside, inner = self.make(row, depth)
        sizes = [self.chance.randint(0, 6) for _ in range(self.chance.randint(1, 12))]
        wanted = self.chance.randint(0, 6)
        text = """  let items = %s.map(fn(size) Item { name: "item ${size}", parts: (0..size).map(fn(part) part.to_i64()) })
  let mut best: Option[Item] = None
  for item in items {
    if item.parts.len() >= best.map(fn(best) best.parts.len()).unwrap_or(0) { best = Some(item) }
  }
  let mut found = 0
  for item in items {
    if item.parts.len() == %d {
      let changed = { ..item, parts: item.parts.push(%s()) }
      found = changed.parts.sum()
      break
    }
  }
  if found == 0 { found = %s() }
  found += first(items, %d).parts.sum() + longer(items, %d, 5).parts.sum()
  found + best.map(fn(best) best.parts.sum()).unwrap_or(0) + items.map(fn(item) item.parts.len().to_i64()).sum()""" % (
            "[%s]" % ", ".join(map(str, sizes)), wanted, inside, inside, wanted, wanted)

        def means(adds):
            value, asked = inner(adds)
            found = value + sum(range(wanted)) if wanted in sizes else 0
            times = 1
            if found == 0:
                found, times = value, times + (wanted in sizes)
            whole = found + 5 + (2 * sum(range(wanted)) if wanted in sizes else 0) + sum(range(max(sizes))) + sum(sizes)
            return whole, Counter({effect: count * times for effect, count in asked.items()})

        return self.add(row, text, means)


def program(number):
    maker = Maker(random.Random(seed * 1_000_003 + number))
    name, means = maker.make(frozenset(), 4)
    rounds = "\nfn main() {\n  for _ in 0..3 { print_line(\"${%s()}\") }\n}\n" % name
    return HEAD + "\n".join(maker.functions) + rounds, "%d\n" % means({})[0] * 3


def tried(number):
    text, wanted = program(number)
    path = os.path.join(folder, "tasks_%d.ast" % number)
    with open(path, "w") as file:
        file.write(text)
    try:
        ran = subprocess.run([asterion, "run", "--target", target, path], capture_output=True, text=True, timeout=120,
                             env={**os.environ, "ASTERION_CHECK_OBJECTS": "2"})
    except subprocess.TimeoutExpired:
        return "it does not end", path
    if ran.returncode == 0 and ran.stdout == wanted:
        os.remove(path)
        return None, path
    said = " | ".join(re.findall(r"(?m)^(?:error|panic|objects).*$", ran.stderr))
    return "wanted %r, but it said %r and %r, and ended with %d" % (wanted, ran.stdout[:200], said[:400], ran.returncode), path


count = Counter()
with ThreadPoolExecutor(int(os.environ.get("AT", "3"))) as runs:
    for problem, path in runs.map(tried, range(programs)):
        count["wrong" if problem else "right"] += 1
        if problem and count["wrong"] <= 10:
            print("FOUND", path, problem, flush=True)
print(seed, programs, dict(count))
sys.exit(1 if count["wrong"] else 0)
