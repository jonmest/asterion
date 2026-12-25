"""A connection in memory (`tcp.answered`) does what one of this machine does, for steps by chance.

python3 connections.py <asterion> <folder> [seed] [count]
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
count = int(sys.argv[4]) if len(sys.argv) > 4 else 2000
os.makedirs(folder, exist_ok=True)
TEXTS = ["", "a", "a b", "\u00e4", "x" * 70, "\r", "a\rb", " ", "\U0001f600"]


def script():
    """Steps that never wait for something that does not come: `there` is what the server has sent and nobody read."""
    steps, there, is_over = [], b"", False

    def step(kind, text="", number=0):
        steps.append({"kind": kind, "text": text, "number": number})

    for _ in range(chance.randint(1, 9)):
        pick = chance.random()
        if pick < 0.5 and not is_over:
            word, text = chance.choice(["echo", "echo", "open", "parts", "bytes", "large", "nothing", "end", "fail", "close"]), chance.choice(TEXTS)
            step("write", word + " " + text + chance.choice(["\n", "\n", "\r\n"]))
            # A `\r` before the end of a line is a part of the end.
            line = text[:-1] if text.endswith("\r") else text
            there += {"echo": line + "\n", "open": line, "parts": line + "\r\n", "large": "x" * 200000 + "\n"}.get(word, "").encode()
            there += b"\xff\xfe\n" if word == "bytes" else b""
            is_over = word in ("end", "fail", "close")
        elif pick < 0.75 and (b"\n" in there or is_over):
            step("line")
            line, _, rest = there.partition(b"\n")
            there = rest if len(line) < 65536 else None
        elif pick < 0.85 and (b"\n" in there or is_over):
            step("short line", number=chance.choice([1, 5, 70, 71]))
            there = None
        elif there or is_over:
            size = chance.randint(1, 80)
            if len(there) >= size or is_over:
                step("bytes", number=size)
                there = there[size:]
        if there is None:
            # What is left after a line that is too long is for nobody.
            break
    if chance.random() < 0.3:
        step("close")
        for _ in range(chance.randint(0, 2)):
            step(chance.choice(["line", "bytes", "write", "close"]), "echo a\n", 3)
    return steps


scripts = [script() for _ in range(count)]
json.dump(scripts, open(os.path.join(folder, "steps.json"), "w"))
shutil.copy(os.path.join(HERE, "connections.ast"), folder)
subprocess.run([asterion, "build", "connections.ast"], cwd=folder, check=True, capture_output=True)
done = subprocess.run(["dist/main", "steps.json"], cwd=folder, capture_output=True, text=True, timeout=300)
if done.returncode:
    print(done.stderr[-3000:])
    sys.exit(1)
real, in_memory = json.load(open(os.path.join(folder, "found.json")))
wrong = [(steps, one, two) for steps, one, two in zip(scripts, real, in_memory) if one != two]
print(count, "scripts,", len(wrong), "different,", sum(one == ["waits"] for one in real), "wait")
for steps, one, two in sorted(wrong, key=lambda each: len(each[0]))[:8]:
    print("  ", [(step["kind"], step["text"][:20], step["number"]) for step in steps])
    print("      network:", str(one)[-260:])
    print("      memory: ", str(two)[-260:])
sys.exit(1 if wrong else 0)
