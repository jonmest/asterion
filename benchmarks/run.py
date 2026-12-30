"""Measures how fast programs in Asterion are, against Rust, Go, and Node. `README.md` says what and how.

just bench                    every group but `services` and `held-back`, in about five minutes
just bench basics             one group
just bench sieve trees        some programs
just bench services           the web services: needs Docker, and says how to get the client of Node
just bench held-back          the programs that nobody looks at while working on speed
just bench --keep             also writes the numbers into `results.json`, with which later runs are compared
just bench --tiny             only runs every program once with a tiny size, and compares what comes out
"""

import argparse
import sys

from runner import around, measure, programs, report, services, sweep

# Groups that are not in `programs.txt`, because they measure something else than one program after the other.
OTHERS = {"sweep": sweep.run, "around": around.run, "services": services.run}

# The group that is measured only if somebody names it.
HELD_BACK = "held-back"


def main():
    options = arguments()
    known = programs.read()
    wanted = set(options.which)
    unknown = wanted - {word for one in known for word in (one.group, one.name)} - set(OTHERS)
    if unknown:
        sys.exit(f"there is no group and no program {', '.join(sorted(unknown))}")
    chosen = [one for one in known if (one.group != HELD_BACK if not wanted else {one.group, one.name} & wanted)]
    if options.keep and wanted - {one.group for one in known} - set(OTHERS):
        sys.exit("`--keep` keeps whole groups, so that all numbers of one are from the same run")
    if chosen:
        programs.build(chosen)
    if options.tiny:
        for program in chosen:
            measure.tiny(program)
        return

    now = report.facts()
    print(f"{now['machine']}, {now['commit'][:9]}")
    cores = measure.Cores()
    numbers, changed = {}, {}
    for group in dict.fromkeys(program.group for program in chosen):
        members = [program for program in chosen if program.group == group]
        found, different = measure_group(group, members, cores, options.keep, now)
        numbers.update(found)
        changed.update(different)
    for name, run in OTHERS.items():
        # The services need containers, so nobody gets them without asking.
        if name in wanted or not wanted and name != "services":
            run(cores, options.keep, now)

    if numbers:
        report.summary(numbers, changed)
    print("\n`x` is how many times slower Asterion is. `~`: the rounds differ by more than a tenth, so look twice.")
    if cores.busy() > 0.15:
        print(f"The machine is busy: other programs had {cores.busy():.0%} of it. Small differences say nothing.")


def arguments():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("which", nargs="*", help="groups or programs")
    parser.add_argument("--keep", action="store_true")
    parser.add_argument("--tiny", action="store_true")
    return parser.parse_args()


def measure_group(group, members, cores, keep, now):
    """Prints the table of a group. Gives its numbers, and how they changed since the kept ones."""
    times = measure.group(members, cores)
    more = {}
    for program in members:
        size, milliseconds = programs.weight(program)
        more[program.name] = {
            "objects": measure.objects(program), "file_kb": size // 1024, "build_ms": milliseconds,
        }
    numbers = report.of_group(times, more)
    report.show(group, numbers)
    changed = report.changes(group, numbers, now)
    report.save(report.LAST, group, numbers, now)
    if keep:
        report.save(report.KEPT, group, numbers, now)
    return numbers, changed


main()
