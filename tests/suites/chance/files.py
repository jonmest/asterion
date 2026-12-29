"""Files on the disk and files in memory do the same, for steps by chance.

python3 files.py <asterion> <folder> [seed] [count]
"""
import json
import os
import random
import shutil
import subprocess
import sys

HERE = os.path.dirname(os.path.realpath(__file__))
asterion, folder = sys.argv[1], sys.argv[2]
chance = random.Random(int(sys.argv[3]) if len(sys.argv) > 3 else 1)
count = int(sys.argv[4]) if len(sys.argv) > 4 else 1500
os.makedirs(folder, exist_ok=True)
shutil.rmtree(os.path.join(folder, "disk"), ignore_errors=True)
NAMES = ["a", "b", "d", "d/a", "d/b", "d/e", "d/e/a", "l", "d/l", "l/a", "l/e", "a/x", "no/a", "d//a", "./a"]
TARGETS = ["a", "b", "d", "d/e", "l", "../b", "..", "e", "no", "d/l", "."]
KINDS = ["write"] * 5 + ["create folder"] * 4 + ["link"] * 3 + ["append", "read", "copy", "copy", "move", "move", "move", "remove", "remove", "remove all", "list", "exists", "info", "link info", "link target", "real path", "inside", "same", "copy folder", "size", "walk", "find", "replace", "replace", "locked", "open", "open", "open", "close", "f read", "f line", "f write", "f write", "f seek", "f position", "f size", "f info", "f read at", "f write at"]


def step():
    kind = chance.choice(KINDS)
    a, b = chance.choice(NAMES), chance.choice(NAMES)
    if kind == "link":
        a = chance.choice(TARGETS)
    if kind == "inside":
        b = chance.choice(NAMES + ["../a", "/etc", "l/../a", ""])
    return {"kind": kind, "a": a, "b": b, "number": chance.randint(0, 999)}


def run(scripts):
    json.dump(scripts, open(os.path.join(folder, "steps.json"), "w"))
    done = subprocess.run(["dist/main", "steps.json"], cwd=folder, capture_output=True, text=True, timeout=100)
    if done.returncode:
        print(done.stderr[-3000:])
        sys.exit(1)
    return json.load(open(os.path.join(folder, "found.json")))


def plain(text):
    """Which of two reasons comes first is not the same where a link leads through a file."""
    return text.replace(": NoFolder", ": Exists") if text.startswith("create the folder") else text


def first(pair):
    return next((at for at, (one, two) in enumerate(zip(*pair)) if plain(one) != plain(two)), None)


shutil.copy(os.path.join(HERE, "files.ast"), folder)
subprocess.run([asterion, "build", "files.ast"], cwd=folder, check=True, capture_output=True)
scripts = [[step() for _ in range(chance.randint(3, 25))] for _ in range(count)]
wrong = {}
for script, pair in zip(scripts, run(scripts)):
    at = first(pair)
    if at is not None:
        wrong.setdefault((script[at]["kind"], pair[0][at].split(" ")[-1][:12], pair[1][at].split(" ")[-1][:12]), (script[: at + 1]))
print(count, "scripts,", len(wrong), "kinds of difference")
for kind, script in list(wrong.items())[:12]:
    # Leaves out steps that the difference does not need.
    at = 0
    while at < len(script) - 1:
        shorter = script[:at] + script[at + 1:]
        pair = run([shorter])[0]
        if first(pair) == len(shorter) - 1:
            script = shorter
        else:
            at += 1
    pair = run([script])[0]
    print("  ", "; ".join("%s %s %s %d" % (one["kind"], one["a"], one["b"], one["number"]) for one in script))
    print("      disk:  ", pair[0][-1][:200])
    print("      memory:", pair[1][-1][:200])
sys.exit(1 if wrong else 0)
