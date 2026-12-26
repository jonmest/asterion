"""Builds functions with very many lines, and compares the time with that of functions with a tenth of them.

python3 long.py <asterion> <folder> [lines]

The steps of the compiler that look at a whole function have to look at each line a few times and not at every pair of
lines [ARC-20]. Some have a budget, and leave the rest of a function as it is when that is used up, so each program also
runs and has to print the right number.
"""
import os
import resource
import subprocess
import sys

# How often the time of the small function a large one may take. It would be 10 if each line took the same time, and 100
# if each took a look at all others.
MOST = 40
# Each name that the budget leaves keeps an array of its own, longer than the one before. So many lines with names can
# still run.
RUN = 10_000


def of_array(body):
    return """fn long(start: Array[i32]) -> Array[i32] {
  let mut all = start
%s  all
}

fn main() { print_line("${long([]).len()}") }
""" % body


def in_loop(body):
    return """fn long(count: i32) -> Array[i32] {
  let mut all: Array[i32] = []
  for _ in 0..count {
%s  }
  all
}

fn main() { print_line("${long(2).len()}") }
""" % body


def chain(lines):
    names = "".join("  let a%d = %s.push(%d)\n" % (at, "a%d" % (at - 1) if at else "all", at) for at in range(lines))
    return of_array(names + "  all = a%d\n" % (lines - 1)), lines if lines <= RUN else None


def pairs(lines):
    return of_array("".join("  let a%d = all.push(%d)\n  all = a%d\n" % (at, at, at) for at in range(lines // 2))), lines // 2 if lines <= RUN else None


def plain(lines):
    return of_array("".join("  all = all.push(%d)\n" % at for at in range(lines))), lines


def looped(lines):
    # A few more reach the limit for the types of one function.
    lines -= lines // 10
    return in_loop("".join("    all = all.push(%d)\n" % at for at in range(lines))), lines * 2


def unused(lines):
    """Each name needs the old value, so none can take its variable."""
    names = "".join("  let a%d = all.push(%d)\n" % (at, at) for at in range(lines))
    return of_array(names + "  all = a%d\n" % (lines - 1)), 1


def time_of(asterion, folder, form, lines):
    text, wanted = form(lines)
    path = os.path.join(folder, "long.ast")
    with open(path, "w", encoding="utf-8") as file:
        file.write(text)
    before = resource.getrusage(resource.RUSAGE_CHILDREN).ru_utime
    done = subprocess.run([asterion, "build", "--target", "browser", path], cwd=folder, capture_output=True, text=True)
    time = resource.getrusage(resource.RUSAGE_CHILDREN).ru_utime - before
    if done.returncode != 0:
        return time, done.stderr[-600:]
    if wanted is None:
        return time, ""
    ran = subprocess.run(["node", os.path.join(folder, "dist", "main.js")], capture_output=True, text=True)
    right = ran.stdout == "%d\n" % wanted
    return time, "" if right else "wanted %d, got %s" % (wanted, (ran.stdout + ran.stderr)[-600:])


def main():
    asterion, folder = os.path.realpath(sys.argv[1]), os.path.realpath(sys.argv[2])
    lines = int(sys.argv[3]) if len(sys.argv) > 3 else 100_000
    os.makedirs(folder, exist_ok=True)
    with open(os.path.join(folder, "package.json"), "w", encoding="utf-8") as file:
        file.write('{"type": "module"}')
    wrong = 0
    for form in (chain, pairs, plain, looped, unused):
        small, first = time_of(asterion, folder, form, lines // 10)
        large, second = time_of(asterion, folder, form, lines)
        problem = first or second or ("" if large < small * MOST else "it takes %d times as long" % (large / small))
        wrong += bool(problem)
        print("%s: %d lines %.1f s, %d lines %.1f s %s" % (form.__name__, lines // 10, small, lines, large, problem), flush=True)
    sys.exit(1 if wrong else 0)


if __name__ == "__main__":
    main()
