"""Runs programs on a quiet core, in turns, and says how far their times can be trusted."""

import os
import pathlib
import re
import statistics
import subprocess
import sys
from dataclasses import dataclass, field

from runner import programs

TURNS = 3
# How long one start of a program goes on. Node has compiled its code after about a tenth of it.
MILLISECONDS = 200
# A middle that is this much above the best round says that something came between.
LARGE_SPREAD = 0.10


@dataclass
class Times:
    """What was measured of one program in one language."""

    rounds: list = field(default_factory=list)
    memory: int = 0

    @property
    def best(self):
        return min(self.rounds)

    @property
    def middle(self):
        return statistics.median(self.rounds)


class Cores:
    """Which core did the least since the last look. A core shares its parts with its twin."""

    def __init__(self):
        self.allowed = sorted(os.sched_getaffinity(0))
        self.before = self.look()
        self.used = None
        self.others = []

    def look(self):
        busy = {}
        with open("/proc/stat") as file:
            for line in file:
                found = re.match(r"cpu(\d+) (.*)", line)
                if found:
                    numbers = [int(number) for number in found[2].split()]
                    busy[int(found[1])] = (sum(numbers) - numbers[3] - numbers[4], sum(numbers))
        return busy

    def quiet(self):
        """The core for the next program. Notes how busy all others were, for the note about the machine."""
        busy = self.busy_since_last()
        self.used = min([core for core in self.allowed if core != self.used] or self.allowed, key=busy.get)
        return self.used

    def quiet_ones(self, count):
        """The cores that did the least, for programs that use several."""
        busy = self.busy_since_last()
        return sorted(self.allowed, key=busy.get)[:count]

    def busy_since_last(self):
        """How much each core did since the last look, where its twin counts half."""
        now = self.look()
        load = {}
        for core in self.allowed:
            busy, whole = (now[core][at] - self.before[core][at] for at in (0, 1))
            load[core] = busy / whole if whole else 0
        self.before = now
        others = [share for core, share in load.items() if core != self.used]
        self.others.append(sum(others) / len(others))
        twins = {core: [load.get(other, 0) for other in twins_of(core)] for core in load}
        return {core: load[core] + max(twins[core], default=0) / 2 for core in load}

    def busy(self):
        """The share of the machine that other programs had."""
        return statistics.mean(self.others) if self.others else 0


def twins_of(core):
    """The other threads of the same core, which share its parts."""
    path = pathlib.Path(f"/sys/devices/system/cpu/cpu{core}/topology/thread_siblings_list")
    if not path.exists():
        return []
    return [int(other) for other in re.findall(r"\d+", path.read_text()) if int(other) != core]


def run_once(command, core, milliseconds, size, **more):
    """One start of a program: its lines, its memory in bytes, and what it wrote to its error output."""
    pin = (lambda: os.sched_setaffinity(0, {core})) if core is not None else None
    process = subprocess.Popen(
        [*map(str, command), size, str(milliseconds)],
        stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        preexec_fn=pin,
        env=programs.environment(**more),
    )
    lines = []
    memory = 0
    for line in process.stdout:
        lines.append(line.rstrip("\n"))
        memory = most_memory(process.pid) or memory
    errors = process.stderr.read()
    if process.wait() != 0 or not lines:
        sys.exit(f"{' '.join(map(str, command))} {size} ended with {process.returncode}\n{errors}")
    return [line.split(" ", 1) for line in lines], memory, errors


def most_memory(process):
    """The most memory that a process had until now, in bytes. What `wait4` says is at least that of Python."""
    try:
        with open(f"/proc/{process}/status") as file:
            found = re.search(r"VmHWM:\s*(\d+)", file.read())
    except OSError:
        return None
    return int(found[1]) * 1024 if found else None


def tiny(program):
    """Runs every language once with the tiny size, and compares with `programs.txt`."""
    for language in languages(program):
        lines, _, _ = run_once(programs.started(program, language), None, 0, program.tiny)
        if lines[0][1] != program.tiny_result:
            print(f"{program.group}/{program.name}: {language} gives {lines[0][1]}, not {program.tiny_result}")


def languages(program):
    return [language for language in program.languages if language != "ocaml" or programs.has_ocaml()]


def group(chosen, cores):
    """The times of all programs of a group, by program and language. Each turn goes through all of them."""
    times = {program.name: {language: Times() for language in languages(program)} for program in chosen}
    results = {}
    for turn in range(TURNS):
        for program in chosen:
            order = languages(program)
            order = order[turn % len(order):] + order[: turn % len(order)]
            for language in order:
                core = None if program.all_cores else cores.quiet()
                command = programs.started(program, language)
                lines, memory, _ = run_once(command, core, MILLISECONDS, program.size)
                results.setdefault(program.name, {}).setdefault(language, set()).update(line[1] for line in lines)
                found = times[program.name][language]
                # The first third is for starting: memory that is new, and code that is not compiled yet.
                found.rounds += [int(line[0]) for line in lines[len(lines) // 3:]]
                found.memory = max(found.memory, memory)
    for name, by_language in results.items():
        if len(set.union(*by_language.values())) != 1:
            sys.exit(f"{name} has different results: {by_language}")
    return times


def objects(program):
    """How many objects our program makes in one round, with those of its start. It is the same on every machine."""
    command = programs.started(program, "ours")
    _, _, errors = run_once(command, None, 0, program.size, ASTERION_CHECK_OBJECTS="1")
    found = re.search(r"objects made: (\d+)", errors)
    return int(found[1]) if found else None
