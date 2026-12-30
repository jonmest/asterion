"""The tables, the file with the numbers, and the comparison with those that are kept."""

import json
import os
import pathlib
import platform
import re
import statistics
import subprocess

from runner import measure, programs

KEPT = programs.HERE / "results.json"
LAST = programs.OUT / "last.json"
NAMES = {"ours": "Asterion", "rust": "Rust", "go": "Go", "node": "Node", "ocaml": "OCaml"}
# A change of the best time that is smaller than this says nothing, also if both runs were quiet.
NOISE = 0.10


def facts():
    """The machine and the versions, without a name of a person or of a computer."""
    said = lambda *command: programs.call(command, cwd=programs.COMPILER).strip()
    cpu = re.search(r"model name\s*: (.*)", pathlib.Path("/proc/cpuinfo").read_text())
    memory = re.search(r"MemTotal: *(\d+)", pathlib.Path("/proc/meminfo").read_text())
    versions = {
        "ours": said(programs.ASTERION, "--version"),
        "rust": said("rustc", "--version"),
        "go": said("go", "version"),
        "node": said("node", "--version"),
    }
    if programs.has_ocaml():
        versions["ocaml"] = said("ocamlfind", "ocamlopt", "-version")
    changed = subprocess.run(["git", "diff", "--quiet", "HEAD"], cwd=programs.HERE).returncode != 0
    return {
        "commit": said("git", "rev-parse", "HEAD") + (" with changes" if changed else ""),
        "machine": f"{cpu[1] if cpu else platform.machine()}, {os.cpu_count()} threads, "
        f"{int(memory[1]) // 1_000_000} GB, {platform.system()} {platform.release().split('-')[0]}",
        "versions": versions,
    }


def of_group(times, more):
    """The numbers of a group for the file. `more` has what is known only of our program, by its name."""
    found = {}
    for name, by_language in times.items():
        found[name] = {
            language: {
                "best_us": max(round(one.best), 1),
                "middle_us": round(one.middle),
                "memory_kb": one.memory // 1024,
            }
            for language, one in by_language.items()
        }
        found[name]["ours"].update(more.get(name, {}))
    return found


def compared(ours, other):
    """How many times slower we are, or faster."""
    ratio = ours / max(other, 1)
    return f"{ratio:.1f}x" if ratio >= 0.95 else f"{1 / ratio:.1f}x faster"


def is_noisy(one):
    return one["middle_us"] / one["best_us"] - 1 > measure.LARGE_SPREAD


def table(rows):
    """Lines of text, with columns that are as wide as they need to be."""
    widths = [max(len(row[at]) for row in rows) for at in range(len(rows[0]))]
    rows = [rows[0], ["-" * width for width in widths], *rows[1:]]
    cell = lambda at, text: text.ljust(widths[at]) if at == 0 else text.rjust(widths[at])
    return ["| " + " | ".join(cell(at, text) for at, text in enumerate(row)) + " |" for row in rows]


def show(group, numbers):
    """The table of a group: our times, and how many times slower we are than each other language."""
    others = [language for language in NAMES if language != "ours" and any(language in one for one in numbers.values())]
    rows = [[group, "best ms", "middle ms", "objects", "MB", "file MB", "build ms",
             *[f"than {NAMES[other]}" for other in others]]]
    for name, by_language in numbers.items():
        ours = by_language["ours"]
        row = [name, f"{ours['best_us'] / 1000:.1f}", f"{ours['middle_us'] / 1000:.1f}" + "~" * is_noisy(ours)]
        row += [f"{ours['objects']:,}" if "objects" in ours else ""]
        row += [f"{ours['memory_kb'] / 1024:.0f}" if ours["memory_kb"] else ""]
        row += [f"{ours['file_kb'] / 1024:.1f}" if "file_kb" in ours else "", str(ours.get("build_ms", ""))]
        for other in others:
            one = by_language.get(other)
            row.append(compared(ours["best_us"], one["best_us"]) + "~" * is_noisy(one) if one else "")
        rows.append(row)
    middles = against(numbers.values())
    rows.append(["middle", *[""] * 6, *[compared(middles[other], 1) for other in others]])
    print("\n".join(["", *table(rows)]))


