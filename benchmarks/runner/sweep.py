"""The group `sweep`: every function of the basic types with a few items and with many."""

import json
import statistics
import subprocess

from runner import measure, programs, report

FOLDER = programs.HERE / "sweep"
SIZES = [4000, 16000, 64000]
# What a processor keeps close to it is full at the largest size, so a time for each item that is a little
# longer says nothing. The square of the size would be 16.
MOST_GROWTH = 4
# How many times slower than Go something may be before it is listed.
MOST_AGAINST_GO = 3
# What takes a shorter time than this, in microseconds, is not measured well enough to say anything.
SHORTEST = 50


def run(cores, keep, now):
    """Measures all cases, and lists the ones to look at."""
    build()
    ours, go = {}, {}
    for _ in range(2):
        measured([programs.OUT / "ours/sweep/dist/main"], cores, ours)
        measured([programs.OUT / "go/sweep"], cores, go)
    print(f"\nsweep: {len(ours)} cases, {len(go)} of them in Go too")
    show_growth(ours)
    show_against_go(ours, go)
    show_changes(ours, go)
    numbers = {name: {"us": times, "go_us": go.get(name)} for name, times in ours.items()}
    report.save(report.LAST, "sweep", numbers, now)
    if keep:
        report.save(report.KEPT, "sweep", numbers, now)


def build():
    main = FOLDER / "ours.ast"
    others = [file for file in sorted(FOLDER.glob("*.ast")) if file != main]
    programs.build_ours("sweep", [main, *others])
    (programs.OUT / "go").mkdir(parents=True, exist_ok=True)
    programs.call(["go", "build", "-o", programs.OUT / "go/", "./sweep"], cwd=programs.HERE)


def measured(command, cores, found):
    """The best times of all cases until now, in microseconds for each size."""
    core = cores.quiet()
    done = subprocess.run(
        ["taskset", "--cpu-list", str(core), *map(str, [*command, *SIZES])],
        stdin=subprocess.DEVNULL, capture_output=True, text=True, check=True, env=programs.environment(),
    )
    for line in done.stdout.splitlines():
        name, *times = line.split("|")
        times = [int(time) for time in times]
        # A case that is too slow for the largest size has fewer times.
        found[name] = [min(pair) for pair in zip(times, found.get(name, times))]


def growth(times):
    """How many times longer one item takes among many than among a few."""
    many = SIZES[len(times) - 1]
    return times[-1] / many / (max(times[0], 1) / SIZES[0]) if times[-1] >= SHORTEST else 1


def show_growth(ours):
    print("What takes longer for each item the more there are:")
    slow = [(growth(times), name, times) for name, times in ours.items() if growth(times) > MOST_GROWTH]
    for grown, name, times in sorted(slow, reverse=True):
        print(f"  {grown:6.0f}x  {name}: {times[-1] / 1000:.0f} ms for {SIZES[len(times) - 1]:,}")
    if not slow:
        print("  nothing")


def show_against_go(ours, go):
    print(f"What takes more than {MOST_AGAINST_GO} times as long as in Go, with nanoseconds for each item:")
    for ratio, name, times, other in sorted(against(ours, go), reverse=True):
        each = lambda time: time * 1000 / SIZES[len(times) - 1]
        print(f"  {ratio:6.0f}x  {name}: {each(times[-1]):,.1f}, Go {each(other):,.1f}")


def against(ours, go):
    for name, times in ours.items():
        if name in go and times[-1] >= SHORTEST:
            other = max(go[name][len(times) - 1], 1)
            if times[-1] / other > MOST_AGAINST_GO:
                yield times[-1] / other, name, times, other


def show_changes(ours, go):
    """What became slower than in the kept numbers. Single cases are short, so only large changes count."""
    kept = json.loads(report.KEPT.read_text()).get("sweep") if report.KEPT.exists() else None
    if kept is None:
        print("There are no kept numbers of this group: `--keep` keeps these.")
        return
    # The cases of Go are the same as before, so what they need more is the machine.
    pairs = [(times[-1], (kept["programs"].get(name) or {}).get("go_us")) for name, times in go.items()]
    slowness = statistics.median([time / old[-1] for time, old in pairs if old and old[-1] >= SHORTEST] or [1])
    for name, times in ours.items():
        old = kept["programs"].get(name)
        if old is None or len(old["us"]) != len(times) or max(times[-1], old["us"][-1]) < SHORTEST:
            continue
        ratio = times[-1] / max(old["us"][-1], 1) / slowness
        if ratio > 1.5:
            print(f"  SLOWER  {name}: {ratio:.1f} times the time of {kept['commit'][:9]}")
        elif ratio < 1 / 1.5:
            print(f"  faster  {name}: {1 / ratio:.1f} times as fast as {kept['commit'][:9]}")