def against(programs_of_groups):
    """For each other language, the middle of how many times slower we are (geometric)."""
    ratios = {}
    for by_language in programs_of_groups:
        for other, one in by_language.items():
            if other != "ours":
                ratios.setdefault(other, []).append(by_language["ours"]["best_us"] / one["best_us"])
    return {other: statistics.geometric_mean(found) for other, found in ratios.items()}


def changes(group, numbers):
    """Prints what became slower or faster than in the kept numbers by more than the noise, beside how the other
    languages did, and what makes other objects. Gives how each of our numbers changed: 2 is twice as much as before."""
    kept = json.loads(KEPT.read_text()).get(group) if KEPT.exists() else None
    if kept is None:
        print("There are no kept numbers of this group: `--keep` keeps these.")
        return {}
    changed = {}
    for name, by_language in numbers.items():
        before = kept["programs"].get(name)
        if before is None:
            continue
        ours, old = by_language["ours"], before["ours"]
        times = ours["best_us"] / old["best_us"] / slowness(by_language, before)
        changed[name] = {"time": times, **{
            part: ours[key] / old[key]
            for part, key in [("memory", "memory_kb"), ("file", "file_kb"), ("time to build", "build_ms")]
            if ours.get(key) and old.get(key)
        }}
        noise = max(NOISE, *[one["middle_us"] / one["best_us"] - 1 for one in [*by_language.values(), old]])
        if times > 1 + noise:
            print(f"  SLOWER  {name}: {times:.2f} times the time of {kept['commit'][:9]}")
        elif times < 1 / (1 + noise):
            print(f"  faster  {name}: {1 / times:.2f} times as fast as {kept['commit'][:9]}")
        # Tasks that wait for each other make a few more or less each time.
        if abs(ours.get("objects", 0) - old.get("objects", 0)) > old.get("objects", 0) / 100:
            print(f"  objects {name}: {old.get('objects')} before, {ours.get('objects')} now")
    return changed


def slowness(by_language, before):
    """How many times slower the other languages are than in the kept numbers. Their programs are the same, so it is
    the machine: another one, or one that is busy."""
    others = [other for other in by_language if other != "ours" and other in before]
    ratios = [by_language[other]["best_us"] / before[other]["best_us"] for other in others]
    return statistics.geometric_mean(ratios) if ratios else 1


def summary(numbers, changed):
    """The middle over all programs of a run, and how they changed since the kept numbers."""
    middles = ", ".join(f"{one:.1f}x slower than {NAMES[other]}" for other, one in against(numbers.values()).items())
    print(f"\nAll {len(numbers)} programs, the middle: {middles}")
    if not changed:
        return
    middle = {
        part: statistics.geometric_mean(one[part] for one in changed.values() if part in one)
        for part in ("time", "memory", "file", "time to build")
    }
    print("Against the kept numbers, the middle: " + ", ".join(f"{part} {one:.2f}" for part, one in middle.items()))
    in_order = sorted(changed, key=lambda name: changed[name]["time"])
    faster = [name for name in in_order if changed[name]["time"] < 1]
    shown = lambda name: f"{name}, {changed[name]['time']:.2f} times the time"
    if faster:
        print(f"The largest gain: {shown(faster[0])}. The smallest gain: {shown(faster[-1])}.")
    if changed[in_order[-1]]["time"] > 1:
        print(f"The largest loss: {shown(in_order[-1])}.")


def save(path, group, numbers, now):
    """Puts the numbers of a group into a file, beside those of the other groups."""
    all_groups = json.loads(path.read_text()) if path.exists() else {}
    all_groups[group] = {**now, "programs": numbers}
    path.write_text(written(all_groups))


def written(all_groups):
    """JSON with a line for each program, so that a change of the file can be read."""
    groups = []
    for group, found in all_groups.items():
        parts = [f"  {json.dumps(name)}: {json.dumps(part)}" for name, part in found.items() if name != "programs"]
        lines = [f"   {json.dumps(name)}: {json.dumps(one)}" for name, one in found["programs"].items()]
        parts.append("  \"programs\": {\n" + ",\n".join(lines) + "\n  }")
        groups.append(f" {json.dumps(group)}: {{\n" + ",\n".join(parts) + "\n }")
    return "{\n" + ",\n".join(groups) + "\n}\n"
